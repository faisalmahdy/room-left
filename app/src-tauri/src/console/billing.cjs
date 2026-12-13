// Run by Room Left in a dedicated Comet data directory. Uses only Node built-ins.
// The interactive sign-in window never has an automation connection.
"use strict";
const {spawn} = require("node:child_process");
const {once} = require("node:events");
const {setTimeout: delay} = require("node:timers/promises");

const billing = "https://platform.claude.com/spending/billing";
function isBilling(url) {
  try {
    const {origin, pathname, username, password} = new URL(url);
    return !username && !password && origin === "https://platform.claude.com" &&
      /^\/(?:spending|settings)\/billing\/?$/.test(pathname);
  } catch {
    return false;
  }
}

// This function executes in the top-level document. Return only a short
// sequence of eligible labels and amounts, preserving breaks between them.
function visibleBalances() {
  if (window !== window.top || !isBilling(location.href) || document.readyState !== "complete") return [];
  // Console also renders its sign-in screen directly at the Billing URL.
  // A landing page can include sample prices, so check before reading amounts.
  const content = document.body.innerText;
  if (!/\b(?:credit balance|promotional credits?)\b/i.test(content)) {
    const controls = Array.from(document.querySelectorAll("button,a,[role=button]"))
      .filter(element => element.getClientRects().length)
      .map(element => element.innerText?.trim() || "");
    if (controls.some(label => /^continue with (google|email|sso)$/i.test(label)) &&
        controls.some(label => /^(log in|sign in|continue with email)$/i.test(label))) {
      return "signin";
    }
  }
  const lines = [];
  for (const raw of content.split(/\r?\n/)) {
    const text = raw.trim().toLowerCase().replace(/\s+/g, " ");
    if (!text) continue;
    if (text.length <= 100 && /^(?:credit balance|available credit balance|prepaid credit balance|promotional credits?|(?:us)?\$|of promotional credit)/.test(text) &&
        /^[a-z0-9 $.,:]+$/.test(text)) {
      lines.push(text);
    } else if (/^(?:of|spent|used|granted)\b|^\//.test(text)) {
      lines.push(text.startsWith("/") ? "/" : text.split(" ")[0]);
    } else if (lines.length && lines.at(-1)) {
      lines.push("");
    }
    if (lines.length > 128) return [];
  }
  return lines;
}

// A private, inherited pipe to this one child. No listening socket and no
// discovery of running browsers. No network, cookie or storage inspection.
async function withComet(executable, run) {
  const child = spawn(executable, [
    "--user-data-dir=" + process.cwd(), "--no-first-run", "--no-default-browser-check",
    "--disable-background-mode", "--disable-sync", "--headless", "--window-size=1280,1000",
    "--remote-debugging-pipe", "about:blank"
  ], {windowsHide:true, stdio:["ignore","ignore","ignore","pipe","pipe"]});
  const closed = once(child, "exit").catch(() => null);
  const [, , , writer, reader] = child.stdio;
  let seq = 0, buffer = "";
  const pending = new Map();
  function send(method, params = {}, sessionId) {
    return new Promise((resolve, reject) => {
      if (writer.destroyed) return reject(new Error());
      const id = ++seq;
      pending.set(id, {resolve, reject});
      writer.write(JSON.stringify({id, method, params, sessionId}) + "\0");
    });
  }
  function abort() {
    for (const request of pending.values()) request.reject(new Error());
    pending.clear();
  }
  writer.on("error", abort);
  reader.on("error", abort);
  reader.on("close", abort);
  reader.setEncoding("utf8");
  reader.on("data", part => {
    buffer += part;
    if (buffer.length > 1024 * 1024) return child.kill();
    let end;
    while ((end = buffer.indexOf("\0")) >= 0) {
      const line = buffer.slice(0, end);
      buffer = buffer.slice(end + 1);
      let message;
      try { message = JSON.parse(line); } catch { continue; }
      const request = pending.get(message.id);
      if (!request) continue;
      pending.delete(message.id);
      if (message.error) request.reject(new Error());
      else request.resolve(message.result);
    }
  });
  const deadline = setTimeout(() => child.kill(), 29000);
  try {
    const {targetId} = await send("Target.createTarget", {url:"about:blank"});
    const {sessionId} = await send("Target.attachToTarget", {targetId, flatten:true});
    const page = (method, params) => send(method, params, sessionId);
    return await run(page, async () => (await send("Target.getTargetInfo", {targetId})).targetInfo.url);
  } finally {
    send("Browser.close").catch(() => {});
    await Promise.race([closed, delay(2500, null, {ref:false})]);
    if (child.exitCode == null) child.kill();
    clearTimeout(deadline);
  }
}

async function read(page, url) {
  const navigation = await page("Page.navigate", {url:billing});
  if (navigation.errorText) return {status:"error"};
  const expression = "(() => { " + isBilling + "; return (" + visibleBalances + ")() })()";
  let last = "", repeats = 0, away = 0;
  // Billing is a client-rendered page. Allow redirects, then require three
  // matching readings to avoid capturing a transient placeholder.
  for (let i = 0; i < 25; i++) {
    await delay(800);
    if (!isBilling(await url())) {
      if (++away >= 6) return {status:"signin"};
      repeats = 0;
      continue;
    }
    // Comet can replace the page's initial execution context on startup.
    const evaluation = await page("Runtime.evaluate", {expression, returnByValue:true}).catch(() => null);
    const rows = evaluation?.result?.value;
    if (rows === "signin") {
      if (++away >= 6) return {status:"signin"};
      repeats = 0;
      continue;
    }
    away = 0;
    if (!Array.isArray(rows) || !rows.some(line => line.includes("$"))) {
      repeats = 0;
      continue;
    }
    const key = JSON.stringify(rows);
    repeats = key === last ? repeats + 1 : 1;
    last = key;
    if (repeats >= 3 && isBilling(await url())) return {status:"ok", rows};
  }
  return {status:"unreadable"};
}

function main() {
  withComet(process.argv[1], read)
    .catch(() => ({status:"error"}))
    .then(result => process.stdout.write(JSON.stringify(result)));
}

module.exports = {withComet, read, visibleBalances, isBilling};
