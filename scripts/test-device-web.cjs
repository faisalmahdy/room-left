// The private page and every fetch run against fixtures, even if a developer
// happens to be connected to Tailscale while running the suite.
const assert = require("node:assert/strict");
const {createHash} = require("node:crypto");
const {readFileSync} = require("node:fs");
const path = require("node:path");

module.exports = async function testDeviceWeb(browser) {
  const html = readFileSync(path.join(__dirname, "../android/server/devices.html"),"utf8").replaceAll("\r\n","\n");
  const hashes = ["style","script"].map(tag => {
    const code = html.split(`<${tag}>`)[1].split(`</${tag}>`)[0];
    return `${tag}-src 'sha256-${createHash("sha256").update(code).digest("base64")}'`;
  });
  const policy = `default-src 'none'; base-uri 'none'; connect-src 'self'; frame-ancestors 'none'; form-action 'none'; img-src data:; ${hashes.join("; ")}`;
  const origin = "https://workshop.example.ts.net:8443";
  const GiB = 2 ** 30;
  const memory = (n, left) => ({total:n*GiB, available:left*GiB});
  const disk = (name,format,n,left) => ({name,format,...memory(n,left),removable:false});
  const now = Date.parse("2026-12-01T12:00:00Z");
  const feed = {version:1, generatedAt:now, selfId:"server", viewerId:"tablet", devices:[
    {id:"server",name:"workshop",os:"linux",online:true,sample:{at:now,memory:memory(16,8),
      disks:[{...disk("/","btrfs",256,26),free:28*GiB},{...disk("Removable 2","ntfs3",32,22),removable:true}],swap:memory(16,0)}},
    {id:"pc",name:"studio-laptop",os:"windows",online:true,sample:{at:now-3000,memory:memory(32,12.5),
      disks:[disk("C:","NTFS",512,200),disk("D:","NTFS",1024,800)]}},
    {id:"tablet",name:"drawing-tablet",os:"iOS",online:true,sample:null},
    {id:"mac",name:"travel-macbook",os:"macOS",online:false,lastSeen:now-3600000,sample:null}
  ]};
  const page = await browser.newPage({viewport:{width:1100,height:880},colorScheme:"dark",serviceWorkers:"block"});
  page.setDefaultTimeout(6000);
  const errors = [], calls = [];
  let online = true;
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", m => { if (m.type() === "error" && /content.security.policy/i.test(m.text())) errors.push(m.text()); });
  await page.route("**/*", async route => {
    const req = route.request();
    if (req.url() === origin + "/devices" && req.method() === "GET")
      return route.fulfill({body:html,contentType:"text/html; charset=utf-8",headers:{"Content-Security-Policy":policy}});
    if (req.url() !== origin + "/v1/capacity" || req.method() !== "GET") {
      errors.push("Unexpected URL or method");
      return route.abort();
    }
    calls.push(req.method());
    return online ? route.fulfill({json:feed}) : route.fulfill({status:503});
  });
  await page.clock.install({time:new Date(now)});
  await page.goto(origin + "/devices");
  await page.clock.runFor(21000);
  assert.equal(calls.length, 0, "manual by default, including on load");
  await page.locator("#refresh").click();
  await page.locator(".card.live").first().waitFor();
  await page.clock.runFor(11000);
  assert.equal(calls.length, 1, "manual refresh runs just once");
  const fit = async () => {
    const overflow = await page.evaluate(() => [...document.querySelectorAll("body,.tabs button,article,.row,.identity,.metric")]
      .filter(node => node.scrollWidth > node.clientWidth + 1).map(node => node.tagName + node.className));
    assert.deepEqual(overflow,[]);
  };
  const capture = async name => {
    if (process.env.DEVICE_DOCS) await page.screenshot({fullPage:true,path:path.join(process.env.DEVICE_DOCS,name+".png")});
  };
  assert.equal(await page.locator(".card.live").count(), 2);
  assert.equal(await page.locator(".peer").count(), 2);
  assert.equal(await page.locator(".metric.low").count(), 1);
  assert.equal(await page.locator(".metric.urgent").count(), 0, "ignore swap pressure");
  assert.match(await page.locator("#cards").innerText(), /2 GiB reserved/);
  assert.match(await page.locator("#waiting").innerText(), /This device/);
  assert.match(await page.locator("#command").textContent(), /pyz workshop$/);
  await fit();
  await capture("device-browser");
  await page.setViewportSize({width:375,height:780});
  await page.emulateMedia({colorScheme:"light"});
  await fit();
  await capture("device-browser-phone");
  const clickTab = name => page.locator(`[data-filter="${name}"]`).click();
  await clickTab("low");
  assert.equal(await page.locator(".card").count(), 1);
  await clickTab("offline");
  assert.match(await page.locator("#waiting").innerText(), /travel-macbook/);
  await clickTab("all");
  feed.devices[0].name = "a".repeat(63);
  feed.devices[1].name = "<img src=x onerror=alert(1)>";
  feed.devices[0].sample.at -= 46000;
  await page.locator("#refresh").click();
  await page.getByText("<img src=x onerror=alert(1)>",{exact:true}).waitFor();
  assert.equal(await page.locator("article img").count(),0);
  assert.equal(await page.locator(".card.live").count(),1);
  assert.equal(await page.locator(".metric.low").count(),0);
  await page.setViewportSize({width:320,height:600});
  await fit();
  online = false;
  await page.locator("#refresh").click();
  await page.locator("#problem").waitFor();
  assert.equal(await page.locator(".card.live").count(),0);
  assert.equal(await page.locator(".card.past").count(),2);
  online = true;
  const attempts = calls.length;
  await page.clock.runFor(10500);
  assert.equal(calls.length, attempts, "manual mode never retries after failure");
  await page.locator("#auto").check();
  await page.locator(".card.live").first().waitFor();
  await page.evaluate(() => window.dispatchEvent(new Event("pagehide")));
  assert.equal(await page.locator("article").count(),0);
  const prior = calls.length;
  await page.clock.runFor(21000);
  assert.equal(calls.length,prior);
  await page.evaluate(() => window.dispatchEvent(new Event("pageshow")));
  await page.locator(".card.live").first().waitFor();
  assert.ok(calls.length > prior);
  await page.locator("#auto").uncheck();
  const stopped = calls.length;
  await page.clock.runFor(21000);
  assert.equal(calls.length, stopped, "turning automatic refresh off stops polling");
  assert.deepEqual(errors,[]);
  await page.close();
  console.log("Read-only device dashboard tests passed.");
};
