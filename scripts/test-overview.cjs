// Windows floating Overview. The only data sources here are the UI test
// fixture and synthetic capacity responses. No host, credentials or CLIs.
const assert = require("node:assert/strict");
const path = require("node:path");

async function setupOverview() {
  const {invoke} = window.__TAURI__.core;
  await invoke("rename_account", {provider:"codex", label:"Personal"});
  const work = await invoke("add_account", {provider:"codex", label:"Work"});
  const {view:v, prefs:p} = fixture;
  const GiB = 1024 ** 3;
  const space = (total, available) => ({total:total*GiB, available:Math.floor(available*GiB)});
  const drive = (name, total, free) => ({name, format:"NTFS", ...space(total,free)});
  const host = {id:"server", name:"home", os:"linux", online:true};
  p.device_list = {localName:"ThinkPad", localIcon:"laptop", localColor:"blue",
    peers:[{...host, alias:"Omarchy", icon:"server", color:"violet"}]};
  p.interval_secs = 0;
  p.devices_auto = false;
  delete p.display.widget_home;
  p.devices = {id:"server", share:true};
  p.display.order = ["codex", work, "claude", "grok", "antigravity"];
  p.subscriptions.higgsfield = {kind:"monthly", date:"2026-11-18"};
  p.apps.find(a => a.id === work).signed_in = true;
  const account = id => v.providers.find(a => a.provider === id);
  Object.assign(account(work), {availability:"ready", status:"1m ago",
    limits:structuredClone([account("codex").limits[1]])});
  Object.assign(account("codex"), {availability:"ready", status:"1m ago", blocked_until:null, lead:[]});
  v.higgsfield = {enabled:true, phase:"ready", reading:{credits:574, plan:"Pro", checked_at:v.now}};
  const calls = fixture.deviceCalls = [];
  fixture.deviceIPC = async (cmd,args) => {
    calls.push([cmd,args?.refresh ?? null]);
    if (cmd === "get_capacity") return structuredClone(fixture.local);
    if (cmd === "get_devices") return {name:"computer", link:structuredClone(p.devices),
      peers:[structuredClone(fixture.host),
        {...host, id:"other", name:"Not selected", sample:{at:Date.now(), memory:space(8,0), disks:[]}}]};
    throw Error("Unexpected overview IPC " + cmd);
  };
  prefs = await invoke("get_preferences");
  display = prefs.display;
  fixture.updateOverview = async ({left=56, minutes=120, state="live", age=1, grok=240, ended=false,
    week=43, ram=12.5, total=32, second=290, disk=96, online=true, peerAge=0} = {}) => {
    const iso = min => new Date(Date.now()+min*60000).toISOString();
    v.now = iso(0);
    for (const a of v.providers) a.observed_at = iso(-1);
    account("codex").observed_at = iso(-age);
    if (ended) prefs.subscriptions.codex = {kind:"ends",date:"2026-11-08"};
    else delete prefs.subscriptions.codex;
    function change(id,index,value,min) {
      const q = account(id).limits[index];
      const countdown = min < 60 ? min+"m" : Math.floor(min/60)+"h "+min%60+"m";
      Object.assign(q,{left:value, value:value+"% left", reached:value === 0, countdown,
        resets_at:iso(min), reset:"Resets in "+countdown, severity:value <= 10 ? "critical" : "healthy"});
      return q;
    }
    change("codex",0,left,minutes).state = state;
    change(work,0,72,4320);
    change("grok",0,62,grok);
    change("claude",1,week,3900);
    // A near-empty model window resetting soon must not replace the account week.
    change("claude",2,2,4);
    fixture.local = {at:Date.now(), memory:space(total,ram),
      disks:[drive("C:",512,127), drive("D:",1000,second)]};
    fixture.host = {...host, online, sample:{at:Date.now()-peerAge, memory:space(16,7),
      disks:[{...drive("/",256,disk), format:"btrfs", free:120*GiB}]}};
    await fixture.events["roomleft://changed"]();
  };
  await fixture.updateOverview({left:10, minutes:61, total:40, ram:8, second:200});
}

module.exports = async function testOverview(page) {
  await page.clock.setFixedTime(new Date("2026-11-09T08:00Z"));
  await page.evaluate(setupOverview);
  const click = id => page.locator(`[data-act="${id}"]`).first().click();
  const update = values => page.evaluate(values => fixture.updateOverview(values), values);
  const card = page.locator(".mini-overview");
  const ai = card.locator(".overview-alert-ai");
  const device = card.locator(".overview-alert-device");
  const hint = card.locator(".overview-reminder");
  const row = id => card.locator(`.overview-ai-row[data-id="${id}"]`);
  const quiet = async () => {
    assert.equal(await ai.count(), 0, "no low quota");
    assert.equal(await device.count(), 0, "no low capacity");
    assert.equal(await hint.count(), 0, "no imminent reset");
  };
  const refresh = () => click("overview-refresh");
  const capture = async state => {
    for (const theme of ["dark","light"]) {
      await page.evaluate(theme => { display.theme = theme; render(); },theme);
      const size = await page.evaluate(() => fixture.size);
      assert.equal(size.mode, "overview");
      assert.ok(size.height <= 580, "the combined overview fits its native window");
      assert.equal(await page.locator("#message").innerText(), "");
      assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
      const clipped = await card.locator("header,button").evaluateAll(items =>
        items.filter(e => e.scrollWidth > e.clientWidth+1 || e.scrollHeight > e.clientHeight+1)
          .map(e => e.textContent.trim()));
      assert.deepEqual(clipped, [], "overview controls should fit");
      if (process.env.DEVICE_DOCS) await page.locator("#app").screenshot({omitBackground:true,
        path:path.join(process.env.DEVICE_DOCS,`widget-overview-${state}-${theme}.png`)});
    }
  };

  await click("mini");
  assert.equal(await card.count(), 1, "Windows opens Overview by default");
  await card.waitFor();
  assert.equal(await card.locator(".overview-ai-row").count(), 6);
  assert.match(await row("claude").innerText(), /43%/);
  assert.match(await row("higgsfield").innerText(), /574/);
  assert.doesNotMatch(await row("higgsfield").innerText(), /%/);
  assert.deepEqual(await page.evaluate(() => fixture.deviceCalls), []);
  assert.equal(await page.evaluate(() => fixture.check), undefined);
  await refresh();
  assert.deepEqual(await page.evaluate(() => fixture.check), {provider:null});
  assert.deepEqual(await page.evaluate(() => fixture.deviceCalls.sort()),
    [["get_capacity",null],["get_devices",false]], "refresh reads selected devices without sharing");
  assert.equal(await card.locator(".overview-device-row").count(), 2);
  assert.match(await card.innerText(), /Omarchy/);
  assert.doesNotMatch(await card.innerText(), /Not selected/);
  await quiet();
  await update({minutes:60});
  assert.match(await hint.innerText(), /56%/);
  await update({left:9, minutes:15});
  assert.match(await ai.innerText(), /9%/);
  assert.equal(await hint.count(), 0, "the same low quota appears only once");
  await update({left:7, minutes:15, age:16});
  await quiet();
  await update({left:5, minutes:15, ended:true});
  await quiet();
  await update({left:8, minutes:-1, state:"expired"});
  await quiet();
  await update({week:8});
  assert.match(await ai.innerText(), /8%/);
  assert.equal(await hint.count(), 0);
  await update({second:199, disk:96});
  await refresh();
  assert.match(await device.innerText(), /ThinkPad/, "19.9% on the second drive, despite rounding to 20%");
  await update({disk:25});
  await refresh();
  assert.match(await device.innerText(), /Omarchy/, "compare available, not reserved free space");
  for (const options of [{online:false}, {peerAge:45001}]) {
    await update({...options,disk:1});
    await refresh();
    await quiet();
  }
  await update({left:6, grok:48, ram:2.5});
  await refresh();
  assert.match(await ai.innerText(), /6%/);
  assert.match(await hint.innerText(), /62%/);
  assert.match(await device.innerText(), /ThinkPad/);
  await capture("alerts");
  await page.evaluate(() => {
    for (let i = 0; i < 3; ++i) {
      prefs.device_list.peers.push({id:"laptop" + i, alias:"Selected computer " + i, os:"windows"});
    }
    render();
  });
  assert.equal(await card.locator(".overview-device-row").count(),5);
  assert.ok(await page.evaluate(() => fixture.size.height <= 580), "all five devices fit with both highlights and reminder");
  const list = card.locator(".overview-machines");
  assert.ok(await list.evaluate(el => el.scrollHeight <= el.clientHeight));
  await page.evaluate(() => {prefs.device_list.peers.length = 1; render();});
  assert.match(await device.innerText(), /8%/);
  await ai.click();
  await page.locator('#app[data-page="detail"]').waitFor();
  await click("back");
  await card.waitFor();
  await device.click();
  await page.locator('#app[data-page="devices"]').waitFor();
  await click("back");
  await card.waitFor();
  await click("minimize");
  await click("restore");
  await card.waitFor();
  const tall = await page.evaluate(() => fixture.size.height);
  await update({});
  await refresh();
  await quiet();
  await capture("quiet");
  assert.ok(await page.evaluate(() => fixture.size.height) < tall, "no blank alert space");
  await click("mini-ai");
  await page.locator(".mini-item").first().waitFor();
  await click("mini-fleet");
  await page.locator(".fleet-device").first().waitFor();
  await click("mini-overview");
  await card.waitFor();
  await quiet();
  await page.evaluate(async () => {
    fixture.events["roomleft://hidden"]();
    await fixture.events["roomleft://shown"]({payload:"widget"});
  });
  await click("restore");
  await card.waitFor();
  await page.evaluate(() => {fixture.check = undefined; fixture.deviceCalls.length = 0;});
  await page.keyboard.press("F5");
  assert.deepEqual(await page.evaluate(() => fixture.check), {provider:null});
  assert.deepEqual(await page.evaluate(() => fixture.deviceCalls.sort()),
    [["get_capacity",null],["get_devices",false]]);
  console.log("Windows Overview widget smoke tests passed.");
};
