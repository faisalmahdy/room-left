// Exercise the background worker with a disposable Comet profile and synthetic
// Billing pages. No credentials, saved accounts or network requests needed.
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const {chromium} = require("playwright-core");
const {withComet, read, isBilling} = require("../app/src-tauri/src/console/billing.cjs");

async function test() {
  const exe = process.env.CHROME_PATH;
  const previous = process.cwd();
  const scratch = await fs.mkdtemp(path.join(os.tmpdir(),"roomleft-comet-check-"));
  try {
    process.chdir(scratch);
    await withComet(exe, async (page, url) => {
      assert.equal(await url(), "about:blank");
      const reply = await page("Runtime.evaluate", {expression:"6 * 7", returnByValue:true});
      assert.equal(reply.result.value, 42);
    });
  } finally {
    process.chdir(previous);
    if (path.dirname(scratch) === os.tmpdir() && path.basename(scratch).startsWith("roomleft-comet-check-")) {
      await fs.rm(scratch, {recursive:true,force:true,maxRetries:4,retryDelay:400});
    }
  }

  for (const url of ["https://platform.claude.com.evil.invalid/spending/billing",
    "https://platform.claude.com/spending/billing/other", "https://example.org/#/spending/billing",
    "http://platform.claude.com/settings/billing"]) assert.equal(isBilling(url), false);
  assert(isBilling("https://platform.claude.com/settings/billing/?via=fixture"));
  const browser = await chromium.launch({executablePath:exe, headless:true});
  try {
    const page = await browser.newPage();
    // Comet can reload the first page as a disposable profile starts. Keep
    // that navigation separate from the fixture's delayed amount timer.
    if (/comet\.exe$/i.test(exe || "")) {
      await page.goto("data:text/html,<title>Comet startup</title>");
      await page.waitForEvent("framenavigated", {predicate:frame => frame === page.mainFrame(),timeout:2300})
        .catch(error => { if (error.name !== "TimeoutError") throw error; });
    }
    const session = await page.context().newCDPSession(page);
    await page.route("**/*", route => route.fulfill({contentType:"text/html",body:
      "<title>Room Left fixture</title><h2>Credit balance</h2><div>US$0.00</div>" +
      "<div hidden>US$800 promotional credits available</div><p>private@example.invalid</p>" +
      "<script>setTimeout(()=>document.body.insertAdjacentHTML('beforeend'," +
      "'<div>US$17.81 promotional credit available</div>'),1100)</script>"}));
    const actual = await read((method,params) => session.send(method,params), () => page.url());
    assert.equal(actual.status,"ok");
    assert.deepEqual(actual.rows,["credit balance","us$0.00","","us$17.81 promotional credit available"]);
    // A fresh navigation may retain the exact Billing URL while signed out.
    await page.route("**/*", route => route.fulfill({contentType:"text/html",body:
      "<h1>Build on the Claude Platform</h1><button>Continue with Google</button>" +
      "<button>Continue with email</button><a>Log in</a><div>US$55.00</div>"}));
    const signedOut = await read((method,params) => session.send(method,params), () => page.url());
    assert.deepEqual(signedOut, {status:"signin"});
    let commands = [];
    const redirected = await read(async method => {commands.push(method);return {};},
      () => "https://platform.claude.com/login");
    assert.equal(redirected.status, "signin");
    assert.deepEqual(commands, ["Page.navigate"]);
    console.log("Comet worker, URL checks, delayed balances and sign-in handling passed.");
  } finally {
    await browser.close();
  }
}
test().catch(error => { console.error(error); process.exitCode = 1; });
