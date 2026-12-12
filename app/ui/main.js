// Room Left's flyout is a view over the same Rust snapshot in every layout.
// Hidden quotas change the overview only. They never change availability.
"use strict";
const { core: { invoke }, event: { listen } } = window.__TAURI__;
const root = document.querySelector("#app");
const styles = { bars: "Bars", blocks: "Blocks", rings: "Rings", compact: "Compact" };
const icons = {
  logo: '<path d="M4 4h16v12a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4Z"/><path fill="currentColor" stroke="none" d="M7 12q2-2 5 0t5 0v4q0 1-1 1H8q-1 0-1-1Z"/>',
  check: '<path d="M20 7v5h-5M4 17v-5h5M5 8a8 8 0 0 1 14.6 2M19 16a8 8 0 0 1-14.6-2"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M9.6 3l.6-1h3.6l.6 2.1 2.2 1.3 2-.6 1.9 3.2-1.5 1.6v2.8l1.5 1.6-1.9 3.3-2-.6-2.2 1.3-.6 2.1h-3.6L9.6 18l-2.2-1.3-2 .6L3.5 14 5 12.4V9.6L3.5 8l1.9-3.2 2 .6 2.2-1.3Z" transform="translate(0 1)"/>',
  next: '<path d="m9 5 7 7-7 7"/>', back: '<path d="M20 12H4m7-7-7 7 7 7"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  mini: '<rect x="2" y="4" width="20" height="16" rx="3"/><rect x="10" y="11" width="9" height="6" rx="1" fill="currentColor" stroke="none"/>',
  minimize: '<path d="M5 12h14"/>',
  expand: '<path d="M14 4h6v6m0-6-7 7M10 20H4v-6m0 6 7-7"/>',
  close: '<path d="m6 6 12 12M6 18 18 6"/>',
  drag: '<path stroke-width="3" d="M9 5h0m6 0h0M9 12h0m6 0h0M9 19h0m6 0h0"/>',
  up: '<path d="M12 20V4m-6 6 6-6 6 6"/>', down: '<path d="M12 4v16m-6-6 6 6 6-6"/>',
  pin: '<path d="m15 3 6 6-2 1-4 4-1 5-9-9 5-1 4-4ZM9 15l-6 6"/>',
  bars: '<path stroke-width="4" d="M3 7h17M3 16h10"/>',
  blocks: '<path stroke-width="3.5" d="M4 6v12M10 6v12m6-12v12"/><path opacity=".35" stroke-width="3" d="M22 6v12"/>',
  rings: '<circle cx="12" cy="12" r="8.6" stroke-width="3.7" opacity=".28"/><path stroke-width="3.7" d="M12 3.4a8.6 8.6 0 1 1-8.6 8.6"/>',
  compact: '<path d="M4 6h9M4 12h9M4 18h9M18 6h2m-2 6h2m-2 6h2"/>',
  claude: Array.from({length: 12}, (_, i) => `<path stroke-width="2.6" transform="rotate(${i * 30 + 9} 12 12)" d="M12 12V${i % 3 ? 2.7 : 1.7}"/>`).join(""),
  codex: '<path stroke-width="2.1" d="M7 19H6a5 5 0 0 1-1.3-9.8A7.5 7.5 0 0 1 19 8.8 5.3 5.3 0 0 1 17.5 19H16M8 10l3 3-3 3m5 0h3"/>',
  grok: '<path d="M20 10a8.5 8.5 0 0 1-12 10L2 22l3-5A8.5 8.5 0 0 1 15 4"/><path d="M10 14 22 2 14 14Z" fill="currentColor"/>',
  antigravity: '<path d="M2 19C7 18 7 5 12 5s5 13 10 14" stroke-width="4"/><path d="m6 15 6-10" stroke="var(--blue)" stroke-width="4"/><path d="m2 19 4-4" stroke="var(--good)" stroke-width="4"/>',
};
const icon = (id) => `<svg class="ico ${id}" viewBox="0 0 24 24" aria-hidden="true">${icons[id]}</svg>`;
const esc = (text) => String(text ?? "").replace(/[&<>"']/g, c => (
  { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const button = (act, label, glyph = act, attrs = "") =>
  `<button class="icon" data-act="${act}" data-focus="${act}" aria-label="${esc(label)}" title="${esc(label)}" ${attrs}>${icon(glyph)}</button>`;
const disabled = yes => yes ? "disabled" : "";
const selected = yes => yes ? "selected" : "";
const checked = yes => yes ? "checked" : "";
const matches = (q, p, l) => q?.provider === p.provider && q.limit === l.id;
const isHidden = (p, l) => display.hidden.some(q => matches(q, p, l));
const styleOf = p => display.overrides[p.provider] || display.style;
const ordered = (items, key) => {
  const order = [...display.order, ...prefs.apps.map(a => a.id)];
  return items.slice().sort((a, b) => order.indexOf(a[key]) - order.indexOf(b[key]));
};
const provider = id => view.providers.find(p => p.provider === id);
const details = p => `data-open="${p.provider}" data-focus="open-${p.provider}"`;

let view, prefs, display;
let page = "overview", current = null, previous = "overview";
// An expanded widget returns to its compact layout on blur. The regular tray
// flyout still disappears when it loses focus.
let dock = null, suspended = null;
let historyData = [], charted = null, period = 0, activityOpen = false;
let lastDraw = "", visible = false, lastSize = "", historyKey = "";
let pending = false, queued = false, saving = false;
const minimizeButton = () => button("minimize", "Minimize to desktop widget");
const grip = () => `<span class="grip" title="Drag to move">${icon("drag")}</span>`;
const hideButton = () => button("hide", "Hide in system tray", "close");

function heading(title, subtitle = "", actions = "") {
  return `<header>${button("back", "Go back")}<div class="head"><h1>${title}</h1>
    ${subtitle ? `<p>${esc(subtitle)}</p>` : ""}</div>${actions}${minimizeButton()}</header>`;
}

function switcher() {
  return `<div class="switcher" role="group" aria-label="Quota design">${Object.entries(styles).map(([key, name]) =>
    `<button data-style="${key}" data-focus="style-${key}" aria-pressed="${display.style === key}">${icon(key)}${name}</button>`
  ).join("")}</div>`;
}

function meter(l, style) {
  if (style === "compact" || l.left == null) return "";
  if (style === "rings") return `<svg aria-hidden="true" viewBox="0 0 32 32" class="ring">
    <circle cx="16" cy="16" r="12"/><circle cx="16" cy="16" r="12" pathLength="100" stroke-dasharray="${l.left} 100"/></svg>`;
  return `<span class="meter ${style}" aria-hidden="true">
    <span class="track"><span style="width:${l.left}%"></span></span>
    ${l.tick != null ? `<i style="left:${l.tick}%" title="Even pace · ${Math.round(l.tick)}% left"></i>` : ""}
  </span>`;
}

function shortLabel(l) {
  if (l.kind === "other") return l.label;
  const span = { session: "5h", weekly: "7d", monthly: "1mo" }[l.kind];
  if (l.scope.type !== "account") return l.scope.name.replace("Claude and GPT", "Claude + GPT") + " · " + span;
  return l.kind === "session" ? "5-hour" : l.label.split(" · ")[0];
}

function overviewLimit(l, p, style) {
  const pinned = matches(display.tray, p, l);
  return `<span class="quota ${l.state} ${l.severity || ""}" title="${esc([l.label, l.value, l.reset, l.pace].filter(Boolean).join(' · '))}">
    <span class="qname">${pinned ? icon("pin") : ""}${esc(shortLabel(l))}</span>
    ${meter(l, style)}
    <strong>${esc(l.value.replace(" left", ""))}</strong>
    <span class="reset">${l.state === "expired" ? "Updating" : esc(l.countdown ?? "—")}</span>
  </span>`;
}

function providerRow(p) {
  const style = styleOf(p);
  const limits = p.limits.filter(l => !isHidden(p, l));
  const status = p.checking && !p.observed_at ? "Checking…" : p.availability === "ready" ? "Ready" : p.status;
  return `<button class="provider ${p.availability} layout-${style}" ${details(p)}>
    <span class="line">${icon(p.provider)}<b>${esc(p.name)}</b>${p.plan ? `<span class="plan">${esc(p.plan)}</span>` : ""}
      <span class="status" title="${esc(p.status)}">${esc(status)}</span>${icon("next")}</span>
    ${p.failure ? `<span class="problem">${esc(p.failure.title)}</span>` : ""}
    ${limits.map(l => overviewLimit(l,p,style)).join("")}
    ${!limits.length && p.limits.length ? '<span class="muted">Quotas hidden · Open for details</span>' : ""}
  </button>`;
}

function overview() {
  const checking = view.providers.some(p => p.checking);
  const ready = view.providers.some(p => ["ready", "partial"].includes(p.availability));
  const uninstalled = view.not_set_up.join(", ");
  return `<header>
    ${icon("logo")}<h1>Room Left</h1>
    <div class="head tally ${ready ? 'good' : ''}" aria-live="polite">${esc(view.tally)}</div>
    ${button("check", "Check all now (F5)", "check", disabled(checking))}
    ${button("mini", "Show all apps in a floating strip", "mini", disabled(!view.providers.length))}
    ${button("settings", "Settings")}
    ${minimizeButton()}
  </header>
  ${view.providers.length ? `${switcher()}
    <button class="summary" data-act="resets" data-focus="resets" title="View all resets">
      ${icon("clock")}<span>${esc(view.subline || view.headline)}</span>
      <span class="link">Resets ${icon("next")}</span>
    </button>
    <div class="columns"><span>Quota</span><span>Left</span><span>Resets in</span></div>
    <section class="list">${ordered(view.providers,"provider").map(providerRow).join("")}</section>
    <footer><span>${uninstalled ? esc("Not set up · " + uninstalled) :
      view.providers.some(p => p.limits.some(l => l.tick != null) && ["blocks","bars"].includes(styleOf(p)))
        ? '<i class="sample-tick"></i> Even pace' : 'Remaining quota'}</span>
      <button class="link" data-act="customize" data-focus="customize">${icon("settings")}Customize</button>
    </footer>` :
    `<section class="empty"><h2>Choose apps to track</h2><p>${uninstalled ? esc("Install and sign in to a command-line app for " + uninstalled + ".") : "Turn on an app to see its quotas here."}</p>
    <button class="action" data-act="settings">Manage apps</button>
    <button class="action" data-act="check">Check again</button></section>`}`;
}

function miniView() {
  const items = ordered(view.providers,"provider").map(p => {
    const visible = p.limits.filter(l => !isHidden(p,l) && l.state === "live");
    const blocked = p.availability === "blocked";
    const l = blocked ? p.limits.find(l => l.reached && l.resets_at === p.blocked_until)
      : visible.find(l => matches(display.tray,p,l)) || visible.filter(l => !l.reached).sort((a,b) => a.left - b.left)[0];
    const valid = l && p.availability !== "unknown";
    const value = blocked ? (l?.countdown || "Limit") : !valid ? "—" : l.value.replace(" left", "");
    const label = blocked ? [p.name,...p.lead].join(" · ") : valid ? [p.name, l.label, l.value, l.reset, p.status].join(" · ") : [p.name, p.status, "No visible live quota"].join(" · ");
    return `<button class="mini-item ${p.availability === 'blocked' ? "critical" : valid ? l.severity : ""}" ${details(p)} aria-label="${esc(label)}" title="${esc(label)}">
      ${icon(p.provider)}<strong>${esc(value)}</strong></button>`;
  });
  return `<div class="strip">${grip()}${items.join("")}
    ${button("expand", "Open overview")}${minimizeButton()}${hideButton()}</div>`;
}

function widgetView() {
  const pin = display.tray;
  const app = pin && provider(pin.provider);
  const limit = app?.limits.find(l => matches(pin, app, l) && l.state === "live");
  const value = pin ? limit?.value ?? "—" : view.tally || "Set up";
  const info = pin ? [app?.name || pin.provider, limit?.label, limit?.value || "Pinned quota unavailable", limit?.reset]
    : [view.tally || view.headline, view.subline];
  const label = esc(["Open Room Left", ...info].filter(Boolean).join(" · "));
  return `<div class="widget">${grip()}
    <button class="restore ${limit?.severity || ""}" data-act="restore" data-focus="restore"
      aria-label="${label}" title="${label}">${icon(pin?.provider || "logo")}<strong>${esc(value)}</strong></button>
    ${hideButton()}</div>`;
}

function pinButton(p, l) {
  const pinned = matches(display.tray, p, l);
  const label = pinned ? "Show app availability instead" : "Show this percentage in the tray and widget";
  return `<button class="icon" data-pin="${esc(l.id)}" data-provider="${p.provider}" data-focus="pin-${p.provider}-${esc(l.id)}"
    title="${label}" aria-label="${label} · ${esc(l.label)}" aria-pressed="${pinned}">${icon("pin")}</button>`;
}

function detail(p) {
  const checked = p.checking ? "Checking…" : p.availability === "ready" ? "Checked " + p.status : p.status;
  const trouble = p.failure ? `<div class="panel trouble"><h2>${esc(p.failure.title)}</h2><p>${esc(p.failure.hint)}</p>
    <button class="action" data-act="check-one" data-focus="retry" ${disabled(p.checking)}>Check again</button></div>` : "";
  const lead = p.lead.length ? `<div class="notice">${p.lead.map(esc).join(" · ")}</div>` : "";
  const limits = p.limits.map(l => `<div class="limit ${l.state} ${l.severity || ""}">
      <div class="line"><b>${esc(l.label)}</b><strong>${esc(l.value)}</strong>${pinButton(p,l)}</div>
      ${meter(l, styleOf(p) === "blocks" ? "blocks" : "bars")}
      <p>${esc(l.reset)}</p>
      ${l.pace ? `<p>${esc(l.pace)}</p>` : ""}
      ${l.budget ? `<p class="budget">${esc(l.budget)}</p>` : ""}
    </div>`).join("");
  const facts = p.facts.map(f => `<div class="fact"><div class="line"><b>${esc(f.label)}</b><b>${esc(f.value)}</b></div>
    ${f.lines.map(line => `<p>${esc(line)}</p>`).join("")}</div>`).join("");
  return heading(`${icon(p.provider)} ${esc(p.name)} <small>${esc(p.plan)}</small>`, checked,
      button("check-one", "Check " + p.name + " now","check",disabled(p.checking)))
    + trouble + lead + (limits ? `<section class="panel">${limits}</section>` : "")
    + (facts ? `<section class="panel">${facts}</section>` : "") + chartCard(p) + activity(p);
}

function chartCard(p) {
  const limits = p.limits.filter(l => l.state !== "expired" && l.resets_at &&
    historyData.some(s => s.limit === l.id && Date.parse(s.end) === Date.parse(l.resets_at)));
  if (!limits.length) return "";
  const active = limits.find(l => l.id === charted) || limits.reduce((a,b) => a.left <= b.left ? a : b);
  const series = historyData.find(s => s.limit === active.id);
  const choices = limits.map(l => `<option value="${esc(l.id)}" ${selected(l === active)}>${esc(l.label)}</option>`).join("");
  return `<section class="panel chart-panel">
    <div class="line"><h2>History</h2><select id="chart" data-focus="chart" aria-label="Chart quota">${choices}</select></div>
    ${series.points.length < 2 ? '<p>History appears after two readings in this window.</p>' :
      chart(series) + '<div class="legend"><span>Quota left</span><span>Even pace</span></div>'}
  </section>`;
}

function chart(series) {
  const start = Date.parse(series.start), end = Date.parse(series.end);
  const x = t => 34 + 316 * (t - start) / (end - start);
  const y = left => 106 - 0.94 * left;
  const stamp = new Intl.DateTimeFormat(undefined, {
    month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23"
  });
  const guides = [100, 50, 0].map(v =>
    `<path class="guide" d="M34 ${y(v)}H350"/><text x="29" y="${y(v)+4}" text-anchor="end">${v}%</text>`).join("");
  const coords = series.points.map(p => [x(Date.parse(p.at)).toFixed(1), y(p.left).toFixed(1)]);
  const last = coords.at(-1);
  const label = `Quota left from ${Math.floor(series.points[0].left)}% to ${Math.floor(series.points.at(-1).left)}% during recorded checks`;
  return `<svg class="chart" viewBox="0 0 358 134" role="img" aria-label="${label}">
    ${guides}<path class="even" d="M34 12L350 106"/>
    <polygon class="area" points="${coords[0][0]},106 ${coords.join(" ")} ${last[0]},106"/>
    <polyline class="burn" points="${coords.join(" ")}"/>
    <circle cx="${last[0]}" cy="${last[1]}" r="3.5"/>
    <text x="34" y="128">${esc(stamp.format(start))}</text>
    <text x="350" y="128" text-anchor="end">Reset ${esc(stamp.format(end))}</text>
  </svg>`;
}

function activity(p) {
  if (!p.activity.length) return "";
  const current = p.activity[period] || p.activity[0];
  const counts = [
    current.requests != null ? current.requests.toLocaleString() + " requests" : "",
    current.sessions != null ? current.sessions + " sessions" : ""
  ].filter(Boolean).join(" · ");
  const stats = current.items.map(item => `<li><b>${Math.round(item.share)}%</b> ${esc(item.text)}</li>`).join("");
  const tops = current.tops.map(t => `<li>${esc(t.label)} · ${t.entries.map(e =>
    esc(e.text) + " " + Math.round(e.share) + "%").join(", ")}</li>`).join("");
  return `<section class="panel activity">
    <button class="line" data-act="fold" data-focus="fold" aria-expanded="${activityOpen}"><b>Activity on this PC</b>${icon("next")}</button>
    ${activityOpen ? `<div><div class="line">${esc(counts)}<select aria-label="Activity period" data-focus="period" id="period">
    ${p.activity.map((a,i) => `<option value="${i}" ${selected(i === period)}>${esc(a.label)}</option>`).join("")}</select></div>
    <ul>${stats}${tops}</ul><p>${esc(p.activity_note)}</p></div>` : ""}</section>`;
}

function resets() {
  function group(restores, title) {
    const entries = view.resets.filter(r => r.restores === restores);
    if (!entries.length) return "";
    return `<section class="panel"><h2>${title}</h2>${entries.map(r =>
      `<button class="line reset-row" data-open="${r.provider}" data-focus="reset-${r.provider}-${esc(r.at)}">
        ${icon(r.provider)}<span><b>${esc(r.what)}</b><small>${esc(r.when)}</small></span>${icon("next")}</button>`).join("")}</section>`;
  }
  return heading("Upcoming resets", "Local time · Soonest first within each group")
    + group(true, "Restores access") + group(false, "Quota resets")
    + (view.resets.length ? "" : '<div class="empty">No upcoming resets confirmed.</div>');
}

function settings() {
  return heading("Settings") + `<section class="panel">
    <button class="setting" data-act="customize" data-focus="customize"><span><b>Customize quotas</b>
      <small>Meter style, app order and tray percentage</small></span>${icon("next")}</button>
    <label class="setting">Theme<select id="theme" data-focus="theme">
      ${["system","light","dark"].map(t => `<option value="${t}" ${selected(display.theme===t)}>${t[0].toUpperCase()+t.slice(1)}</option>`).join("")}
    </select></label>
  </section>
  <section class="panel"><h2>Apps to track</h2>
    ${ordered(prefs.apps,"id").map(a => `<label class="setting">${icon(a.id)}<span><b>${esc(a.name)}</b>
      <small>${esc(a.cli)}${a.installed ? "" : " · Not installed"}</small></span>
      <input type="checkbox" role="switch" data-app="${a.id}" data-focus="app-${a.id}" ${checked(a.tracked)}></label>`).join("")}
  </section>
  <section class="panel">
    <label class="setting">Check every<select id="interval" data-focus="interval">
      ${[2,5,15].map(n => `<option value="${n*60}" ${selected(prefs.interval_secs===n*60)}>${n} minutes</option>`).join("")}
    </select></label>
    <label class="setting"><span>Quota alerts<small>Low, critical (5%) and refilled after empty. Requires the installed Windows app.</small></span>
      <select id="alerts" data-focus="alerts">${[0,10,20,30].map(n => `<option value="${n}" ${selected(n===(display.alerts||0))}>${n ? n + "% left" : "Off"}</option>`).join("")}</select></label>
    <label class="setting">Start with Windows<input type="checkbox" role="switch" id="autostart" data-focus="autostart" ${checked(prefs.autostart)}></label>
  </section>
  <footer><span>Room Left ${esc(prefs.version)} · GPL-3.0</span><button class="link" data-act="quit" data-focus="quit">Quit Room Left</button></footer>`;
}

function customize() {
  const pin = display.tray;
  const apps = ordered(view.providers,"provider");
  const pinned = pin && provider(pin.provider)?.limits.find(l => matches(pin,provider(pin.provider),l));
  return heading("Customize quotas") + switcher() + `<section class="panel">
    <div class="setting"><span><b>Tray and widget</b><small>${pin ?
      esc((prefs.apps.find(a => a.id === pin.provider)?.name || "") + " · " + (pinned?.label || "Quota unavailable")) :
      "Shows how many apps are ready. Pin a quota below to show its percentage."}</small></span>
    ${pin ? '<button class="action" data-act="unpin" data-focus="unpin">Unpin</button>' : ""}</div>
  </section>
  <p class="hint">Choose what appears in the overview and mini view. All limits still count toward availability.</p>
  ${apps.map((p,i) => `<section class="panel choices"><div class="line">${icon(p.provider)}<b>${esc(p.name)}</b>
    <select data-override="${p.provider}" data-focus="style-for-${p.provider}" aria-label="${esc(p.name)} meter style">
      <option value="">Default</option>${Object.entries(styles).map(([key,title]) =>
        `<option value="${key}" ${selected(display.overrides[p.provider]===key)}>${title}</option>`).join("")}
    </select>
    ${["up","down"].map((dir,k) => `<button class="icon" data-move="${k ? 1 : -1}" data-index="${i}" data-focus="${p.provider}-${dir}" aria-label="Move ${esc(p.name)} ${dir}" ${disabled(k ? i===apps.length-1 : !i)}>${icon(dir)}</button>`).join("")}
    </div>
    ${p.limits.map(l => `<div class="choice line">
      <label><input type="checkbox" data-quota="${esc(l.id)}" data-provider="${p.provider}" data-focus="show-${p.provider}-${esc(l.id)}" ${checked(!isHidden(p,l))}>${esc(l.label)}</label>
      ${pinButton(p,l)}</div>`).join("") || '<p>No quotas reported yet.</p>'}
  </section>`).join("")}
  <footer><button class="link" data-focus="defaults" data-act="defaults">Reset layout</button>
    <button class="action" data-act="done" data-focus="done">Done</button></footer>`;
}

// Plain text provided by the CLIs is escaped at the point of display.
// Only redraw when the visible page changes, preserving keyboard focus and scroll.
function render() {
  if (!view || !prefs) return;
  if (page === "detail" && !provider(current)) page = "overview";
  if (page === "mini" && !view.providers.length) {
    page = dock = "widget";
    suspended = null;
  }
  document.documentElement.dataset.theme = display.theme;
  const html = ({ overview, widget: widgetView, mini: miniView, settings, customize, resets,
    detail: () => detail(provider(current)) })[page]();
  if (lastDraw === html) return;
  lastDraw = html;
  const focus = document.activeElement?.dataset?.focus;
  const scroll = document.scrollingElement.scrollTop;
  root.dataset.page = page;
  root.innerHTML = html;
  document.scrollingElement.scrollTop = scroll;
  if (focus) root.querySelector(`[data-focus="${CSS.escape(focus)}"]`)?.focus({preventScroll:true});
  fit();
}

function fit() {
  if (!visible || !view) return;
  const height = Math.ceil(root.getBoundingClientRect().height);
  const mode = page === dock ? dock : dock ? "expanded" : "tray";
  const key = mode === dock ? mode : mode + "-" + height;
  if (!height || key === lastSize) return;
  lastSize = key;
  invoke("fit", { height, mode }).catch(report);
}

function go(next, id = null) {
  if (next === "mini") dock = "mini";
  if (next === "detail" || next === "customize") previous = page;
  page = next;
  current = id;
  historyData = [];
  historyKey = "";
  charted = null;
  period = 0;
  activityOpen = false;
  document.scrollingElement.scrollTop = 0;
  render();
  if (next === "detail") loadHistory().catch(report);
}

function minimize() {
  if (page === "widget") return;
  suspended = {page, scroll: document.scrollingElement.scrollTop};
  page = dock = "widget";
  render();
}

function restore() {
  if (!suspended) return go("overview");
  page = suspended.page;
  if (page === "mini") dock = "mini";
  const scroll = suspended.scroll;
  suspended = null;
  render();
  document.scrollingElement.scrollTop = scroll;
  return loadHistory();
}

function collapse() {
  if (!visible || !dock || page === dock) return;
  if (dock === "mini") go("mini");
  else minimize();
}

function back() {
  if (page === "widget" || (page === "overview" && !dock)) return invoke("hide");
  if (page === "mini") return minimize();
  if (page === "overview") return collapse();
  go(page === "customize" || page === "detail" ? previous : "overview");
}

async function loadHistory() {
  if (page !== "detail") return;
  const key = current + ":" + provider(current)?.observed_at;
  if (historyKey === key) return;
  historyKey = key;
  const result = await invoke("get_history", { provider: current });
  if (key !== historyKey) return;
  historyData = result;
  render();
}

// Coalesce simultaneous provider events. Ignore the hidden WebView entirely.
async function refresh() {
  if (!visible || !prefs) return;
  if (pending) { queued = true; return; }
  pending = true;
  try {
    view = await invoke("get_view");
    render();
    await loadHistory();
  } catch (e) {
    historyKey = "";
    report(e);
  } finally {
    pending = false;
    if (queued) { queued = false; refresh(); }
  }
}

let noticeTimer;
function report(error) {
  const message = document.getElementById("message");
  message.textContent = String(error || "Couldn’t update Room Left.");
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => message.textContent = "", 5000);
}

async function changeDisplay(change) {
  const next = structuredClone(display);
  change(next);
  await invoke("set_display", {display: next});
  display = next;
}

function act(d) {
  if (d.open) return go("detail", d.open);
  if (d.style) return changeDisplay(o => o.style = d.style);
  if (d.move) return changeDisplay(o => {
    const ids = ordered(view.providers, "provider").map(p => p.provider);
    const i = Number(d.index), j = i + Number(d.move);
    [ids[i], ids[j]] = [ids[j], ids[i]];
    o.order = ids;
  });
  if (d.pin) return changeDisplay(o => {
    const same = o.tray?.provider === d.provider && o.tray.limit === d.pin;
    o.tray = same ? null : {provider: d.provider, limit: d.pin};
  });
  switch (d.act) {
    case "settings": case "customize": case "resets": case "mini": return go(d.act);
    case "minimize": return minimize();
    case "restore": return restore();
    case "done": case "expand": return go("overview");
    case "back": return back();
    case "check-one": case "check": return invoke("check_now", {provider: d.act === "check" ? null : current});
    case "fold": activityOpen = !activityOpen; return;
    case "hide": case "quit": return invoke(d.act);
    case "unpin": return changeDisplay(o => o.tray = null);
    case "defaults": return changeDisplay(o => Object.assign(o, {style:"bars", overrides:{}, hidden:[], order:[], tray:null}));
  }
}

async function change(el) {
  const { id, value, checked, dataset: d } = el;
  if (id === "period") period = Number(value);
  if (id === "chart") charted = value;
  if (id === "theme") return changeDisplay(o => o.theme = value);
  if (id === "alerts") return changeDisplay(o => o.alerts = Number(value) || null);
  if (id === "interval") {
    await invoke("set_interval", {secs: Number(value)});
    prefs.interval_secs = Number(value);
  }
  if (id === "autostart") prefs.autostart = await invoke("set_autostart", {enabled: checked});
  if (d.app) {
    await invoke("set_tracked", {provider: d.app, tracked: checked});
    prefs.apps.find(a => a.id === d.app).tracked = checked;
    await refresh();
  }
  if (d.override) return changeDisplay(o => {
    if (value) o.overrides[d.override] = value;
    else delete o.overrides[d.override];
  });
  if (d.quota) return changeDisplay(o => {
    o.hidden = o.hidden.filter(q => q.provider !== d.provider || q.limit !== d.quota);
    if (!checked) o.hidden.push({provider:d.provider, limit:d.quota});
  });
}

async function dispatch(operation) {
  if (saving) return;
  saving = true;
  try { await operation(); }
  catch (error) { report(error); lastDraw = ""; }
  finally { saving = false; render(); }
}

root.addEventListener("click", e => {
  const target = e.target.closest("button");
  if (target && !target.disabled) dispatch(() => act(target.dataset));
});
root.addEventListener("change", e => dispatch(() => change(e.target)));
root.addEventListener("mousedown", e => {
  if (e.button === 0 && e.target.closest(".grip")) invoke("drag").catch(report);
});
document.addEventListener("keydown", e => {
  if (!view) return;
  if (e.key === "Escape") dispatch(back);
  if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) {
    e.preventDefault();
    dispatch(() => act({act: page === "detail" ? "check-one" : "check"}));
  }
});
document.addEventListener("contextmenu", e => e.preventDefault());

// Windows can discard a resize sent while the whole window is minimized.
// Reapply the compact layout once it is back on screen.
window.addEventListener("focus", () => {
  if (visible && page === dock && Math.abs(innerHeight - root.offsetHeight) > 1) {
    lastSize = "";
    fit();
  }
});

function openPage(target) {
  lastSize = lastDraw = "";
  if (visible && view && target === "widget") {
    minimize();
    return refresh();
  }
  if (!visible) dock = null;
  visible = true;
  if (target === "widget") dock = "widget";
  page = target;
  suspended = null;
  historyKey = "";
  document.scrollingElement.scrollTop = 0;
  return refresh();
}

async function start() {
  await Promise.all([
    listen("roomleft://changed", refresh),
    listen("roomleft://hidden", () => { visible = false; }),
    listen("roomleft://collapse", collapse),
    listen("roomleft://shown", ({payload}) => openPage(payload)),
  ]);
  prefs = await invoke("get_preferences");
  display = prefs.display;
  if (prefs.opening || visible) await openPage(prefs.opening || page);
  new ResizeObserver(fit).observe(root);
  setInterval(refresh, 30000);
}
start().catch(report);
