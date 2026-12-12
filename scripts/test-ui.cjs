// Run with playwright-core and a Chromium binary. No CLI, real settings or network.
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

function setup() {
  const now = Date.parse("2026-11-09T08:00Z");
  const iso = minutes => new Date(now + minutes * 60000).toISOString();
  function limit(id, label, kind, left, minutes, scope = "account", name, tick = null) {
    const countdown = minutes == null ? null : minutes >= 1440 ? Math.floor(minutes/1440) + "d " + Math.floor(minutes/60%24) + "h"
      : minutes >= 60 ? Math.floor(minutes/60) + "h " + String(minutes%60).padStart(2,"0") + "m" : minutes + "m";
    return { id, label, scope:{type:scope, name}, kind, left, tick, countdown,
      value:left + "% left", state:"live", reached:left === 0, resets_at:minutes ? iso(minutes) : null,
      severity:left<=10 ? "critical" : left<=30 ? "low" : "healthy",
      reset: countdown ? "Resets in " + countdown : "No reset scheduled" };
  }
  const app = (provider, name, limits, extra = {}) => ({
    provider, name, limits, availability:"ready", observed_at:iso(-1), status:"1m ago", checking:false,
    lead:[], facts:[], activity:[], ...extra
  });
  const providers = [
    app("claude","Claude",[
      {...limit("session","5-hour session","session",68,112,"account",null,37), pace:"Using less than an even pace · 68% left, 37% expected"},
      {...limit("weekly","Weekly · All models","weekly",43,3900,"account",null,39), pace:"On pace · 43% left, 39% expected",budget:"About 15% a day until reset"},
      {...limit("weekly:fable","Weekly · Fable","weekly",18,3900,"model","Fable",39), pace:"Using faster than an even pace · 18% left, 39% expected",budget:"About 6% a day until reset"},
    ], {activity:[{label:"Last 24h", sessions:3, requests:45, items:[{share:60,text:"Start fresh when switching tasks"}], tops:[]}]}),
    app("codex","Codex",[limit("session","5-hour session","session",0,48),limit("weekly","Weekly","weekly",74,5040,"account",null,50)],
      {plan:"Plus", availability:"blocked", blocked_until:iso(48), status:"Limit reached", lead:["5-hour limit reached", "Resets in 48m"], facts:[{label:"Credits left",value:"1,250",lines:[]}]}),
    app("grok","Grok",[limit("weekly","Weekly","weekly",9,1750,"account",null,17)]),
    app("antigravity","Antigravity",[
      limit("gemini-5h","Gemini · 5-hour","session",87,230,"pool","Gemini",77),
      limit("gemini-weekly","Gemini · Weekly","weekly",61,6000,"pool","Gemini",60),
      limit("3p-5h","Claude and GPT · 5-hour","session",100,null,"pool","Claude and GPT"),
      limit("3p-weekly","Claude and GPT · Weekly","weekly",100,null,"pool","Claude and GPT")
    ]),
  ];
  const resets = providers.flatMap(p => p.limits.filter(l => l.resets_at).map(l => ({
    at:l.resets_at, provider:p.provider, what:p.name + " · " + l.label, when:"in " + l.countdown, restores:l.reached
  }))).sort((a,b) => a.at.localeCompare(b.at));
  const prefs = { opening:"overview", display:{style:"bars", theme:"system",hidden:[], overrides:{}, order:[], tray:null, alerts:null},
    apps:providers.map(p => ({id:p.provider,name:p.name,cli:p.name+" CLI",tracked:true,installed:true})),
    autostart:false, interval_secs:300, version:"0.4.2" };
  const state = window.fixture = {prefs, view:{providers, resets, tally:"3 of 4 ready", subline:"Next reset · Codex in 48m", not_set_up:[]}, historyReads:0, reads:0, events:{}};
  window.__TAURI__ = {
    event:{listen:(name,fn) => state.events[name] = fn},
    core:{invoke:async (cmd,args) => {
      switch(cmd) {
        case "get_view": state.reads++; return structuredClone({...state.view, providers:providers.filter((p,i) => prefs.apps[i].tracked)});
        case "get_preferences": return structuredClone(prefs);
        case "get_history":
          state.historyReads++;
          return providers.find(p => p.provider===args.provider).limits.filter(l => l.resets_at).map(l => {
            const end = Date.parse(l.resets_at);
            const start = end - (l.kind === "weekly" ? 10080 : 300) * 60000;
            return {limit:l.id, start:new Date(start).toISOString(), end:l.resets_at,
              points:[0,.04,.15,.16,.28,.28,.45,.56,.57,.69,.79,.91,.91,1].map((f,i)=>({
                at:new Date(start+(now-start)*i/13).toISOString(), left:100-(100-l.left)*f
              }))};
          });
        case "set_display": prefs.display = structuredClone(args.display); return;
        case "set_tracked": prefs.apps.find(a => a.id===args.provider).tracked = args.tracked; return;
        case "set_interval": prefs.interval_secs = args.secs; return;
        case "set_autostart": return prefs.autostart = args.enabled;
        case "fit": state.size = args; state.fits = (state.fits || 0) + 1; return;
        case "check_now": state.check = args; return;
        case "hide": return state.events["roomleft://hidden"]();
        case "quit": case "drag": return;
        default: throw Error("Unexpected IPC " + cmd);
      }
    }}
  };
}

async function run() {
  const browser = await chromium.launch({ executablePath:process.env.CHROME_PATH, headless:true });
  try {
    const page = await browser.newPage({ viewport:{width:416,height:680}, colorScheme:"dark", timezoneId:"UTC",
      deviceScaleFactor:process.env.DOCS ? 2 : 1, reducedMotion:"reduce" });
    page.setDefaultTimeout(4000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    page.on("request", r => {
      if (r.resourceType() === "image" && !r.url().startsWith("file:")) errors.push("External logo " + r.url());
    });
    await page.addInitScript(setup);
    const allLogos = ["claude.svg", "codex.png", "grok.png", "antigravity.svg"];
    const checkLogos = async (selector, expected) => {
      const loaded = await page.locator(selector + " img.ico").evaluateAll(images => Promise.all(images.map(async img => {
        await img.decode();
        return img.getAttribute("src");
      })));
      assert.deepEqual(loaded, expected.map(file => "logos/" + file), selector);
    };
    const screenshot = async name => {
      await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
      assert.equal(await page.locator("#message").innerText(), "");
      assert.equal(await page.evaluate(() => document.body.scrollWidth<=innerWidth), true, name + " overflow");
      if (["overview","blocks","compact","rings"].includes(name)) {
        assert.ok(await page.evaluate(() => fixture.size.height <= 680), name + " taller than flyout");
      }
      if (process.env.DOCS) await page.locator("#app").screenshot({path:path.join(process.env.DOCS,name+".png")});
    };
    const click = selector => page.locator(selector).first().click();
    const action = id => click("[data-act="+id+"]");
    const mode = async expected => assert.equal(await page.evaluate(() => fixture.size.mode), expected);
    const compact = async name => {
      await mode("widget");
      await page.setViewportSize({width:144, height:40});
      assert.equal(await page.evaluate(() => document.scrollingElement.scrollHeight), 40);
      await screenshot(name);
    };
    const expanded = async () => {
      await mode("expanded");
      await page.setViewportSize({width:416, height:680});
    };
    const show = target => page.evaluate(payload => fixture.events["roomleft://shown"]({payload}), target);
    const blur = () => page.evaluate(() => fixture.events["roomleft://collapse"]());
    const assertCount = async (sel, expected) => assert.equal(await page.locator(sel).count(), expected,sel);
    const pref = () => page.evaluate(() => fixture.prefs.display);
    await page.goto(pathToFileURL(path.resolve(__dirname,"../app/ui/index.html")).href);
    await page.waitForSelector(".provider");
    assert.equal(await page.title(), "Room Left");
    assert.equal(await page.locator("h1").innerText(), "Room Left");
    await checkLogos("header", ["tide.svg"]);
    await assertCount(".provider",4);
    await assertCount(".quota",10);
    await checkLogos(".provider", allLogos);
    await screenshot("overview");
    for (const style of ["blocks","rings","compact","bars"]) {
      await click("[data-style="+style+"]");
      assert.equal((await pref()).style,style);
      await assertCount(".layout-"+style,4);
      await assertCount(".quota",10);
      if (style !== "bars") await screenshot(style);
    }
    assert.equal(await page.evaluate(() => fixture.reads),1);
    await mode("tray");
    await action("minimize");
    await compact("widget");
    await checkLogos(".widget", allLogos);
    assert.equal(await page.locator(".restore").innerText(), "3 of 4 ready");
    await action("restore");
    await expanded();
    await blur();
    await mode("widget");
    // Simulate restoring the old overview bounds after a Windows minimize.
    await page.evaluate(() => {
      const before = fixture.fits;
      window.dispatchEvent(new Event("focus"));
      if (fixture.fits !== before + 1) throw Error("Widget did not recover its size");
    });
    await action("hide");
    await show("overview");
    await mode("tray");
    assert.equal(await page.evaluate(() => fixture.check), undefined);
    await action("resets");
    await screenshot("resets");
    await click("[data-open=codex]");
    await page.getByText("Credits left").waitFor();
    await action("back");
    await page.getByText("Upcoming resets").waitFor();
    await action("back");
    await click("[data-open=claude]");
    await page.waitForSelector(".chart");
    await checkLogos("header", ["claude.svg"]);
    await screenshot("detail");
    await page.selectOption("#chart","weekly");
    await action("fold");
    await page.getByText("45 requests",{exact:false}).waitFor();
    await click("[data-pin=weekly]");
    assert.equal((await pref()).tray.limit,"weekly");
    await action("minimize");
    await compact("widget-pin");
    await checkLogos(".widget", ["claude.svg"]);
    assert.equal(await page.locator(".restore").innerText(),"43% left");
    await show("widget");
    await mode("widget");
    await page.evaluate(() => {
      Object.assign(fixture.view.providers[0].limits[1], {left:42, value:"42% left"});
      return fixture.events["roomleft://changed"]();
    });
    assert.equal(await page.locator(".restore").innerText(),"42% left");
    await page.evaluate(() => {
      Object.assign(fixture.view.providers[0].limits[1], {left:43, value:"43% left"});
      return fixture.events["roomleft://changed"]();
    });
    await action("restore");
    await expanded();
    assert.equal(await page.inputValue("#chart"),"weekly");
    await page.getByText("45 requests",{exact:false}).waitFor();
    await page.evaluate(() => fixture.events["roomleft://changed"]());
    assert.equal(await page.evaluate(() => fixture.historyReads),2);
    await page.keyboard.press("Escape");
    await action("customize");
    await checkLogos(".choices", allLogos);
    await screenshot("customize");
    await page.selectOption("[data-override=claude]","rings");
    await click("[data-provider=claude][data-quota=weekly]");
    await click("[data-move='1']");
    await action("done");
    await assertCount(".layout-rings .quota",2);
    assert.equal(await page.locator(".provider").first().getAttribute("data-open"),"codex");
    await action("mini");
    await mode("mini");
    await page.setViewportSize({width:416, height:48});
    assert.equal(await page.locator(".mini-item").first().innerText(),"48m");
    const reordered = ["codex.png","claude.svg","grok.png","antigravity.svg"];
    await checkLogos(".strip", reordered);
    await screenshot("mini");
    await page.keyboard.press("Escape");
    await compact("widget-from-strip");
    await action("restore");
    await mode("mini");
    await page.setViewportSize({width:416, height:48});
    await click(".mini-item");
    await expanded();
    await blur();
    await mode("mini");
    await click(".mini-item");
    await action("back");
    await action("expand");
    await action("settings");
    await page.selectOption("#theme","light");
    await page.selectOption("#alerts","20");
    await page.selectOption("#interval","900");
    await click("#autostart");
    assert.equal((await pref()).alerts,20);
    await checkLogos(".setting", reordered);
    await screenshot("settings");
    await click("[data-app=grok]");
    await action("back");
    await assertCount(".provider",3);
    await screenshot("light");
    await page.evaluate(() => {
      const [c,x] = fixture.view.providers;
      c.failure = {title:"Sign in to Claude Code",hint:"Sign in and retry."};
      c.status="Last reading 20m ago"; c.availability="unknown";
      c.limits.forEach(l=>Object.assign(l,{state:"stale",severity:null,tick:null}));
      x.limits[0] = {...x.limits[0],state:"expired",left:null,value:"—",countdown:null};
      x.status="Awaiting new reading"; x.availability="unknown";
      return fixture.events["roomleft://changed"]();
    });
    await assertCount(".expired",1);
    await assertCount(".stale",2);
    await screenshot("stale");
    await show("widget");
    await compact("widget-stale");
    assert.equal(await page.locator(".restore").innerText(),"—");
    assert.match(await page.locator(".restore").getAttribute("title"),/unavailable/);
    await show("overview");
    await expanded();
    await action("settings");
    for (const id of ["codex","claude","antigravity"]) await click("[data-app="+id+"]");
    await action("back");
    await page.getByText("Choose apps to track").waitFor();
    await action("minimize");
    await page.keyboard.press("Escape");
    await show("widget");
    await action("restore");
    await page.getByText("Choose apps to track").waitFor();
    const reads = await page.evaluate(() => {fixture.events["roomleft://hidden"](); return fixture.reads});
    await page.evaluate(() => fixture.events["roomleft://changed"]());
    assert.equal(await page.evaluate(() => fixture.reads),reads);
    assert.deepEqual(errors,[]);
    console.log("Flyout smoke tests passed.");
  } finally { await browser.close(); }
}
run().catch(error => {console.error(error);process.exitCode=1});
