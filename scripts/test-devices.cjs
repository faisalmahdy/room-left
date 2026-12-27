// Device checks run against synthetic Tauri commands. Never touch a live
// Tailscale connection, system tools, the clipboard or system preferences.
const assert = require("node:assert/strict");
const path = require("node:path");
const {pathToFileURL} = require("node:url");

function installDevices() {
  const GiB = 1024 ** 3;
  const memory = (total,available) => ({total:total*GiB, available:available*GiB});
  const disk = (name, format, total, available, removable = false) => ({
    name, format, ...memory(total,available), removable
  });
  const state = window.machines = {
    calls:[], tools:[], localReads:0, peerReads:0, changes:[],
    local:{memory:memory(32,12.5),disks:[disk("C:","NTFS",512,124),disk("D:","NTFS",1024,608)]},
    remote:{name:"studio-laptop",link:{id:"host",share:false},serverAddress:"server.example.ts.net:8443",
      error:null, peers:[
        {id:"host",name:"workshop",os:"linux",online:true,canHost:true,sample:{
          at:Date.now(),serverAt:Date.now(),memory:memory(16,7.25),swap:memory(16,0.25),
          disks:[{...disk("/","btrfs",256,26),free:28*GiB},disk("Removable 2","ntfs3",32,22,true)]}},
        {id:"mac",name:"mac-studio",os:"macOS",online:true,sample:{
          at:Date.now()-13000,memory:memory(64,30),disks:[disk("/","APFS",2048,772)]}},
        {id:"tablet",name:"drawing-tablet",os:"iOS",online:true,sample:{
          at:Date.now()-180000,memory:memory(8,0.2),disks:[]}},
        {id:"phone",name:"pocket",os:"android",online:true,sample:null},
        {id:"long",name:"travel-macbook",os:"macOS",online:false,lastSeen:Date.now()-3_600_000,sample:null},
      ]},
  };
  fixture.deviceIPC = async (cmd,args) => {
    state.calls.push(cmd);
    switch (cmd) {
      case "get_capacity":
        state.localReads++;
        if (state.localError) throw state.localError;
        return structuredClone({...state.local,at:Date.now()});
      case "get_devices": {
        state.peerReads++;
        const result = structuredClone(state.remote);
        if (!result.link || result.error) result.peers.forEach(d => d.sample = null);
        if (state.hold) await new Promise(r => state.resume = r);
        return result;
      }
      case "connect_devices":
        state.changes.push(args.link);
        if (state.holdSave) await new Promise(r => state.finishSave = r);
        if (state.connectionError) throw state.connectionError;
        state.remote.link = args.link;
        return;
      case "manage_capacity": state.tools.push(args.tool); return;
      default: throw Error("Unexpected device IPC " + cmd);
    }
  };
  Object.defineProperty(navigator,"clipboard",{value:{writeText:async text => {state.clipboard = text;}}});
}

module.exports = async function testDevices(browser, setup) {
  const mac = !!process.env.WEBKIT;
  const page = await browser.newPage({viewport:{width:416,height:680}, colorScheme:"dark", reducedMotion:"reduce"});
  page.setDefaultTimeout(6000);
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.clock.install({time:new Date("2026-12-01T12:00Z")});
  await page.addInitScript(setup,mac ? "macos" : "windows");
  await page.goto(pathToFileURL(path.resolve(__dirname,"../app/ui/index.html")).href);
  await page.locator(".device-entry").waitFor();
  await page.evaluate(installDevices);
  const click = id => page.locator(`[data-act="${id}"]`).first().click();
  const key = () => page.keyboard.press(mac ? "Meta+r" : "F5");
  const esc = () => page.keyboard.press("Escape");
  const row = id => page.locator(`.device-row[data-id="${id}"]`);
  const text = () => page.locator("#app").innerText();
  const shot = async name => {
    if (process.env.DEVICE_DOCS) await page.locator("#app").screenshot({path:path.join(process.env.DEVICE_DOCS,`${name}.png`)});
  };
  const fit = async () => {
    const errors = await page.evaluate(() => {
      const checked = [...document.querySelectorAll(".device-brief,.device-title,.device-entry,header,.device-filters button,.space-card,.space-counters span,.device-tools,.device-guide")];
      return checked.filter(el => el.scrollWidth > el.clientWidth+1).map(el => el.className || el.tagName);
    });
    assert.deepEqual(errors,[]);
    assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
  };
  await fit();
  await shot("desktop-overview");
  await click("devices");
  await row("host").waitFor();
  assert.equal(await page.locator(".device-row").count(), 6);
  assert.equal(await page.locator(".device-badge.now").count(), 3);
  assert.equal(await page.locator(".device-warning").count(), 1, "stale readings are excluded");
  assert.match(await row("this-computer").innerText(), /12.5 GiB/);
  assert.match(await row("tablet").innerText(), /Last reading/);
  assert.match(await row("phone").innerText(), /Waiting for a report/);
  assert.match(await row("long").innerText(), /Offline/);
  await fit();
  await shot("devices");
  await page.evaluate(() => { machines.remote.peers.at(-1).name = "averylongmachinename".repeat(3); });
  await key();
  await fit();
  await row("tablet").click();
  assert.match(await text(), /Only RAM is shared/);
  await esc();
  await page.locator('[data-focus="show-low"]').click();
  assert.equal(await page.locator(".device-row").count(), 1);
  await row("host").click();
  assert.match(await text(), /Device details/);
  assert.match(await text(), /2 GiB reserved/);
  assert.match(await text(), /230 GiB|228 GiB/);
  assert.match(await text(), /Removable/);
  assert.equal(await page.locator(".space-card").count(), 4);
  assert.equal(await page.locator(".space-track.urgent").count(), 0, "swap is neutral");
  assert.equal(await page.locator(".space-track.tight").count(), 1);
  assert.equal(await page.locator(".device-tools").count(), 0);
  await fit();
  await shot("devices-disk");
  for (let i = 0; i < 2; i++) {
    await page.evaluate(() => { machines.remote.peers[0].sample.at += 3000; });
    await page.clock.runFor(10000);
  }
  assert.equal(await page.locator(".device-trend").count(), 0, "clock adjustment is not a new sample");
  await esc();
  await page.locator('[data-focus="show-all"]').click();
  await row("this-computer").click();
  assert.equal(await page.locator(".space-card").count(), 3);
  await page.locator('[data-id="memory"]').click();
  await page.locator('[data-id="storage"]').click();
  assert.deepEqual(await page.evaluate(() => machines.tools), ["memory","storage"]);
  await page.evaluate(() => machines.local.memory.available = 2*1024**3);
  await page.clock.runFor(11000);
  await page.locator(".device-trend").waitFor();
  assert.match(await text(), /2 GiB/);
  await key();
  assert.equal(await page.evaluate(() => fixture.check), undefined, "refresh never checks quotas");
  await fit();
  await esc();
  await row("phone").click();
  assert.match(await text(), /Android/);
  await esc();
  await click("device-setup");
  await shot("devices-settings");
  await click("device-copy-web");
  assert.equal(await page.evaluate(() => machines.clipboard), "https://server.example.ts.net:8443/devices");
  await click("device-copy");
  assert.equal(await page.evaluate(() => machines.clipboard), "server.example.ts.net:8443");
  await click("device-copy-reporter");
  assert.equal(await page.evaluate(() => machines.clipboard), "python3 -I RoomLeft-Reporter.pyz server");
  await page.evaluate(() => { machines.holdSave = true; });
  await page.locator("#share-capacity").click();
  await page.waitForFunction(() => !!machines.finishSave);
  await click("minimize");
  await click("restore");
  await page.evaluate(() => { machines.holdSave = false; machines.finishSave(); });
  await page.locator("#share-capacity:checked").waitFor();
  assert.equal(await page.locator(".device-error").count(), 0, "reopening during a save");
  assert.deepEqual(await page.evaluate(() => machines.changes.at(-1)), {id:"host",share:true});
  await click("device-disconnect");
  await page.locator('[data-act="device-connect"][data-id="host"]').waitFor();
  assert.equal(await page.locator("#share-capacity").count(), 0);
  await page.evaluate(() => machines.connectionError = "Upgrade this server first.");
  await click("device-connect");
  await page.locator(".device-error").waitFor();
  assert.match(await text(), /Upgrade this server first/);
  await page.evaluate(() => machines.connectionError = "");
  await click("device-connect");
  await page.locator("#share-capacity").waitFor();
  assert.equal(await page.locator("#share-capacity").isChecked(), false);
  await esc();
  await page.evaluate(() => machines.remote.error = "Offline. Check Tailscale.");
  await key();
  await page.locator(".device-connect").waitFor();
  assert.match(await row("host").innerText(), /Last reading/);
  assert.equal(await page.locator(".device-badge.now").count(), 1);
  await page.clock.fastForward(86_400_000);
  await page.waitForFunction(() => !document.querySelector('.device-row[data-id="host"] .device-readings'));
  assert.doesNotMatch(await row("host").innerText(), /Last reading/);
  await page.evaluate(() => {
    machines.remote.error = null;
    machines.remote.peers[0].sample.at = Date.now();
    machines.remote.peers[0].online = false;
    machines.remote.peers[1].name = "<img src=x onerror=alert(1)>";
  });
  await key();
  await row("mac").getByText("<img src=x onerror=alert(1)>",{exact:true}).waitFor();
  assert.equal(await row("mac").locator("img").count(), 0);
  assert.match(await row("host").innerText(), /Offline/);
  await page.locator('[data-focus="show-offline"]').click();
  assert.equal(await page.locator(".device-row").count(),2);
  await page.locator('[data-focus="show-all"]').click();
  await page.setViewportSize({width:390,height:620});
  for (const tone of await page.evaluate(() => Object.keys(palettes))) {
    await page.evaluate(tone => {display.palette = tone; display.theme = "light"; render();}, tone);
    await fit();
  }
  await page.evaluate(() => {display.palette = "tide"; display.theme = "dark"; render();});
  await page.setViewportSize({width:416,height:680});
  await page.evaluate(() => {machines.hold = true;});
  await key();
  await page.waitForFunction(() => !!machines.resume);
  await click("minimize");
  await page.evaluate(() => {machines.hold = false; machines.resume();});
  const reads = await page.evaluate(() => machines.calls.length);
  await page.clock.runFor(25000);
  assert.equal(await page.evaluate(() => machines.calls.length),reads,"collapsed widget stops sampling");
  await click("restore");
  await row("host").waitFor();
  await page.evaluate(() => fixture.events["roomleft://hidden"]());
  const hidden = await page.evaluate(() => machines.calls.length);
  await page.clock.runFor(15000);
  assert.equal(await page.evaluate(() => machines.calls.length),hidden);
  await page.evaluate(() => {
    machines.remote = {name:null, peers:[], link:null, error:"Install Tailscale to see your other devices."};
    fixture.view.providers.length = 0;
    return fixture.events["roomleft://shown"]({payload:"overview"});
  });
  await click("devices");
  await page.getByText("Install Tailscale to see your other devices.").waitFor();
  assert.equal(await page.locator(".device-row").count(), 1);
  await row("this-computer").click();
  await page.evaluate(() => machines.localError = "Drive unavailable");
  await key();
  await page.getByText("Drive unavailable").waitFor();
  assert.equal(await page.locator(".device-badge.now").count(), 0);
  await esc();
  await esc();
  await page.locator("#app[data-page=overview]").waitFor();
  assert.equal(await page.locator("#message").innerText(), "");
  assert.deepEqual(errors,[]);
  await page.close();
  console.log("Device capacity tests passed.");
};
