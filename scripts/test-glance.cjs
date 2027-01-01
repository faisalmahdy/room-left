// Glance: the home page, the floating widget and the small button. The only
// data sources are the UI test fixture and synthetic capacity responses.
const assert = require("node:assert/strict");
const path = require("node:path");

async function setupGlance() {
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
  p.display.widget_home = "overview";
  delete p.display.home;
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
    // This computer's load is a local counter, read only while Home is open.
    if (cmd === "get_load") { fixture.loads = (fixture.loads || 0) + 1; return fixture.loads === 1 ? null : fixture.load ?? 37; }
    calls.push([cmd,args?.refresh ?? null]);
    if (cmd === "get_capacity") return structuredClone(fixture.local);
    if (cmd === "get_devices") return {name:"computer", link:structuredClone(p.devices),
      peers:[structuredClone(fixture.host),
        {...host, id:"other", name:"Not selected", sample:{at:Date.now(), memory:space(8,0), disks:[]}}]};
    throw Error("Unexpected Glance IPC " + cmd);
  };
  prefs = await invoke("get_preferences");
  display = prefs.display;
  fixture.updateGlance = async ({left=56, minutes=120, state="live", age=1, grok=6000, ended=false,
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
    change(work,0,50,4320);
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
  await fixture.updateGlance({left:10, minutes:61, total:40, ram:8, second:200});
}

module.exports = async function testGlance(page) {
  const start = new Date("2026-11-09T08:00Z");
  await page.clock.setFixedTime(start);
  await page.evaluate(setupGlance);
  const click = id => page.locator(`[data-act="${id}"]`).first().click();
  const update = values => page.evaluate(values => fixture.updateGlance(values), values);
  const later = async minutes => {
    await page.clock.setFixedTime(new Date(start.getTime() + minutes * 60000));
    await page.evaluate(() => { fixture.view.now = new Date().toISOString(); return fixture.events["roomleft://changed"](); });
  };
  const card = page.locator(".glance");
  const title = () => card.locator(".answer h2").innerText();
  const sub = () => card.locator(".answer p").innerText();
  const item = id => card.locator(`[data-peek="${id}"]`);
  const has = async (id, name) => assert.ok((await item(id).getAttribute("class")).split(" ").includes(name), `${id} is ${name}`);
  const not = async (id, name) => assert.ok(!(await item(id).getAttribute("class")).split(" ").includes(name), `${id} is not ${name}`);
  const refresh = () => click("glance-refresh");
  const size = () => page.evaluate(() => fixture.size);
  const calls = () => page.evaluate(() => fixture.deviceCalls.sort());
  const capture = async state => {
    for (const theme of ["dark","light"]) {
      await page.evaluate(theme => { display.theme = theme; render(); }, theme);
      assert.equal(await page.locator("#message").innerText(), "");
      assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth), state + " overflow");
      const clipped = await card.locator("header, .answer h2, .answer p, .column strong").evaluateAll(items =>
        items.filter(e => e.scrollWidth > e.clientWidth + 1).map(e => e.textContent.trim()));
      assert.deepEqual(clipped, [], state + " text should fit");
      if (process.env.DEVICE_DOCS) await page.locator("#app").screenshot({omitBackground:true,
        path:path.join(process.env.DEVICE_DOCS,`glance-${state}-${theme}.png`)});
    }
  };

  // Opening never checks anything. A device nobody has read is never said to have room.
  await click("mini");
  await card.waitFor();
  assert.equal((await size()).mode, "overview");
  assert.equal(await card.locator(".column.ai, .column.credit").count(), 6);
  assert.match(await item("claude").innerText(), /43%/);
  assert.match(await item("higgsfield").innerText(), /574/);
  assert.doesNotMatch(await item("higgsfield").innerText(), /%/);
  assert.equal(await item("higgsfield").locator(".water").count(), 0, "credits have no level");
  assert.deepEqual(await calls(), []);
  assert.equal(await page.evaluate(() => fixture.check), undefined);
  assert.equal(await title(), "Plenty of room");
  assert.equal(await sub(), "Devices need a check.");

  await refresh();
  assert.deepEqual(await page.evaluate(() => fixture.check), {provider:null});
  assert.deepEqual(await calls(), [["get_capacity",null],["get_devices",false]], "refresh reads selected devices without sharing");
  assert.equal(await card.locator(".column.device").count(), 2);
  assert.doesNotMatch(await card.innerText(), /Not selected/);
  assert.equal(await title(), "Plenty of room");
  assert.match(await sub(), /^Next reset is Codex Personal/);

  // Unused room about to reset is worth a line. The same quota is never named twice.
  await update({minutes:60});
  assert.equal(await title(), "Codex Personal resets in 1h, 56% unused");
  await update({left:9, minutes:15});
  assert.equal(await title(), "Codex Personal is down to 9%");
  assert.doesNotMatch(await sub(), /Codex Personal/);
  await has("codex", "bad");
  await update({left:10, minutes:120});
  await not("codex", "bad");

  // An old reading keeps its number and its warning. It turns soft and speaks in the past tense.
  await update({left:7, minutes:300, age:16});
  assert.equal(await title(), "Codex Personal was down to 7%");
  await has("codex", "old");
  assert.match(await item("codex").innerText(), /7%/);
  assert.match(await card.locator(".stamp").innerText(), /16m ago/);
  assert.equal(await page.locator(".glance.aged").count(), 1);
  assert.doesNotMatch(await card.innerText(), /Saved/);
  await update({left:5, minutes:15, ended:true});
  assert.match(await item("codex").innerText(), /Ended/);
  assert.equal(await title(), "Plenty of room");
  await update({left:8, minutes:-1, state:"expired"});
  assert.match(await item("codex").innerText(), /74%/, "the weekly limit is still known");
  await has("codex", "old");
  assert.equal(await title(), "Plenty of room", "a passed reset is not a warning");
  await update({week:8});
  assert.equal(await title(), "Claude is down to 8%");

  // Out for days is old news. Something that can still be acted on goes first.
  const block = minutes => page.evaluate(minutes => {
    const at = new Date(Date.now() + minutes * 60000).toISOString(), a = fixture.view.providers.find(p => p.provider === "grok");
    Object.assign(a, {availability:"blocked", blocked_until:at});
    Object.assign(a.limits[0], {left:0, reached:true, resets_at:at, state:"live"});
    return fixture.events["roomleft://changed"]();
  }, minutes);
  await block(4 * 1440);
  assert.equal(await title(), "Claude is down to 8%");
  assert.match(await sub(), /^Grok is out until Fri 08:00\./);
  assert.match(await item("grok").innerText(), /in 4d/);
  await has("grok", "out");
  await block(48);
  assert.equal(await title(), "Grok is back at 08:48");
  await page.evaluate(() => Object.assign(fixture.view.providers.find(p => p.provider === "grok"), {availability:"ready", blocked_until:null}));

  // Devices share the shelf, the sentence and the 20% rule.
  await update({second:199, disk:96});
  await refresh();
  assert.equal(await title(), "ThinkPad is low on disk", "19.9% on the second drive, despite rounding to 20%");
  await update({disk:25});
  await refresh();
  assert.equal(await title(), "Omarchy is low on disk", "compare available, not reserved free space");
  assert.match(await item("server").innerText(), /25 disk/);
  assert.equal(await item("server").locator(".gauge.low").count(), 1);
  await update({online:false, disk:1});
  await refresh();
  assert.equal(await title(), "Plenty of room");
  assert.match(await item("server").innerText(), /Offline/);
  await update({left:6, ram:2.5});
  await refresh();
  assert.equal(await title(), "Codex Personal is down to 6%");
  assert.match(await sub(), /^ThinkPad is low on memory\./);

  // Use first: the long window with the most room about to be lost. Only one is lit.
  await update({left:6, grok:2880});
  await refresh();
  assert.equal(await title(), "Use Grok first");
  assert.equal(await sub(), "Refills Wed, partly unused. Codex Personal is at 6%.");
  await has("grok", "lit");
  assert.equal(await card.locator(".column.lit:not(.device)").count(), 1);
  await update({grok:5600});
  assert.equal(await title(), "Plenty of room", "62% with four days to go is an even pace");
  await update({left:6, grok:2880, age:20});
  assert.equal(await title(), "Use Grok first", "an old reading can still say what refills soon");
  // Run on: clearly the most memory free. A close second lights nothing.
  await update({ram:12.5});
  await refresh();
  await has("this-computer", "lit");
  await update({ram:8});
  await refresh();
  assert.equal(await card.locator(".column.device.lit").count(), 0);
  await update({left:6, grok:2880, ram:12.5});
  await refresh();
  await capture("busy");
  // Memory moves by the minute, so a warning about it expires. A full disk stays full.
  await update({ram:2.5, disk:25});
  await refresh();
  await has("this-computer", "warn");
  await later(20);
  await not("this-computer", "warn");
  await has("server", "warn");
  await page.clock.setFixedTime(start);

  // Pointing at a column borrows the sentence and gives it back. Nothing moves.
  await update({left:6});
  await refresh();
  const before = await size(), said = await title();
  assert.equal(said, "Codex Personal is down to 6%");
  await item("server").hover();
  assert.equal(await title(), "Omarchy");
  assert.match(await sub(), /7 of 16 GiB memory · 96 of 256 GiB disk free/);
  assert.deepEqual(await size(), before);
  await page.mouse.move(2, 2);
  assert.equal(await title(), said);
  await item("claude").focus();
  assert.match(await sub(), /43% left/);
  await page.evaluate(() => document.activeElement.blur());
  assert.equal(await title(), said);

  // Clicking zooms into the same picture. The card keeps its size and Esc comes back.
  await item("claude").click();
  assert.equal(await title(), "Claude");
  assert.equal(await card.locator(".shelf.zoom .column").count(), 3);
  assert.match(await card.locator(".shelf.zoom").innerText(), /5h[\s\S]*68%[\s\S]*7d[\s\S]*43%[\s\S]*Fable/);
  assert.equal(await card.locator(".zoom [data-pace]").count(), 3, "an even pace is marked");
  assert.deepEqual(await size(), before);
  await card.locator('[data-peek="weekly"]').hover();
  assert.match(await sub(), /43% left · resets/);
  await page.mouse.move(2, 2);
  await page.keyboard.press("Escape");
  assert.equal(await title(), said);
  assert.equal(await card.locator(".zoom").count(), 0);
  await item("this-computer").click();
  assert.deepEqual(await card.locator(".zoom .who").allInnerTexts(), ["Memory", "C:", "D:"]);
  assert.deepEqual(await size(), before);
  // The full page is one step further, and Back returns to the zoom.
  await card.locator('.notes [data-act="devices"]').click();
  await page.locator('#app[data-page="devices"]').waitFor();
  await click("back");
  await card.waitFor();
  assert.equal(await title(), "ThinkPad");
  await item("codex").click();
  await card.locator(".notes [data-open=codex]").click();
  await page.locator('#app[data-page="detail"]').waitFor();
  await click("back");
  await card.waitFor();
  await click("glance-out");
  assert.equal(await title(), said);

  // Water moves from the last level it was seen at, and lands on the new one.
  await page.emulateMedia({reducedMotion:"no-preference"});
  const level = () => item("codex").evaluate(e => parseFloat(getComputedStyle(e).getPropertyValue("--left")));
  await update({left:50});
  const moving = await level();
  assert.ok(moving < 50, "the level rises instead of jumping");
  await page.waitForFunction(() => getComputedStyle(document.querySelector('[data-peek="codex"]')).getPropertyValue("--left").startsWith("50"));
  await page.emulateMedia({reducedMotion:"reduce"});
  await update({left:6});
  assert.equal(await level(), 6);

  // The small button is the same shelf: five accounts, two devices, one figure.
  await click("minimize");
  assert.equal(await page.locator(".pill .bars i").count(), 7);
  assert.equal(await page.locator(".pill .restore strong").innerText(), "6%");
  assert.match(await page.locator(".pill .restore").getAttribute("title"), /Codex Personal is down to 6%/);
  await click("restore");
  await card.waitFor();
  await update({});
  await refresh();
  await capture("quiet");
  assert.equal((await size()).height, before.height, "news never resizes the card");
  await click("minimize");
  assert.equal(await page.locator(".pill .restore strong .ok").count(), 1);
  await click("restore");
  await update({grok:2880});
  await click("minimize");
  assert.equal(await page.locator(".pill .pick .grok").count(), 1, "the button shows what to use first");
  assert.equal(await page.locator(".pill .bars .lit").count(), 2);
  await click("restore");

  // Nine plans and nine devices still fit the native window.
  await page.evaluate(() => {
    window.kept = structuredClone({view, prefs});
    const grok = view.providers.find(p => p.provider === "grok");
    for (let i = 1; i < 4; ++i) {
      view.providers.push({...structuredClone(grok), provider:"grok-" + i, name:"Grok · Team " + i});
      prefs.apps.push({id:"grok-" + i, name:"Grok · Team " + i, label:"Team " + i, tracked:true, installed:true});
    }
    for (let i = 0; i < 7; ++i) prefs.device_list.peers.push({id:"pc" + i, alias:"Selected computer " + i, os:"windows"});
    render();
  });
  assert.equal(await card.locator(".column").count(), 18);
  assert.ok((await size()).height <= 580, "a full card fits its window");
  await page.evaluate(() => { view = kept.view; prefs = kept.prefs; render(); });

  // The other widgets remain, and lead back.
  await page.evaluate(() => act({act:"mini-ai"}));
  await page.locator(".mini-item").first().waitFor();
  await click("mini-fleet");
  await page.locator(".fleet-device").first().waitFor();
  await click("mini-overview");
  await card.waitFor();

  // Home is the Android layout: the same sentence, a row each, today on a line and the week ahead.
  assert.equal(await page.evaluate(() => fixture.loads || 0), 0, "the widget never measures the processor");
  await click("expand");
  await page.locator('#app[data-page="glance"]').waitFor();
  const home = page.locator(".home");
  const row = id => home.locator(`[data-row="${id}"]`);
  const names = kind => home.locator(`.rows.${kind} .row .name`).allInnerTexts();
  const verdict = async () => [await home.locator(".verdict h2").innerText(), await home.locator(".verdict p").innerText()];
  const flat = async locator => (await locator.innerText()).replace(/\s+/g, " ").trim();
  const shot = async state => {
    for (const theme of ["dark","light"]) {
      await page.evaluate(theme => { display.theme = theme; render(); }, theme);
      assert.equal(await page.locator("#message").innerText(), "");
      assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth), state + " overflow");
      const clipped = await home.locator("header, .verdict h2, .verdict p, .row .name, .row .who small, .row .left, .row .when, .cap, .card-head, .moments .what, .quiet, .tab").evaluateAll(items =>
        items.filter(e => e.scrollWidth > e.clientWidth + 1).map(e => e.textContent.trim()));
      assert.deepEqual(clipped, [], state + " text should fit");
      if (process.env.DEVICE_DOCS) await page.locator("#app").screenshot({omitBackground:true,
        path:path.join(process.env.DEVICE_DOCS,`glance-${state}-${theme}.png`)});
    }
  };
  assert.deepEqual(await verdict(), ["Use Grok first", "Refills Wed, partly unused."]);
  assert.equal(await flat(home.locator(".ready")), "5 of 5 ready now");
  assert.deepEqual(await names("ai"), ["Codex Personal", "Codex Work", "Claude · Weekly", "Grok", "Antigravity", "Higgsfield"]);
  assert.equal(await flat(row("codex")), "Codex Personal 56% 2h");
  assert.equal(await flat(row("claude")), "Claude · Weekly 43% 2d 17h", "the account week, not the model window");
  assert.equal(await flat(row("grok")), "Grok Use first 62% 2d");
  assert.equal(await home.locator(".rows.ai .row.lit").count(), 1);
  assert.equal(await row("grok").locator(".bar").evaluate(e => e.style.getPropertyValue("--left")), "62.0%");
  assert.equal(await flat(row("higgsfield")), "Higgsfield Credits · renews Nov 18 574");
  assert.equal(await row("higgsfield").locator(".bar").count(), 0, "credits have no level");
  assert.deepEqual(await names("devices"), ["ThinkPad", "Omarchy"]);
  // This computer's processor is measured here; another device's comes with its report.
  await home.locator('[data-row="this-computer"] .cpu', {hasText:"37%"}).waitFor();
  assert.equal(await flat(row("this-computer")), "ThinkPad 37% 13 / 32 127 / 512");
  assert.match(await flat(row("server")), /^Omarchy \S+ 7 \/ 16 96 \/ 256$/);
  // Today is the next 24 hours: three in words, all of them on the line.
  assert.deepEqual(await home.locator(".moments .what").allInnerTexts(),
    ["Claude Fable · 7d refills", "Claude 5-hour refills", "Codex Personal 5-hour refills"]);
  assert.deepEqual(await home.locator(".moments time").allInnerTexts(), ["08:04", "09:52", "10:00"]);
  assert.equal(await home.locator(".dayline .knot").count(), 5);
  assert.equal(await home.locator(".dayline .knot.warn").count(), 1, "a reset credit about to expire");
  assert.equal(await flat(home.locator(".today .link")), "2 more today");
  // The line's labels and the stops above it stay inside the card.
  assert.deepEqual(await home.locator(".dayline i span").allInnerTexts(), ["now", "1h", "3h", "6h", "12h", "24h"]);
  assert.ok(await home.locator(".today").evaluate(card => {
    const box = card.getBoundingClientRect(), head = card.querySelector(".card-head").getBoundingClientRect();
    return [...card.querySelectorAll(".knot, .dayline i span")].every(e => {
      const r = e.getBoundingClientRect();
      return r.left >= box.left && r.right <= box.right && r.top >= head.bottom - 1 && r.height < 20;
    });
  }), "the day line fits its card");
  // The week opens on the first day that has something.
  assert.equal(await home.locator(".dates .date").count(), 8);
  assert.deepEqual(await home.locator(".dates .date:not(.idle) b").allInnerTexts(), ["11", "12", "13"]);
  assert.equal(await flat(home.locator(".week .quiet")), "Wed Nov 11 · Grok refills");
  await home.locator('.date[data-id="4"]').click();
  assert.equal(await flat(home.locator(".week .quiet")), "Fri Nov 13 · Antigravity refills");
  assert.equal(await home.locator(".date.on b").innerText(), "13");
  await home.locator('.date[data-id="2"]').click();
  assert.ok(await home.locator(".dates .date").evaluateAll(cells => cells.every(c => c.scrollHeight <= c.clientHeight)), "each day fits its cell");
  await shot("home");
  assert.ok((await size()).height <= 680, "home fits the flyout");
  assert.ok(await page.evaluate(() => document.documentElement.scrollHeight <= innerHeight), "nothing to scroll");

  // An account that ran out says so, and when it is back.
  await block(48);
  assert.deepEqual(await verdict(), ["Grok is back at 08:48", "The rest has room."]);
  assert.equal(await flat(row("grok")), "Grok Out 48m");
  assert.equal(await row("grok").locator(".when.back").count(), 1);
  assert.equal(await flat(home.locator(".ready")), "4 of 5 ready now");
  assert.equal(await home.locator(".moments .what").first().innerText(), "Claude Fable · 7d refills");
  assert.ok((await home.locator(".moments .what").allInnerTexts()).includes("Grok is back"));
  await shot("home-out");
  await page.evaluate(() => Object.assign(fixture.view.providers.find(p => p.provider === "grok"), {availability:"ready", blocked_until:null}));
  await update({grok:2880});
  // A long sentence gets smaller letters before it takes a second line, and the page still fits.
  await page.evaluate(() => { appInfo("grok").label = "Research team"; });
  await block(48);
  assert.deepEqual(await verdict(), ["Grok Research team is back at 08:48", "The rest has room."]);
  assert.equal(await home.locator(".verdict h2.long").count(), 1);
  await shot("home-long");
  assert.ok((await size()).height <= 680, "a two-line sentence still fits the flyout");
  await page.evaluate(() => {
    delete appInfo("grok").label;
    Object.assign(fixture.view.providers.find(p => p.provider === "grok"), {availability:"ready", blocked_until:null});
  });
  await update({grok:2880});

  // Old, ended and offline are said in the row, never drawn as room.
  await update({age:20, ended:true, online:false, grok:2880});
  await click("glance-refresh");
  await home.locator('[data-row="server"] .note').waitFor();
  assert.equal(await flat(row("codex")), "Codex Personal Ended");
  assert.equal(await row("codex").locator(".bar").count(), 0, "an ended plan has no level");
  assert.equal(await flat(row("server")), "Omarchy Offline");
  assert.equal(await row("server").locator(".bar").count(), 0, "an offline device has no level");
  assert.equal(await flat(home.locator(".ready")), "4 of 5 ready now");
  assert.deepEqual(await home.locator(".moments .what").allInnerTexts(),
    ["Claude Fable · 7d refills", "Claude 5-hour refills", "Antigravity Gemini · 5h refills"], "an ended plan has nothing coming back");
  assert.equal(await home.locator(".dayline .knot").count(), 3);
  await shot("home-away");
  await update({grok:2880});
  await click("glance-refresh");
  await home.locator('[data-row="server"] .cap').first().waitFor();

  // Every section is one step away, and Back returns here.
  await click("overview");
  await page.locator('#app[data-page="overview"]').waitFor();
  assert.equal(await page.locator("h1").innerText(), "All limits");
  // The processor is only measured while Home is open.
  const measured = await page.evaluate(() => fixture.loads);
  await page.waitForTimeout(3400);
  assert.equal(await page.evaluate(() => fixture.loads), measured, "leaving Home stops measuring");
  await click("back");
  await page.locator('#app[data-page="glance"]').waitFor();
  await row("claude").click();
  await page.locator('#app[data-page="detail"]').waitFor();
  await click("back");
  await row("server").click();
  await page.locator('#app[data-page="devices"]').waitFor();
  await click("back");
  await home.locator(".today .link").click();
  await page.locator('#app[data-page="resets"]').waitFor();
  await click("back");
  await home.locator('.tab[data-act="subscription-dates"]').click();
  await page.locator('#app[data-page="subscriptions"]').waitFor();
  await click("back");
  await page.locator('#app[data-page="glance"]').waitFor();
  assert.equal(await home.locator('.tab[aria-current="page"]').innerText(), "Glance");
  await page.evaluate(() => {fixture.check = undefined; fixture.deviceCalls.length = 0;});
  await page.keyboard.press("F5");
  assert.deepEqual(await page.evaluate(() => fixture.check), {provider:null});
  assert.deepEqual(await calls(), [["get_capacity",null],["get_devices",false]]);
  // A new processor figure is written into the row. The page is not drawn again, so no click is lost.
  await row("this-computer").evaluate(e => { e.kept = true; });
  await page.evaluate(() => { fixture.load = 91; });
  await home.locator('[data-row="this-computer"] .cpu.low', {hasText:"91%"}).waitFor();
  assert.ok(await row("this-computer").evaluate(e => e.kept === true), "the row is still the same element");

  // Anyone who prefers the cards can open to them.
  await click("settings");
  await page.locator("#home").selectOption("limits");
  await click("back");
  await page.locator('#app[data-page="overview"]').waitFor();
  assert.equal(await page.locator("h1").innerText(), "Room Left");
  console.log("Glance smoke tests passed.");
};
