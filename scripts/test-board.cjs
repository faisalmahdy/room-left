// Everything: the small Windows widget that is always open. Synthetic readings only.
const assert = require("node:assert/strict");
const path = require("node:path");
const {pathToFileURL} = require("node:url");

function setupBoard() {
  const f = window.fixture, base = window.__TAURI__.core.invoke, GiB = 2 ** 30, calls = f.calls = [];
  const space = (total, free) => ({total:total * GiB, available:free * GiB});
  delete f.prefs.display.widget_home;
  delete f.prefs.display.home;
  f.prefs.opening = "widget";
  f.prefs.interval_secs = 0;
  f.prefs.devices_auto = false;
  f.prefs.devices = {id:"server", share:true};
  f.prefs.device_list = {localName:"ThinkPad (Desk)", peers:[
    {id:"studio", name:"studio", alias:"Mac Studio", os:"macOS"}, {id:"air", name:"air", alias:"MacBook Air", os:"macOS"}]};
  f.view.higgsfield = {enabled:true, phase:"ready", reading:{credits:547.43, plan:"Pro", checked_at:f.view.providers[0].observed_at}};
  f.load = 29;
  f.local = {memory:space(15.7, 5.2), disks:[{name:"C:", ...space(366, 158)}, {name:"D:", ...space(586, 316)}]};
  f.studio = {cpu:12.4, memory:space(64, 30), disks:[{name:"/", ...space(926, 412)}, {name:"Removable 2", ...space(7.5, .4)}]};
  window.__TAURI__.core.invoke = async (cmd, args) => {
    calls.push(cmd + (args?.refresh === undefined ? "" : ":" + args.refresh));
    if (cmd === "get_load") { f.asked = (f.asked || 0) + 1; return f.asked === 1 ? null : f.load; }
    if (cmd === "get_capacity") return {at:Date.now(), ...structuredClone(f.local)};
    if (cmd === "get_devices") return {name:"thinkpad", link:structuredClone(f.prefs.devices), peers:[
      {id:"studio", name:"studio", os:"macOS", online:true, sample:{at:Date.now(), ...structuredClone(f.studio)}},
      {id:"air", name:"air", os:"macOS", online:false, sample:null}]};
    if (cmd === "drag" || cmd === "quit") return;
    return base(cmd, args);
  };
}

module.exports = async function testBoard(browser, setup) {
  const page = await browser.newPage({viewport:{width:348, height:190}, timezoneId:"UTC", locale:"en-US", colorScheme:"light", reducedMotion:"reduce",
    deviceScaleFactor:process.env.DEVICE_DOCS ? 2 : 1});
  page.setDefaultTimeout(4000);
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.clock.install({time:new Date("2026-11-09T08:00Z")});
  await page.addInitScript(setup, "windows");
  await page.addInitScript(setupBoard);
  await page.goto(pathToFileURL(path.resolve(__dirname, "../app/ui/index.html")).href);
  const card = page.locator(".board"), row = name => card.locator(".pc", {hasText:name});
  const cells = async name => (await row(name).innerText()).split(/\s*\n\s*|\s{2,}/).filter(Boolean);
  const count = name => page.evaluate(name => fixture.calls.filter(c => c === name).length, name);
  const shot = async name => { if (process.env.DEVICE_DOCS) await page.locator("#app").screenshot({path:path.join(process.env.DEVICE_DOCS, `board-${name}.png`)}); };

  // It opens by itself, small, and fills in without a click, a key or a pointer.
  await card.waitFor();
  assert.equal(await page.locator(".widget").count(), 0, "there is no small button to open first");
  await page.clock.runFor(2000);
  assert.deepEqual(await cells("This PC"), ["This PC", "29%", "10.5 GB / 15.7 GB", "208 GB / 366 GB"], "CPU, then used of total for memory and the tightest drive");
  assert.deepEqual(await cells("Mac Studio"), ["Mac Studio", "12%", "34 GB / 64 GB", "514 GB / 926 GB"], "other computers have a CPU figure too");
  assert.match(await row("Mac Studio").getAttribute("title"), /Removable 2 · 7\.1 GB of 7\.5 GB used, 0\.4 GB free/, "a USB stick is listed, but never stands for the computer");
  assert.equal(await row("MacBook Air").count(), 0, "small spends no line on a computer that is offline");
  assert.equal(await card.locator(".cols small").first().innerText(), "1 offline");
  assert.match((await card.locator(".subs").innerText()).replace(/\s+/g, " "), /43 0 9 61 547/);
  assert.match(await row("This PC").getAttribute("title"), /ThinkPad \(Desk\)[\s\S]*C: · 208 GB of 366 GB used, 158 GB free\nD: · 270 GB of 586 GB used, 316 GB free/);
  const size = await page.evaluate(() => fixture.size);
  assert.equal(size.mode, "compact");
  assert.ok(size.height <= 160, "the widget stays small, not " + size.height);
  // Each figure has a bar as full as the figure says, and all three line up.
  const bars = name => row(name).locator(".stripe").evaluateAll(items => items.map(e => {
    const fill = parseFloat(getComputedStyle(e, "::after").width), r = e.getBoundingClientRect();
    return {full:Math.round(fill / r.width * 100), top:r.top, height:r.height, gap:r.top - e.previousElementSibling.getBoundingClientRect().bottom};
  }));
  const full = async (name, want) => { // within a percent, since a bar ends on a whole pixel
    const got = (await bars(name)).map(b => b.full);
    assert.ok(got.length === want.length && got.every((v, n) => Math.abs(v - want[n]) <= 1), `${name} bars: ${got}, not ${want}`);
  };
  await full("This PC", [29, 67, 57]);
  await full("Mac Studio", [12, 53, 56]);
  assert.equal(new Set((await bars("This PC")).map(b => b.top)).size, 1, "the bars share one line");
  assert.ok((await bars("This PC")).every(b => b.height === 5 && b.gap >= 0), "a bar never covers its figure");
  // Every number has to end inside the window, at the width the window really has.
  const inside = async () => {
    assert.equal(await page.evaluate(() => document.querySelector("#app").offsetWidth), page.viewportSize().width);
    assert.ok(await card.locator(".use").evaluateAll(items => items.every(e => e.scrollWidth <= e.clientWidth)), "used and total fit their column");
    assert.deepEqual(await card.locator("b, small, .use, header button").evaluateAll(items => items.filter(e => {
      const r = e.getBoundingClientRect();
      return r.right > innerWidth || r.left < 0 || e.getClientRects().length > 1;
    }).map(e => e.textContent)), [], "nothing is cut off or wrapped");
    assert.ok(await card.locator(".name").evaluate(e => e.scrollWidth <= e.clientWidth), "the time and date fit");
    assert.match(await card.locator(".name").innerText(), /07:59, Nov 9$/);
  };
  await inside();
  for (const palette of ["ledger", "phosphor", "tide"]) {
    await page.evaluate(palette => { display.palette = palette; lastDraw = ""; render(); }, palette);
    await inside();
  }
  await page.evaluate(() => {
    window.kept = structuredClone(view);
    for (const p of view.providers) { Object.assign(p, {availability:"ready", blocked_until:null}); for (const l of p.limits) Object.assign(l, {left:100, reached:false}); }
    render();
  });
  assert.match((await card.locator(".subs").innerText()).replace(/\s+/g, " "), /100 100 100 100 547/);
  assert.ok(await card.locator(".sub").evaluateAll(items => items.every((e, n) => !n || e.getBoundingClientRect().left >= items[n-1].getBoundingClientRect().right - .5)), "full plans never run into each other");
  await inside();
  await page.evaluate(() => { view = kept; render(); });

  // The header is always there. Zoom switches between two sizes and is remembered.
  assert.deepEqual(await card.locator("header .icon").evaluateAll(b => b.map(e => e.dataset.act)), ["glance-refresh", "board-zoom", "hide", "quit"]);
  await card.locator('[data-act="board-zoom"]').click();
  assert.equal(await page.evaluate(() => fixture.prefs.display.widget_large), true);
  assert.equal(await page.evaluate(() => fixture.size.mode), "board");
  assert.ok(await page.evaluate(() => fixture.size.height) <= 250);
  await page.setViewportSize({width:436, height:270});
  await inside();
  assert.match(await row("MacBook Air").innerText(), /Offline/);
  await shot("large");
  // A page opened from here is measured at its own width, before the window grows.
  await row("This PC").click();
  await page.locator('#app[data-page="devices"]').waitFor();
  assert.equal(await page.evaluate(() => document.querySelector("#app").offsetWidth), 416);
  await page.setViewportSize({width:416, height:680});
  await page.waitForFunction(() => !("grow" in document.querySelector("#app").dataset));
  await page.evaluate(() => fixture.events["roomleft://collapse"]());
  await card.waitFor();
  await page.setViewportSize({width:436, height:270});
  await inside();
  await card.locator('[data-act="board-zoom"]').click();
  assert.equal(await page.evaluate(() => fixture.size.mode), "compact");
  await page.setViewportSize({width:348, height:190});
  await shot("light");
  // The same goes for the small size.
  await row("This PC").click();
  await page.locator('#app[data-page="devices"]').waitFor();
  assert.equal(await page.evaluate(() => document.querySelector("#app").offsetWidth), 416);
  await page.setViewportSize({width:416, height:680});
  await page.waitForFunction(() => !("grow" in document.querySelector("#app").dataset));
  await page.evaluate(() => fixture.events["roomleft://collapse"]());
  await card.waitFor();
  await page.setViewportSize({width:348, height:190});
  await inside();
  await page.mouse.move(174, 188); // off the row it clicked

  // This computer is live. The others are read twice a minute. Nothing is
  // uploaded, no app is listed and no subscription is checked.
  await page.evaluate(() => { fixture.calls.length = 0; fixture.load = 94; fixture.local.memory.available = 1.2 * 2 ** 30; fixture.studio.disks[0].available = 80 * 2 ** 30; });
  await page.clock.runFor(6500);
  assert.deepEqual(await cells("This PC"), ["This PC", "94%", "14.5 GB / 15.7 GB", "208 GB / 366 GB"]);
  assert.equal(await row("This PC").locator(".warn").count(), 2, "busy CPU and low memory stand out");
  await full("This PC", [94, 92, 57]); // the bars move with the figures
  assert.equal(await row("This PC").locator(".low > .stripe").count(), 2, "and their bars take the same color");
  assert.deepEqual(await cells("Mac Studio"), ["Mac Studio", "12%", "34 GB / 64 GB", "514 GB / 926 GB"]);
  // A computer whose Room Left predates CPU sharing says what to do.
  await page.evaluate(() => { delete fixture.studio.cpu; });
  await page.clock.runFor(30_000);
  assert.deepEqual(await cells("Mac Studio"), ["Mac Studio", "Update", "34 GB / 64 GB", "846 GB / 926 GB"]);
  assert.match(await row("Mac Studio").getAttribute("title"), /CPU · update Room Left on that computer/);
  assert.equal((await bars("Mac Studio")).length, 2, "no bar stands for a figure that is missing");
  assert.equal(await row("Mac Studio").locator(".warn").count(), 1);
  assert.equal(await count("get_devices:false"), 1, "one read in 36 seconds");
  assert.equal(await count("get_devices:true"), 0);
  assert.equal(await count("get_activity"), 0);
  assert.equal(await page.evaluate(() => fixture.check), undefined);
  await shot("low");

  // The header always says when the subscriptions were refreshed, by time and date.
  assert.equal(await card.locator(".name").innerText(), "Updated 07:59, Nov 9");
  assert.match(await card.locator(".name").getAttribute("title"), /^Last refresh: Mon, Nov 9 at 07:59 \(\d+m ago\)/);
  await page.clock.runFor(20 * 60_000);
  await page.evaluate(() => { fixture.view.now = new Date().toISOString(); return fixture.events["roomleft://changed"](); });
  assert.equal(await card.locator(".name").innerText(), "Updated 07:59, Nov 9", "an old time stays until the next refresh");
  assert.match(await card.locator(".subs").innerText(), /43/);
  await page.keyboard.press("F5");
  assert.deepEqual(await page.evaluate(() => fixture.check), {provider:null});
  assert.equal(await count("get_devices:true"), 0, "a refresh from the widget never uploads");
  const checking = on => page.evaluate(on => { for (const p of fixture.view.providers) p.checking = on; return fixture.events["roomleft://changed"](); }, on);
  await checking(true);
  assert.equal(await card.locator(".name").innerText(), "Checking…");
  await page.evaluate(() => {
    fixture.view.providers[0].failure = {title:"Couldn’t check Claude", hint:""};
    for (const p of fixture.view.providers.slice(1)) p.observed_at = new Date().toISOString();
  });
  await checking(false);
  assert.equal(await card.locator(".name").innerText(), "Updated 08:20, Nov 9", "a refresh shows its own time and date");
  assert.equal(await card.locator(".sub.late").count(), 1, "only the number whose check failed is dimmed");
  assert.match(await card.locator(".sub").first().getAttribute("title"), /Not updated since 07:59, Nov 9$/);

  // Drag it by any part. A press that stays put is a click, and leaving comes back here.
  const box = await row("This PC").boundingBox();
  await page.mouse.move(box.x + 40, box.y + 10);
  await page.mouse.down();
  await page.mouse.move(box.x + 60, box.y + 24, {steps:3});
  assert.equal(await count("drag"), 1);
  const fits = await count("fit");
  await page.evaluate(() => { document.activeElement?.blur(); });
  await page.mouse.up();
  await page.evaluate(() => { if (page !== "mini") go("mini"); });
  await page.mouse.move(box.x + 70, box.y + 26);
  assert.ok(await count("fit") > fits, "the new place is saved when the drag ends");
  await card.locator(".sub").first().click();
  await page.locator('#app[data-page="detail"]').waitFor();
  assert.equal(await page.evaluate(() => fixture.size.mode), "expanded");
  const idle = await count("get_load");
  await page.clock.runFor(10_000);
  assert.equal(await count("get_load"), idle, "live readings pause while another page is open");
  await page.evaluate(() => fixture.events["roomleft://collapse"]());
  await card.waitFor();
  await page.keyboard.press("Escape");
  await card.waitFor();

  // Hidden means idle, and one tray click brings the widget back, not the big page.
  await card.locator('[data-act="hide"]').click();
  assert.equal(await count("hide"), 1);
  await page.evaluate(() => fixture.events["roomleft://hidden"]());
  const before = await page.evaluate(() => fixture.calls.length);
  await page.clock.runFor(120_000);
  assert.equal(await page.evaluate(() => fixture.calls.length), before, "a hidden widget does no work");
  await page.evaluate(() => fixture.events["roomleft://shown"]({payload:"overview"}));
  await card.waitFor();
  assert.equal(await page.evaluate(() => fixture.size.mode), "compact");
  // With the widget in view, the same click opens Room Left itself.
  await page.evaluate(() => fixture.events["roomleft://shown"]({payload:"overview"}));
  await page.locator('#app[data-page="glance"]').waitFor();
  await page.evaluate(() => fixture.events["roomleft://collapse"]());
  await card.waitFor();
  await card.locator('[data-act="quit"]').click();
  assert.equal(await count("quit"), 1);

  // Every other layout is still a choice, and minimizing leads back to this one.
  await page.evaluate(() => act({act:"settings"}));
  assert.deepEqual(await page.locator("#widget-layout option").allInnerTexts(), ["Everything", "Glance", "Quota card", "Slim strip", "Devices"]);
  assert.equal(await page.locator("#widget-layout").inputValue(), "everything");
  await page.locator('[data-act="minimize"]').click();
  await card.waitFor();
  assert.deepEqual(errors, []);
  await page.close();
  console.log("Everything widget smoke tests passed.");
};
