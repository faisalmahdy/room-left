// Chromium covers Windows and Mac. WEBKIT=1 runs the Mac flow in WebKit.
// The fixtures use no CLIs, real settings, clipboard or network.
const { chromium, webkit } = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const testDevices = require("./test-devices.cjs");
const testDeviceWeb = require("./test-device-web.cjs");

// Chromium inherits reduced transparency from the host OS. A real machine
// can have it on, so set both states explicitly before testing the glass switch.
const sessions = new WeakMap();
async function mediaMode(page, scheme, transparency = "no-preference") {
  if (process.env.WEBKIT) return page.emulateMedia({colorScheme:scheme});
  if (!sessions.has(page)) sessions.set(page, await page.context().newCDPSession(page));
  await sessions.get(page).send("Emulation.setEmulatedMedia", {features:[
    {name:"prefers-color-scheme", value:scheme},
    {name:"prefers-reduced-transparency", value:transparency},
    {name:"prefers-reduced-motion", value:"reduce"},
  ]});
}

function setup(platform = "windows") {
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
    lead:[], facts:[], activity:[], spend:[], ...extra
  });
  const providers = [
    app("claude","Claude",[
      {...limit("session","5-hour session","session",68,112,"account",null,37), pace:"1h 33m to spare · 68% left, 37% expected"},
      {...limit("weekly","Weekly · All models","weekly",43,3900,"account",null,39), pace:"On pace · 43% left, 39% expected",budget:"About 15% a day until reset"},
      {...limit("weekly:fable","Weekly · Fable","weekly",18,3900,"model","Fable",39), pace:"Rest 1d 11h to be back on pace · 18% left, 39% expected",budget:"About 6% a day until reset"},
    ], {activity:[{label:"Last 24h", sessions:3, requests:45, items:[{share:60,text:"Start fresh when switching tasks"}], tops:[]}],
        spend:[{label:"Usage runs on", value:"Your subscription", lines:[], notable:false}]}),
    app("codex","Codex",[limit("session","5-hour session","session",0,48),limit("weekly","Weekly","weekly",74,5040,"account",null,50)],
      {plan:"Plus", availability:"blocked", blocked_until:iso(48), status:"Limit reached",
       lead:["5-hour limit reached", "Resets in 48m", "Your quota refills before any reset credits expire."],
       reset_credits:{count:2, undated:0, expiries:[
         {at:iso(195), count:1, countdown:"3h 15m"}, {at:iso(9000), count:1, countdown:"6d 6h"}
       ]},
       balance:{label:"Usage credits left",unit:"credits",value:"12,345.67",exact:"12,345.6789"}}),
    app("grok","Grok",[limit("weekly","Weekly","weekly",9,1750,"account",null,17)],
      {balance:{label:"Prepaid balance (USD)",unit:"prepaid",value:"$12.50",exact:"$12.50"},
       spend:[{label:"Additional usage", value:"$0.00 spent", lines:["Count restarts Dec 1 00:00 · in 21d", "Top-ups use a saved payment method"], notable:false}]}),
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
  const prefs = { platform, opening:"overview", display:{home:"limits", style:"bars", theme:"system",hidden:[], overrides:{}, order:[], tray:null, alerts:null,
    claude_widget:"off", focus_quotas:false, reset_clock:false, solid:false, widget_strip:false, widget_home:"ai"},
    apps:providers.map((p,i) => ({id:p.provider,name:p.name,cli:p.name+" CLI",tracked:true,installed:true,
      sign_in:["claude auth login", "codex login", "grok login", "agy"][i]})),
    autostart:false, interval_secs:300, version:"0.6.0", console_balance:null, claude_resets:null, subscriptions:{},
    console_sync:{available:true,enabled:false,phase:"off",message:null} };
  const state = window.fixture = {prefs, view:{now:iso(0), providers, resets, notes:{}, tally:"3 of 4 ready", subline:"Next reset · Codex in 48m", not_set_up:[],
    higgsfield:{enabled:false, phase:"off", reading:null}}, historyReads:0, reads:0, events:{}};
  // Forecasts come with the recorded history. A range, in the app's own words.
  const outlooks = {
    "claude:weekly:fable":{low:0, high:0, out_first:iso(1500), out_last:iso(2600),
      text:"At your pace it runs out between Tue 09:00 and Wed 03:20, before the reset."},
    "claude:weekly":{low:12, high:30, out_first:null, out_last:null, text:"On course to reset with 12% to 30% unused."},
  };
  const brands = new Map(providers.map(p => [p.provider, p.name]));
  let nextAccount = 100;
  window.__TAURI__ = {
    event:{listen:(name,fn) => state.events[name] = fn},
    core:{invoke:async (cmd,args) => {
      switch(cmd) {
        case "get_view": state.reads++; return structuredClone({...state.view, providers:providers.filter((p,i) => prefs.apps[i].tracked)});
        case "get_preferences": return structuredClone(prefs);
        case "set_subscription_date": {
          const {id,schedule} = args;
          if (schedule === null) delete prefs.subscriptions[id];
          else prefs.subscriptions[id] = structuredClone(schedule);
          return structuredClone(prefs.subscriptions);
        }
        case "connect_higgsfield": case "refresh_higgsfield": case "login_higgsfield": case "disconnect_higgsfield": {
          (state.creditCalls ||= []).push(cmd);
          if (state.creditError) throw "private CLI output";
          const phase = cmd === "disconnect_higgsfield" ? "off" : cmd === "login_higgsfield" ? "login" : "loading";
          if (phase === "off") delete prefs.subscriptions.higgsfield;
          state.view.higgsfield = {phase, enabled:phase !== "off", reading:phase === "loading" ? state.view.higgsfield.reading : null};
          return structuredClone(state.view.higgsfield);
        }
        case "get_history":
          state.historyReads++;
          return providers.find(p => p.provider===args.provider).limits.filter(l => l.resets_at).map(l => {
            const end = Date.parse(l.resets_at);
            const start = end - (l.kind === "weekly" ? 10080 : 300) * 60000;
            return {limit:l.id, start:new Date(start).toISOString(), end:l.resets_at,
              outlook:outlooks[args.provider + ":" + l.id] || null,
              points:[0,.04,.15,.16,.28,.28,.45,.56,.57,.69,.79,.91,.91,1].map((f,i)=>({
                at:new Date(start+(now-start)*i/13).toISOString(), left:100-(100-l.left)*f
              }))};
          });
        case "set_display": prefs.display = structuredClone(args.display); return;
        case "set_note":
          (state.noteCalls ||= []).push(args);
          if (args.text) state.view.notes[args.provider] = {text:args.text, saved_at:iso(0), returned_at:null};
          else delete state.view.notes[args.provider];
          return;
        case "set_tracked": prefs.apps.find(a => a.id===args.provider).tracked = args.tracked; return;
        case "set_interval": prefs.interval_secs = args.secs; return;
        case "set_devices_auto": prefs.devices_auto = args.enabled; return;
        case "set_autostart": return prefs.autostart = args.enabled;
        case "fit": state.size = args; state.fits = (state.fits || 0) + 1; return;
        case "check_now": {
          state.check = args;
          const extra = providers.find(p => p.provider===args.provider && p.provider.includes("-"));
          if (extra) {
            const base = extra.provider.split("-")[0];
            const source = providers.find(p => p.provider === base);
            Object.assign(extra, {
              availability:"ready", status:"Just now", observed_at:iso(0),
              limits:structuredClone(source.limits),
            });
            if (base === "codex") Object.assign(extra, {
              plan:"Plus", limits:[limit("weekly","Weekly","weekly",62,840)],
              balance:{label:"Usage credits left",unit:"credits",value:"45.50",exact:"45.50"},
              reset_credits:{count:1,undated:1,expiries:[]},
            });
            if (base === "grok") extra.balance = {...source.balance,value:"$3.00",exact:"$3.00"};
            await state.events["roomleft://changed"]();
          }
          return;
        }
        case "add_account": {
          const id = args.provider + "-" + nextAccount++;
          const base = brands.get(args.provider);
          const name = base + " · " + args.label;
          const i = prefs.apps.findIndex(a => a.id === args.provider);
          if (!prefs.apps[i].label) prefs.apps[i].name = providers[i].name = base + " · Default";
          prefs.apps.push({id, name, label:args.label, cli:prefs.apps[i].cli, tracked:true, installed:true, signed_in:false});
          providers.push(app(id,name,[],{availability:"unknown",observed_at:null,status:""}));
          return id;
        }
        case "login_account": {
          (state.logins ||= []).push(args.provider);
          if (state.holdLogin) await new Promise(resolve => state.resumeLogin = resolve);
          if (state.loginError) throw state.loginError;
          prefs.apps.find(a => a.id === args.provider).signed_in = true;
          providers.find(p => p.provider === args.provider).failure = null;
          return;
        }
        case "rename_account": {
          const base = brands.get(args.provider.split("-")[0]);
          const name = args.label ? base + " · " + args.label : base;
          Object.assign(prefs.apps.find(a => a.id === args.provider), {label:args.label,name});
          providers.find(p => p.provider === args.provider).name = name;
          return;
        }
        case "remove_account": {
          prefs.apps.splice(prefs.apps.findIndex(a => a.id === args.provider), 1);
          providers.splice(providers.findIndex(p => p.provider === args.provider), 1);
          delete prefs.subscriptions[args.provider];
          if (prefs.display.tray?.provider === args.provider) prefs.display.tray = null;
          if (prefs.display.widget_balance === args.provider) prefs.display.widget_balance = null;
          return;
        }
        case "open_claude_console":
          (state.opened ||= []).push(args.page);
          if (args.page === "plan_usage" && prefs.console_sync.enabled) {
            prefs.console_sync = {...prefs.console_sync, phase:"setup", usage_open:true};
            state.events["roomleft://console"]({payload:{sync:prefs.console_sync, balance:prefs.console_balance}});
          }
          return;
        case "import_claude_credits":
          if (args.text !== "Credit balance: $12.50\nPromotional credits: $8.00") throw "Copy both balance rows.";
          prefs.console_balance = {credit_micros:12500000,promotional_micros:8000000,synced_at:new Date().toISOString()};
          return structuredClone(prefs.console_balance);
        case "import_claude_resets":
          if (args.text !== "Limit resets\n2 weekly resets") throw "Include the Limit resets heading.";
          prefs.claude_resets = {count:2,grants:[{kind:"weekly",count:2}],synced_at:new Date().toISOString()};
          return structuredClone(prefs.claude_resets);
        case "sync_claude_resets":
          if (state.resetError) throw state.resetError;
          prefs.claude_resets = structuredClone(state.nextResets);
          return structuredClone(prefs.claude_resets);
        case "clear_claude_resets":
          prefs.claude_resets = null;
          return null;
        case "sync_claude_credits":
          state.syncs = (state.syncs || 0) + 1;
          if (state.holdSync) await new Promise(resolve => state.resume = resolve);
          if (state.syncError) throw state.syncError;
          prefs.console_balance = structuredClone(state.nextBalance);
          return structuredClone(prefs.console_balance);
        case "set_console_auto":
          (state.autoRequests ||= []).push(args.enabled);
          if (state.cometError) throw state.cometError;
          prefs.console_sync = {available:true,enabled:args.enabled,phase:args.enabled ? "setup" : "off",message:null};
          return structuredClone({sync:prefs.console_sync,balance:prefs.console_balance});
        case "clear_claude_credits":
          prefs.console_balance = null;
          prefs.console_sync = {available:true,enabled:false,phase:"off",message:null};
          return;
        case "hide": state.hidden = true; return state.events["roomleft://hidden"]();
        case "quit": case "drag": return;
        default:
          if (state.deviceIPC) return state.deviceIPC(cmd, args);
          throw Error("Unexpected IPC " + cmd);
      }
    }}
  };
}

async function testMac(browser) {
  const page = await browser.newPage({viewport:{width:416,height:680}, colorScheme:"dark", reducedMotion:"reduce", locale:"en-US"});
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.addInitScript(setup, "macos");
  await mediaMode(page, "dark");
  await page.goto(pathToFileURL(path.resolve(__dirname, "../app/ui/index.html")).href);
  const action = id => page.locator(`[data-act="${id}"]`).first().click();
  const show = target => page.evaluate(payload => fixture.events["roomleft://shown"]({payload}), target);
  const checkPage = async (name, mode = "tray") => {
    await page.waitForSelector(`#app[data-page="${name}"]`);
    assert.equal(await page.evaluate(() => fixture.size.mode), mode);
    assert.equal(await page.locator("#message").innerText(), "");
    assert.doesNotMatch(await page.locator("#app").innerHTML(), /Windows|this PC|Comet|system tray|F5|sync-credits|sync-resets/);
    assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth), name + " overflow");
    if (process.env.DOCS && process.env.WEBKIT) {
      const capture = await page.evaluate(() => document.querySelector(".mac-setup") ? "setup"
        : document.querySelector(".strip") ? "strip" : document.querySelector("#app").dataset.page);
      await page.locator("#app").screenshot({omitBackground:true, path:path.join(process.env.DOCS,"mac-"+capture+".png")});
    }
  };
  await checkPage("overview");
  await page.getByRole("button", {name:"Refresh all (⌘R)"}).waitFor();
  assert.equal(await page.locator("html").getAttribute("data-platform"), "macos");
  const finish = () => page.locator("#app").evaluate(app => getComputedStyle(app).backgroundImage);
  assert.match(await finish(), /linear-gradient/, "WebKit paints the glass finish");
  for (const wait of ["48m", "1h 17m", "10d 19h"]) {
    await page.evaluate(wait => {
      fixture.view.providers[1].limits[0].countdown = wait;
      return fixture.events["roomleft://changed"]();
    }, wait);
    assert.ok(await page.locator(".ways, .way.hold b").evaluateAll(items =>
      items.length === 2 && items.every(item => item.scrollWidth <= item.clientWidth)), "Hold my place fits at " + wait);
  }
  const ink = () => page.locator("body").evaluate(body => getComputedStyle(body).color);
  const dark = await ink();
  await mediaMode(page, "light");
  assert.notEqual(await ink(), dark, "Tide follows system appearance");
  await page.keyboard.press("Meta+r");
  assert.deepEqual(await page.evaluate(() => fixture.check), {provider:null});
  await page.evaluate(() => fixture.prefs.apps[0].installed = false);
  await page.keyboard.press("Meta+,");
  await checkPage("settings");
  await page.getByText("Claude CLI · Not installed").waitFor();
  await page.locator("#glass").uncheck();
  assert.equal(await finish(), "none");
  await page.getByRole("switch", {name:"Open at login"}).check();
  assert.equal(await page.evaluate(() => fixture.prefs.autostart), true);
  await page.locator("#interval").selectOption("0");
  await page.getByText("Press ⌘R to check quotas.").waitFor();
  await page.evaluate(() => fixture.prefs.apps[0].installed = true);
  await action("accounts");
  await checkPage("accounts");
  await page.getByText("0 of 4 extra accounts on this Mac").waitFor();
  await page.getByText("Claude CLI", {exact:true}).waitFor();
  await page.keyboard.press("Meta+w");
  assert.equal(await page.evaluate(() => fixture.hidden), true);
  await show("settings");
  await action("customize");
  await checkPage("customize");
  await page.getByText("Menu bar and widget").waitFor();
  await page.locator('[data-pin="session"][data-provider="claude"]').click();
  assert.deepEqual(await page.evaluate(() => fixture.prefs.display.tray), {provider:"claude",limit:"session"});
  await action("done");
  await page.locator(".provider[data-open=claude]").click();
  await checkPage("detail");
  await page.keyboard.press("Meta+r");
  assert.deepEqual(await page.evaluate(() => fixture.check), {provider:"claude"});

  // Dispatch only to the focused input. Keep the machine's clipboard untouched.
  const paste = async (kind, text) => {
    const input = page.locator(`[data-import="${kind}"]`);
    assert.equal(await input.evaluate((el, rows) => {
      const data = new DataTransfer();
      data.setData("text/plain", rows);
      const event = new ClipboardEvent("paste", {bubbles:true, cancelable:true, clipboardData:data});
      return el.dispatchEvent(event);
    }, text), false, "paste should not insert raw rows");
    assert.equal(await input.inputValue(), "");
  };
  const returnFrom = async (target, field) => {
    await page.locator(`[data-console="${target}"]`).click();
    await page.evaluate(() => fixture.events["roomleft://hidden"]());
    await show("overview");
    assert.equal(await page.evaluate(() => document.activeElement.dataset.import), field);
  };
  await page.locator('[data-console="usage"]').click();
  await returnFrom("billing", "credits");
  await paste("credits", "Credit balance: $12.50\nPromotional credits: $8.00");
  assert.deepEqual(await page.locator(".console-balance strong").allInnerTexts(), ["$12.50","$8.00"]);
  await paste("credits", "private unrelated text");
  await page.getByText("Copy both balance rows.").waitFor();
  assert.doesNotMatch(await page.locator("#app").innerHTML(), /private unrelated text/);
  assert.deepEqual(await page.locator(".console-balance strong").allInnerTexts(), ["$12.50","$8.00"]);
  await returnFrom("plan_usage", "resets");
  await paste("resets", "Limit resets\n2 weekly resets");
  await page.getByText("2 saved").waitFor();
  await checkPage("resets");
  assert.deepEqual(await page.evaluate(() => fixture.opened), ["usage","billing","plan_usage"]);
  assert.equal(await page.evaluate(() => fixture.syncs || fixture.autoRequests), undefined);
  await action("clear-resets");
  await action("manage-api");
  await action("clear-credits");
  assert.deepEqual(await page.evaluate(() => [fixture.prefs.claude_resets,fixture.prefs.console_balance]), [null,null]);
  await action("back");
  await action("mini");
  for (const height of [148, 48]) {
    if (height === 48) await action("toggle-strip");
    await page.setViewportSize({width:416,height});
    await checkPage("mini","mini");
    assert.ok(await page.locator('[data-act="mini-fleet"]').isVisible(), "Mac devices shortcut in the card and strip");
    assert.equal(await page.evaluate(() => document.scrollingElement.scrollHeight), height);
  }
  await action("minimize");
  await page.setViewportSize({width:172,height:40});
  await checkPage("widget","widget");
  assert.ok(await page.locator('[data-act="mini-fleet"]').isVisible(), "Mac devices shortcut in the collapsed widget");
  assert.equal(await page.evaluate(() => document.scrollingElement.scrollHeight), 40);
  await action("hide");
  await page.setViewportSize({width:416,height:680});
  await page.evaluate(() => {
    fixture.view.not_set_up = fixture.view.providers.map(p => p.name);
    fixture.view.providers.length = 0;
  });
  await show("overview");
  await checkPage("overview");
  assert.deepEqual(await page.locator(".mac-setup code").allInnerTexts(), ["claude auth login","codex login","grok login","agy"]);

  // Six tiles still share one row. Adjacent, already-ended plans have
  // longer labels than monthly renewals and must stay inside their tiles.
  await page.reload();
  await page.locator(".provider").first().waitFor();
  await page.evaluate(async () => {
    const {invoke} = window.__TAURI__.core;
    await invoke("add_account", {provider:"codex", label:"Studio"});
    for (const {id} of fixture.prefs.apps) fixture.prefs.subscriptions[id] = {kind:"ends",date:"2026-05-29"};
    fixture.view.higgsfield = {enabled:true, phase:"ready", reading:{credits:1234.5678, checked_at:fixture.view.now}};
    prefs = await invoke("get_preferences");
    display = prefs.display;
    await fixture.events["roomleft://changed"]();
  });
  await action("mini");
  await page.setViewportSize({width:416,height:166});
  await checkSubscriptionLayout(page,6);
  assert.equal(await page.locator(".dials.six time").filter({hasText:"Ended May 29"}).count(), 5);
  await action("toggle-strip");
  await page.setViewportSize({width:416,height:110});
  await checkSubscriptionLayout(page,6);
  const tile = page.locator('.strip .credit-tile');
  assert.match(await tile.getAttribute("aria-label"), /1,234\.5678 credits left/);
  assert.ok(await tile.locator("strong").evaluate(el => el.scrollWidth <= el.clientWidth + 1), "the credit label fits beside its logo");
  assert.deepEqual(errors, []);
  await page.close();
  console.log("Mac flyout smoke tests passed.");
}

async function testHiggsfield(browser) {
  const page = await browser.newPage({viewport:{width:416,height:680}, timezoneId:"UTC", locale:"en-US"});
  page.setDefaultTimeout(4000);
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.addInitScript(setup, process.env.WEBKIT ? "macos" : "windows");
  await page.goto(pathToFileURL(path.resolve(__dirname, "../app/ui/index.html")).href);
  const action = id => page.locator(`[data-act="${id}"]`).first().click();
  const row = page.locator(".higgsfield-row");
  const reading = {credits:1234.5678, plan:"Ultra", workspace:"Team <studio>", checked_at:"2026-11-09T07:58:00Z"};
  const update = (phase, value = null) => page.evaluate(([phase,reading]) => {
    fixture.view.higgsfield = {enabled:true, phase, reading};
    return fixture.events["roomleft://changed"]();
  }, [phase, value]);
  await page.waitForSelector(".provider");
  assert.equal(await row.count(), 0);
  await action("settings");
  await action("higgsfield-connect");
  await row.getByText("Checking credits…").waitFor();
  assert.ok(await row.locator("button").first().isDisabled());
  await update("missing");
  assert.equal(await row.locator("code").innerText(), "npm install -g @higgsfield/cli");
  await action("higgsfield-refresh");
  await update("signed_out", reading);
  assert.equal(await row.locator("strong").count(), 0);
  await action("higgsfield-login");
  await row.getByText(/Finish signing in/).waitFor();
  assert.ok(await row.locator("[data-act=higgsfield-disconnect]").isEnabled());
  await action("back");
  await update("ready", reading);
  assert.equal(await row.locator("strong").innerText(), "1,234.5678 credits left");
  assert.equal(await row.locator("small").first().textContent(), "Checked 07:58 · Ultra · Team <studio>");
  assert.equal(await row.locator("studio").count(), 0);
  assert.equal(await page.locator(".tally").innerText(), "3 of 4 ready");
  assert.equal(await page.locator(".provider").count(), 4);
  await row.locator("img").evaluate(img => img.decode());
  await action("resets");
  assert.match(await row.innerText(), /1,234\.5678 credits left/);
  await update("failed", reading);
  assert.match(await row.innerText(), /Saved 07:58/);
  assert.match(await row.innerText(), /Couldn’t refresh/);
  await update("choose_workspace", reading);
  assert.equal(await row.locator("strong").count(), 0);
  assert.match(await row.innerText(), /Select a workspace/);
  await update("ready", {...reading, credits:12.34000015258789});
  assert.equal(await row.locator("strong").innerText(), "12.34 credits left");
  await update("ready", {...reading, credits:0.00001});
  assert.equal(await row.locator("strong").innerText(), "<0.0001 credits left");
  await update("idle", reading);
  assert.match(await row.innerText(), /Saved 07:58/);
  await action("higgsfield-refresh");
  await row.getByText("Checking credits…").waitFor();
  await update("ready", {...reading,credits:0});
  assert.equal(await row.locator("strong").innerText(), "0 credits left");
  await action("back");
  await action("mini");
  const tile = page.locator('.mini-item[data-id="higgsfield"]');
  assert.equal(await page.locator(".mini-credit, .dial-card header .higgsfield").count(), 0);
  assert.equal(await page.locator(".dials > .mini-item").count(), 5);
  assert.equal(await page.locator(".dials .dial .ring").count(), 4, "only the quota readings have meters");
  assert.match(await tile.innerText(), /0\s*cr/i);
  assert.doesNotMatch(await tile.innerText(), /%/);
  assert.equal(await tile.locator(".ring").count(), 0);
  assert.equal(await tile.locator("time").count(), 0, "no billing date inferred from a credit check");
  await update("failed", reading);
  assert.match(await tile.getAttribute("title"), /1,234\.5678/);
  assert.match(await tile.getAttribute("title"), /saved/i);
  await update("signed_out", reading);
  assert.doesNotMatch(await tile.getAttribute("title"), /1,234/);
  await update("ready", {...reading, credits:0});
  await page.evaluate(() => {
    fixture.prefs.apps.forEach(app => app.tracked = false);
    fixture.view.resets = [];
    return fixture.events["roomleft://shown"]({payload:"overview"});
  });
  assert.equal(await page.locator(".tally").count(), 0);
  await action("resets");
  assert.equal(await row.locator("strong").innerText(), "0 credits left");
  assert.ok(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
  await action("back");
  await action("settings");
  await action("higgsfield-disconnect");
  await row.getByText("Connect", {exact:true}).waitFor();
  assert.deepEqual(await page.evaluate(() => fixture.creditCalls),
    ["connect_higgsfield","refresh_higgsfield","login_higgsfield","refresh_higgsfield","disconnect_higgsfield"]);
  await page.evaluate(() => { fixture.creditError = true; });
  await action("higgsfield-connect");
  await page.getByText(/Couldn’t update Higgsfield/).waitFor();
  assert.doesNotMatch(await page.locator("body").innerText(), /private CLI output/);
  assert.deepEqual(errors, []);
  await page.close();
  console.log("Higgsfield credit tests passed.");
}

async function checkSubscriptionLayout(page, count) {
  const cards = page.locator(".dials > .mini-item, .strip-items > .mini-item");
  assert.equal(await cards.count(), count);
  assert.equal(await cards.locator(".higgsfield").count(), 1);
  assert.ok(await page.evaluate(() => fixture.size.mode === "mini" && fixture.size.height <= 244));
  assert.ok(await cards.evaluateAll(items => items.every(item =>
    item.scrollWidth <= item.clientWidth + 1 && item.scrollHeight <= item.clientHeight + 1 &&
    item.getBoundingClientRect().bottom <= fixture.size.height + 1)),
    `all ${count} subscriptions fit in the desktop widget`);
}

async function testSubscriptionDates(browser) {
  const page = await browser.newPage({viewport:{width:416,height:680}, timezoneId:"UTC", locale:"en-US",
    colorScheme:"light", reducedMotion:"reduce"});
  page.setDefaultTimeout(4000);
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.addInitScript(setup, process.env.WEBKIT ? "macos" : "windows");
  await page.clock.setFixedTime(new Date("2027-01-09T08:00Z"));
  await page.goto(pathToFileURL(path.resolve(__dirname,"../app/ui/index.html")).href);
  await page.locator(".provider").first().waitFor();
  const action = (name,id) => page.locator(`[data-act="${name}"]${id ? `[data-id="${id}"]` : ""}`).first().click();
  const shot = async name => {
    if (process.env.SUBSCRIPTION_DOCS) await page.locator("#app").screenshot({
      path:path.join(process.env.SUBSCRIPTION_DOCS,name+".png")});
  };
  await page.evaluate(async () => {
    // Two local Codex profiles must have independent billing schedules.
    const {invoke} = window.__TAURI__.core;
    await invoke("rename_account",{provider:"codex",label:"Home"});
    const id = await invoke("add_account",{provider:"codex",label:"Studio"});
    const {view:v,prefs:p} = fixture;
    p.apps.find(a => a.id === id).signed_in = true;
    const weekly = v.providers[1].limits[1];
    Object.assign(v.providers.at(-1), {plan:"Plus",availability:"ready",status:"1m ago",limits:[weekly]});
    v.now = new Date().toISOString();
    v.providers.forEach(a => a.observed_at = v.now);
    v.higgsfield = {enabled:true,phase:"ready",reading:{plan:"Ultra",credits:482.75,checked_at:v.now}};
    p.interval_secs = 0;
    p.subscriptions = {
      claude:{kind:"monthly",date:"2027-01-11"}, grok:{kind:"monthly",date:"2027-01-16"},
      antigravity:{kind:"monthly",date:"2027-02-02"}
    };
    prefs = await invoke("get_preferences");
    display = prefs.display;
    await fixture.events["roomleft://changed"]();
  });
  const edit = id => action("edit-subscription",id);
  const input = page.locator("#subscription-date");
  const save = async (id,date,kind = "monthly") => {
    await edit(id);
    if (kind !== "monthly") await action("subscription-kind",kind);
    await input.fill(date);
    await action("subscription-save");
    await input.waitFor({state:"hidden"});
    assert.deepEqual(await page.evaluate(key => fixture.prefs.subscriptions[key],id), {date,kind});
  };
  const dateOn = id => page.locator(`.mini-item[data-${id === "higgsfield" ? "id" : "open"}="${id}"] time`);
  const shown = async id => dateOn(id).getAttribute("datetime");
  const advance = async date => {
    await page.clock.setFixedTime(new Date(date + "T08:00Z"));
    await page.evaluate(() => {
      fixture.view.now = new Date().toISOString();
      return fixture.events["roomleft://changed"]();
    });
  };
  await action("mini");
  await checkSubscriptionLayout(page,6);
  assert.equal(await dateOn("codex").count(),0, "a quota reset is not a plan renewal");
  await action("subscription-dates");
  await page.locator('#app[data-page="subscriptions"]').waitFor();
  await save("higgsfield","2027-01-12");
  await save("codex","2027-01-31");
  await save("codex-100","2027-01-25","ends");
  await shot("subscription-dates");
  await edit("higgsfield");
  assert.equal(await input.inputValue(),"2027-01-12");
  await input.fill("2027-02-10");
  await action("subscription-cancel");
  await action("back");
  await checkSubscriptionLayout(page,6);
  assert.equal(await shown("higgsfield"),"2027-01-12");
  assert.equal(await shown("codex"),"2027-01-31");
  assert.equal(await shown("codex-100"),"2027-01-25");
  assert.equal(await page.locator(".dials .mini-item time").count(),6);
  await shot("subscription-widget");
  await action("toggle-strip");
  await checkSubscriptionLayout(page,6);
  assert.equal(await page.locator('.strip-items > .mini-item[data-id="higgsfield"]').count(),1);
  await action("toggle-strip");
  await advance("2027-02-03");
  assert.equal(await shown("codex"),"2027-02-28");
  assert.equal(await shown("codex-100"),"2027-01-25","an end date does not recur");
  await advance("2027-03-01");
  assert.equal(await shown("codex"),"2027-03-31","February did not change the billing day");
  await advance("2028-02-01");
  assert.equal(await shown("codex"),"2028-02-29");
  await action("subscription-dates");
  await edit("codex");
  await action("subscription-clear");
  await input.waitFor({state:"hidden"});
  await page.keyboard.press("Escape");
  await page.locator(".dials").waitFor();
  assert.equal(await dateOn("codex").count(),0);
  assert.equal(await shown("codex-100"),"2027-01-25");
  assert.ok(await page.evaluate(() => !fixture.check && !fixture.creditCalls), "editing dates never starts a provider check");
  assert.deepEqual(errors,[]);
  await page.close();
  console.log("Subscription date tests passed.");
}

async function run() {
  const browser = process.env.WEBKIT ? await webkit.launch()
    : await chromium.launch({ executablePath:process.env.CHROME_PATH, headless:true });
  try {
    if (!process.env.WEBKIT) {
      const overview = await browser.newPage({viewport:{width:416,height:680},timezoneId:"UTC",locale:"en-US",
        reducedMotion:"reduce", deviceScaleFactor:process.env.DEVICE_DOCS ? 2 : 1});
      const errors = [];
      overview.on("pageerror", e => errors.push(e.message));
      overview.setDefaultTimeout(5000);
      await overview.addInitScript(setup, "windows");
      await overview.goto(pathToFileURL(path.resolve(__dirname,"../app/ui/index.html")).href);
      if (/comet\.exe$/i.test(process.env.CHROME_PATH || "")) {
        await overview.waitForEvent("framenavigated", {predicate: frame => frame === overview.mainFrame(),timeout:2300})
          .catch(error => { if (error.name !== "TimeoutError") throw error; });
      }
      await overview.waitForSelector(".device-entry");
      await require("./test-glance.cjs")(overview);
      assert.deepEqual(errors, []);
      await overview.close();
    }
    if (!process.env.WEBKIT) await require("./test-board.cjs")(browser, setup);
    await testHiggsfield(browser);
    await testSubscriptionDates(browser);
    await testDeviceWeb(browser);
    await testDevices(browser, setup);
    await testMac(browser);
    if (process.env.WEBKIT) return;
    const page = await browser.newPage({ viewport:{width:416,height:680}, colorScheme:"dark", timezoneId:"UTC", locale:"en-US",
      deviceScaleFactor:process.env.DOCS ? 2 : 1, reducedMotion:"reduce" });
    page.setDefaultTimeout(4000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    page.on("request", r => {
      if (r.resourceType() === "image" && !r.url().startsWith("file:")) errors.push("External logo " + r.url());
    });
    await page.addInitScript(setup);
    await mediaMode(page, "dark");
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
      if (["overview","blocks","compact","rings"].includes(name) || name.startsWith("coast-")) {
        assert.ok(await page.evaluate(() => fixture.size.height <= 680), name + " taller than flyout");
      }
      if (process.env.DOCS) await page.locator("#app").screenshot({omitBackground:true, path:path.join(process.env.DOCS,name+".png")});
    };
    // A part of the page for the README, from one element through another.
    const crop = async (name, from, to = from) => {
      if (!process.env.DOCS) return;
      const clip = await page.evaluate(([first, last]) => {
        const a = document.querySelector(first).getBoundingClientRect(), b = document.querySelector(last).getBoundingClientRect();
        return {x:0, y:Math.max(0, a.top + scrollY - 8), width:innerWidth, height:b.bottom - a.top + 13};
      }, [from, to]);
      await page.screenshot({omitBackground:true, fullPage:true, clip, path:path.join(process.env.DOCS,name+".png")});
    };
    const click = selector => page.locator(selector).first().click();
    const action = id => click("[data-act="+id+"]");
    const mode = async expected => assert.equal(await page.evaluate(() => fixture.size.mode), expected);
    const compact = async (name, api = false) => {
      await mode("widget");
      assert.equal(await page.evaluate(() => fixture.size.api), api, name + " native width");
      await page.setViewportSize({width:api ? 260 : 172, height:40});
      assert.equal(await page.evaluate(() => document.scrollingElement.scrollHeight), 40);
      assert.equal(await page.locator(".widget-api").count(), Number(api));
      await screenshot(name);
    };
    const expanded = async () => {
      await mode("expanded");
      await page.setViewportSize({width:416, height:680});
    };
    const mini = async height => {
      await mode("mini");
      assert.equal(await page.evaluate(() => fixture.size.height), height, "native mini height");
      await page.setViewportSize({width:416, height});
      assert.equal(await page.evaluate(() => document.scrollingElement.scrollHeight), height, "mini overflow");
    };
    const show = target => page.evaluate(payload => fixture.events["roomleft://shown"]({payload}), target);
    const changeCredits = credits => page.evaluate(credits => {
      fixture.view.providers[1].reset_credits = credits;
      return fixture.events["roomleft://changed"]();
    }, credits);
    const changeBalance = balance => page.evaluate(balance => {
      fixture.view.providers[1].balance = balance;
      return fixture.events["roomleft://changed"]();
    }, balance);
    const consoleUpdate = (phase, message = null, balance) => page.evaluate(({phase,message,balance}) => {
      const sync = {available:phase !== "missing",enabled:phase !== "missing",phase:phase === "missing" ? "off" : phase,message};
      if (balance !== undefined) fixture.prefs.console_balance = balance;
      fixture.prefs.console_sync = sync;
      fixture.events["roomleft://console"]({payload:{sync,balance:fixture.prefs.console_balance}});
    }, {phase,message,balance});
    const blur = () => page.evaluate(() => fixture.events["roomleft://collapse"]());
    const assertCount = async (sel, expected) => assert.equal(await page.locator(sel).count(), expected,sel);
    const checkConsole = async () => {
      const panel = page.getByRole("region", {name:"Claude Console"});
      const before = await page.evaluate(() => fixture.opened?.length || 0);
      await panel.getByRole("button", {name:"API usage"}).click();
      await panel.getByRole("button", {name:"Billing"}).press("Enter");
      assert.deepEqual(await page.evaluate(n => fixture.opened.slice(n), before), ["usage","billing"]);
      assert.equal(await page.evaluate(() => fixture.check), undefined);
    };
    const pref = () => page.evaluate(() => fixture.prefs.display);
    await page.goto(pathToFileURL(path.resolve(__dirname,"../app/ui/index.html")).href);
    // Comet reloads the first local page once when its temporary profile finishes starting.
    if (/comet\.exe$/i.test(process.env.CHROME_PATH || "")) {
      await page.waitForEvent("framenavigated", {predicate: frame => frame === page.mainFrame(),timeout:2300})
        .catch(error => { if (error.name !== "TimeoutError") throw error; });
    }
    await page.waitForSelector(".provider");
    const original = await page.evaluate(() => fixture.view.providers[1].reset_credits);
    const originalBalance = await page.evaluate(() => fixture.view.providers[1].balance);
    assert.equal(await page.title(), "Room Left");
    assert.equal(await page.locator("h1").innerText(), "Room Left");
    await checkLogos("header", ["tide.svg"]);
    await assertCount(".provider",4);
    // Two untouched Antigravity pool limits share one quiet line.
    await assertCount(".quota",9);
    assert.match(await page.locator(".quota.fold").innerText(), /Claude \+ GPT\s+untouched\s+100%/);
    await checkLogos(".provider > .line", allLogos);
    // One problem never hides another: what is back and when, then what is low.
    assert.deepEqual(await page.locator(".summary").allInnerTexts(), ["Codex back at 08:48 · 48m", "Grok nearly out · 9% · 1d 5h"]);
    assert.deepEqual(await page.locator(".summary").evaluateAll(lines => lines.map(line => line.dataset.jump)), ["codex", "grok"]);
    const marks = id => page.locator(`.provider[data-open=${id}] .status`);
    assert.equal(await marks("claude").innerText(), "Fable low");
    assert.equal(await marks("codex").innerText(), "Back at 08:48");
    assert.equal(await marks("grok").innerText(), "Nearly out");
    await assertCount(".status.flag.low .ico.low, .status.flag.critical .ico.critical, .status.flag.reached .ico.clock", 3);
    await assertCount(".provider[data-open=antigravity] .status.flag", 0);
    // A limit that ran out shows time served and time to go, not an empty bar.
    await assertCount(".provider[data-open=codex] .quota.reached .wait i", 30);
    await assertCount(".provider[data-open=codex] .wait :is(.now, .todo)", 5);
    const wayTexts = async () => (await page.locator(".provider[data-open=codex] .way").allInnerTexts()).map(text => text.replace(/\s+/g, " "));
    const waysFit = () => page.locator(".ways").evaluate(row => row.scrollWidth <= row.clientWidth &&
      [...row.children].every(chip => chip.getBoundingClientRect().width > 40));
    assert.deepEqual(await wayTexts(), ["Wait 48m · free", "Antigravity · 100%", "Hold my place"]);
    assert.ok(await waysFit(), "three ways fit on one line");
    await assertCount(".provider:not([data-open=codex]) .way", 0);
    assert.equal(await page.locator("footer .fresh").innerText(), "Updated 07:59");
    await assertCount(".horizon .scene.lit:not(.fog)", 1);
    assert.match(await page.locator(".scene title").textContent(), /Tide 38%.*Codex is aground.*lamp is lit/);
    await assertCount(".credit-summary", 1);
    await assertCount(".balance-summary",2);
    assert.deepEqual(await page.locator(".balance-summary").allInnerTexts(),["12,345.67 credits","$12.50 prepaid"]);
    assert.match(await page.locator("[data-open=codex] .balance-summary").getAttribute("title"), /12,345.6789/);
    const summary = page.locator(".provider[data-open=codex] .credit-summary");
    assert.match(await summary.innerText(), /2 reset credits\s+1 lapses in 3h 15m/);
    await assertCount(".credit-summary.soon", 1);
    assert.match(await summary.getAttribute("title"), /Nov 9, 2026, 11:15/);
    await screenshot("overview");
    // The meter style lives in Customize. The footer says how fresh the page is.
    await assertCount("[data-page=overview] [data-style]", 0);
    const setStyle = async style => {
      await action("customize");
      await click("[data-style="+style+"]");
      await action("done");
    };
    for (const style of ["blocks","rings","compact","bars"]) {
      await setStyle(style);
      assert.equal((await pref()).style,style);
      await assertCount(".layout-"+style,4);
      await assertCount(".quota",9);
      await assertCount(".provider[data-open=codex] .wait", style === "blocks" || style === "bars" ? 1 : 0);
      if (style !== "bars") await screenshot(style);
    }
    assert.equal(await page.evaluate(() => fixture.reads),1);
    await mode("tray");
    await action("minimize");
    await compact("widget");
    await checkLogos(".widget", allLogos);
    assert.equal(await page.locator(".restore strong").innerText(), "3 of 4 ready");
    assert.equal(await page.locator(".widget-credits").innerText(), "2");
    assert.match(await page.locator(".restore").getAttribute("title"), /Codex · 2 reset credits · Next expires in 3h 15m/);
    assert.match(await page.locator(".restore").getAttribute("title"), /Codex · Usage credits left · 12,345.6789/);
    assert.match(await page.locator(".restore").getAttribute("title"), /Grok · Prepaid balance \(USD\) · \$12.50/);
    await changeCredits({count:10,undated:10,expiries:[]});
    assert.equal(await page.locator(".widget-credits").innerText(), "9+");
    assert.match(await page.locator(".restore").getAttribute("title"), /10 reset credits · Expiry not reported/);
    assert.ok(await page.locator(".restore").evaluate(node => node.scrollWidth <= node.clientWidth));
    await changeCredits(null);
    await assertCount(".widget-credits", 0);
    await changeCredits(original);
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
    await action("restore");
    await expanded();
    await action("mini");
    await mini(148);
    await checkLogos(".dial-card .mini-item", allLogos);
    await assertCount(".dial-card .mini-item .dial .ring", 4);
    const claudeDial = page.locator(".dial-card [data-open=claude] strong");
    assert.equal(await claudeDial.innerText(), "43%", "Claude account week, even with a lower Fable limit");
    assert.equal(await page.locator(".dial-card [data-open=codex] strong").innerText(), "48m");
    await assertCount(".dial-card [data-open=codex] strong .clock", 1);
    await screenshot("dial-dark");
    await mediaMode(page, "light");
    await screenshot("dial-light");
    await action("toggle-strip");
    await mini(48);
    assert.equal(await page.locator(".strip [data-open=claude] strong").innerText(), "43%");
    await screenshot("strip-light");
    await action("toggle-strip");
    await mini(148);
    await mediaMode(page, "dark");
    await action("minimize");
    await compact("widget-from-card");
    await action("restore");
    await mini(148);
    assert.equal(await claudeDial.innerText(), "43%");
    await action("hide");
    await show("overview");
    await page.setViewportSize({width:416,height:680});
    await mode("tray");
    assert.equal(await page.evaluate(() => fixture.check), undefined);
    await action("resets");
    // The next day on one line: what refills, what returns, and what lapses.
    const day = page.getByRole("region", {name:"Next 24 hours"});
    assert.deepEqual(await day.locator(".stop").evaluateAll(stops => stops.map(stop => stop.title)), [
      "Codex · 5-hour session · access returns · 08:48 · in 48m",
      "Claude · 5-hour session · refills · 09:52 · in 1h 52m",
      "Codex · 1 reset credit lapses · 11:15 · in 3h 15m",
      "Antigravity · Gemini · 5-hour · refills · 11:50 · in 3h 50m"]);
    await assertCount(".stop.restores[data-open=codex]", 1);
    await assertCount(".stop.lapse .ticket", 1);
    assert.equal(await day.locator("p").innerText(), "First · Codex · 5-hour session · access returns at 08:48, in 48m");
    assert.deepEqual(await day.locator(".axis span").allInnerTexts(), ["now", "1h", "3h", "6h", "12h", "24h"]);
    assert.ok(await day.locator(".stop").evaluateAll(stops => stops.every((a, i) => stops.slice(i + 1).every(b => {
      const p = a.getBoundingClientRect(), q = b.getBoundingClientRect();
      return p.right <= q.left || q.right <= p.left || p.bottom <= q.top || q.bottom <= p.top;
    }))), "stops never cover one another");
    await crop("day", "header", ".runway");
    assert.deepEqual(await page.locator(".balance-row strong").allInnerTexts(),["12,345.6789","$12.50"]);
    await assertCount(".credits .expiry-row", 2);
    assert.deepEqual(await page.locator(".credits time").allInnerTexts(), ["Nov 9, 2026, 11:15", "Nov 15, 2026, 14:00"]);
    await screenshot("resets");
    assert.equal(await page.evaluate(() => fixture.opened), undefined);
    await checkConsole();
    assert.equal(await page.evaluate(() => fixture.syncs), undefined);
    await assertCount(".console-balance strong",0);
    await page.evaluate(() => {
      fixture.nextBalance = {credit_micros:54250000,promotional_micros:37550000,synced_at:"2026-11-09T07:45:00Z"};
      fixture.holdSync = true;
    });
    await action("sync-credits");
    await page.waitForSelector("[data-act=sync-credits]:disabled");
    await changeCredits(null);
    await assertCount("[data-act=sync-credits]:disabled",1);
    await page.evaluate(() => { fixture.resume(); fixture.holdSync = false; });
    await page.waitForSelector(".sync-stamp");
    const apiAmounts = () => page.locator(".console-balance strong").allInnerTexts();
    assert.deepEqual(await apiAmounts(), ["$54.25", "$37.55"]);
    assert.match(await page.locator(".console-balance").innerText(),/Includes\s+\$37\.55\s+in promotional credits/i);
    assert.equal(await page.locator(".sync-stamp time").innerText(),"Nov 9, 2026, 07:45");
    await page.evaluate(() => fixture.syncError = "Open Billing and try again.");
    await action("sync-credits");
    await page.locator(".sync-error").waitFor();
    assert.equal(await page.locator(".sync-error").innerText(),"Open Billing and try again.");
    assert.deepEqual(await apiAmounts(), ["$54.25", "$37.55"]);
    assert.equal(await page.locator(".sync-stamp time").innerText(),"Nov 9, 2026, 07:45");
    await page.evaluate(() => fixture.syncError = null);
    await action("sync-credits");
    await assertCount(".sync-error",0);
    await changeCredits(original);
    assert.equal(await page.evaluate(() => fixture.autoRequests),undefined);
    await page.getByRole("button",{name:"Connect Comet"}).press("Enter");
    await page.locator(".sync-note").getByText(/close the separate Comet window/).waitFor();
    await assertCount("[data-act=sync-credits]",0);
    await assertCount("[data-act=connect-comet]",0);
    await screenshot("comet-setup");
    await consoleUpdate("syncing");
    await assertCount("[data-act=sync-credits]:disabled",1);
    await assertCount("[data-act=connect-comet]:disabled",1);
    await consoleUpdate("ready");
    await page.locator(".comet-controls").getByText("Comet · Every 15 min").waitFor();
    await consoleUpdate("error","Comet <unavailable>");
    assert.equal(await page.locator(".sync-error").innerText(),"Comet <unavailable>");
    assert.deepEqual(await apiAmounts(),["$54.25", "$37.55"]);
    await consoleUpdate("signin");
    await page.getByRole("button",{name:"Reconnect"}).click();
    assert.deepEqual(await page.evaluate(() => fixture.autoRequests),[true,true]);
    await consoleUpdate("ready");
    await action("stop-comet");
    assert.deepEqual(await apiAmounts(),["$54.25", "$37.55"]);
    assert.deepEqual(await page.evaluate(() => fixture.autoRequests),[true,true,false]);
    await page.evaluate(() => fixture.cometError = "Couldn’t start Comet.");
    await action("connect-comet");
    assert.equal(await page.locator(".sync-error").innerText(),"Couldn’t start Comet.");
    await page.evaluate(() => fixture.cometError = null);
    await consoleUpdate("missing");
    await assertCount(".comet-controls",0);
    await assertCount("[data-act=sync-credits]:enabled",1);
    await consoleUpdate("paused","Claude tracking is off.");
    await assertCount("[data-act=sync-credits]:disabled",1);
    await page.evaluate(() => fixture.events["roomleft://hidden"]());
    await consoleUpdate("ready",null,{
      credit_micros:950000, promotional_micros:0, synced_at:"2026-11-09T08:15:00Z"
    });
    await show("resets");
    await assertCount(".console-links",0);
    assert.equal(await page.locator(".api-row strong").innerText(),"$0.95");
    await action("manage-api");
    assert.deepEqual(await apiAmounts(), ["$0.95","$0.00"]);
    assert.equal(await page.locator(".sync-stamp time").innerText(),"Nov 9, 2026, 08:15");
    await consoleUpdate("ready",null,await page.evaluate(() => fixture.nextBalance));
    await click(".credits[data-open=codex]");
    await assertCount("[data-console]",0);
    await page.getByText("Usage credits left").waitFor();
    // A blocked app lists what can be done and what each costs, before the numbers.
    const waysForward = page.getByRole("region", {name:"Ways forward"});
    assert.deepEqual(await waysForward.locator(".way-row b").allInnerTexts(), ["Wait", "Switch to Antigravity", "Use a reset credit"]);
    assert.deepEqual(await waysForward.locator(".way-row em").allInnerTexts(), ["48m · free", "now · free", "now · 1 of 2"]);
    assert.match(await waysForward.innerText(), /refills by itself at 08:48/);
    assert.match(await waysForward.innerText(), /Your quota refills before any reset credits expire\./);
    await assertCount(".limit.reached .wait i", 48);
    await assertCount(".limit:not(.reached) .wait", 0);
    assert.ok(await page.evaluate(() => {
      const top = selector => document.querySelector(selector).getBoundingClientRect().top;
      return top(".ways-panel") < top(".limit") && top(".limit") < top(".balance-panel");
    }), "ways forward, then limits, then balances");
    assert.equal(await page.locator(".balance-panel strong").innerText(),"12,345.6789");
    await assertCount(".credits .expiry-row", 2);
    await page.getByText("2 available", {exact:true}).waitFor();
    await screenshot("credits");
    await click("[data-pin=weekly]");
    await click("[data-balance=codex]");
    assert.equal((await pref()).widget_balance,"codex");
    assert.equal((await pref()).tray.limit,"weekly");
    await action("minimize");
    await compact("widget-balance");
    assert.equal(await page.locator(".restore strong").innerText(),"12,345.67");
    assert.equal(await page.locator(".widget-credits").innerText(),"2");
    assert.match(await page.locator(".restore").getAttribute("title"), /12,345.6789/);
    await changeBalance(null);
    assert.equal(await page.locator(".restore strong").innerText(),"—");
    assert.match(await page.locator(".restore").getAttribute("title"), /Pinned balance unavailable/);
    await changeBalance({...originalBalance, value:"0", exact:"0"});
    assert.equal(await page.locator(".restore strong").innerText(),"0");
    await changeBalance(originalBalance);
    await action("restore");
    await expanded();
    await click("[data-balance=codex]");
    assert.equal((await pref()).widget_balance,null);
    await action("minimize");
    await compact("widget-credits");
    assert.equal(await page.locator(".restore strong").innerText(), "74% left");
    assert.equal(await page.locator(".widget-credits").innerText(), "2");
    await action("restore");
    await expanded();
    await click("[data-pin=weekly]");
    await changeCredits({count:3,undated:1,expiries:[{...original.expiries[0], count:2}]});
    assert.match(await page.locator(".credits").innerText(), /2 credits expire/);
    assert.match(await page.locator(".credits").innerText(), /1 reset credit · Expiry not reported/);
    await changeCredits({count:0,undated:0,expiries:[]});
    await page.getByText("0 available", {exact:true}).waitFor();
    await assertCount(".credits .expiry-row", 0);
    await changeCredits(null);
    await assertCount(".credits", 0);
    await action("back");
    await page.getByRole("heading",{name:"Credits & resets",exact:true}).waitFor();
    await assertCount(".credits", 0);
    await assertCount(".balance-row",3);
    await action("back");
    await assertCount(".credit-summary", 0);
    await changeCredits({count:1,undated:1,expiries:[]});
    assert.match(await summary.innerText(), /1 reset credit\s+Expiry not reported/);
    await changeCredits({count:1,undated:0,expiries:[original.expiries[1]]});
    assert.match(await summary.innerText(), /1 reset credit\s+Expires in 6d 6h/);
    await changeCredits(original);
    await click("[data-open=claude]");
    await assertCount(".credits", 0);
    await page.waitForSelector(".chart");
    // A forecast is a range between two paces: a wedge on the chart and one sentence.
    await assertCount(".chart .cone", 1);
    assert.match(await page.locator(".chart").getAttribute("aria-label"), /from 100% to 18% during recorded checks\. At your pace it runs out/);
    assert.equal(await page.locator(".chart-panel .outlook").innerText(), "At your pace it runs out between Tue 09:00 and Wed 03:20, before the reset.");
    assert.deepEqual(await page.locator(".legend span").allInnerTexts(), ["Quota left", "Even pace", "Where it is heading"]);
    // Running out early takes the place of the pace sentence, on that limit only.
    const limitText = await page.locator(".limit").allInnerTexts();
    assert.match(limitText[2], /runs out between Tue 09:00 and Wed 03:20/);
    assert.doesNotMatch(limitText[2], /back on pace/);
    assert.match(limitText[1], /On pace · 43% left, 39% expected/);
    assert.doesNotMatch(limitText[1], /On course/);
    await crop("forecast", ".chart-panel");
    await checkLogos("header", ["claude.svg"]);
    assert.equal(await page.locator(".api-row strong").innerText(),"$54.25");
    await action("manage-api");
    assert.deepEqual(await apiAmounts(), ["$54.25", "$37.55"]);
    await assertCount("[data-act=stop-comet]",1);
    assert.equal(await page.evaluate(() => fixture.syncs),3);
    await screenshot("detail");
    await checkConsole();
    await mediaMode(page, "light");
    await page.evaluate(() => fixture.nextBalance = {
      credit_micros:1234567890, promotional_micros:null, synced_at:"2026-11-09T08:00:00Z"
    });
    await page.locator("[data-act=sync-credits]").press("Enter");
    assert.deepEqual(await apiAmounts(), ["$1,234.56789"]);
    assert.doesNotMatch(await page.locator(".console-balance").innerText(),/Includes .*promotional credits/i);
    assert.equal(await page.locator(".sync-stamp time").innerText(),"Nov 9, 2026, 08:00");
    await screenshot("console-light");
    await action("clear-credits");
    assert.equal(await page.evaluate(() => fixture.prefs.console_balance),null);
    assert.equal(await page.evaluate(() => fixture.prefs.console_sync.enabled),false);
    await page.getByRole("button",{name:"Connect Comet"}).waitFor();
    await assertCount(".console-balance strong",0);
    await assertCount(".sync-stamp",0);
    await mediaMode(page, "dark");
    await page.selectOption("#chart","weekly");
    assert.equal(await page.locator(".chart-panel .outlook").innerText(), "On course to reset with 12% to 30% unused.");
    await page.selectOption("#chart","session");
    await assertCount(".chart .cone, .chart-panel .outlook", 0);
    await page.selectOption("#chart","weekly");
    await action("fold");
    await page.getByText("45 requests",{exact:false}).waitFor();
    await click("[data-pin=weekly]");
    assert.equal((await pref()).tray.limit,"weekly");
    await action("minimize");
    await compact("widget-pin");
    await checkLogos(".widget", ["claude.svg"]);
    await assertCount(".widget-credits",0);
    assert.equal(await page.locator(".restore").innerText(),"43% left");
    assert.doesNotMatch(await page.locator(".restore").getAttribute("title"),/reset credit/);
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
    await assertCount(".spend-panel .fact", 1);
    assert.match(await page.getByRole("region", {name:"Beyond the plan"}).innerText(), /Usage runs on\s+Your subscription/);
    await page.keyboard.press("Escape");
    await action("customize");
    await checkLogos(".choices", allLogos);
    await screenshot("customize");
    await click("[data-balance=grok]");
    assert.equal((await pref()).widget_balance,"grok");
    await click("[data-focus=unpin-balance]");
    assert.equal((await pref()).widget_balance,null);
    await page.selectOption("[data-override=claude]","rings");
    await click("[data-provider=claude][data-quota=weekly]");
    await click("[data-move='1']");
    await action("done");
    await assertCount(".layout-rings .quota",2);
    assert.equal(await page.locator(".provider").first().getAttribute("data-open"),"codex");
    await action("mini");
    await mini(148);
    assert.equal(await claudeDial.innerText(), "—", "a hidden account week never falls back to Fable");
    await action("toggle-strip");
    assert.equal((await pref()).widget_strip, true);
    await mini(48);
    assert.equal(await page.locator(".strip [data-open=claude] strong").innerText(), "—");
    assert.equal(await page.locator(".mini-item").first().innerText(),"48m");
    assert.match(await page.locator(".mini-item").first().getAttribute("title"), /2 reset credits/);
    assert.match(await page.locator(".mini-item").first().getAttribute("title"), /12,345.6789/);
    const reordered = ["codex.png","claude.svg","grok.png","antigravity.svg"];
    await checkLogos(".strip", reordered);
    await screenshot("mini");
    await page.keyboard.press("Escape");
    await compact("widget-from-strip");
    await action("restore");
    await mini(48);
    await action("toggle-strip");
    assert.equal((await pref()).widget_strip, false);
    await mini(148);
    await action("toggle-strip");
    await mini(48);
    await click(".mini-item");
    await expanded();
    await blur();
    await mode("mini");
    await click(".mini-item");
    await action("back");
    await action("expand");
    await action("settings");
    const appearance = async (theme, finish) => {
      const display = await pref();
      assert.equal(display.theme, theme);
      assert.equal(display.solid, finish === "solid");
      assert.equal(await page.isChecked("#glass"), finish === "glass");
      await assertCount(`[data-theme-choice=${theme}][aria-pressed=true]`, 1);
      await assertCount(`html[data-theme=${theme}][data-finish=${finish}]`, 1);
    };
    await appearance("system","glass");
    const finish = () => page.locator("#app").evaluate(e => {
      const css = getComputedStyle(e);
      return [css.backgroundImage, css.backgroundColor];
    });
    await mediaMode(page, "dark");
    assert.match((await finish())[0], /linear-gradient/);
    await mediaMode(page, "dark", "reduce");
    assert.equal((await finish())[0], "none", "respect reduced transparency");
    await mediaMode(page, "dark");
    await page.selectOption("#widget-layout","card");
    assert.equal((await pref()).widget_strip,false);
    await screenshot("settings-glass");
    await click("[data-theme-choice=dark]");
    await click("#glass");
    await appearance("dark","solid");
    assert.deepEqual(await finish(), ["none", "rgb(10, 10, 10)"]);
    await screenshot("solid");
    await click("[data-theme-choice=light]");
    assert.deepEqual(await finish(), ["none", "rgb(252, 252, 252)"]);
    await click("[data-theme-choice=system]");
    await appearance("system","solid");
    await click("#glass");
    await click("[data-theme-choice=light]");
    await appearance("light","glass");
    // A palette is separate from light and dark. One applies to both until split.
    const palette = async () => { const d = await pref(); return [d.palette, d.palette_light ?? null]; };
    await assertCount("[data-palette-choice]", 15);
    await assertCount("html[data-palette=tide] [data-palette-choice=tide][aria-pressed=true]", 1);
    await click("[data-palette-choice=phosphor]");
    assert.deepEqual(await palette(), ["phosphor", null]);
    await assertCount("html[data-palette=phosphor] [data-palette-choice=phosphor][aria-pressed=true]", 1);
    assert.match(await page.locator("body").evaluate(e => getComputedStyle(e).fontFamily), /Cascadia Mono/);
    const tide = page.locator("[data-palette-choice=tide]");
    await tide.hover();
    assert.equal(await tide.evaluate(e => getComputedStyle(e).backgroundColor),
      "rgb(252, 252, 252)", "each chip previews its own palette even on hover");
    await click("#split-palette");
    assert.deepEqual(await palette(), ["phosphor", "phosphor"]);
    await click("[data-palette-choice=ledger]");
    assert.deepEqual(await palette(), ["phosphor", "ledger"], "the choice applies to the appearance on screen");
    await assertCount("html[data-palette=ledger]", 1);
    await click("[data-theme-choice=dark]");
    await assertCount("html[data-palette=phosphor]", 1);
    await click("[data-palette-choice=t3-code]");
    assert.deepEqual(await palette(), ["t3-code", "ledger"]);
    await click("[data-theme-choice=system]");
    await assertCount("html[data-palette=t3-code]", 1);
    await mediaMode(page, "light");
    await page.waitForSelector("html[data-palette=ledger] [data-palette-choice=ledger][aria-pressed=true]");
    await screenshot("palette-ledger");
    await mediaMode(page, "dark");
    await page.waitForSelector("html[data-palette=t3-code]");
    await click("#split-palette");
    assert.deepEqual(await palette(), ["t3-code", null]);
    await click("[data-palette-choice=tide]");
    await click("[data-theme-choice=light]");
    assert.deepEqual(await palette(), ["tide", null]);
    await appearance("light","glass");
    assert.equal(await page.evaluate(() => fixture.check), undefined);
    // A limit reached and back again is on by default. Warnings are opt-in.
    assert.equal(await page.inputValue("#alerts"), "limits");
    await page.selectOption("#alerts","off");
    assert.deepEqual([(await pref()).alerts_off, (await pref()).alerts], [true, null]);
    await page.selectOption("#alerts","limits");
    assert.deepEqual([(await pref()).alerts_off, (await pref()).alerts], [false, null]);
    await page.selectOption("#alerts","20");
    assert.equal(await page.inputValue("#alerts"), "20");
    await page.selectOption("#interval","0");
    assert.equal(await page.evaluate(() => fixture.prefs.interval_secs),0);
    await page.getByText("Press F5 to check quotas.", {exact:false}).waitFor();
    await action("back");
    await show("overview");
    await page.evaluate(() => fixture.events["roomleft://changed"]());
    assert.equal(await page.evaluate(() => fixture.check),undefined);
    await action("check");
    assert.deepEqual(await page.evaluate(() => fixture.check),{provider:null});
    await click(".provider[data-open=claude]");
    await page.keyboard.press("F5");
    assert.deepEqual(await page.evaluate(() => fixture.check),{provider:"claude"});
    await consoleUpdate("ready",null,null);
    await page.getByText("Comet · Manual").waitFor();
    await assertCount("[data-act=sync-credits]:enabled",1);
    await consoleUpdate("missing",null,null);
    await action("back");
    await action("settings");
    assert.equal(await page.inputValue("#interval"),"0");
    await page.selectOption("#interval","900");
    assert.equal(await page.evaluate(() => fixture.prefs.interval_secs),900);
    await click("#autostart");
    assert.equal((await pref()).alerts,20);
    await checkLogos(".setting", reordered);
    await screenshot("settings");
    await click("[data-app=grok]");
    await action("back");
    await assertCount(".provider",3);
    await screenshot("light");
    await action("settings");
    await click("[data-app=claude]");
    await action("back");
    await action("resets");
    await assertCount("[data-console]",0);
    await action("back");
    await action("settings");
    await click("[data-app=claude]");
    await action("back");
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

    // Start from an unpinned widget. The reported credit balance already
    // includes the promotional portion, so test both readings independently.
    await page.reload();
    await page.waitForSelector(".provider");
    await page.clock.setFixedTime(new Date("2026-11-09T08:00:00Z"));
    const fresh = {credit_micros:58_050_000, promotional_micros:22_250_000, synced_at:"2026-11-09T07:45:00Z"};
    const apiButton = page.locator(".widget-api");
    const apiValue = apiButton.locator("strong");
    const chooseApi = async value => {
      await page.selectOption("#claude-widget",value);
      assert.equal((await pref()).claude_widget,value);
    };
    await consoleUpdate("ready",null,fresh);
    await action("resets");
    await action("manage-api");
    assert.equal(await page.inputValue("#claude-widget"),"off");

    // Saved plan resets have their own sync, independent of Console billing.
    const saved = page.locator(".claude-resets");
    await assertCount("[data-act=sync-resets]:disabled",1);
    await click("[data-console=plan_usage]");
    await assertCount("[data-console=plan_usage]:enabled",1);
    await page.getByRole("button",{name:"Show Comet"}).waitFor();
    await assertCount("[data-act=sync-resets]:enabled",1);
    assert.match(await saved.innerText(), /separate Comet window/);
    assert.match(await page.locator(".sync-note").innerText(), /Billing sync resumes/);
    assert.deepEqual(await page.evaluate(() => fixture.opened), ["plan_usage"]);
    await page.evaluate(() => fixture.nextResets = {count:2,synced_at:new Date().toISOString(),
      grants:[{kind:"Weekly",count:1,expires_at:"2026-11-09T10:15:00Z"},
        {kind:"Fable",count:1,expires:"Mar 8, 2027"}]});
    await action("sync-resets");
    assert.match(await saved.innerText(), /2 saved/);
    await action("back");
    assert.match(await page.locator("[data-open=claude] .credit-summary").innerText(), /2 reset credits/);

    // Closing the setup window resumes Billing. The quota overview shows API
    // dollars even with the optional floating balance switched off.
    await consoleUpdate("ready");
    const claudeAmount = ".provider[data-open=claude] .balance-summary";
    const balanceText = async () => (await page.locator(claudeAmount).innerText()).replace(/\s+/g," ").trim();
    const apiTooltip = await page.locator(claudeAmount).getAttribute("title");
    assert.equal(await balanceText(), "$58.05 API credits");
    assert.match(apiTooltip,/Credit balance.*\$58\.05/i);
    assert.match(apiTooltip,/\$22\.25.*included/i);
    assert.match(apiTooltip,/Last sync.*07:45/i);
    assert.doesNotMatch(apiTooltip,/\$80\.30/);
    await assertCount(claudeAmount + ".saved",0);
    await assertCount(".credit-summary",2);
    const checkFit = async () => {
      await assertCount(".provider .balance-summary",3);
      const clipped = await page.locator(".provider .balance-summary").evaluateAll(badges => badges.filter(b => {
        const rect = b.getBoundingClientRect(), row = b.closest(".provider").getBoundingClientRect();
        return !rect.width || !rect.height || b.scrollWidth > b.clientWidth + 1 || b.scrollHeight > b.clientHeight + 1 ||
          rect.left < row.left || rect.right > row.right || rect.top < row.top || rect.bottom > row.bottom;
      }).map(b => b.innerText));
      assert.deepEqual(clipped,[], "clipped balances");
      assert.ok(await page.evaluate(() => fixture.size.height <= 680), "full overview exceeds the Windows flyout");
    };
    await checkFit();
    await screenshot("coast-dark");
    await mediaMode(page, "light");
    await screenshot("coast-light");
    for (const style of ["compact","rings","blocks","bars"]) {
      await setStyle(style);
      await assertCount(".layout-"+style,4);
      await checkFit();
      if (style === "compact") await screenshot("coast-compact");
    }
    await mediaMode(page, "dark");
    await action("focus-quotas");
    assert.equal((await pref()).focus_quotas,true);
    await assertCount(".quota",4);
    await assertCount(".provider:has(.quota)",4);
    assert.match(await page.locator(".provider[data-open=claude] .quota").innerText(), /Fable.*7d/);
    const codexQuota = page.locator(".provider[data-open=codex] .quota");
    assert.match(await codexQuota.innerText(), /5-hour/);
    assert.equal(await codexQuota.locator(".reset").innerText(),"48m");
    await action("time-mode");
    assert.equal((await pref()).reset_clock,true);
    assert.match(await codexQuota.locator(".reset").innerText(),/08:48/);
    await screenshot("coast-focus");
    await action("time-mode");
    await action("focus-quotas");
    assert.equal((await pref()).reset_clock,false);
    assert.equal((await pref()).focus_quotas,false);
    await assertCount(".quota",9);
    for (const [phase, reading] of [
      ["ready",{...fresh,synced_at:"2026-11-09T07:29:00Z"}],
      ["error",fresh], ["missing",fresh],
    ]) {
      await consoleUpdate(phase,null,reading);
      assert.equal(await balanceText(), "$58.05 API credits");
      await assertCount(claudeAmount + ".saved .clock",1);
    }
    await consoleUpdate("ready",null,{...fresh,credit_micros:null});
    await assertCount(claudeAmount,0);
    await consoleUpdate("ready",null,{...fresh,credit_micros:0,promotional_micros:0});
    assert.equal(await balanceText(),"$0.00 API credits");
    await consoleUpdate("ready",null,{...fresh,credit_micros:125,promotional_micros:0});
    assert.equal(await balanceText(),"<$0.01 API credits");
    assert.match(await page.locator(claudeAmount).getAttribute("title"),/\$0\.000125/);
    await consoleUpdate("ready",null,fresh);
    const noApi = /API credits|Claude API|\$58\.05|\$22\.25/i;
    await action("mini");
    assert.doesNotMatch(await page.locator(".mini-item[data-open=claude]").getAttribute("title"),noApi);
    await action("expand");
    await click(".provider[data-open=claude]");
    await click("[data-console=plan_usage]");
    await assertCount("[data-console=plan_usage]",1);
    assert.match(await saved.innerText(), /Fable.*Mar 8, 2027/s);
    assert.match(await saved.innerText(), /Weekly.*Nov 9, 2026, 10:15/s);
    await screenshot("claude-resets");
    await page.evaluate(() => fixture.resetError = "Show Limit resets and try again.");
    await action("sync-resets");
    assert.match(await page.locator(".reset-error").innerText(), /Show Limit resets/);
    assert.match(await saved.innerText(), /2 saved/);
    await action("minimize");
    await compact("widget-claude-resets");
    assert.equal(await page.locator(".widget-credits").innerText(), "4");
    assert.doesNotMatch(await page.locator(".restore").getAttribute("title"),noApi);
    assert.match(await page.locator(".restore").getAttribute("title"), /Claude · 2 reset credits/);
    await page.clock.setFixedTime(new Date("2026-11-09T10:15:00Z"));
    await page.evaluate(() => fixture.events["roomleft://changed"]());
    assert.equal(await page.locator(".widget-credits").innerText(), "3");
    assert.match(await page.locator(".restore").getAttribute("title"), /Claude · 1 reset credit · 1 Fable reset/);

    // The dated snapshot stays in details when it ages out of the widget.
    await page.clock.setFixedTime(new Date("2026-11-10T09:00:00Z"));
    await page.evaluate(() => fixture.events["roomleft://changed"]());
    assert.equal(await page.locator(".widget-credits").innerText(), "2");
    assert.doesNotMatch(await page.locator(".restore").getAttribute("title"), /Claude · 2 reset credits/);
    await action("restore");
    await expanded();
    assert.match(await saved.innerText(), /2 saved/);
    await page.clock.setFixedTime(new Date("2026-11-09T08:00:00Z"));
    await page.evaluate(() => {
      fixture.resetError = null;
      fixture.nextResets = {count:0,synced_at:new Date().toISOString(),grants:[]};
    });
    await action("sync-resets");
    await assertCount(".reset-error",0);
    assert.match(await saved.innerText(), /0 saved/);
    await action("minimize");
    assert.equal(await page.locator(".widget-credits").innerText(), "2");
    await action("restore");
    await action("clear-resets");
    await consoleUpdate("ready");
    await assertCount("[data-act=sync-resets]:disabled",1);
    await assertCount("[data-console=plan_usage]:enabled",1);
    assert.equal(await page.evaluate(() => fixture.prefs.claude_resets),null);
    assert.doesNotMatch(await saved.innerText(), /0 saved/);
    assert.deepEqual(await page.evaluate(() => fixture.prefs.console_balance),fresh);
    await action("back");
    await action("resets");
    await action("manage-api");
    assert.equal(await page.inputValue("#claude-widget"),"off");
    await chooseApi("balance");
    await action("minimize");
    await compact("widget-claude",true);
    await checkLogos(".restore",allLogos);
    assert.equal(await page.locator(".restore strong").innerText(),"3 of 4 ready");
    assert.equal(await page.locator(".widget-credits").innerText(),"2");
    assert.equal(await apiValue.innerText(),"$58.05");
    await assertCount(".widget-api.saved",0);
    const tooltip = await apiButton.getAttribute("title");
    assert.match(tooltip,/Credit balance.*\$58\.05/i);
    assert.match(tooltip,/Promotional credits.*\$22\.25/i);
    assert.match(tooltip,/\$22\.25 \(included\)/);
    assert.doesNotMatch(tooltip,/\$80\.30/);
    assert.match(tooltip,/Last sync.*07:45/i);
    await mediaMode(page, "light");
    await compact("widget-claude-light",true);
    await mediaMode(page, "dark");

    // Background events must update both the reading and the window size
    // while the compact widget stays open.
    await consoleUpdate("ready",null,{...fresh,synced_at:"2026-11-09T07:29:00Z"});
    await assertCount(".widget-api.saved",1);
    assert.match(await apiButton.getAttribute("title"),/07:29/);
    await compact("widget-claude-saved",true);
    await consoleUpdate("error","Couldn’t sync.",fresh);
    await assertCount(".widget-api.saved",1);
    await consoleUpdate("missing");
    await assertCount(".widget-api.saved",1);
    await consoleUpdate("ready",null,{...fresh,credit_micros:999_999_999_000_000});
    assert.equal(await apiValue.innerText(),"$999.99M");
    assert.match(await apiButton.getAttribute("title"),/\$999,999,999\.00/);
    await consoleUpdate("ready",null,{...fresh,credit_micros:null});
    assert.equal(await apiValue.innerText(),"—");
    await consoleUpdate("ready",null,{...fresh,credit_micros:0,promotional_micros:0});
    assert.equal(await apiValue.innerText(),"$0.00");
    await consoleUpdate("ready",null,{...fresh,credit_micros:125,promotional_micros:0});
    assert.equal(await apiValue.innerText(),"<$0.01");
    assert.match(await apiButton.getAttribute("title"),/\$0\.000125/);
    await consoleUpdate("ready",null,null);
    await compact("widget-claude-cleared");
    await consoleUpdate("ready",null,fresh);
    await compact("widget-claude-restored",true);
    await assertCount(".widget-api.saved",0);
    await action("open-api");
    await expanded();
    await checkLogos("header",["claude.svg"]);
    assert.equal(await page.inputValue("#claude-widget"),"balance");
    await page.waitForFunction(() => {
      const card = document.querySelector(".console-links")?.getBoundingClientRect();
      return card && card.top >= 0 && card.bottom <= innerHeight;
    });
    await chooseApi("promotional");
    await click("[data-pin=weekly]");
    await action("minimize");
    await compact("widget-claude-pinned",true);
    assert.equal(await page.locator(".restore strong").innerText(),"43% left");
    assert.equal(await apiValue.innerText(),"$22.25");
    await consoleUpdate("ready",null,{...fresh,promotional_micros:null});
    assert.equal(await apiValue.innerText(),"—");
    await consoleUpdate("ready",null,{...fresh,promotional_micros:0});
    assert.equal(await apiValue.innerText(),"$0.00");
    await action("restore");
    await expanded();
    await chooseApi("off");
    await action("minimize");
    await compact("widget-claude-off");
    await action("restore");
    await expanded();
    await chooseApi("balance");
    await show("overview");
    await action("settings");
    await click("[data-app=claude]");
    await action("minimize");
    await compact("widget-claude-disabled");
    assert.equal(await page.evaluate(() => fixture.syncs),undefined);

    // Use only synthetic logins. Browser sign-in can outlast the flyout.
    await page.setViewportSize({width:416,height:680});
    await page.reload();
    await page.waitForSelector(".provider");
    await action("settings");
    await page.selectOption("#interval","0");
    await action("accounts");
    const chooseAccounts = provider => page.locator(`[data-act=manage-provider][data-provider=${provider}]`).press("Enter");
    await checkLogos(".provider-list",allLogos);
    await assertCount(".account-count",4);
    await chooseAccounts("codex");
    await assertCount("[data-account=codex] [data-act=remove-account]",0);
    await assertCount("[data-account=codex] [data-act=login-account]",0);
    await action("rename-account");
    const nickname = page.locator("#account-name");
    await nickname.fill("Personal");
    await nickname.press("Enter");
    await page.getByText("Personal",{exact:true}).waitFor();
    await action("add-account");
    await nickname.fill("personal");
    await action("save-account");
    await page.getByRole("alert").filter({hasText:"different name"}).waitFor();
    await nickname.fill("name@example.test");
    await action("save-account");
    await page.getByRole("alert").filter({hasText:"digits"}).waitFor();
    assert.equal(await page.evaluate(() => fixture.logins), undefined);
    await page.evaluate(() => fixture.holdLogin = true);
    await nickname.fill("Work");
    await action("save-account");
    const profile = page.locator("[data-account=codex-100]");
    await profile.getByText("Continue in your browser").waitFor();
    await assertCount("[data-act=login-account]:disabled",1);
    await action("back");
    await page.getByText("2 accounts").waitFor();
    await action("back");
    await action("back");
    const workRow = page.locator(".provider[data-open=codex-100]");
    await workRow.getByText("Signing in…").waitFor();
    await page.evaluate(() => fixture.events["roomleft://hidden"]());
    await show("overview");
    await page.evaluate(() => {
      fixture.holdLogin = false;
      fixture.loginError = "Timed out.";
      fixture.resumeLogin();
    });
    await workRow.getByText("Sign in").waitFor();
    await workRow.click();
    await page.getByText("Timed out.").waitFor();
    await page.evaluate(() => fixture.loginError = null);
    await action("login-account");
    await page.getByText("Refresh for usage").waitFor();
    assert.deepEqual(await page.evaluate(() => fixture.logins), ["codex-100","codex-100"]);
    assert.equal(await page.evaluate(() => fixture.check), undefined, "manual mode waits after sign-in");
    await page.evaluate(() => {
      fixture.view.providers.find(p => p.provider === "codex-100").failure = {
        title:"Sign in to Codex CLI",hint:"Sign in with Codex CLI"
      };
      return fixture.events["roomleft://changed"]();
    });
    await page.getByText("Sign in to ChatGPT").waitFor();
    await action("login-account");
    await page.getByText("Refresh for usage").waitFor();
    await action("check-one");
    assert.deepEqual(await page.evaluate(() => fixture.check),{provider:"codex-100"});
    await page.getByText("Each credit restores",{exact:false}).waitFor();
    await click("[data-pin=weekly]");
    assert.deepEqual((await pref()).tray, {provider:"codex-100",limit:"weekly"});
    await action("minimize");
    await compact("subscription-pin");
    assert.equal(await page.locator(".restore strong").innerText(),"62% left");
    assert.equal(await page.locator(".widget-logos").innerText(),"Work");
    await action("restore");
    await expanded();
    await click("[data-balance=codex-100]");
    await action("minimize");
    await compact("subscription-balance");
    assert.equal(await page.locator(".restore strong").innerText(),"45.50");
    await action("restore");
    await expanded();
    await action("back");
    await checkLogos(".provider > .line",["claude.svg","codex.png","codex.png","grok.png","antigravity.svg"]);
    assert.match(await workRow.innerText(),/Codex · Work/);
    assert.match(await workRow.innerText(),/45.50 credits/);
    assert.match(await page.locator(".provider[data-open=codex]").innerText(),/Codex · Personal/);
    await action("resets");
    await assertCount(".credits[data-open=codex-100]",1);
    await assertCount(".balance-row[data-open=codex-100]",1);
    await action("back");
    await action("mini");
    await mini(148);
    assert.equal(await page.locator(".mini-item[data-open=codex-100] small").innerText(),"Work");
    await action("toggle-strip");
    await mini(88);
    await page.locator(".strip [data-open=codex-100]").click();
    await expanded();
    await action("accounts");
    await assertCount("[data-account=codex-100]",1);
    await action("back");
    await assertCount("[data-balance=codex-100]",1);
    await show("overview");
    await action("settings");
    await action("accounts");
    await page.evaluate(() => {
      fixture.prefs.claude_resets = {count:2,synced_at:new Date().toISOString(),grants:[{kind:"weekly",count:2}]};
    });
    await consoleUpdate("ready",null,fresh);
    // Other providers may reuse nicknames, while sharing a four-account cap.
    for (const [id,label] of [["claude-101","Work"],["grok-102","Work"],["antigravity-103","Twenty four letter label"]]) {
      const base = id.split("-")[0];
      await chooseAccounts(base);
      if (base === "antigravity") await page.getByText(/agy 1\.5\.16/).waitFor();
      await action("add-account");
      await nickname.fill(label);
      const before = await page.evaluate(() => fixture.check);
      await nickname.press("Enter");
      const row = page.locator(`[data-account=${id}]`);
      await row.getByText("Signed in").waitFor();
      assert.deepEqual(await page.evaluate(() => fixture.check),before);
      await row.getByText("Refresh").click();
      assert.deepEqual(await page.evaluate(() => fixture.check),{provider:id});
      if (base === "antigravity") {
        await assertCount("[data-act=add-account]",0);
        await page.getByText(/All four extra accounts/).waitFor();
      }
      await page.keyboard.press("Escape");
    }
    assert.deepEqual(await page.locator(".account-count").allInnerTexts(),Array(4).fill("2 accounts"));
    await screenshot("accounts");
    await chooseAccounts("grok");
    await assertCount("[data-act=add-account]",0);
    await show("overview");
    await assertCount(".provider",8);
    await checkLogos(".provider > .line",allLogos.flatMap(f => [f,f]));
    await assertCount(".provider[data-open=claude] .balance-summary",1);
    await assertCount(".provider[data-open=claude] .credit-summary",1);
    await assertCount(".provider[data-open=claude-101] :is(.balance-summary,.credit-summary)",0);
    assert.match(await page.locator(".provider[data-open=grok-102] .balance-summary").innerText(),/\$3\.00/);
    await assertCount(".provider[data-open=antigravity-103] .quota",3);
    await screenshot("subscriptions");
    await action("resets");
    await page.getByText("Claude API credits · Default").waitFor();
    await page.getByText("Claude limit resets · Default").waitFor();
    await action("back");
    await click(".provider[data-open=claude-101]");
    await assertCount("[data-console],.claude-resets",0);
    await action("accounts");
    await assertCount("[data-account=claude-101]",1);
    await action("back");
    await action("back");
    await page.setViewportSize({width:340,height:680});
    assert.ok(await page.locator(".provider > .line").evaluateAll(rows =>
      rows.every(row => row.scrollWidth <= row.clientWidth + 4)), "account balances fit beside the nicknames");
    await page.setViewportSize({width:416,height:680});
    await action("mini");
    await mini(88);
    await assertCount(".strip .mini-item",8);
    await action("toggle-strip");
    await mini(148);
    await assertCount(".dial-card .mini-item",8);
    assert.equal(await page.locator(".mini-item[data-open=claude-101] strong").innerText(),"43%");
    const allFit = await page.locator(".mini-item").evaluateAll(rows =>
      rows.every(row=>row.scrollHeight<=row.clientHeight && row.scrollWidth<=row.clientWidth));
    assert.ok(allFit,"all eight subscriptions fit on the desktop quota card");
    await page.evaluate(() => {
      fixture.view.higgsfield = {enabled:true,phase:"ready",reading:{credits:1234.5678,checked_at:fixture.view.now}};
      return fixture.events["roomleft://changed"]();
    });
    await checkSubscriptionLayout(page,9);
    await action("toggle-strip");
    await checkSubscriptionLayout(page,9);
    await action("toggle-strip");
    await page.evaluate(() => {
      fixture.view.higgsfield = {enabled:false,phase:"off",reading:null};
      return fixture.events["roomleft://changed"]();
    });
    await action("expand");
    await expanded();
    await action("settings");
    await action("accounts");
    await chooseAccounts("codex");
    await profile.getByText("Remove").click();
    await page.keyboard.press("Escape");
    await profile.getByText("Remove").click();
    await page.evaluate(() => {
      for (const app of fixture.prefs.apps) if (app.id.startsWith("grok")) app.installed = false;
    });
    await action("confirm-remove");
    await assertCount("[data-account=codex-100]",0);
    assert.equal((await pref()).tray,null);
    assert.equal((await pref()).widget_balance,null);
    await assertCount("[data-act=add-account]",1);
    await action("back");
    await page.setViewportSize({width:340,height:680});
    await page.getByText("Grok CLI not installed").waitFor();
    await chooseAccounts("grok");
    await assertCount("[data-act=add-account]:disabled",1);
    await assertCount("[data-account=grok-102] [data-act=remove-account]",1);
    await screenshot("accounts-missing-cli");
    await action("back");
    await page.setViewportSize({width:416,height:680});
    await action("back");
    await action("back");
    await assertCount(".provider[data-open=codex-100]",0);
    await assertCount(".provider[data-open=codex]",1);
    await action("minimize");
    await compact("subscriptions-minimized");
    await checkLogos(".restore", allLogos);

    // Hold my place: one line when a limit stops you, handed back with the app.
    await page.setViewportSize({width:416,height:680});
    await page.reload();
    await page.waitForSelector(".provider");
    const changed = () => page.evaluate(() => fixture.events["roomleft://changed"]());
    const codexCard = page.locator(".provider[data-open=codex]");
    await codexCard.click();
    const noteField = page.locator("#place-note");
    await page.getByRole("region", {name:"Hold my place"}).getByText("You get it back the moment Codex is.").waitFor();
    await action("save-note");
    assert.equal(await page.evaluate(() => fixture.noteCalls), undefined, "an empty line holds nothing");
    await noteField.fill("step 3 of the migration");
    await noteField.evaluate(field => field.setSelectionRange(4, 4));
    await changed();
    assert.deepEqual(await noteField.evaluate(field => [field.value, document.activeElement === field, field.selectionStart]),
      ["step 3 of the migration", true, 4], "a redraw while typing keeps the words and the caret");
    await noteField.press("Enter");
    const holding = page.getByRole("region", {name:"Holding your place"});
    await holding.getByText("step 3 of the migration").waitFor();
    assert.match(await holding.innerText(), /Written 08:00 · returned when Codex is back/);
    assert.deepEqual(await page.evaluate(() => fixture.noteCalls), [{provider:"codex", text:"step 3 of the migration"}]);
    await screenshot("place-page");
    await crop("place", ".ways-panel", ".hold-panel");
    await action("edit-note");
    assert.equal(await noteField.inputValue(), "step 3 of the migration");
    await noteField.fill("something else");
    await page.keyboard.press("Escape");
    await holding.getByText("step 3 of the migration").waitFor();
    await action("back");
    assert.deepEqual(await wayTexts(), ["Wait 48m · free", "Antigravity · 100%", "step 3 of the migration"]);
    assert.ok(await waysFit(), "a held note fits beside the other ways");
    await assertCount(".held-note", 0);
    // Past the reset with no fresh reading, nothing says the app is back.
    const codexState = await page.evaluate(() => structuredClone(fixture.view.providers[1]));
    await page.evaluate(() => {
      const codex = fixture.view.providers[1];
      Object.assign(codex, {availability:"unknown", status:"Awaiting new reading", blocked_until:null, lead:[]});
      codex.limits[0] = {...codex.limits[0], state:"expired", left:null, value:"—", countdown:null, reached:false, severity:null};
      return fixture.events["roomleft://changed"]();
    });
    assert.match(await page.locator(".held-note:not(.back)").innerText(), /Holding your place\s*step 3 of the migration/);
    assert.doesNotMatch((await page.locator(".summary").allInnerTexts()).join(), /note/);
    // A fresh reading shows Codex usable, and Room Left has handed the note back.
    await page.evaluate(() => {
      const codex = fixture.view.providers[1];
      Object.assign(codex, {availability:"ready", status:"just now"});
      codex.limits[0] = {...codex.limits[0], state:"live", left:100, value:"100% left", countdown:"4h 59m", severity:"healthy",
        resets_at:new Date(Date.parse(fixture.view.now) + 299 * 60000).toISOString()};
      fixture.view.notes.codex.returned_at = fixture.view.now;
      return fixture.events["roomleft://changed"]();
    });
    assert.match(await page.locator(".held-note.back").innerText(), /You were here\s*step 3 of the migration/);
    await assertCount(".ways", 0);
    assert.deepEqual(await page.locator(".summary").allInnerTexts(), ["Grok nearly out · 9% · 1d 5h", "Codex is back · you left a note"]);
    await screenshot("place-back-page");
    await crop("place-back", ".horizon", ".provider[data-open=codex]");
    await click(".summary[data-jump=codex]");
    const here = page.getByRole("region", {name:"You were here"});
    assert.match(await here.innerText(), /step 3 of the migration[\s\S]*Written 08:00 · Codex came back 08:00/);
    await action("copy-note");
    await here.getByRole("button", {name:"Copied"}).waitFor();
    await action("clear-note");
    await assertCount(".hold-panel", 0);
    assert.deepEqual(await page.evaluate(() => fixture.noteCalls.at(-1)), {provider:"codex", text:""});
    await action("back");
    await assertCount(".held-note", 0);
    await page.evaluate(saved => {
      Object.assign(fixture.view.providers[1], saved);
      return fixture.events["roomleft://changed"]();
    }, codexState);
    assert.deepEqual(await wayTexts(), ["Wait 48m · free", "Antigravity · 100%", "Hold my place"]);

    // Money beyond the plan has its own shelf, and reaches the card only when it moves.
    await assertCount(".spend-summary", 0);
    await click(".provider[data-open=grok]");
    const beyond = page.getByRole("region", {name:"Beyond the plan"});
    assert.match(await beyond.innerText(), /Additional usage\s+\$0\.00 spent\s+Count restarts Dec 1 00:00 · in 21d\s+Top-ups use a saved payment method/);
    assert.ok(await page.evaluate(() => {
      const top = selector => document.querySelector(selector).getBoundingClientRect().top;
      return top(".balance-panel") < top(".spend-panel");
    }), "what is left, then what was spent");
    await page.evaluate(() => {
      Object.assign(fixture.view.providers[2].spend[0], {value:"$3.20 spent", notable:true});
      return fixture.events["roomleft://changed"]();
    });
    await assertCount(".spend-panel .fact.notable", 1);
    await screenshot("spend-page");
    await crop("spend", ".balance-panel", ".spend-panel");
    await action("back");
    const spent = page.locator(".provider[data-open=grok] .spend-summary");
    assert.equal((await spent.innerText()).replace(/\s+/g, " ").trim(), "Additional usage $3.20 spent");
    assert.match(await spent.getAttribute("title"), /Grok · Additional usage · \$3\.20 spent · Count restarts/);
    assert.equal(await page.locator(".provider[data-open=grok] .balance-summary").innerText(), "$12.50 prepaid", "spent and left are never merged");
    await screenshot("spend-overview");
    // More events than three rows can hold: none is drawn over another, and none is dropped.
    await page.evaluate(() => {
      const now = Date.parse(fixture.view.now);
      fixture.view.resets = [50, 52, 54, 56, 58, 60].map((minutes, i) => ({at:new Date(now + minutes * 60000).toISOString(),
        provider:["claude","codex","grok","antigravity"][i % 4], what:"App " + i, when:"", restores:false}));
      return fixture.events["roomleft://changed"]();
    });
    await action("resets");
    const crowded = page.getByRole("region", {name:"Next 24 hours"}).locator(".stop");
    assert.deepEqual(await crowded.evaluateAll(stops => [stops.length, stops.reduce((n, stop) => n + stop.title.split("\n").length, 0),
      stops.at(-2).innerText, stops.every((a, i) => stops.slice(i + 1).every(b => {
        const p = a.getBoundingClientRect(), q = b.getBoundingClientRect();
        return p.right <= q.left || q.right <= p.left || p.bottom <= q.top || q.bottom <= p.top;
      }))]), [4, 7, "+3", true]);
    assert.deepEqual(errors,[]);
    console.log("Flyout smoke tests passed.");
  } finally { await browser.close(); }
}
run().catch(error => {console.error(error);process.exitCode=1});
