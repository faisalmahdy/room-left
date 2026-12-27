// Device checks run against synthetic Tauri commands. Never touch a live
// Tailscale connection, system tools, the clipboard or system preferences.
const assert = require("node:assert/strict");
const path = require("node:path");
const {pathToFileURL} = require("node:url");

function installDevices(savedList) {
  const GiB = 1024 ** 3;
  const memory = (total,available) => ({total:total*GiB, available:available*GiB});
  const disk = (name, format, total, available, removable = false) => ({
    name, format, ...memory(total,available), removable
  });
  const state = window.machines = {
    calls:[], tools:[], localReads:0, peerReads:0, changes:[], refreshes:[],
    local:{memory:memory(32,12.5),disks:[disk("C:","NTFS",512,124),disk("D:","NTFS",1024,608)]},
    activity:{cpuPercent:18,privateMemory:true,apps:[
      {name:"Editor",memoryBytes:1.5*GiB,cpuPercent:3.5,processes:4},
      {name:"Browser",memoryBytes:3*GiB,cpuPercent:1,processes:12},
      {name:"Music",memoryBytes:GiB,cpuPercent:0,processes:2},
      {name:"Compiler",memoryBytes:GiB/4,cpuPercent:11,processes:1},
      {name:"<img src=x>",memoryBytes:GiB/8,cpuPercent:null,processes:1},
    ]},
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
  const windows = prefs.platform === "windows";
  const entry = ({id,name,os}, alias = "") => ({id,name,os,alias});
  if (windows) {
    fixture.prefs.devices = structuredClone(state.remote.link);
    fixture.prefs.device_list = savedList ?? {
      localName:"", peers:state.remote.peers.filter(d => d.id !== "phone").map(d => entry(d))
    };
    // Keep persisted settings separate from the copy held by the WebView.
    prefs.devices = structuredClone(fixture.prefs.devices);
    prefs.device_list = structuredClone(fixture.prefs.device_list);
  }
  fixture.deviceIPC = async (cmd,args) => {
    state.calls.push(cmd);
    switch (cmd) {
      case "get_capacity":
        state.localReads++;
        if (state.localError) throw state.localError;
        return structuredClone({...state.local,at:Date.now()});
      case "get_activity":
        return structuredClone({...state.activity,checkedAt:Date.now()});
      case "discover_devices":
        if (state.discoveryError) throw state.discoveryError;
        return state.remote.peers.map(({id,name,os,online,canHost}) => ({id,name,os,online,canHost}));
      case "edit_device_list": {
        const {action,id,alias} = args;
        if (state.editError) throw state.editError;
        const list = fixture.prefs.device_list;
        const existing = list.peers.find(p => p.id === id);
        if (action === "add") {
          const candidate = state.remote.peers.find(p => p.id === id);
          if (existing || !candidate) throw "Device unavailable.";
          list.peers.push(entry(candidate, alias));
        } else if (action === "remove" && existing) {
          list.peers = list.peers.filter(p => p.id !== id);
        } else if (action === "rename" && id === "this-computer") {
          list.localName = alias;
        } else if (action === "rename" && existing) {
          existing.alias = alias;
        } else throw "Invalid device edit.";
        return structuredClone(list);
      }
      case "get_devices": {
        state.peerReads++;
        state.refreshes.push(args.refresh);
        const result = structuredClone(state.remote);
        if (windows && !state.unfiltered) {
          result.peers = result.peers.filter(d => fixture.prefs.device_list.peers.some(p => p.id === d.id));
        }
        if (!result.link || result.error) result.peers.forEach(d => d.sample = null);
        if (state.hold) await new Promise(r => state.resume = r);
        return result;
      }
      case "connect_devices":
        state.changes.push(args.link);
        if (state.holdSave) await new Promise(r => state.finishSave = r);
        if (state.connectionError) throw state.connectionError;
        state.remote.link = args.link;
        fixture.prefs.devices = structuredClone(args.link);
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
  const control = (action, id) => page.locator(`[data-act="device-${action}"][data-id="${id}"]`);
  const key = () => page.keyboard.press(mac ? "Meta+r" : "F5");
  const esc = () => page.keyboard.press("Escape");
  const row = id => page.locator(`.device-row[data-id="${id}"]`);
  const text = () => page.locator("#app").innerText();
  const shot = async name => {
    if (process.env.DEVICE_DOCS) await page.locator("#app").screenshot({path:path.join(process.env.DEVICE_DOCS,`${name}.png`)});
  };
  const fit = async () => {
    const errors = await page.evaluate(() => {
      const checked = [...document.querySelectorAll(".capacity-overview,.activity-row,.capacity-line,.gauge-pair,.fleet-line,.fleet-number,.device-title,.device-entry,header,.device-filters button,.space-card,.space-counters span,.device-tools,.device-guide")];
      return checked.filter(el => el.scrollWidth > el.clientWidth+1).map(el => el.className || el.tagName);
    });
    assert.deepEqual(errors,[]);
    assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
  };
  await fit();
  await shot("desktop-overview");
  await click("devices");
  const calls = () => page.evaluate(() => machines.calls);
  await page.locator('header [data-act="device-refresh"]').waitFor();
  assert.deepEqual(await calls(), [], "opening Devices in manual mode reads nothing");
  await shot("devices-manual");
  await key();
  await row("host").waitFor();
  await row("this-computer").locator(".capacity-overview").waitFor();
  const firstCheck = await calls();
  const expected = mac ? ["get_capacity","get_devices"] : ["get_activity","get_capacity","get_devices"];
  assert.deepEqual([...firstCheck].sort(), expected, "one manual refresh checks each data source once");
  assert.deepEqual(await page.evaluate(() => machines.refreshes), [true]);
  assert.equal(await page.evaluate(() => fixture.check), undefined, "refresh does not check AI accounts");
  const groups = page.locator(".activity-row");
  if (!mac) {
    assert.equal(await groups.count(), 3);
    assert.match(await groups.first().innerText(), /Browser/);
    await page.locator('[data-act="device-sort"][data-id="cpu"]').click();
    assert.match(await groups.first().innerText(), /Compiler/);
    await click("device-more");
    assert.equal(await groups.count(), 5);
    assert.match(await groups.last().innerText(), /<img src=x>/);
    assert.equal(await groups.locator("img[src=x]").count(), 0);
    await fit();
    await click("device-more");
    assert.equal(await groups.count(), 3);
  } else {
    assert.equal(await groups.count(), 0, "other platforms skip the Windows activity reader");
  }
  assert.equal(await page.locator(".device-row").count(), mac ? 6 : 5);
  assert.equal(await page.locator(".device-badge.now").count(), 3);
  assert.equal(await page.locator(".device-warning").count(), 1, "stale readings are excluded");
  const measures = id => row(id).locator(".capacity-line:not(.capacity-legend)");
  assert.equal(await measures("this-computer").count(), 3);
  assert.match(await measures("this-computer").first().innerText(), /RAM\s+39%\s+19.5\s+12.5\s+32/);
  assert.match(await measures("host").nth(1).innerText(), /Root\s+10%\s+228\s+26\s+256/);
  assert.match(await measures("host").last().innerText(), /Removable 2/);
  assert.match(await row("tablet").innerText(), /Last reading/);
  if (mac) assert.match(await row("phone").innerText(), /Waiting for a report/);
  else assert.equal(await row("phone").count(), 0, "never add a discovered device automatically");
  assert.match(await row("long").innerText(), /Offline/);
  await fit();
  await shot("devices");
  await page.clock.runFor(30000);
  await click("minimize");
  await click("restore");
  await row("host").waitFor();
  await esc();
  await click("mini");
  if (!mac) {
    assert.deepEqual(await page.locator(".mini-switch button").allInnerTexts(), ["AI","Devices"]);
    await page.setViewportSize({width:416,height:244});
  }
  const computerTab = mac ? "mini-devices" : "mini-fleet";
  const compact = page.locator(mac ? ".capacity-mini" : ".fleet-body");
  await click(computerTab);
  if (mac) await shot("mini-devices");
  assert.deepEqual(await calls(), firstCheck, "sorting, time and switching views reuse the manual reading");
  await key();
  assert.equal(await page.evaluate(() => machines.localReads), 2, "the Devices widget refreshes capacity");
  assert.equal(await page.evaluate(() => machines.peerReads), mac ? 1 : 2);
  assert.equal(await page.evaluate(() => fixture.check), undefined, "the Devices widget never refreshes AI");
  await click("minimize");
  await page.setViewportSize({width:172,height:40});
  await click(computerTab);
  await page.setViewportSize({width:416,height:mac ? 148 : 244});
  await compact.waitFor();
  if (!mac) {
    assert.equal(await page.locator(".fleet-device").count(), 4);
    const local = page.locator('.fleet-device[data-id="this-computer"]');
    assert.match(await local.innerText(), /18%/);
    assert.match(await local.innerText(), /124/);
    const host = page.locator('.fleet-device[data-id="host"]');
    assert.match(await host.innerText(), /26/);
    assert.match(await text(), /Saved/);
    assert.doesNotMatch(await text(), /pocket/);
    assert.ok(await page.evaluate(() => fixture.size.height <= 244), "the native widget fits all rows");
    await fit();
    await shot("widget-devices");
    await host.click();
    await page.setViewportSize({width:416,height:680});
    await page.locator(".device-identity").waitFor();
    assert.match(await text(), /workshop/);
    assert.doesNotMatch(await text(), /Top apps|CPU used/);
    await page.locator('[data-focus="switch-Next"]').click();
    assert.match(await text(), /mac-studio/);
    await page.locator('[data-focus="switch-Previous"]').click();
    assert.match(await text(), /workshop/);
    await esc();
    await page.setViewportSize({width:416,height:244});
    await compact.waitFor();
    assert.equal(await page.evaluate(() => machines.peerReads), 2, "navigation never schedules a refresh");
    await key();
    assert.equal(await page.evaluate(() => machines.peerReads), 3);
    assert.equal(await page.evaluate(() => machines.refreshes.at(-1)), false, "widget refresh is read-only");
    assert.equal(await page.evaluate(() => fixture.check), undefined);
    await click("device-next");
    assert.match(await text(), /travel-macbook/);
    assert.equal(await local.count(), 1, "this PC remains pinned on every page");
    await fit();
    await click("device-prev");
    assert.match(await text(), /workshop/);
    assert.equal(await page.evaluate(() => machines.peerReads), 3, "paging reuses existing readings");
  }
  await fit();
  await click("devices");
  await page.setViewportSize({width:416,height:680});
  await row("host").waitFor();
  if (!mac) {
    const before = await calls();
    await click("device-manage");
    assert.deepEqual(await calls(), before, "managing the list is local");
    assert.equal(await control("remove","this-computer").count(), 0);
    await click("device-add");
    await control("pick","phone").waitFor();
    assert.deepEqual(await calls(), [...before, "discover_devices"]);
    await control("pick","phone").click();
    await esc();
    await control("rename","phone").waitFor();
    await esc();
    assert.deepEqual(await calls(), [...before, "discover_devices","edit_device_list"],
      "adding a device neither shares data nor refreshes subscriptions");
    await row("phone").waitFor();
  }
  await esc();
  await compact.waitFor();
  assert.equal(await page.evaluate(() => machines.localReads), mac ? 2 : 3, "the shortcut and Back keep the snapshot");
  await click("mini-ai");
  await click("expand");
  await click("settings");
  assert.equal(await page.locator("#devices-auto").isChecked(), false);
  const interval = await page.locator("#interval").inputValue();
  await page.locator("#devices-auto").check();
  await page.waitForFunction(() => fixture.prefs.devices_auto === true);
  assert.equal(await page.locator("#interval").inputValue(), interval, "device and AI schedules are independent");
  await esc();
  await page.evaluate(() => {
    machines.remote.peers[0].sample.at = machines.remote.peers[0].sample.serverAt = Date.now();
    machines.remote.peers[1].sample.at = Date.now()-13000;
  });
  await click("devices");
  const localBefore = await page.evaluate(() => machines.localReads);
  const peerBefore = await page.evaluate(() => machines.peerReads);
  await page.clock.runFor(11000);
  assert.ok(await page.evaluate(() => machines.localReads) > localBefore, "automatic local checks while visible");
  assert.ok(await page.evaluate(() => machines.peerReads) > peerBefore, "automatic remote checks while visible");
  await page.evaluate(() => { machines.remote.peers.at(-1).name = "averylongmachinename".repeat(3); });
  await key();
  await fit();
  assert.match(await row("phone").innerText(), /Waiting for a report/);
  await row("tablet").click();
  assert.match(await text(), /Only RAM is shared/);
  await esc();
  await page.locator('[data-focus="show-low"]').click();
  assert.equal(await page.locator(".device-row").count(), 1);
  await row("host").click();
  assert.equal(await groups.count(), 0, "local app names stay off remote device details");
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
  await page.locator('[data-act="device-tool"][data-id="memory"]').click();
  await page.locator('[data-act="device-tool"][data-id="storage"]').click();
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
  assert.equal(await page.evaluate(() => machines.clipboard), "python3 -I RoomLeft-Reporter.pyz --once server");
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
  if (mac) assert.equal(await page.locator(".device-row").count(), 1);
  else assert.equal(await page.locator(".device-row.sampled").count(), 1, "unavailable devices lose their readings");
  await row("this-computer").click();
  await page.evaluate(() => machines.localError = "Drive unavailable");
  await key();
  await page.getByText("Drive unavailable").waitFor();
  assert.equal(await page.locator(".device-badge.now").count(), 0);
  await esc();
  await esc();
  await page.locator("#app[data-page=overview]").waitFor();
  await click("settings");
  await page.locator("#devices-auto").uncheck();
  await page.waitForFunction(() => fixture.prefs.devices_auto === false);
  await esc();
  const disabledAt = await calls();
  await click("devices");
  await page.clock.runFor(30000);
  assert.deepEqual(await calls(), disabledAt, "turning off automation also stops it on the next visit");
  await page.clock.fastForward(86400001);
  assert.equal(await groups.count(), 0, "expired app activity is removed");
  await page.evaluate(() => { machines.localError = null; });
  await click("device-refresh");
  await row("this-computer").locator(".capacity-overview").waitFor();
  if (mac) assert.equal(await page.evaluate(() => machines.refreshes.at(-1)), true);
  assert.equal(await page.locator("#message").innerText(), "");
  if (!mac) {
    const openWidget = async (list, sharing) => {
      await page.reload();
      await page.locator(".device-entry").waitFor();
      await page.evaluate(installDevices, list);
      await page.evaluate(share => {
        machines.remote.link.share = fixture.prefs.devices.share = prefs.devices.share = share;
      }, sharing);
      await click("minimize");
      await click("mini-fleet");
      await page.setViewportSize({width:416,height:244});
      await page.clock.runFor(60000);
      assert.deepEqual(await calls(), [], "no polling after opening the linked widget");
      await click("device-check");
      await compact.waitFor();
    };
    const expand = async () => {
      await click("devices");
      await page.setViewportSize({width:416,height:680});
      await row("this-computer").waitFor();
    };
    const rename = async (id, name) => {
      await control("rename",id).click();
      await page.locator("#device-name").fill(name);
      await click("device-save");
    };
    const roster = () => page.evaluate(() => fixture.prefs.device_list);

    // A previously configured server is independent of the new, opt-in list.
    await openWidget({localName:"",peers:[]}, false);
    assert.deepEqual((await calls()).sort(), ["get_activity","get_capacity"]);
    assert.doesNotMatch(await text(), /workshop|mac-studio/);
    assert.match(await page.locator(".local-drive").innerText(), /D: free\s+608\s*\/\s*1,024/);
    await fit();
    await shot("mini-devices");
    await page.evaluate(() => {
      for (const name of ["E:","F:","G:"]) machines.local.disks.push({...machines.local.disks[1],name});
    });
    await key();
    assert.equal(await page.locator(".local-drive").count(), 3);
    assert.ok(await page.evaluate(() => document.querySelector("#app").offsetHeight <= 244));
    await expand();
    assert.equal(await measures("this-computer").count(), 6, "open the full dashboard for all five drives and RAM");
    await key();
    assert.equal(await page.evaluate(() => machines.peerReads), 0, "no sharing and no selected peers stays local");
    await click("device-manage");
    await control("rename","this-computer").click();
    await page.locator("#device-name").fill("x".repeat(33));
    await click("device-save");
    await page.getByText("Choose a name up to 32 characters.").waitFor();
    assert.equal((await roster()).localName,"");
    await page.locator("#device-name").fill("Studio PC");
    await page.locator("#device-name").press("Enter");
    await click("device-add");
    await control("pick","host").waitFor();
    await fit();
    await shot("devices-add");
    const search = page.locator("#device-search");
    await search.fill("does not exist");
    await page.getByText("No matching devices.").waitFor();
    await search.fill("workshop");
    await control("pick","host").waitFor();
    assert.equal(await control("pick","mac").isVisible(), false);
    await search.fill("");
    await control("pick","host").click();
    await control("pick","mac").click();
    await esc();
    await rename("mac","Editing desk");
    await control("rename","mac").waitFor();
    await fit();
    await shot("devices-manage");
    const malicious = "<img src=x onerror=alert(1)>";
    await page.evaluate(() => { machines.editError = "Cannot save <img src=x>"; });
    await rename("mac",malicious);
    await page.getByText(/Cannot save/).waitFor();
    assert.equal(await page.locator("#app img[src=x]").count(), 0);
    assert.equal((await roster()).peers.find(d => d.id === "mac").alias, "Editing desk");
    await page.evaluate(() => { machines.editError = null; });
    await click("device-save");
    await control("rename","mac").waitFor();
    const saved = await roster();
    assert.equal(saved.localName, "Studio PC");
    assert.equal(saved.peers.find(d => d.id === "mac").alias, malicious);
    assert.equal(await page.evaluate(() => machines.changes.length), 0, "list edits never change the server");

    // Restart from the saved list. Widget reads never request an upload, even
    // when the server is selected as a device and sharing is enabled.
    await openWidget(saved, true);
    assert.deepEqual((await calls()).sort(), ["get_activity","get_capacity","get_devices"]);
    assert.match(await text(), /Studio PC/);
    assert.ok((await text()).includes(malicious));
    assert.equal(await page.locator("#app img[src=x]").count(), 0);
    assert.deepEqual(await page.evaluate(() => machines.refreshes), [false]);
    await page.evaluate(() => { machines.remote.error = "Server offline"; });
    await key();
    await page.getByText("Server unavailable").waitFor();
    assert.match(await page.locator('.fleet-device[data-id="host"]').innerText(), /Saved/);
    await fit();
    await expand();
    await key();
    assert.deepEqual(await page.evaluate(() => machines.refreshes), [false,false,true]);
    // Offline edits work from the local list. Removing the sync server's card
    // must not disconnect it, change its sharing policy or cause a new upload.
    await page.evaluate(() => { machines.discoveryError = "Offline. Check Tailscale."; });
    await click("device-manage");
    await rename("mac","Desk Mac");
    await control("remove","host").click();
    await esc();
    assert.equal((await roster()).peers.length, 2, "cancel preserves the device");
    await control("remove","host").click();
    await click("device-confirm");
    await control("rename","mac").waitFor();
    assert.equal((await roster()).peers.length, 1);
    await click("device-add");
    await page.getByText(/Offline. Check Tailscale/).waitFor();
    await esc();
    await esc();
    assert.equal(await row("host").count(), 0);
    assert.match(await row("mac").innerText(), /Desk Mac/);
    assert.deepEqual(await page.evaluate(() => machines.refreshes), [false,false,true]);
    // An unexpectedly overbroad response cannot re-add a removed or unseen peer.
    await page.evaluate(() => {
      machines.unfiltered = true;
      machines.remote.error = machines.discoveryError = null;
    });
    await key();
    assert.deepEqual(await page.locator(".device-row").evaluateAll(rows => rows.map(r => r.dataset.id)),
      ["this-computer","mac"]);
    await click("device-manage");
    await click("device-add");
    await control("pick","host").click();
    await esc();
    await control("rename","host").waitFor();
    assert.deepEqual(await page.evaluate(() => machines.remote.link), {id:"host",share:true});
    assert.deepEqual(await page.evaluate(() => machines.changes), []);
    assert.equal(await page.evaluate(() => fixture.check), undefined);
    await openWidget({localName:"",peers:[]}, true);
    assert.deepEqual((await calls()).sort(), ["get_activity","get_capacity"], "a linked, sharing PC stays local in the widget");
    await expand();
    await click("device-setup");
    await page.locator('[data-act="device-copy-web"]').waitFor();
    assert.deepEqual(await page.evaluate(() => machines.refreshes), [false], "setup doesn't upload");
    await esc();
    await key();
    assert.deepEqual(await page.evaluate(() => machines.refreshes), [false,true], "full refresh keeps explicit sharing");
    assert.equal(await page.locator(".device-row").count(),1,"the server stays out of the list");
  }
  assert.deepEqual(errors,[]);
  await page.close();
  console.log("Device capacity tests passed.");
};
