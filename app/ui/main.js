// Room Left's flyout is a view over the same Rust snapshot in every layout.
// Hidden quotas change the overview only. They never change availability.
"use strict";
const { core: { invoke }, event: { listen } } = window.__TAURI__;
const root = document.querySelector("#app");
const styles = { bars: "Bars", blocks: "Blocks", rings: "Rings", compact: "Compact" };
const themes = { system: "System", light: "Light", dark: "Dark" };
// A palette is separate from light and dark, the way T3 Code keeps a theme per appearance.
const palettes = { tide: "Tide", cockpit: "Cockpit", ledger: "Ledger", phosphor: "Phosphor", sumi: "Sumi",
  aurora: "Aurora", blueprint: "Blueprint", "t3-code": "T3 Code", "t3-chat": "T3 Chat", grove: "Grove",
  ocean: "Ocean", ember: "Ember", iris: "Iris", motel: "Motel", butter: "Butter" };
const darkQuery = matchMedia("(prefers-color-scheme: dark)");
// WebKit may not recognize the transparency query. Honor an explicit request
// to reduce transparency without making glass depend on "no-preference".
const solidQuery = matchMedia("(prefers-reduced-transparency: reduce), (prefers-contrast: more)");
const isDark = () => display.theme === "dark" || (display.theme !== "light" && darkQuery.matches);
const known = id => Object.hasOwn(palettes, id) ? id : "tide";
const paletteNow = () => known((!isDark() && display.palette_light) || display.palette);
// Minutes in each kind of window. A wait is drawn against the window that ran out.
const windowMinutes = { session: 300, weekly: 10080, monthly: 43200 };
const icons = {
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.8"/>',
  calendar: '<rect x="3" y="5" width="18" height="16" rx="3"/><path d="M7 3v4m10-4v4M3 10h18m-13 5h2m4 0h2"/>',
  repeat: '<path d="M20 10A8 8 0 0 0 6.3 6.3L4 9m0-5v5h5m-5 5a8 8 0 0 0 13.7 3.7L20 15m0 5v-5h-5"/>',
  devices: '<rect x="2" y="4" width="16" height="12" rx="2"/><path d="M6 20h5m-1-4v4"/><rect x="14" y="9" width="8" height="12" rx="1.7" fill="var(--bg)"/><path d="M17.5 18.5h1"/>',
  phone: '<rect x="6" y="2" width="12" height="20" rx="2.5"/><path d="M11 18.5h2"/>',
  drive: '<path d="M2 13 5 5h14l3 8"/><rect x="2" y="13" width="20" height="7" rx="2"/><path d="M6 16.5h.1m3.5 0h.1"/>',
  memory: '<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10v3m4-3v3m4-3v3m4-3v3M5 18v2m4-2v2m6-2v2m4-2v2"/>',
  network: '<circle cx="5" cy="6" r="2.75"/><circle cx="19" cy="8" r="2.75"/><circle cx="11" cy="19" r="2.75"/><path d="m7.8 6.4 8.5 1.2M6 8.5l4 8M17.3 10.3l-4.6 6.4"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  pencil: '<path d="m15.5 5.5 3 3M4 20l4-1L20 7a2.1 2.1 0 0 0-3-3L5 16l-1 4Z"/>',
  remove: '<path d="M4 7h16m-11 0V4h6v3M6 7l1 13h10l1-13m-8 4v5m4-5v5"/>',
  zoomin: '<circle cx="10" cy="10" r="6.5"/><path d="m15 15 5 5M7.2 10h5.6M10 7.2v5.6"/>',
  zoomout: '<circle cx="10" cy="10" r="6.5"/><path d="m15 15 5 5M7.2 10h5.6"/>',
  search: '<circle cx="10" cy="10" r="6.5"/><path d="m15 15 5 5"/>',
  accounts: '<circle cx="9" cy="8" r="3.5"/><path d="M2 20v-1a6 6 0 0 1 6-6h2a6 6 0 0 1 6 6v1M16 5a3.5 3.5 0 0 1 0 6m2 3c2.4.7 4 2.3 4 5v1"/>',
  system: '<rect x="2.5" y="4" width="19" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>',
  light: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.4 1.4m11.2 11.2L19 19M5 19l1.4-1.4M17.6 6.4 19 5"/>',
  dark: '<path d="M21 13A9 9 0 0 1 11 3a9 9 0 1 0 10 10Z"/>',
  slim: '<rect x="2" y="7" width="20" height="10" rx="3"/><path d="M7 12h.1M12 12h.1M17 12h.1"/>',
  sliders: '<path d="M3 7h4m4 0h10M3 17h10m4 0h4"/><circle cx="9" cy="7" r="2"/><circle cx="15" cy="17" r="2"/>',
  focus: '<path d="M3 5h18M6 12h12m-9 7h6"/>',
  swap: '<path d="M4 8h15l-4-4m5 12H5l4 4"/>',
  arrow: '<path d="M3 12h17m-6-6 6 6-6 6"/>',
  check: '<path d="M20 7v5h-5M4 17v-5h5M5 8a8 8 0 0 1 14.6 2M19 16a8 8 0 0 1-14.6-2"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M9.6 3l.6-1h3.6l.6 2.1 2.2 1.3 2-.6 1.9 3.2-1.5 1.6v2.8l1.5 1.6-1.9 3.3-2-.6-2.2 1.3-.6 2.1h-3.6L9.6 18l-2.2-1.3-2 .6L3.5 14 5 12.4V9.6L3.5 8l1.9-3.2 2 .6 2.2-1.3Z" transform="translate(0 1)"/>',
  next: '<path d="m9 5 7 7-7 7"/>', back: '<path d="M20 12H4m7-7-7 7 7 7"/>',
  external: '<path d="M7 17 18 6M7 6h11v11"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  ticket: '<path d="M4 5h16a1 1 0 0 1 1 1v3a3 3 0 0 0 0 6v3a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-3a3 3 0 0 0 0-6V6a1 1 0 0 1 1-1ZM14 5v2m0 4v2m0 4v2"/>',
  coins: '<ellipse cx="12" cy="6" rx="8" ry="3.5"/><path d="M4 6v11.5c0 2 3.6 3.5 8 3.5s8-1.5 8-3.5V6M4 11.75c0 2 3.6 3.5 8 3.5s8-1.5 8-3.5"/>',
  mini: '<rect x="2" y="4" width="20" height="16" rx="3"/><rect x="10" y="11" width="9" height="6" rx="1" fill="currentColor" stroke="none"/>',
  minimize: '<path d="M5 12h14"/>',
  expand: '<path d="M14 4h6v6m0-6-7 7M10 20H4v-6m0 6 7-7"/>',
  close: '<path d="m6 6 12 12M6 18 18 6"/>',
  ok: '<path stroke-width="2.4" d="m5 12.5 4.5 4.5L19 7.5"/>',
  drag: '<path stroke-width="3" d="M9 5h0m6 0h0M9 12h0m6 0h0M9 19h0m6 0h0"/>',
  up: '<path d="M12 20V4m-6 6 6-6 6 6"/>', down: '<path d="M12 4v16m-6-6 6 6 6-6"/>',
  pin: '<path d="m15 3 6 6-2 1-4 4-1 5-9-9 5-1 4-4ZM9 15l-6 6"/>',
  bars: '<path stroke-width="4" d="M3 7h17M3 16h10"/>',
  blocks: '<path stroke-width="3.5" d="M4 6v12M10 6v12m6-12v12"/><path opacity=".35" stroke-width="3" d="M22 6v12"/>',
  rings: '<circle cx="12" cy="12" r="8.6" stroke-width="3.7" opacity=".28"/><path stroke-width="3.7" d="M12 3.4a8.6 8.6 0 1 1-8.6 8.6"/>',
  compact: '<path d="M4 6h9M4 12h9M4 18h9M18 6h2m-2 6h2m-2 6h2"/>',
  // One shape per state, so color is never the only signal.
  place: '<path d="M7 3.5h10a1 1 0 0 1 1 1V21l-6-4.4L6 21V4.5a1 1 0 0 1 1-1Z"/>',
  low: '<path d="M12 4.5 21 19.5H3Z"/>',
  critical: '<path fill="currentColor" d="M12 3.5 21.5 20h-19Z"/><path stroke="var(--bg)" stroke-width="2.3" d="M12 10v4m0 3.2v.1"/>',
};
// The Room Left mark and provider logos are local. The labels carry the names.
const logos = { logo: "tide.svg", claude: "claude.svg", codex: "codex.png", grok: "grok.png", antigravity: "antigravity.svg",
  higgsfield: "higgsfield.png" };
const extraAccount = id => /^(?:codex|claude|grok|antigravity)-[1-9]\d*$/.test(id);
const brand = id => extraAccount(id) ? id.split("-")[0] : id;
function icon(key) {
  const id = brand(key);
  return Object.hasOwn(logos, id)
    ? `<img class="ico ${id}" src="logos/${logos[id]}" alt="" draggable="false">`
    : `<svg class="ico ${id}" viewBox="0 0 24 24" aria-hidden="true">${icons[id]}</svg>`;
}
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
  const order = [...display.order];
  for (const {id} of prefs.apps) {
    if (order.includes(id)) continue;
    if (!extraAccount(id)) order.push(id);
    else order.splice(order.findLastIndex(other => brand(other) === brand(id)) + 1, 0, id);
  }
  return items.slice().sort((a, b) => order.indexOf(a[key]) - order.indexOf(b[key]));
};
const provider = id => view.providers.find(p => p.provider === id);
const appInfo = id => prefs.apps.find(a => a.id === id);
const accountsFor = id => prefs.apps.filter(a => brand(a.id) === id);
const providerName = id => appInfo(brand(id)).name.split(" · ")[0];
const nicknameFor = id => appInfo(id)?.label || (accountsFor(id).length > 1 ? "Default" : "");
const claudeTitle = title => {
  const label = nicknameFor("claude");
  return esc(label ? `${title} · ${label}` : title);
};
const details = p => `data-open="${p.provider}" data-focus="open-${p.provider}"`;

let view, prefs, display;
const onMac = () => prefs?.platform === "macos";
const localDevice = () => onMac() ? "this Mac" : "this PC";
const customizeHint = () => onMac() ? "Meters, app order and menu bar percentage" : "Meter style, app order and tray percentage";
// "glance" is home. "overview" lists every limit, one step deeper.
let page = "glance", current = null, previous = "glance";
const homePage = () => display?.home === "limits" ? "overview" : "glance";
// An expanded widget returns to its compact layout on blur. The regular tray
// flyout still disappears when it loses focus.
let dock = null, suspended = null, miniMode = "ai";
let historyData = [], charted = null, period = 0, activityOpen = false;
let lastDraw = "", visible = false, lastSize = "", historyKey = "";
let pending = false, queued = false, saving = false;
// Hold my place: one line about what a limit interrupted. Room Left keeps it
// and hands it back when a fresh reading shows the app usable again.
let noteDraft = null, noteCopied = false;
const noteFor = p => view.notes?.[p?.provider];
const usable = p => ["ready", "partial"].includes(p.availability);
const minimizeButton = () => button("minimize", "Minimize to desktop widget");
const grip = () => `<span class="grip" title="Drag to move">${icon("drag")}</span>`;
const hideButton = () => button("hide", onMac() ? "Hide in menu bar (⌘W)" : "Hide in system tray", "close");

function heading(title, subtitle = "", actions = "") {
  return `<header>${button("back", "Go back")}<div class="head"><h1>${title}</h1>
    ${subtitle ? `<p>${esc(subtitle)}</p>` : ""}</div>${actions}${minimizeButton()}</header>`;
}

function switcher() {
  return `<div class="switcher" role="group" aria-label="Quota design">${Object.entries(styles).map(([key, name]) =>
    `<button data-style="${key}" data-focus="style-${key}" title="${name}" aria-label="${name}" aria-pressed="${display.style === key}">${icon(key)}${name}</button>`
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

const shortTime = new Intl.DateTimeFormat(undefined, {hour:"2-digit", minute:"2-digit", hourCycle:"h23"});
const weekday = new Intl.DateTimeFormat(undefined, {weekday:"short"});
const calendar = new Intl.DateTimeFormat(undefined, {month:"short", day:"numeric"});
function localTime(at) {
  const now = new Date(view.now || Date.now()), date = new Date(at);
  if (date.toDateString() === now.toDateString()) return shortTime.format(date);
  // Use local calendar boundaries, even on days with a clock change.
  const week = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 7);
  return date < week ? weekday.format(date) + " " + shortTime.format(date) : calendar.format(date);
}

function resetTime(limit) {
  if (limit.state === "expired") return "Updating";
  const at = Date.parse(limit.resets_at);
  if (!display.reset_clock || !Number.isFinite(at)) return limit.countdown ?? "—";
  return localTime(at);
}

// Waiting is time, not allowance, so it never looks like a quota bar: ticks
// of the window that ran out, filling toward the moment it is back.
function waitMeter(l, style, ticks = 30) {
  if (style === "compact") return "";
  if (style === "rings") return meter({left: 0}, "rings");
  const length = windowMinutes[l.kind], left = (Date.parse(l.resets_at) - Date.parse(view.now)) / 60000;
  if (!length || !Number.isFinite(left)) return meter({left: 0}, style);
  const todo = Math.min(ticks, Math.max(1, Math.round(left / length * ticks)));
  return `<span class="wait" aria-hidden="true">${"<i></i>".repeat(ticks - todo)}<i class="now"></i>${'<i class="todo"></i>'.repeat(todo - 1)}</span>`;
}
const waiting = l => l.reached && l.state === "live";
const flag = l => !waiting(l) && l.state === "live" && ["low", "critical"].includes(l.severity) ? icon(l.severity) : "";

function overviewLimit(l, p, style) {
  const pinned = matches(display.tray, p, l);
  const wait = waiting(l);
  return `<span class="quota ${l.state} ${wait ? "reached" : l.severity || ""}" title="${esc([l.label, l.value, l.reset, l.pace].filter(Boolean).join(' · '))}">
    <span class="qname">${pinned ? icon("pin") : ""}${esc(shortLabel(l))}</span>
    ${wait ? waitMeter(l, style) : meter(l, style)}
    <strong>${flag(l)}${esc(l.value.replace(" left", ""))}</strong>
    <span class="reset">${esc(resetTime(l))}</span>
  </span>`;
}

// A pool nobody has touched says so on one quiet line instead of a row per window.
function overviewRows(p, style) {
  const limits = overviewQuotas(p);
  const pool = l => l.scope.type === "pool" ? l.scope.name : null;
  const untouched = l => l.state === "live" && l.left >= 100 && !l.resets_at;
  const folded = new Set(display.focus_quotas ? [] : limits.map(pool).filter(name => name &&
    limits.filter(l => pool(l) === name).length > 1 && p.limits.filter(l => pool(l) === name).every(untouched)));
  const seen = new Set();
  return limits.map(l => {
    const name = pool(l);
    if (!folded.has(name)) return overviewLimit(l, p, style);
    if (seen.has(name)) return "";
    seen.add(name);
    const label = name.replace("Claude and GPT", "Claude + GPT");
    return `<span class="quota live fold" title="${esc(name + " · every limit is untouched")}">
      <span class="qname">${esc(label)}</span>
      ${style === "rings" ? meter({left: 100}, "rings") : style === "compact" ? "" : '<span class="untouched">untouched</span>'}
      <strong>100%</strong><span class="reset">—</span>
    </span>`;
  }).join("");
}

// The WebView knows the local offset on the expiry date, even across a DST change.
const creditDate = new Intl.DateTimeFormat(undefined, {
  month: "short", day: "numeric", year: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23"
});
const expiryStamp = expiry => creditDate.format(Date.parse(expiry.at));
const creditCount = n => n + (n === 1 ? " reset credit" : " reset credits");
const expiryLabel = c => c.expiries.length
  ? (c.count === 1 ? "Expires" : "Next expires") + " in " + c.expiries[0].countdown
  : "Expiry not reported";

// A manually checked subscription is a dated snapshot. Keep older results
// in details only, separate from live CLI quotas and Console auto-sync.
function currentCredits(p) {
  if (p?.provider !== "claude") return p?.reset_credits;
  const saved = prefs.claude_resets;
  if (!saved) return;
  const age = Date.now() - Date.parse(saved.synced_at);
  if (!(age >= 0 && age < 86400000)) return;
  const grants = saved.grants.filter(g => !g.expires_at || Date.parse(g.expires_at) > Date.now());
  if (grants.length === saved.grants.length) return saved;
  return {...saved, grants, count:grants.reduce((n,g) => n + g.count, 0)};
}

const grantDate = g => g.expires_at ? creditDate.format(Date.parse(g.expires_at)) : g.expires;
const grantExpiry = g => grantDate(g) ? "Expires " + grantDate(g) : "Expiry not reported";
const grantLabel = g => g.count + " " + g.kind + (g.count === 1 ? " reset" : " resets");

function creditHint(p, includeName = true) {
  const c = currentCredits(p);
  if (!c) return "";
  const label = (includeName ? p.name + " · " : "") + creditCount(c.count);
  if (c.grants) return [label, ...c.grants.map(g => grantLabel(g) + " · " + grantExpiry(g)),
    "Checked " + creditDate.format(Date.parse(c.synced_at))].join(" · ");
  if (!c.count) return label;
  const date = c.expiries.length ? " · " + expiryStamp(c.expiries[0]) : "";
  return label + " · " + expiryLabel(c) + date;
}

// Inside 24 hours an expiry is a loss with a deadline, so it says how many lapse.
function lapsing(c) {
  const next = c.grants?.[0] || c.expiries?.[0];
  const at = Date.parse(next?.expires_at || next?.at);
  const left = at - (c.grants ? Date.now() : Date.parse(view.now));
  return left > 0 && left < 86400000 ? next.count : 0;
}

function summaryExpiry(c) {
  const at = c.grants?.[0]?.expires_at || c.expiries?.[0]?.at;
  if (!at) return c.grants ? grantExpiry(c.grants[0]) : expiryLabel(c);
  const date = new Date(at);
  const soon = lapsing(c);
  const prefix = soon ? soon + (soon === 1 ? " lapses" : " lapse") : c.count === 1 ? "Expires" : "Next expires";
  if (display.reset_clock) return prefix + " " + calendar.format(date) + " · " + shortTime.format(date);
  if (!c.grants) return soon ? prefix + " in " + c.expiries[0].countdown : expiryLabel(c);
  const minutes = Math.ceil((date.getTime() - Date.now()) / 60000);
  const hours = Math.floor(minutes / 60);
  const duration = hours >= 24 ? Math.floor(hours / 24) + "d " + hours % 24 + "h"
    : hours ? hours + "h " + minutes % 60 + "m" : Math.max(1, minutes) + "m";
  return prefix + " in " + duration;
}

function creditSummary(p) {
  const c = currentCredits(p);
  if (!c?.count) return "";
  const note = summaryExpiry(c);
  return `<span class="credit-summary${lapsing(c) ? " soon" : ""}" title="${esc(creditHint(p))}">${icon("ticket")}
    ${creditCount(c.count)}<span>${esc(note)}</span></span>`;
}

function creditSchedule(c) {
  const rows = c.expiries.map(e =>
    `<span class="expiry-row"><span>${e.count} ${e.count === 1 ? "credit expires" : "credits expire"}
      <time datetime="${esc(e.at)}">${esc(expiryStamp(e))}</time></span>
      <span>in ${esc(e.countdown)}</span></span>`).join("");
  return rows + (c.undated ? `<span class="expiry-row">${creditCount(c.undated)} · Expiry not reported</span>` : "");
}

function creditPanel(p) {
  if (p.provider === "claude") return claudeResets();
  const c = p.reset_credits;
  if (!c) return "";
  return `<section class="panel credits">
    <div class="line">${icon("ticket")}<h2>Reset credits</h2><b>${c.count} available</b></div>
    ${c.count && brand(p.provider) === "codex" ? "<p>Each credit restores the 5-hour and weekly limits.</p>" : ""}
    ${creditSchedule(c)}
  </section>`;
}

// The Mac version imports only the rows a person explicitly pastes. The
// browser stays separate, and only the parsed reading comes back from Rust.
function pasteField(kind, busy) {
  const credits = kind === "credits";
  const label = credits ? "Paste credit balances" : "Paste limit resets";
  const hint = credits ? "Copy the Credit balance and Promotional credits rows from Billing."
    : "Copy the Limit resets heading and the rows below it from Usage.";
  return `<label class="paste-field"><small id="help-${kind}">${hint}</small>
    <input type="text" data-import="${kind}" data-focus="paste-${kind}" aria-label="${label}"
      aria-describedby="help-${kind}" autocomplete="off" autocorrect="off" spellcheck="false" ${disabled(busy)}
      placeholder="${busy ? "Checking…" : label + " (⌘V)"}"></label>`;
}

let resetBusy = false, resetError = "";
function claudeResets() {
  const sync = prefs.console_sync;
  const dedicated = sync.enabled || sync.usage_open;
  const needsWindow = dedicated && !sync.usage_open;
  const openingBlocked = needsWindow && ["setup", "syncing", "paused"].includes(sync.phase);
  const current = currentCredits(provider("claude"));
  const saved = current || prefs.claude_resets;
  const older = saved && !current;
  const rows = saved?.grants.map(g => `<div class="expiry-row"><span>${esc(grantLabel(g))}</span>
    <span>${g.expires_at && Date.parse(g.expires_at) <= Date.now() ? "Expired" : esc(grantExpiry(g))}</span></div>`).join("") || "";
  return `<section class="panel claude-resets" aria-label="Claude limit resets">
    <div class="line">${icon(page === "resets" ? "claude" : "ticket")}
      <h2>${page === "resets" ? claudeTitle("Claude limit resets") : "Limit resets"}</h2>
      ${saved ? `<strong>${saved.count} saved</strong>` : ""}
    </div>
    ${rows}
    ${saved ? `<div class="line reset-stamp"><small>${older || onMac() ? "Last saved" : "Checked"} · <time datetime="${esc(saved.synced_at)}">${creditDate.format(Date.parse(saved.synced_at))}</time></small>
      <button class="link" data-act="clear-resets" data-focus="clear-resets" ${disabled(resetBusy)}
        title="Remove this saved reading from Room Left">Clear</button></div>` : ""}
    ${resetError ? `<p role="alert" class="reset-error">${esc(resetError)}</p>`
      : onMac() ? (older ? "<p>Paste a fresh reading to update the widget.</p>" : "")
      : sync.usage_open ? "<p>Keep Limit resets visible in the separate Comet window. Sync here before closing it.</p>"
      : needsWindow && (!saved || older) ? "<p>Open Usage in Room Left’s Comet window and sign in if needed. Syncing won’t use a reset.</p>"
      : !saved ? "<p>Open Usage and keep Limit resets in view. Syncing won’t use a reset.</p>"
      : older ? "<p>Sync again to update the widget.</p>" : ""}
    <div class="line reset-actions">
      <button class="link" data-console="plan_usage" data-focus="plan-usage" ${disabled(resetBusy || openingBlocked)}
        title="${dedicated ? "Open Claude Settings → Usage in Room Left’s separate Comet window" : "Open Claude Settings → Usage in your browser"}">${sync.usage_open ? "Show Comet" : "Open Usage"} ${icon("external")}</button>
      ${onMac() ? "" : `<button class="action" data-act="sync-resets" data-focus="sync-resets" ${disabled(resetBusy || needsWindow)}
        title="${needsWindow ? "Open Usage in Room Left’s Comet window first" : "Read Limit resets from the visible Claude Usage page"}">
        ${icon("check")}${resetBusy ? "Checking…" : "Sync resets"}</button>`}
    </div>
    ${onMac() ? pasteField("resets", resetBusy) : ""}
  </section>`;
}

async function updateResets(clear, text) {
  if (resetBusy) return;
  resetBusy = true;
  resetError = "";
  render();
  try {
    prefs.claude_resets = text !== undefined ? await invoke("import_claude_resets", {text})
      : await invoke(clear ? "clear_claude_resets" : "sync_claude_resets");
  } catch (error) {
    resetError = String(error);
  } finally {
    resetBusy = false;
    render();
  }
}

function balanceHint(p, includeName = true) {
  if (!p?.balance) return "";
  return [includeName && p.name, p.balance.label, p.balance.exact].filter(Boolean).join(" · ");
}

// Console funds belong to the selected organization. Keep them out of
// provider balances, pins, and the widget's default tooltip.
function consoleReading() {
  const {console_balance: balance, console_sync: sync} = prefs;
  if (!balance) return null;
  const {credit_micros: credit, promotional_micros: promo} = balance;
  const at = Date.parse(balance.synced_at);
  const saved = !sync.enabled || !["ready", "syncing"].includes(sync.phase)
    || Date.now() - at >= 30 * 60 * 1000;
  const hint = [saved && "Saved reading", "Credit balance " + exactUsd(credit),
    "Promotional credits " + exactUsd(promo) + (includesPromo(credit, promo) ? " (included)" : ""),
    (onMac() ? "Saved at " : "Last sync ") + creditDate.format(at), sync.message].filter(Boolean).join(" · ");
  return {credit, promo, saved, hint};
}

function balanceSummary(p) {
  const api = p.provider === "claude" && consoleReading();
  if (api?.credit == null && !p.balance) return "";
  const {value, unit, saved, hint} = api?.credit != null
    ? {value:compactUsd(api.credit), unit:"API credits", saved:api.saved, hint:"Claude API · " + api.hint}
    : {...p.balance, hint:balanceHint(p)};
  return `<span class="balance-summary${saved ? " saved" : ""}" title="${esc(hint)}" aria-label="${esc(hint)}">
    ${icon(saved ? "clock" : "coins")}<span><strong>${esc(value)}</strong> ${esc(unit)}</span></span>`;
}

function balancePin(p) {
  const active = display.widget_balance === p.provider;
  const action = active ? "Unpin balance from widget" : "Pin balance to widget";
  return `<button class="icon" data-balance="${p.provider}" data-focus="balance-${p.provider}"
    title="${action}" aria-label="${action} · ${esc(p.name)}" aria-pressed="${active}">${icon("pin")}</button>`;
}

function balancePanel(p) {
  const b = p.balance;
  if (!b && display.widget_balance !== p.provider) return "";
  return `<section class="panel balance-panel">
    <div class="line">${icon("coins")}<h2>${esc(b?.label || "Balance unavailable")}</h2>
      <strong>${esc(b?.exact || "—")}</strong>${balancePin(p)}</div>
  </section>`;
}

let creditAction = "", creditError = "", apiExpanded = false;
const usd = new Intl.NumberFormat("en-US", {
  style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: 6
});
const exactUsd = micros => micros == null ? "Not shown" : usd.format(micros / 1e6);
const includesPromo = (credit, promo) => promo != null && credit != null && promo <= credit;

function compactUsd(micros) {
  if (micros == null) return "—";
  if (micros > 0 && micros < 10_000) return "<$0.01";
  // Truncate only on the compact display. Keep the exact figure in its tooltip.
  if (micros >= 1e12) return usd.format(Math.floor(micros / 1e10) / 100) + "M";
  return usd.format(Math.floor(micros / 10_000) / 100);
}

// Both values come directly from the same Console reading. The promotional
// portion is already included in Credit balance and must never be added to it.
function consoleAmounts({credit_micros: credit, promotional_micros: promo}) {
  const main = credit == null ? '<span class="muted">Not shown</span>' : `<strong>${exactUsd(credit)}</strong>`;
  const part = promo == null ? "Promotional credits · Not shown"
    : includesPromo(credit, promo) ? `Includes <strong>${exactUsd(promo)}</strong> in promotional credits`
      : `Promotional credits · <strong>${exactUsd(promo)}</strong>`;
  return `<div><small>Credit balance</small>${main}<small>${part}</small></div>`;
}

function consoleWidgetSetting() {
  return `<label class="line console-widget-setting" for="claude-widget">Floating widget
    <select id="claude-widget" data-focus="claude-widget">
      <option value="off" ${selected(display.claude_widget === "off")}>Off</option>
      <option value="balance" ${selected(display.claude_widget === "balance")}>Credit balance</option>
      <option value="promotional" ${selected(display.claude_widget === "promotional")}>Promotional credits</option>
    </select></label>`;
}

function cometControls({available, enabled, phase}) {
  if (!available && !enabled) return "";
  const setup = phase === "setup";
  const manual = prefs.interval_secs === 0;
  const reconnect = enabled || phase === "signin";
  const label = setup ? "Waiting for Comet" : phase === "signin" ? "Sign-in required"
    : phase === "paused" ? "Sync paused"
    : manual ? (enabled ? "Comet · Manual" : "Manual sync")
    : enabled ? "Comet · Every 15 min" : "Auto-sync every 15 min";
  return `<div class="line comet-controls">
    <small role="status" class="${enabled && phase === "ready" ? "connected" : ""}">${label}</small>
    ${available && !setup ? `<button class="link" data-act="connect-comet" data-focus="connect-comet"
      title="Sign in once, choose your organization, then close the separate Comet window"
      ${disabled(creditAction || phase === "syncing")}>${reconnect ? "Reconnect" : "Connect Comet"}</button>` : ""}
    ${enabled ? `<button class="link" data-act="stop-comet" data-focus="stop-comet"
      title="Disconnect Comet and keep the saved balance" ${disabled(creditAction)}>${manual ? "Disconnect" : "Stop auto-sync"}</button>` : ""}
  </div>`;
}

// This subscription reports credits, without an allowance or reset window.
// Keep it out of the ready count and quota controls.
const creditNumber = new Intl.NumberFormat(undefined, { maximumFractionDigits:4 });
let higgsfieldAction = "";
function higgsfieldReading() {
  const state = view.higgsfield;
  const phase = higgsfieldAction === "login" ? "login" : higgsfieldAction ? "loading" : state.phase;
  const reading = state.enabled && !["login", "signed_out", "choose_workspace", "off"].includes(phase) ? state.reading : null;
  const at = Date.parse(reading?.checked_at);
  const saved = !!reading && (phase !== "ready" || Date.parse(view.now) - at > 15 * 60_000);
  const count = !reading ? "" : reading.credits > 0 && reading.credits < .0001 ? "<0.0001" : creditNumber.format(reading.credits);
  const amount = reading ? count + (reading.credits === 1 ? " credit left" : " credits left") : "";
  const prompt = ({signed_out:"Sign in", login:"Sign in", choose_workspace:"Workspace", loading:"Checking",
    missing:"Install CLI", failed:"Retry"})[phase] || "Refresh";
  return {phase,reading,at,saved,count,amount,prompt};
}

function higgsfieldRow() {
  const state = view.higgsfield;
  const setup = page === "settings";
  if (!state || (!setup && !state.enabled)) return "";
  const {phase,reading,at,saved,amount} = higgsfieldReading();
  const busy = phase === "loading" || phase === "login";
  const stamp = Number.isFinite(at) ? (saved ? "Saved" : "Checked") + " " +
    (new Date(at).toDateString() === new Date(view.now).toDateString() ? shortTime : creditDate).format(at) : "";
  const caption = [stamp, reading?.plan, reading?.workspace].filter(Boolean).join(" · ");
  const hint = {
    off:"Check subscription credits with the Higgsfield CLI.",
    loading:higgsfieldAction === "disconnect" ? "Disconnecting…" : "Checking credits…",
    login:"Finish signing in to Higgsfield in your browser.",
    signed_out:"Sign in to check subscription credits.",
    choose_workspace:"Select a workspace in the Higgsfield CLI, then refresh.",
    failed:"Couldn’t refresh credits. Try again.",
    idle:reading ? "" : "Refresh to check subscription credits.",
  }[phase];
  const action = (id, label, title) => `<button class="link" data-act="higgsfield-${id}" data-focus="higgsfield-${id}"
    aria-label="${title}" title="${title}" ${disabled(higgsfieldAction || (busy && id !== "disconnect"))}>${label}</button>`;
  const sync = !state.enabled ? action("connect","Connect","Connect Higgsfield")
    : phase === "signed_out" || phase === "login" ? action("login","Sign in","Sign in to Higgsfield")
    : button("higgsfield-refresh", "Refresh Higgsfield credits", "check", disabled(busy));
  return `<div class="higgsfield-row" aria-label="Higgsfield subscription" role="group">
    <div class="line">
      ${icon("higgsfield")}
      <span class="higgsfield-name"><b>Higgsfield</b>
        ${caption ? `<small title="${esc(caption)}">${esc(caption)}</small>` : ""}
        ${!state.enabled ? `<small>${esc(hint)}</small>` : ""}
      </span>
      ${amount ? `<strong class="${saved ? "saved" : ""}" aria-live="polite">${esc(amount)}</strong>` : ""}
      ${sync}
    </div>
    ${state.enabled && (setup || hint || phase === "missing") ? `<div class="line higgsfield-help">
      <small role="status">${phase === "missing" ? "Install the Higgsfield CLI, then refresh. <code>npm install -g @higgsfield/cli</code>"
        : esc(hint || "Uses the CLI’s active workspace.")}</small>
      ${setup ? action("disconnect", "Disconnect", "Disconnect Higgsfield and forget its saved balance and date") : ""}
    </div>` : ""}
    ${state.enabled && !setup ? subscriptions.link("higgsfield") : ""}
  </div>`;
}

async function updateHiggsfield(action) {
  if (higgsfieldAction) return;
  higgsfieldAction = action;
  render();
  try {
    view.higgsfield = await invoke(action + "_higgsfield");
    if (action === "disconnect" && prefs.subscriptions) delete prefs.subscriptions.higgsfield;
  } catch {
    report("Couldn’t update Higgsfield. Please try again.");
  } finally {
    higgsfieldAction = "";
    if (visible) render();
    // Reconcile a changed event that arrived while the command was pending.
    await refresh();
  }
}

function apiRow() {
  const api = consoleReading();
  const when = creditDate.format(Date.parse(prefs.console_balance.synced_at));
  const amount = api.credit == null ? "Not shown" : exactUsd(api.credit);
  const state = prefs.console_sync;
  const status = state.usage_open ? "Billing paused while Usage is open" :
    state.phase === "signin" ? "Sign in to refresh" : (api.saved ? "Saved" : "Synced") + " · " + when;
  return `<button class="line reset-row balance-row api-row" data-act="manage-api" data-focus="manage-api"
      aria-expanded="${apiExpanded}" title="${esc(api.hint)}">
    ${icon(page === "resets" ? "claude" : "coins")}
    <span><b>${page === "resets" ? claudeTitle("Claude API credits") : "API credits"}</b>
      <small>${esc(status)}</small></span>
    <strong>${esc(amount)}</strong>${icon("next")}
  </button>`;
}

function claudeConsole() {
  const {console_balance: balance, console_sync: sync} = prefs;
  if (balance && !apiExpanded && !creditAction) {
    return page === "detail" ? `<section class="panel">${apiRow()}</section>` : "";
  }
  const checking = creditAction === "sync-credits" || sync.phase === "syncing";
  const setup = sync.phase === "setup";
  const notice = creditError || sync.message || ({
    setup: prefs.interval_secs === 0 ? (sync.usage_open ? "Close Usage, then click Sync to check Billing."
      : "Sign in, close the Comet window, then click Sync.")
      : sync.usage_open ? "Billing sync resumes when you close the Usage window."
      : "Sign in, choose your organization, then close the separate Comet window.",
    signin: "Reconnect Comet to sign in again.",
    error: "Couldn’t refresh the balance. Try syncing again."
  })[sync.phase];
  const warning = creditError || sync.phase === "error" || sync.phase === "signin";
  const contents = balance ? consoleAmounts(balance)
    : onMac() ? "" : `<div><b>API credits left</b>${!sync.enabled && !notice
        ? "<p>Keep Billing visible for a one-time sync.</p>" : ""}</div>`;
  return `<section class="panel console-links" aria-label="Claude Console">
    <div class="line">${icon("claude")}<h2>Claude Console</h2>
      <button class="link" data-console="usage" data-focus="claude-usage"
        title="Open API usage in your browser">API usage ${icon("external")}</button>
      <button class="link" data-console="billing" data-focus="claude-billing"
        title="Open Billing for credit balances and expiry dates">Billing ${icon("external")}</button>
      ${balance && page === "detail" ? button("manage-api","Collapse API credits","up") : ""}
    </div>
    ${onMac() && !balance ? "" : `<div class="console-balance" aria-live="polite">
      ${contents}
      ${onMac() || setup || sync.phase === "signin" ? "" : `<button class="action" data-act="sync-credits" data-focus="sync-credits"
        title="${sync.enabled ? "Check credits in the background with Comet" : "Read visible API balances from your open Claude Billing tab"}"
        ${disabled(creditAction || checking || sync.phase === "paused")}>
        ${icon("check")}${checking ? "Syncing…" : "Sync"}</button>`}
    </div>`}
    ${balance ? `<div class="line sync-stamp"><small>${onMac() ? "Saved" : "Last sync"} · <time datetime="${esc(balance.synced_at)}">${creditDate.format(Date.parse(balance.synced_at))}</time></small>
      <button class="link" data-act="clear-credits" data-focus="clear-credits"
        title="${sync.enabled ? "Stop automatic checks and remove this saved balance" : "Remove the saved API balance from " + localDevice()}"
        ${disabled(creditAction)}>${sync.enabled ? "Clear &amp; stop" : "Clear"}</button></div>` : ""}
    ${balance || display.claude_widget !== "off" ? consoleWidgetSetting() : ""}
    ${onMac() ? pasteField("credits", creditAction) : cometControls(sync)}
    ${notice ? `<p class="${warning ? "sync-error" : "sync-note"}" role="${warning ? "alert" : "status"}">${esc(notice)}</p>` : ""}
  </section>`;
}

function applyConsole({sync, balance}) {
  prefs.console_sync = sync;
  prefs.console_balance = balance;
  creditError = "";
}

// Navigation and quota checks remain available while Comet is working.
async function updateCredits(action, text) {
  if (creditAction) return;
  apiExpanded = true;
  creditAction = action;
  creditError = "";
  render();
  try {
    if (action === "clear-credits") {
      await invoke("clear_claude_credits");
      applyConsole({balance:null, sync:{available:prefs.console_sync.available, enabled:false, phase:"off"}});
    } else if (action === "import-credits") {
      prefs.console_balance = await invoke("import_claude_credits", {text});
    } else if (action === "sync-credits") {
      prefs.console_balance = await invoke("sync_claude_credits");
    } else {
      applyConsole(await invoke("set_console_auto", {enabled:action === "connect-comet"}));
    }
  } catch (error) {
    creditError = String(error);
  } finally {
    creditAction = "";
    render();
  }
}

function overviewQuotas(p) {
  const limits = p.limits.filter(l => !isHidden(p, l));
  if (!display.focus_quotas) return limits;
  const live = limits.filter(l => l.state === "live" && l.left != null);
  // If several quotas are empty, show the one that determines access.
  const blocked = live.find(l => l.reached && p.blocked_until && p.blocked_until === l.resets_at);
  const lowest = blocked || live.sort((a,b) => a.left - b.left)[0];
  return lowest ? [lowest] : limits;
}

// How much general-purpose room an app still has. Pools are alternatives,
// so the best one counts.
function room(p) {
  if (!["ready", "partial"].includes(p.availability)) return 0;
  const live = p.limits.filter(l => l.state === "live" && l.left != null);
  const account = live.filter(l => l.scope.type === "account");
  if (account.length) return Math.min(...account.map(l => l.left));
  const pools = new Map();
  for (const l of live.filter(l => l.scope.type === "pool")) {
    pools.set(l.scope.name, Math.min(pools.get(l.scope.name) ?? 100, l.left));
  }
  return pools.size ? Math.max(...pools.values()) : live.length ? Math.max(...live.map(l => l.left)) : 0;
}

// A ready app with a tight limit must not wear the same dot as an untouched one.
function appMark(p) {
  if (p.availability !== "ready") return null;
  const tight = p.limits.filter(l => l.state === "live" && !l.reached && ["low", "critical"].includes(l.severity))
    .sort((a, b) => a.left - b.left)[0];
  if (!tight) return null;
  const who = tight.scope.type === "account" ? "" : tight.scope.name.replace("Claude and GPT", "Claude + GPT") + " ";
  const text = tight.severity === "critical" ? who + "nearly out" : who ? who + "low" : "running low";
  return {severity:tight.severity, text:text[0].toUpperCase() + text.slice(1)};
}

function alternative(p) {
  return view.providers.filter(o => o.provider !== p.provider).map(o => ({app:o, left:room(o)}))
    .filter(o => o.left > 0).sort((a, b) => b.left - a.left)[0];
}

// A blocked app is a set of choices. The free ones are named on the card.
function ways(p) {
  if (p.availability !== "blocked") return "";
  const limit = p.limits.find(l => waiting(l) && l.resets_at === p.blocked_until);
  const other = alternative(p);
  const wait = limit?.countdown ? `<span class="way first">${icon("clock")}<b>Wait ${esc(limit.countdown)}</b> · free</span>` : "";
  const swap = other ? `<span class="way">${icon(other.app.provider)}<b>${esc(other.app.name)}</b> · ${Math.floor(other.left)}%</span>` : "";
  const note = noteFor(p);
  const place = note ? `<span class="way held" title="${esc("Holding your place · " + note.text)}">${icon("place")}<b>${esc(note.text)}</b></span>`
    : `<span class="way hold">${icon("place")}<b>Hold my place</b></span>`;
  return `<span class="ways">${wait}${swap}${place}</span>`;
}

// The line the person wrote for themselves, on the card of the app it is about.
function heldNote(p) {
  const note = noteFor(p);
  if (!note || p.availability === "blocked") return "";
  const back = usable(p);
  return `<span class="held-note${back ? " back" : ""}" title="${esc((back ? "You were here · " : "Holding your place · ") + note.text)}">
    ${icon("place")}${back ? "You were here" : "Holding your place"}<span>${esc(note.text)}</span></span>`;
}

// Money beyond the plan, on the card only while it is moving or stops use.
function spendSummary(p) {
  return (p.spend || []).filter(s => s.notable).map(s =>
    `<span class="spend-summary" title="${esc([p.name, s.label, s.value, ...s.lines].join(" · "))}">${icon("coins")}
      ${esc(s.label)}<span>${esc(s.value)}</span></span>`).join("");
}

function providerRow(p) {
  const style = styleOf(p);
  const limits = overviewQuotas(p);
  const account = accountStatus(p) || (p.checking && !p.observed_at ? "Checking…" : "");
  const back = !account && p.availability === "blocked" && Date.parse(p.blocked_until);
  const mark = !account && !back && appMark(p);
  const status = account || (back ? "Back at " + localTime(back) : mark ? mark.text : p.availability === "ready" ? "Ready" : p.status);
  const detail = [p.plan, p.status].filter(Boolean).join(" · ");
  return `<button class="provider ${p.availability} layout-${style}" ${details(p)}>
    <span class="line">
      ${icon(p.provider)}<b title="${esc([p.name,detail].filter(Boolean).join(" · "))}">${esc(p.name)}</b>
      ${p.plan && p.availability === "ready" ? `<span class="plan" title="${esc(p.plan)}">${esc(p.plan)}</span>` : ""}
      <span class="status${back ? " flag reached" : mark ? " flag " + mark.severity : ""}" title="${esc(detail)}">${back ? icon("clock") : mark ? icon(mark.severity) : ""}${esc(status)}</span>
      ${balanceSummary(p)}${icon("next")}
    </span>
    ${p.failure ? `<span class="problem">${esc(p.failure.title)}</span>` : ""}
    ${overviewRows(p, style)}
    ${!limits.length && p.limits.length ? '<span class="muted">Quotas hidden · Open for details</span>' : ""}
    ${ways(p)}
    ${heldNote(p)}
    ${spendSummary(p)}
    ${creditSummary(p)}
    ${subscriptions.stamp(p.provider)}
  </button>`;
}

// The two most useful facts, in order of urgency: what broke, what is back
// and when, then what is running low. One problem must never hide another.
// A regular quota refill doesn't imply that a blocked provider will be usable again.
function nextEvents() {
  const apps = view.providers, lines = [];
  const failed = apps.find(p => p.failure);
  if (failed) lines.push({app:failed, text:failed.name + " needs attention", glyph:"low", tone:"low"});
  const back = view.resets.find(r => r.restores && provider(r.provider)?.availability === "blocked");
  if (back) {
    const app = provider(back.provider);
    const limit = app.limits.find(l => l.resets_at === back.at);
    lines.push({app, text:`${app.name} back at ${localTime(back.at)}${limit?.countdown ? " · " + limit.countdown : ""}`, tone:"reached"});
  }
  const low = apps.flatMap(app => app.limits
    .filter(l => l.state === "live" && !l.reached && ["critical","low"].includes(l.severity))
    .map(limit => ({app,limit}))).sort((a,b) => a.limit.left - b.limit.left)[0];
  if (low) {
    const {app,limit} = low;
    const who = limit.scope.type === "account" ? app.name : limit.scope.name;
    lines.push({app, glyph:limit.severity, tone:limit.severity, text:[who + (limit.severity === "critical" ? " nearly out" : " low"),
      limit.value.replace(" left", ""), limit.countdown].filter(Boolean).join(" · ")});
  }
  // Good news takes a line only when no problem needs it.
  const noted = apps.find(p => usable(p) && noteFor(p));
  if (noted && lines.length < 2) lines.push({app:noted, glyph:"place", text:`${noted.name} is back · you left a note`});
  if (lines.length) return lines.slice(0, 2);
  const next = view.resets.find(r => {
    const app = provider(r.provider);
    return app && app.availability !== "unknown";
  });
  if (next) {
    const app = provider(next.provider);
    const limit = app.limits.find(l => l.resets_at === next.at);
    const when = limit?.countdown ? "in " + limit.countdown : next.when.split(" · ")[0];
    return [{app, text:`${app.name} resets ${when}`}];
  }
  return [{text:view.subline || "View credits & resets"}];
}

// The same answer the floating card gives: how old is what you are looking at?
function freshness(apps) {
  const times = apps.map(p => Date.parse(p.observed_at)).filter(Number.isFinite);
  return apps.some(p => p.checking) ? "Checking…"
    : apps.some(p => p.availability === "unknown" || p.failure) ? "Check status"
    : times.length ? "Updated " + shortTime.format(Math.min(...times)) : "";
}

// The header is a gauge. The tide is the average room across tracked apps.
// Each app is a boat, aground while it is blocked. The lamp is lit only when
// something needs you. Fog means readings that may no longer be true.
function scene(apps) {
  const list = ordered(apps, "provider");
  const tide = list.length ? list.reduce((sum, p) => sum + room(p), 0) / list.length / 100 : .6;
  const blocked = list.filter(p => p.availability === "blocked");
  const lit = blocked.length > 0 || list.some(p => p.limits.some(l => l.state === "live" && !l.reached && l.severity === "critical"));
  const fog = list.some(p => p.limits.some(l => l.state === "stale"));
  const step = Math.min(23, 78 / Math.max(1, list.length - 1)), size = list.length > 5 ? .8 : 1;
  const boats = list.map((p, i) => {
    const at = `translate(${(258 + i * step).toFixed(1)} 93) scale(${size})`;
    if (p.availability === "blocked") return `<g transform="${at}"><ellipse class="f" cx="0" cy="2.4" rx="11" ry="2.6" fill="var(--sc-shade)"/>
      <g transform="rotate(-13)"><path class="f" d="M-6.5-2.6h13l-2.4 3.9h-8.2z" fill="var(--sc-near)"/><path d="M.4-2.6v-11M.4-13.2l4 1.4" stroke="var(--sc-near)" stroke-width="1.1" stroke-linecap="round"/></g></g>`;
    if (p.availability === "unknown") return `<g transform="${at}" opacity=".7"><path d="M-6.5-2.4h13l-2.4 3.9h-8.2zM.4-2.4v-11M.9-12.6l5.6 8.2H.9z" stroke="var(--sc-gull)" stroke-width=".9" stroke-dasharray="1.6 1.6" stroke-linejoin="round"/></g>`;
    return `<g transform="${at}"><g class="bob"><path class="f" d="M-6.5-2.4h13l-2.4 3.9h-8.2z" fill="var(--sc-near)"/><path d="M.4-2.4v-11.4" stroke="var(--sc-near)" stroke-linecap="round"/>
      <path class="f" d="M1.1-13.2l5.8 8.6H1.1z" fill="var(--sc-foam)"/><path class="f" d="M-.5-11l-4.2 6.4h4.2z" fill="var(--sc-foam)" opacity=".8"/><path d="M-4.5 3.6h9" stroke="var(--sc-foam)" stroke-width=".8" stroke-linecap="round" opacity=".5"/></g></g>`;
  }).join("");
  const label = !list.length ? "" : fog ? "Fog: some readings are old, so this picture is not certain."
    : `Tide ${Math.round(tide * 100)}%: the average room across ${list.length === 1 ? "your app" : "your " + list.length + " apps"}. `
      + (blocked.length ? blocked.map(p => p.name).join(" and ") + (blocked.length === 1 ? " is" : " are") + " aground until a limit resets. " : "Every boat is afloat. ")
      + (lit ? "The lamp is lit because something needs you." : "The lamp is dark because nothing does.");
  return `<svg class="scene${lit ? " lit" : ""}${fog ? " fog" : ""}" viewBox="0 0 416 124" preserveAspectRatio="xMaxYMax slice" fill="none"
    ${label ? `role="img" aria-label="${esc(label)}"><title>${esc(label)}</title>` : 'aria-hidden="true">'}
    <defs>
      <linearGradient id="sc-sky" x2="0" y2="1"><stop stop-color="var(--sc-top)"/><stop offset=".55" stop-color="var(--sc-mid)"/><stop offset="1" stop-color="var(--sc-low)"/></linearGradient>
      <linearGradient id="sc-sea" x2="0" y2="1"><stop stop-color="var(--sc-sea)"/><stop offset="1" stop-color="var(--sc-deep)"/></linearGradient>
      <radialGradient id="sc-glow"><stop stop-color="var(--sc-sun)" stop-opacity=".8"/><stop offset="1" stop-color="var(--sc-sun)" stop-opacity="0"/></radialGradient>
      <linearGradient id="sc-beam"><stop stop-color="var(--sc-beam)" stop-opacity="0"/><stop offset="1" stop-color="var(--sc-beam)" stop-opacity=".62"/></linearGradient>
      <linearGradient id="sc-fog"><stop stop-color="var(--bg)" stop-opacity="0"/><stop offset=".3" stop-color="var(--bg)" stop-opacity=".9"/><stop offset=".7" stop-color="var(--bg)" stop-opacity=".9"/><stop offset="1" stop-color="var(--bg)" stop-opacity="0"/></linearGradient>
      <path id="sc-pine" d="M0 0l-2.3 6h1L-4 11h2.1l-3.6 7h4.9v4h1.2v-4h5L2.1 11H4L1.4 6h1Z"/>
    </defs>
    <path class="sky" fill="url(#sc-sky)" d="M0 0h416v112H0z"/>
    <g class="crisp">
      <circle cx="276" cy="74" r="50" fill="url(#sc-glow)" opacity=".54"/><circle class="f" cx="276" cy="74" r="13.5" fill="var(--sc-sun)"/>
      <g fill="var(--sc-star)"><circle cx="214" cy="36" r=".8"/><circle cx="254" cy="18" r=".6"/><circle cx="237" cy="58" r="1"/><circle cx="372" cy="44" r=".8"/><circle cx="401" cy="30" r=".65"/><circle cx="318" cy="36" r=".6"/><circle cx="182" cy="17" r=".75"/><path d="M265 39l.65 2.4L268 42l-2.35.65L265 45l-.6-2.35L262 42l2.4-.6Z"/></g>
      <path fill="var(--sc-cloud)" d="M197 61q12-.7 18-3t14-1q6-5 11-3t10 5l12 2zM346 50q5-1 9-3 9-6 17-2l9 2 12 2v1Z"/>
      <g stroke="var(--sc-gull)" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M0 0q3-1 5 2 1-3 5-4" transform="translate(226 42) rotate(-8)"/><path d="M0 0q3-1 5 2 1-3 5-4" transform="translate(212 51) scale(.76) rotate(12)"/></g>
    </g>
    <path class="f crisp" fill="var(--sc-far)" d="M111 90l43-8 22 1 32-8 8 2 13-4 8 4 13 1 10 4 24 3 10-4 16-1 12-6 44-2 50-14v70H111Z"/>
    <path class="f crisp" fill="var(--sc-cape)" d="M150 96l44-13 11 2 25-4 8 3 11 1 9 4 13 1 11 3 28-7 15-1 12-4 6-1 17-6 5 2 21-8 30 1v60H150Z"/>
    <g class="crisp"><path d="M243 74v36" stroke="var(--sc-foam)" stroke-width="3.2"/><path d="M243 76v4m0 4v4m0 4v4m0 4v4" stroke="var(--sc-near)" stroke-width="3.2"/><path d="M240.4 74h5.2" stroke="var(--sc-near)" stroke-width="1.4" stroke-linecap="round"/></g>
    <g transform="translate(0 ${(12 - tide * 12).toFixed(1)})">
      <path class="sea" fill="url(#sc-sea)" d="M-4 92h424v60H-4z"/>
      <path fill="var(--sc-glint)" opacity=".6" d="M250 95.5h54l-17 1h-23zM262 99h30l-12 1zM274 103h20l-13 1z"/>
      <path d="M176 98q14-2 28 0t28 0M196 106q16-2 32 0t32 0M300 111q14-2 28 0" stroke="var(--sc-foam)" stroke-width=".8" stroke-linecap="round" opacity=".4"/>
      ${boats}
    </g>
    <g class="beam"><path d="M368 56l-128-9 4 24Z" fill="url(#sc-beam)"/><circle cx="368" cy="56" r="13" fill="url(#sc-glow)"/></g>
    <g transform="translate(36 0)">
      <g fill="var(--sc-slope)"><use href="#sc-pine" transform="translate(369 68) scale(.76)"/><use href="#sc-pine" transform="translate(377 63) scale(1.12)"/></g>
      <path class="f" fill="var(--sc-slope)" d="M353 92l14-11 17-1 32-7v40h-66z"/>
      <path class="f" fill="var(--sc-paint)" d="M327.5 60h9.5l3.5 31-17 1z"/><path fill="var(--sc-shade)" d="M333 60h4l3.5 31-7 .4z"/>
      <path fill="var(--sc-stripe)" d="M326.5 67h11.3l.8 7h-13zM324.8 81h14.5l.7 5h-16z"/>
      <path fill="var(--sc-beam)" d="M328 53h8v6h-8z"/>
      <path d="M327 59v-6h10v6m-7-6v6m4-6v6m-2-13v4m-8 9h16" stroke="var(--sc-near)" stroke-width=".9"/>
      <path fill="var(--sc-near)" d="M325 59h14l-2 3h-10zm1-6 6-5 6 5z"/>
      <path class="f" fill="var(--sc-paint)" d="M341 83l6-5 6 5v9h-12Z"/><path fill="var(--sc-shade)" d="M353 83h10v9h-10Z"/><path fill="var(--sc-stripe)" d="M339 84l8-7h11l7 7h-13l-5-5-5 5z"/>
      <path class="f" fill="var(--sc-moss)" d="M290 104l14-9 9-2 3-3 12 1 3 2 17-2 18-4 8 2 15-4 19-1v40H290z"/>
      <path class="f" fill="var(--sc-slope)" d="M284 108l12-7 10-1 6-4 13-1 4-3 7 2 6-1 7 3 27-6 40-4v40H284z"/>
      <path class="f" fill="var(--sc-near)" d="M296 110l12-5 7-4 8 1 4-4 5 4 5-1 8 3 10-6 14-2 2-2 25-4 20 1v40H296Z"/>
      <g fill="var(--sc-near)"><use href="#sc-pine" transform="translate(356 80) scale(1.05)"/><use href="#sc-pine" transform="translate(366 76) scale(1.3)"/><use href="#sc-pine" transform="translate(377 70) scale(1.6)"/></g>
    </g>
    <g class="mist"><rect x="150" y="60" width="320" height="15" rx="7.5" fill="url(#sc-fog)"/><rect x="190" y="78" width="300" height="13" rx="6.5" fill="url(#sc-fog)"/><rect x="130" y="93" width="330" height="15" rx="7.5" fill="url(#sc-fog)"/></g>
  </svg>`;
}

function macSetup() {
  const apps = prefs.apps.filter(a => !extraAccount(a.id) && prefs.apps.some(b => b.tracked && brand(b.id) === a.id));
  return `<section class="mac-setup"><h2>Set up Room Left on your Mac</h2>
    <p>Install a command-line app below and run its sign-in command in Terminal. Then choose Check again.</p>
    <ul class="panel">${apps.map(a => `<li class="line">${icon(a.id)}<b>${esc(a.cli)}</b>
      <code title="Select, then press ⌘C to copy">${esc(a.sign_in)}</code></li>`).join("")}</ul>
    <footer><button class="link" data-act="settings">Manage apps</button>
      <button class="action" data-act="check">${icon("check")}Check again</button></footer>
  </section>`;
}

function overview() {
  const apps = view.providers;
  const subscription = view.higgsfield?.enabled ? `<section class="panel subscription">${higgsfieldRow()}</section>` : "";
  const checking = apps.some(p => p.checking);
  const ready = apps.filter(p => ["ready", "partial"].includes(p.availability)).length;
  const uninstalled = view.not_set_up.join(", ");
  const loading = apps.every(p => !p.observed_at && !p.failure);
  const headline = loading && !checking && prefs.interval_secs === 0 ? "Refresh to see usage"
    : loading ? "Checking apps…" : !ready ? (apps.some(p => p.availability === "unknown") ? "Status unknown" : "All limits reached")
    : ready === apps.length && ready > 1 ? `All ${ready} ready` : `${ready} of ${apps.length} ready`;
  const lines = nextEvents();
  const focus = display.focus_quotas, clock = display.reset_clock;
  const pace = apps.some(p => overviewQuotas(p).some(l => l.tick != null) && ["blocks","bars"].includes(styleOf(p)));
  return `<div class="horizon">
    ${scene(apps)}
    <header>
      ${homePage() === "overview" ? `${icon("logo")}<h1>Room Left</h1>` : `${button("back", "Go back")}<h1>All limits</h1>`}
      <button class="device-entry" data-act="devices" data-focus="devices" title="${deviceManager.available() ? "CPU usage on " + localDevice() + ", memory and storage on your devices" : "Memory and storage on your devices"}">${icon("devices")}Devices</button>
      ${button("check", onMac() ? "Refresh all (⌘R)" : "Refresh all (F5)", "check", disabled(checking))}
      ${button("mini", "Show floating widget", "mini")}
      ${button("settings", onMac() ? "Settings (⌘,)" : "Settings")}
      ${minimizeButton()}
    </header>
    ${apps.length ? `<div class="tally" aria-live="polite">${esc(headline)}</div>
      ${lines.map((next, i) => `<button class="summary ${next.tone || ""}" ${next.app ? `data-jump="${next.app.provider}"` : 'data-act="resets"'} data-focus="next-event${i || ""}"
        title="${esc(next.text)}">${icon(next.glyph || "clock")}<span>${esc(next.text)}</span>${icon("arrow")}</button>`).join("")}` : ""}
  </div>
  ${apps.length ? `<div class="columns">
      <button data-act="focus-quotas" data-focus="focus-quotas" aria-pressed="${!!focus}"
        title="${focus ? "Show all visible quotas" : "Show only the lowest live quota for each app"}">
        ${icon("focus")}${focus ? "Lowest only" : "All quotas"}</button>
      <span title="${pace ? "A vertical line marks the remaining quota at an even pace" : "Remaining quota"}">Left</span>
      <button data-act="time-mode" data-focus="time-mode" aria-pressed="${!!clock}"
        title="${clock ? "Show time until each reset" : "Show local reset times"}">${clock ? "Resets at" : "Resets in"}${icon("swap")}</button>
    </div>
    <section class="list">${ordered(apps,"provider").map(providerRow).join("")}${subscription}</section>
    ${uninstalled ? `<p class="missing">Not set up · ${esc(uninstalled)}</p>` : ""}
    <footer>
      <button class="link" data-act="resets" data-focus="resets" title="View balances, saved resets and scheduled resets">${icon("ticket")}Credits &amp; resets</button>
      <span class="fresh" title="When the oldest quota reading was taken">${esc(freshness(apps))}</span>
      <button class="link" data-act="customize" data-focus="customize" title="${customizeHint()}">${icon("sliders")}Customize</button>
    </footer>` : subscription ? `${subscription}<footer>
      <button class="link" data-act="resets" data-focus="resets">${icon("ticket")}Credits &amp; resets</button>
      <button class="link" data-act="settings">Manage apps</button>
    </footer>` : onMac() && uninstalled ? macSetup() :
    `<section class="empty"><h2>Choose apps to track</h2><p>${uninstalled ? esc("Install and sign in to a command-line app for " + uninstalled + ".") : "Turn on an app to see its quotas here."}</p>
    <button class="action" data-act="settings">Manage apps</button>
    <button class="action" data-act="check">Check again</button></section>`}`;
}

function miniQuota(p) {
  if (p.availability === "unknown") return;
  const live = p.limits.filter(l => l.state === "live" && l.left != null);
  if (p.availability === "blocked") {
    return live.find(l => l.reached && l.resets_at === p.blocked_until);
  }
  const visible = live.filter(l => !isHidden(p, l));
  const pin = visible.find(l => matches(display.tray, p, l));
  if (pin) return pin;
  // Match the phone card. A missing account week must never turn into a Fable reading.
  if (brand(p.provider) === "claude") {
    return visible.find(l => l.scope.type === "account" && l.kind === "weekly");
  }
  return visible.filter(l => !l.reached).sort((a,b) => a.left - b.left)[0];
}

function miniItem(p, showLabels) {
  const l = miniQuota(p);
  const blocked = p.availability === "blocked";
  const value = blocked ? (l?.countdown || "Limit") : l ? l.value.replace(" left", "") : "—";
  const info = blocked ? [p.name,...p.lead] : l ? [p.name, l.label, l.value, l.reset, p.status]
    : [p.name, p.status, "No visible live quota"];
  const label = esc([...info, balanceHint(p, false), creditHint(p, false),subscriptions.next(p.provider)?.label].filter(Boolean).join(" · "));
  const logo = icon(p.provider);
  const dial = display.widget_strip ? logo : `<span class="dial">${meter({left:l?.left ?? 0}, "rings")}${logo}</span>`;
  const clock = blocked && l?.countdown && !display.widget_strip ? icon("clock") : "";
  const nickname = nicknameFor(p.provider) || p.name;
  return `<button class="mini-item ${blocked ? "reached" : l?.severity || "unavailable"}" ${details(p)}
    aria-label="${label}" title="${label}">${dial}<strong>${clock || (l && !blocked ? flag(l) : "")}${esc(value)}</strong>
    ${showLabels ? `<small>${esc(nickname)}</small>` : ""}${subscriptions.stamp(p.provider,true)}</button>`;
}

// Credits have no reliable denominator. Use a plain logo and the actual
// balance, with a dated reminder independent of quota usage and resets.
function creditTile() {
  const {reading,saved,count,amount,prompt,phase} = higgsfieldReading();
  const date = subscriptions.next("higgsfield");
  const title = ["Higgsfield",amount || prompt,saved && "Saved",date?.label || "Set subscription date"].filter(Boolean).join(" · ");
  // Keep small fractional balances exact. Longer balances keep their full
  // value in the tooltip, editor and overview.
  const short = reading && count.length > 8 && reading.credits >= 1
    ? new Intl.NumberFormat("en-US",{notation:reading.credits >= 10000 ? "compact" : "standard",
      maximumFractionDigits:2}).format(reading.credits) : count;
  const value = short ? short + " cr" : prompt;
  const control = reading ? "edit-subscription" : ["signed_out","login","missing","choose_workspace"].includes(phase) ? "settings" : "resets";
  return {reading, saved, value, title, control, date};
}

function higgsfieldItem() {
  const {saved, value, title, control} = creditTile();
  const logo = icon("higgsfield");
  return `<button class="mini-item credit-tile${saved ? " saved" : ""}" data-id="higgsfield"
    data-act="${control}" data-focus="mini-higgsfield" title="${esc(title)}" aria-label="${esc(title)}">
    ${display.widget_strip ? logo : `<span class="dial">${logo}${saved ? icon("clock") : ""}</span>`}
    <strong class="${value.length > 9 ? "fine" : value.length > 7 ? "wide" : ""}">${esc(value)}</strong>
    <small>Higgsfield</small>${subscriptions.stamp("higgsfield",true)}</button>`;
}

function computerShortcut() {
  return deviceManager.available()
    ? button("mini-fleet", "Show devices widget", "devices")
    : button("mini-devices", "Show computer widget", "system");
}

const windowsWidget = () => prefs.platform === "windows";
const widgetHome = () => windowsWidget() ? (display.widget_home || (display.widget_strip ? "ai" : "everything")) : "ai";
const homeMode = () => ({devices:"fleet", everything:"board"})[widgetHome()] || widgetHome();

function miniView() {
  const apps = ordered(view.providers, "provider");
  const fleet = miniMode === "fleet", computer = fleet || miniMode === "pc";
  const tabs = `<div class="mini-switch" role="group" aria-label="Widget view">
    ${windowsWidget() ? `<button data-act="mini-overview" data-focus="mini-overview" aria-pressed="${miniMode === "overview"}">Overview</button>` : ""}
    <button data-act="mini-ai" data-focus="mini-ai" aria-pressed="${miniMode === "ai"}" ${disabled(!apps.length && !view.higgsfield?.enabled)}>AI</button>
    ${deviceManager.available() ? `<button data-act="mini-fleet" data-focus="mini-fleet" aria-pressed="${fleet}">Devices</button>`
      : `<button data-act="mini-devices" data-focus="mini-devices" aria-pressed="${miniMode === "pc"}">PC</button>`}</div>`;
  if (miniMode === "overview") return glance.widget();
  if (miniMode === "board") return board.render();
  const action = computer ? button("device-refresh",fleet ? "Refresh my devices without sharing " + (onMac() ? "(⌘R)" : "(F5)") : "Refresh this computer","check",disabled(devicePanel.busy()))
    : button("check","Refresh subscriptions","check",disabled(apps.some(p => p.checking)));
  if (computer) return `<div class="dial-card pc-card${fleet ? " fleet-card" : ""}">
    <header>${grip()}${tabs}<span class="muted">${devicePanel.readingTime(true)}</span>${action}
      ${button("devices","Open Devices","expand")}${minimizeButton()}${hideButton()}</header>
    ${fleet ? devicePanel.fleet() : devicePanel.mini()}</div>`;
  const strip = display.widget_strip;
  const named = apps.some(p => nicknameFor(p.provider));
  const credits = !!view.higgsfield?.enabled;
  const count = apps.length + Number(credits);
  const dated = apps.some(p => prefs.subscriptions?.[p.provider]) || (credits && !!prefs.subscriptions?.higgsfield);
  const items = apps.map(p => miniItem(p, !strip || named || dated)).join("") + (credits ? higgsfieldItem() : "");
  const columns = Math.ceil(count / 2);
  const calendar = `<button class="dates-button" data-act="subscription-dates" data-focus="subscription-dates"
    title="Subscription dates" aria-label="Subscription dates">${icon("calendar")}Dates</button>`;
  const actions = button("toggle-strip", strip ? "Show quota card" : "Show slim strip", strip ? "rings" : "slim")
    + button("expand", "Open overview") + minimizeButton() + hideButton();
  if (strip && count) {
    const rows = count > 4 || (count === 4 && (credits || dated)), crowded = count > 6 && (credits || dated);
    return `<div class="strip${rows ? " two-rows" : ""}${dated ? " dated" : ""}${crowded ? " crowded" : ""}">${grip()}
      <div class="strip-items" style="--columns:${crowded ? 3 : rows ? columns : count}">${items}</div>
      ${action}${computerShortcut()}${actions}</div>`;
  }
  const status = freshness(apps);
  const compactStatus = status === "Check status" ? "Review" : status.replace(/^Updated /,"");
  const stacked = count > 6 && (credits || dated);
  return `<div class="dial-card ai-card${dated ? " dated" : ""}${stacked ? " stacked" : ""}">
    <header>${grip()}${tabs}<span class="muted" title="${esc(status)}">${esc(compactStatus)}</span>${calendar}${action}${actions}</header>
    <div class="dials${stacked ? " grid" : count > 6 ? " two-rows" : ""}${count === 6 ? " six" : ""}" style="--columns:${columns}">${items}</div>
  </div>`;
}

function widgetApi() {
  if (!prefs.console_balance || !provider("claude") || display.claude_widget === "off") return "";
  const {credit, promo, saved, hint} = consoleReading();
  const promotional = display.claude_widget === "promotional";
  const value = compactUsd(promotional ? promo : credit);
  const label = esc("Open Claude API credits · " + hint);
  return `<button class="widget-api${saved ? " saved" : ""}" data-act="open-api" data-focus="open-api"
      aria-label="${label}" title="${label}">
    <span>${icon("claude")}${promotional ? "Promo" : "API credits"}${saved ? icon("clock") : ""}</span>
    <strong>${esc(value)}</strong>
  </button>`;
}

function widgetView() {
  const balanceId = display.widget_balance;
  const pin = balanceId ? null : display.tray;
  // A pinned figure keeps its place. Otherwise the button is the shelf itself.
  if (!balanceId && !pin && homePage() === "glance" && view.providers.length) return glance.pill();
  const id = balanceId || pin?.provider;
  const apps = ordered(view.providers, "provider");
  const brands = [...new Set(apps.map(p => brand(p.provider)))];
  const marks = id ? icon(id) : brands.map(icon).join("") || icon("logo");
  const nickname = id && nicknameFor(id);
  const app = id && provider(id);
  const limit = pin && app?.limits.find(l => matches(pin, app, l) && l.state === "live");
  const value = balanceId ? app?.balance?.value ?? "—" : pin ? limit?.value ?? "—" : view.tally || "Set up";
  const info = balanceId ? [app?.name || balanceId, !app?.balance && "Pinned balance unavailable"]
    : pin ? [app?.name || pin.provider, limit?.label, limit?.value || "Pinned quota unavailable", limit?.reset]
      : [view.tally || view.headline, apps.map(p => p.name).join(", "), view.subline];
  const tracked = id ? [app] : apps;
  const count = tracked.reduce((sum, p) => sum + (currentCredits(p)?.count || 0), 0);
  const badge = count ? `<span class="widget-credits" aria-hidden="true">${icon("ticket")}${count > 9 ? "9+" : count}</span>` : "";
  const credits = tracked.flatMap(p => [balanceHint(p, !id), creditHint(p, !id)]);
  const label = esc(["Open Room Left", ...info, ...credits].filter(Boolean).join(" · "));
  return `<div class="widget">${grip()}
    <button class="restore ${nickname ? "named-pin" : ""} ${balanceId ? "balance-pin" : limit?.severity || ""}" data-act="restore" data-focus="restore"
      aria-label="${label}" title="${label}"><span class="widget-logos">${marks}${nickname ? `<span>${esc(nickname)}</span>` : balanceId ? esc(app?.balance?.unit || "balance") : ""}</span>
      <span class="widget-reading"><strong>${esc(value)}</strong>${badge}</span></button>
    ${widgetApi()}${computerShortcut()}${hideButton()}</div>`;
}

function pinButton(p, l) {
  const pinned = matches(display.tray, p, l);
  const label = pinned ? "Show app availability instead"
    : onMac() ? "Show this percentage in the menu bar and widget" : "Show this percentage in the tray and widget";
  return `<button class="icon" data-pin="${esc(l.id)}" data-provider="${p.provider}" data-focus="pin-${p.provider}-${esc(l.id)}"
    title="${label}" aria-label="${label} · ${esc(l.label)}" aria-pressed="${pinned}">${icon("pin")}</button>`;
}

function detail(p) {
  const checked = p.checking ? "Checking…" : p.availability === "ready" ? "Checked " + p.status : p.status;
  const login = needsLogin(p.provider) || signingIn === p.provider;
  const trouble = login ? `<section class="panel trouble">
    <h2>${signingIn === p.provider ? "Continue in your browser" : "Sign in to " + esc(loginName(p.provider))}</h2>
    <p>${esc(signInErrors.get(p.provider) || loginHint(p.provider))}</p>
    ${signInButton(p.provider)}</section>`
    : p.failure ? `<div class="panel trouble"><h2>${esc(p.failure.title)}</h2><p>${esc(p.failure.hint)}</p>
    <button class="action" data-act="check-one" data-focus="retry" ${disabled(p.checking)}>Check again</button></div>` : "";
  const lead = p.lead.length ? `<div class="notice">${p.lead.slice(0, 2).map(esc).join(" · ")}</div>` : "";
  // Running out before the reset is the one forecast worth a line of its own.
  const early = l => outlookFor(l)?.out_first ? outlookFor(l).text : "";
  const limits = p.limits.map(l => `<div class="limit ${l.state} ${waiting(l) ? "reached" : l.severity || ""}">
      <div class="line"><b>${esc(l.label)}</b><strong>${flag(l)}${esc(l.value)}</strong>${pinButton(p,l)}</div>
      ${waiting(l) ? waitMeter(l, "bars", 48) : meter(l, styleOf(p) === "blocks" ? "blocks" : "bars")}
      <p>${esc(l.reset)}</p>
      ${early(l) ? `<p class="outlook">${esc(early(l))}</p>` : l.pace ? `<p>${esc(l.pace)}</p>` : ""}
      ${l.budget ? `<p class="budget">${esc(l.budget)}</p>` : ""}
    </div>`).join("");
  const facts = p.facts.map(f => `<div class="fact"><div class="line"><b>${esc(f.label)}</b><b>${esc(f.value)}</b></div>
    ${f.lines.map(line => `<p>${esc(line)}</p>`).join("")}</div>`).join("");
  return heading(`${icon(p.provider)}<span>${esc(p.name)} <small>${esc(p.plan)}</small></span>`, accountStatus(p) || checked,
      button("accounts", "Manage " + providerName(p.provider) + " accounts")
      + button("check-one", "Check " + p.name + (onMac() ? " now (⌘R)" : " now"),"check",disabled(p.checking || login)))
    + trouble + lead + subscriptions.link(p.provider) + waysPanel(p) + placePanel(p) + (limits ? `<section class="panel">${limits}</section>` : "")
    + balancePanel(p) + spendPanel(p) + creditPanel(p) + (p.provider === "claude" ? claudeConsole() : "")
    + (facts ? `<section class="panel">${facts}</section>` : "") + chartCard(p) + activity(p);
}

// Being stopped is a loss of control. Listing what can be done, and what each
// costs, gives it back. Room Left never spends a credit itself.
function waysPanel(p) {
  if (p.availability !== "blocked") return "";
  const limit = p.limits.find(l => waiting(l) && l.resets_at === p.blocked_until);
  const other = alternative(p), credits = currentCredits(p);
  const row = (glyph, title, note, cost, attrs = "") => `<${attrs ? "button" : "div"} class="line way-row" ${attrs}>
    <span class="way-icon">${icon(glyph)}</span><span><b>${esc(title)}</b><small>${esc(note)}</small></span><em>${esc(cost)}</em></${attrs ? "button" : "div"}>`;
  const rows = [
    limit?.resets_at ? row("clock", "Wait", "It refills by itself at " + localTime(limit.resets_at), [limit.countdown, "free"].filter(Boolean).join(" · ")) : "",
    other ? row(other.app.provider, "Switch to " + other.app.name, Math.floor(other.left) + "% of its tightest limit is left", "now · free",
      `data-open="${other.app.provider}" data-focus="switch-${other.app.provider}"`) : "",
    credits?.count ? row("ticket", "Use a reset credit", p.lead[2] || "Spend it in " + providerName(p.provider) + ". Room Left never does it for you.",
      "now · 1 of " + credits.count) : "",
  ].join("");
  return rows ? `<section class="panel ways-panel" aria-label="Ways forward"><h2>Ways forward</h2>${rows}</section>` : "";
}

// An unfinished job keeps nagging until it has a place to resume. One line,
// handed back when the limit lifts, lets a person leave instead of watching.
function placePanel(p) {
  const note = noteFor(p), blocked = p.availability === "blocked";
  const editing = noteDraft?.id === p.provider;
  if (!note && !blocked && !editing) return "";
  if (editing || !note) return `<section class="panel hold-panel" aria-label="Hold my place">
    <label for="place-note"><b>Hold my place</b>
      <small>One line about what you were doing. You get it back the moment ${esc(p.name)} is.</small></label>
    <div class="line"><input id="place-note" data-focus="place-note" type="text" maxlength="140" autocomplete="off"
        value="${esc(editing ? noteDraft.value : "")}" placeholder="What were you in the middle of?">
      ${note ? '<button class="link" data-act="cancel-note" data-focus="cancel-note">Cancel</button>' : ""}
      <button class="action" data-act="save-note" data-focus="save-note">${icon("place")}Hold</button></div>
  </section>`;
  const back = usable(p), title = back ? "You were here" : "Holding your place";
  const status = "Written " + localTime(note.saved_at) + (back
    ? (note.returned_at ? ` · ${p.name} came back ${localTime(note.returned_at)}` : "")
    : blocked ? ` · returned when ${p.name} is back` : " · waiting for a fresh reading");
  return `<section class="panel hold-panel ${back ? "back" : "held"}" aria-label="${title}">
    <div class="line">${icon("place")}<h2>${title}</h2></div>
    <p class="note">${esc(note.text)}</p>
    <div class="line place-actions"><small>${esc(status)}</small>
      ${back ? `<button class="link" data-act="copy-note" data-focus="copy-note">${noteCopied ? "Copied" : "Copy"}</button>
          <button class="action" data-act="clear-note" data-focus="clear-note">Done</button>`
        : `<button class="link" data-act="edit-note" data-focus="edit-note">Edit</button>
          <button class="link" data-act="clear-note" data-focus="clear-note">Clear</button>`}
    </div>
  </section>`;
}

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const area = Object.assign(document.createElement("textarea"), {value:text});
    document.body.append(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  }
}

function saveNote(text) {
  return invoke("set_note", {provider:current, text}).then(() => {
    noteDraft = null;
    noteCopied = false;
    return refresh();
  });
}

// Money beyond the plan sits on its own shelf, apart from percentages and credits.
function spendPanel(p) {
  if (!p.spend?.length) return "";
  return `<section class="panel spend-panel" aria-label="Beyond the plan">${p.spend.map(s =>
    `<div class="fact${s.notable ? " notable" : ""}"><div class="line">${icon("coins")}<b>${esc(s.label)}</b><strong>${esc(s.value)}</strong></div>
      ${s.lines.map(line => `<p>${esc(line)}</p>`).join("")}</div>`).join("")}</section>`;
}

function chartCard(p) {
  const limits = p.limits.filter(l => l.state !== "expired" && l.resets_at &&
    historyData.some(s => s.limit === l.id && Date.parse(s.end) === Date.parse(l.resets_at)));
  if (!limits.length) return "";
  const active = limits.find(l => l.id === charted) || limits.reduce((a,b) => a.left <= b.left ? a : b);
  const series = historyData.find(s => s.limit === active.id);
  const heading = outlookFor(active);
  const choices = limits.map(l => `<option value="${esc(l.id)}" ${selected(l === active)}>${esc(l.label)}</option>`).join("");
  return `<section class="panel chart-panel">
    <div class="line"><h2>History</h2><select id="chart" data-focus="chart" aria-label="Chart quota">${choices}</select></div>
    ${series.points.length < 2 ? '<p>History appears after two readings in this window.</p>' :
      chart(series, heading, Date.parse(p.observed_at))
      + `<div class="legend"><span>Quota left</span><span>Even pace</span>${heading ? "<span>Where it is heading</span>" : ""}</div>`
      + (heading ? `<p class="outlook">${esc(heading.text)}</p>` : "")}
  </section>`;
}

// A forecast comes from recorded history, and only for a reading that is live.
// It is a range between two paces, so it is drawn as a wedge and never as a line.
function outlookFor(l) {
  if (l.state !== "live" || l.reached || !l.resets_at) return null;
  return historyData.find(s => s.limit === l.id && Date.parse(s.end) === Date.parse(l.resets_at))?.outlook || null;
}

function chart(series, heading, seen) {
  const start = Date.parse(series.start), end = Date.parse(series.end);
  const x = t => 34 + 316 * (t - start) / (end - start);
  const y = left => 106 - 0.94 * left;
  const stamp = new Intl.DateTimeFormat(undefined, {
    month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23"
  });
  const guides = [100, 50, 0].map(v =>
    `<path class="guide" d="M34 ${y(v)}H350"/><text x="29" y="${y(v)+4}" text-anchor="end">${v}%</text>`).join("");
  const coords = series.points.map(p => [x(Date.parse(p.at)).toFixed(1), y(p.left).toFixed(1)]);
  // Only changes are recorded. Up to the newest reading the line is level.
  const tail = series.points.at(-1);
  if (seen > Date.parse(tail.at) && seen < end) coords.push([x(seen).toFixed(1), y(tail.left).toFixed(1)]);
  const last = coords.at(-1);
  let cone = "";
  if (heading) {
    const reach = (out, left) => (out ? [x(Date.parse(out)), 106] : [350, y(left)]).map(n => n.toFixed(1));
    const fast = reach(heading.out_first, heading.low), slow = reach(heading.out_last, heading.high);
    const corner = heading.out_first && !heading.out_last ? ["350,106"] : [];
    cone = `<polygon class="cone" points="${[last, fast, ...corner, slow].join(" ")}"/>
      <path class="reach" d="M${last}L${fast}M${last}L${slow}"/>`;
  }
  const label = `Quota left from ${Math.floor(series.points[0].left)}% to ${Math.floor(tail.left)}% during recorded checks`
    + (heading ? ". " + heading.text : "");
  return `<svg class="chart" viewBox="0 0 358 134" role="img" aria-label="${esc(label)}">
    ${guides}<path class="even" d="M34 12L350 106"/>
    <polygon class="area" points="${coords[0][0]},106 ${coords.join(" ")} ${last[0]},106"/>
    ${cone}<polyline class="burn" points="${coords.join(" ")}"/>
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
    <button class="line" data-act="fold" data-focus="fold" aria-expanded="${activityOpen}"><b>Activity on ${localDevice()}</b>${icon("next")}</button>
    ${activityOpen ? `<div><div class="line">${esc(counts)}<select aria-label="Activity period" data-focus="period" id="period">
    ${p.activity.map((a,i) => `<option value="${i}" ${selected(i === period)}>${esc(a.label)}</option>`).join("")}</select></div>
    <ul>${stats}${tops}</ul><p>${esc(p.activity_note)}</p></div>` : ""}</section>`;
}

// Everything that refills or lapses in the next day, on one line. The first
// hours get the most room, because that is where the decisions are.
function dayAhead() {
  const now = Date.parse(view.now), events = [];
  const soon = at => at > now && at - now <= 86400000;
  for (const r of view.resets) {
    if (soon(Date.parse(r.at))) events.push({at:Date.parse(r.at), provider:r.provider, restores:r.restores,
      text:r.what + (r.restores ? " · access returns" : " · refills")});
  }
  for (const p of view.providers) {
    const c = currentCredits(p);
    const dated = c?.grants ? c.grants.map(g => ({at:g.expires_at, count:g.count})) : c?.expiries || [];
    for (const e of dated) {
      if (soon(Date.parse(e.at))) events.push({at:Date.parse(e.at), provider:p.provider, lapse:true,
        text:`${p.name} · ${e.count} reset ${e.count === 1 ? "credit lapses" : "credits lapse"}`});
    }
  }
  return events.sort((a, b) => a.at - b.at);
}

function runway() {
  if (!view.providers.length) return "";
  const now = Date.parse(view.now), events = dayAhead();
  const place = minutes => Math.sqrt(minutes / 1440) * 100;
  const away = at => {
    const minutes = Math.max(1, Math.round((at - now) / 60000));
    return minutes >= 60 ? Math.floor(minutes / 60) + "h " + String(minutes % 60).padStart(2, "0") + "m" : minutes + "m";
  };
  // Stops closer than a marker's width go on separate rows. With three rows
  // taken, a stop joins the one before it, which then counts what it carries.
  const rows = [], drawn = [];
  for (const e of events) {
    const left = place((e.at - now) / 60000);
    let row = rows.findIndex(edge => left - edge >= 7.5);
    if (row < 0 && rows.length < 3) row = rows.length;
    if (row < 0) { drawn.at(-1).more.push(e); continue; }
    rows[row] = left;
    drawn.push({...e, left, row, more:[]});
  }
  const stops = drawn.map(e => {
    const label = [e, ...e.more].map(each => `${each.text} · ${localTime(each.at)} · in ${away(each.at)}`).join("\n");
    return `<button class="stop${e.restores ? " restores" : ""}${e.lapse ? " lapse" : ""}" style="left:${e.left.toFixed(2)}%;--row:${e.row}"
      data-open="${e.provider}" data-focus="stop-${e.provider}-${e.at}" title="${esc(label)}" aria-label="${esc(label)}">${icon(e.lapse ? "ticket" : e.provider)}${
      e.more.length ? `<b>+${e.more.length}</b>` : ""}</button>`;
  }).join("");
  const ticks = [[0, "now"], [60, "1h"], [180, "3h"], [360, "6h"], [720, "12h"], [1440, "24h"]].map(([minutes, name]) =>
    `<i style="left:${place(minutes).toFixed(2)}%"><span>${name}</span></i>`).join("");
  const first = events[0];
  return `<section class="panel runway" aria-label="Next 24 hours">
    <h2>Next 24 hours</h2>
    <div class="day" style="--rows:${Math.max(1, rows.length)}">${stops}<div class="axis" aria-hidden="true">${ticks}</div></div>
    <p>${first ? esc(`First · ${first.text} at ${localTime(first.at)}, in ${away(first.at)}`) : "Nothing refills or lapses in the next 24 hours."}</p>
  </section>`;
}

function resets() {
  const apps = ordered(view.providers, "provider");
  const balances = apps.filter(p => p.balance || (p.provider === "claude" && prefs.console_balance));
  const subscription = higgsfieldRow();
  const funds = balances.length || subscription ? `<section class="panel"><h2>Balances</h2>
    ${balances.map(p => p.provider === "claude" && prefs.console_balance ? apiRow() : `<button class="line reset-row balance-row" data-open="${p.provider}" data-focus="funds-${p.provider}">
      ${icon(p.provider)}<span><b>${esc(p.name)}</b><small>${esc(p.balance.label)}</small></span>
      <strong>${esc(p.balance.exact)}</strong>${icon("next")}
    </button>`).join("")}${subscription}</section>` : "";
  const spares = apps.filter(p => p.reset_credits);
  const credits = spares.length ? `<section class="panel"><h2>Reset credits</h2>
    ${spares.map(p => `<button class="reset-row credits" ${details(p)}>
      <span class="line">${icon(p.provider)}<b>${esc(p.name)}</b><b>${p.reset_credits.count} available</b>${icon("next")}</span>
      ${creditSchedule(p.reset_credits)}
    </button>`).join("")}</section>` : "";
  function group(restores, title) {
    const entries = view.resets.filter(r => r.restores === restores);
    if (!entries.length) return "";
    return `<section class="panel"><h2>${title}</h2>${entries.map(r =>
      `<button class="line reset-row" data-open="${r.provider}" data-focus="reset-${r.provider}-${esc(r.at)}">
        ${icon(r.provider)}<span><b>${esc(r.what)}</b><small>${esc(r.when)}</small></span>${icon("next")}</button>`).join("")}</section>`;
  }
  return heading("Credits &amp; resets", "Expiry and reset times are local",button("subscription-dates","Subscription dates","calendar"))
    + runway() + funds + (provider("claude") ? claudeConsole() + claudeResets() : "") + credits
    + group(true, "Restores access") + group(false, "Quota resets")
    + (view.resets.length ? "" : '<div class="empty">No automatic resets confirmed.</div>');
}

// The default session belongs to the user's CLI. Each additional
// subscription signs in using a separate profile managed by Room Left.
let accountEditor = null, signingIn = null, accountFrom = null, accountProvider = null;
const signInErrors = new Map();
const loginName = id => brand(id) === "codex" ? "ChatGPT" : providerName(id);
const loginHint = id => appInfo(id).installed
  ? `Choose your other ${loginName(id)} account in the browser. Your default login stays separate.`
  : `Install ${appInfo(id).cli} to sign in.`;
const needsLogin = id => extraAccount(id) && (appInfo(id)?.signed_in === false ||
  signInErrors.has(id) || provider(id)?.failure?.title.startsWith("Sign in"));

function accountStatus(p) {
  if (!extraAccount(p.provider)) return "";
  if (signingIn === p.provider) return "Signing in…";
  if (needsLogin(p.provider)) return "Sign in";
  return !p.checking && !p.failure && !p.observed_at ? "Refresh for usage" : "";
}

function signInButton(id) {
  return `<button class="action" data-act="login-account" data-provider="${id}" data-focus="login-${id}"
    ${disabled(signingIn || !appInfo(id)?.installed)}>${signingIn === id ? "Signing in…" : signInErrors.has(id) ? "Retry sign-in" : "Sign in"}</button>`;
}

function accountForm() {
  const {id, value, error, remove} = accountEditor;
  const cancel = `<button class="link" data-act="cancel-account" data-focus="cancel-account">Cancel</button>`;
  if (remove) return `<div class="account-editor">
    <h2>Remove ${esc(appInfo(id).name)}?</h2>
    <p>This removes its Room Left login on ${localDevice()}. Your subscription and phone stay active.</p>
    <div class="line">${cancel}<button class="action remove" data-act="confirm-remove" data-focus="confirm-remove">Remove account</button></div>
  </div>`;
  return `<div class="account-editor">
    <label for="account-name">${id ? "Rename account" : "Account nickname"}</label>
    <input id="account-name" data-focus="account-name" type="text" value="${esc(value)}"
      maxlength="24" placeholder="${id === accountProvider ? "Default" : "Work"}" autocomplete="off" spellcheck="false"
      aria-describedby="account-help" aria-invalid="${!!error}">
    <p id="account-help" ${error ? 'role="alert"' : ""}>${esc(error || (id === accountProvider
      ? "Leave blank to restore the default name." : id ? "Use a name you’ll recognize on your widget."
      : loginHint(accountProvider)))}</p>
    <div class="line">${cancel}
      <button class="action primary" data-act="save-account" data-focus="save-account">${id ? "Save" : "Add &amp; sign in"}</button>
    </div>
  </div>`;
}

function accountCard(a) {
  if (accountEditor?.id === a.id) return `<section class="panel">${accountForm()}</section>`;
  const extra = extraAccount(a.id), pending = signingIn === a.id;
  const reading = provider(a.id);
  const problem = signInErrors.get(a.id);
  const state = !a.installed ? loginHint(a.id) : pending ? "Continue in your browser"
    : problem || (needsLogin(a.id) ? "Sign-in required"
      : !a.tracked ? "Tracking off" : reading?.checking ? "Checking…"
      : [reading?.plan, reading?.status].filter(Boolean).join(" · ") || (extra ? "Signed in" : "Default CLI login"));
  const name = nicknameFor(a.id) || (extra ? a.name : "Default");
  return `<section class="panel account" data-account="${a.id}">
    <div class="line">${icon(a.id)}
      <span><b>${esc(name)}</b><small role="${problem ? "alert" : "status"}">${esc(state)}</small></span>
      ${extra && (needsLogin(a.id) || pending) ? signInButton(a.id)
        : a.tracked && a.installed ? `<button class="action" data-act="refresh-account" data-provider="${a.id}"
          data-focus="refresh-${a.id}" ${disabled(reading?.checking)}>Refresh</button>` : ""}
    </div>
    <div class="line account-controls"><small>${extra ? "Room Left login" : "Default login"}</small>
      <button class="link" data-act="rename-account" data-provider="${a.id}" data-focus="rename-${a.id}" ${disabled(pending)}>Rename</button>
      ${extra ? `<button class="link remove" data-act="remove-account" data-provider="${a.id}"
        data-focus="remove-${a.id}" ${disabled(pending || reading?.checking)}>Remove</button>` : ""}
    </div></section>`;
}

function accounts() {
  const extras = prefs.apps.filter(a => extraAccount(a.id)).length;
  const phone = `<p class="hint">Your phone reads accounts from its sync server. Sign in there separately and use the same nicknames.</p>`;
  if (!accountProvider) {
    const rows = prefs.apps.filter(a => !extraAccount(a.id)).map(a => {
      const group = accountsFor(a.id);
      const names = group.map(account => nicknameFor(account.id) || "Default").join(" · ");
      const status = !a.installed ? a.cli + " not installed" : group.length > 1 || a.label ? names : a.cli;
      return `<button class="setting" data-act="manage-provider" data-provider="${a.id}" data-focus="provider-${a.id}">
        ${icon(a.id)}<span><b>${esc(providerName(a.id))}</b><small title="${esc(status)}">${esc(status)}</small></span>
        <span class="account-count">${group.length} ${group.length === 1 ? "account" : "accounts"}</span>${icon("next")}</button>`;
    }).join("");
    return heading("Accounts", `${extras} of 4 extra accounts on ${localDevice()}`)
      + `<section class="panel provider-list">${rows}</section>` + phone;
  }
  const apps = accountsFor(accountProvider);
  const primary = appInfo(accountProvider);
  const note = accountProvider === "antigravity" ? "Use agy 1.5.16 or newer to keep logins separate."
    : accountProvider === "claude" ? "Claude Console credits and saved limit resets appear on the default account only." : "";
  return heading(`${icon(accountProvider)} ${esc(providerName(accountProvider))} accounts`, primary.cli + " on " + localDevice())
    + apps.map(accountCard).join("")
    + (accountEditor?.id === "" ? `<section class="panel">${accountForm()}</section>`
      : extras < 4 ? `<button class="add-account" data-act="add-account" data-focus="add-account"
          ${disabled(signingIn || !primary.installed)}>${icon("plus")}Add account</button>`
      : `<p class="hint">All four extra accounts are in use. Remove one to add another.</p>`)
    + (note ? `<p class="hint">${note}</p>` : "") + phone;
}

function editAccount(id = "", remove = false) {
  accountEditor = {id, value:appInfo(id)?.label || "", remove};
  render();
  const field = root.querySelector("#account-name");
  field?.select();
  (field || root.querySelector("[data-act=cancel-account]"))?.focus();
}

async function updateAccounts() {
  prefs = await invoke("get_preferences");
  display = prefs.display;
  historyKey = "";
  await refresh();
}

// Signing in can take minutes. Keep navigation, settings and other checks usable.
async function signIn(id) {
  if (signingIn || !extraAccount(id)) return;
  signingIn = id;
  signInErrors.delete(id);
  render();
  try {
    await invoke("login_account", {provider:id});
    const next = await invoke("get_preferences");
    const app = appInfo(id);
    if (app) app.signed_in = next.apps.find(a => a.id === id)?.signed_in;
  } catch (error) {
    signInErrors.set(id, String(error));
  } finally {
    signingIn = null;
    await refresh();
  }
}

async function saveAccount() {
  const {id, value} = accountEditor;
  const label = value.trim();
  if ((!label && id !== accountProvider) || (label && !/[a-z0-9]/i.test(label)) || /[^a-z0-9 ._-]/i.test(label)) {
    accountEditor.error = "Use 1–24 letters, digits, spaces, periods, hyphens or underscores.";
  } else if ((id !== accountProvider && label.toLowerCase() === "default") || accountsFor(accountProvider).some(a => a.id !== id &&
    (a.label || "Default").toLowerCase() === (label || "Default").toLowerCase())) {
    accountEditor.error = "Choose a different name for this account.";
  } else {
    if (id) await invoke("rename_account", {provider:id, label});
    const created = !id && await invoke("add_account", {provider:accountProvider,label});
    accountEditor = null;
    await updateAccounts();
    if (created) signIn(created).catch(report);
    return;
  }
  render();
  root.querySelector("#account-name")?.focus();
}

async function removeAccount() {
  const id = accountEditor?.id;
  if (!extraAccount(id) || !accountEditor.remove || signingIn === id) return;
  await invoke("remove_account", {provider:id});
  signInErrors.delete(id);
  accountEditor = null;
  await updateAccounts();
}

// Hearing that a limit was reached, and that it is back, is on unless turned off.
const alertChoice = () => display.alerts_off ? "off" : String(display.alerts || "limits");

function settings() {
  const alertHint = onMac()
    ? "Allow Room Left in System Settings → Notifications. Higher thresholds also warn at 10%."
    : "A limit reached, and the moment it is back. Add a warning at a level you choose and at 10% left. Requires the installed Windows app.";
  return heading("Settings") + `<section class="panel refresh-settings">
    <h2>Refresh</h2>
    <label class="setting"><span><b>AI subscriptions</b><small>${prefs.interval_secs === 0
      ? onMac() ? "Press ⌘R to check quotas." : "Press F5 to check quotas. Use Sync for Claude API credits."
      : "Check on a schedule, even in the tray."}</small></span>
      <select id="interval" data-focus="interval" aria-label="Refresh subscriptions">
      <option value="0" ${selected(prefs.interval_secs===0)}>Manual</option>
      ${[2,5,15].map(n => `<option value="${n*60}" ${selected(prefs.interval_secs===n*60)}>Every ${n} minutes</option>`).join("")}
    </select></label>
    <label class="setting"><span><b>Auto-refresh Devices</b>
      <small>${prefs.devices_auto ? "Local checks every 5s while visible. Peers every 10s. Sharing, if enabled, runs every 15s in the background."
        : "Manual. Use Refresh in the Devices dashboard or widget."}</small></span>
      <input type="checkbox" role="switch" id="devices-auto" data-focus="devices-auto" ${checked(prefs.devices_auto)}></label>
    <button class="setting" data-act="devices" data-focus="devices"><span><b>Devices</b>
      <small>${deviceManager.available() ? "CPU, memory, storage and device names" : "Memory, storage and Tailscale sharing"}</small></span>${icon("next")}</button>
  </section>
  <section class="panel appearance">
    <h2>Appearance</h2>
    <div class="switcher" role="group" aria-label="Theme">
      ${Object.entries(themes).map(([key, label]) =>
        `<button data-theme-choice="${key}" data-focus="theme-${key}" aria-pressed="${display.theme === key}">${icon(key)}${label}</button>`
      ).join("")}
    </div>
    <div class="palettes" role="group" aria-label="Palette">
      ${Object.entries(palettes).map(([key, name]) =>
        `<button data-palette-choice="${key}" data-swatch="${key}" data-focus="palette-${key}" aria-pressed="${paletteNow() === key}"><i></i>${name}</button>`
      ).join("")}
    </div>
    <label class="setting"><span>Separate palette for light mode<small>${display.palette_light
      ? "Choosing for " + (isDark() ? "dark" : "light") + " mode now" : "One palette for light and dark"}</small></span>
      <input type="checkbox" role="switch" id="split-palette" data-focus="split-palette" ${checked(!!display.palette_light)}></label>
    <label class="setting"><span>Glass background${solidQuery.matches ? "<small>Using a solid background for accessibility.</small>" : ""}</span>
      <input type="checkbox" role="switch" id="glass" data-focus="glass" ${checked(!display.solid && !solidQuery.matches)} ${disabled(solidQuery.matches)}></label>
    <label class="setting">Opens to<select id="home" data-focus="home">
      <option value="glance" ${selected(homePage() === "glance")}>Glance</option>
      <option value="limits" ${selected(homePage() === "overview")}>All limits</option>
    </select></label>
    <label class="setting">Floating widget<select id="widget-layout" data-focus="widget-layout">
      ${windowsWidget() ? `<option value="everything" ${selected(widgetHome() === "everything")}>Everything</option>
        <option value="overview" ${selected(widgetHome() === "overview")}>Glance</option>` : ""}
      <option value="card" ${selected(widgetHome() === "ai" && !display.widget_strip)}>Quota card</option>
      <option value="strip" ${selected(widgetHome() === "ai" && display.widget_strip)}>Slim strip</option>
      ${windowsWidget() ? `<option value="devices" ${selected(widgetHome() === "devices")}>Devices</option>` : ""}
    </select></label>
    <button class="setting" data-act="customize" data-focus="customize"><span><b>Customize quotas</b>
      <small>${customizeHint()}</small></span>${icon("next")}</button>
  </section>
  <section class="panel"><h2 class="line tracked-heading">Apps to track
    <button class="link" data-act="accounts" data-focus="accounts">Accounts ${icon("next")}</button></h2>
    <button class="setting" data-act="subscription-dates" data-focus="subscription-dates">${icon("calendar")}
      <span><b>Subscription dates</b><small>Monthly renewals and end dates</small></span>${icon("next")}</button>
    ${ordered(prefs.apps,"id").map(a => `<label class="setting">${icon(a.id)}<span><b>${esc(a.name)}</b>
      <small>${esc(a.cli)}${a.installed ? "" : " · Not installed"}</small></span>
      <input type="checkbox" role="switch" data-app="${a.id}" data-focus="app-${a.id}" ${checked(a.tracked)}></label>`).join("")}
    ${higgsfieldRow()}
  </section>
  <section class="panel">
    <label class="setting"><span>Quota alerts<small>${alertHint}</small></span>
      <select id="alerts" data-focus="alerts">${[["off","Off"],["limits","Reached and back"],[10,"Also at 10% left"],[20,"Also at 20% left"],[30,"Also at 30% left"]].map(([value, label]) =>
        `<option value="${value}" ${selected(String(value) === alertChoice())}>${label}</option>`).join("")}</select></label>
    <label class="setting">${onMac() ? "Open at login" : "Start with Windows"}<input type="checkbox" role="switch" id="autostart" data-focus="autostart" ${checked(prefs.autostart)}></label>
  </section>
  <footer><span>Room Left ${esc(prefs.version)} · GPL-3.0</span><button class="link" data-act="quit" data-focus="quit">Quit Room Left</button></footer>`;
}

function customize() {
  const pin = display.tray;
  const balanceName = prefs.apps.find(a => a.id === display.widget_balance)?.name;
  const apps = ordered(view.providers,"provider");
  const pinned = pin && provider(pin.provider)?.limits.find(l => matches(pin,provider(pin.provider),l));
  return heading("Customize quotas") + switcher() + `<section class="panel">
    <div class="setting"><span><b>${onMac() ? "Menu bar" : "Tray"}${balanceName ? "" : " and widget"}</b><small>${pin ?
      esc((prefs.apps.find(a => a.id === pin.provider)?.name || "") + " · " + (pinned?.label || "Quota unavailable")) :
      "Shows how many apps are ready. Pin a quota to show its percentage."}</small></span>
    ${pin ? '<button class="action" data-act="unpin" data-focus="unpin">Unpin</button>' : ""}</div>
    ${balanceName ? `<div class="setting"><span><b>Widget</b><small>${esc(balanceName)} · Credit balance</small></span>
      <button class="action" data-balance="${display.widget_balance}" data-focus="unpin-balance">Unpin</button></div>` : ""}
  </section>
  <p class="hint">Choose what appears in the overview and mini view. All limits still count toward availability.</p>
  ${apps.map((p,i) => `<section class="panel choices"><div class="line">${icon(p.provider)}<b>${esc(p.name)}</b>
    <select data-override="${p.provider}" data-focus="style-for-${p.provider}" aria-label="${esc(p.name)} meter style">
      <option value="">Default</option>${Object.entries(styles).map(([key,title]) =>
        `<option value="${key}" ${selected(display.overrides[p.provider]===key)}>${title}</option>`).join("")}
    </select>
    ${["up","down"].map((dir,k) => `<button class="icon" data-move="${k ? 1 : -1}" data-index="${i}" data-focus="${p.provider}-${dir}" aria-label="Move ${esc(p.name)} ${dir}" ${disabled(k ? i===apps.length-1 : !i)}>${icon(dir)}</button>`).join("")}
    </div>
    ${p.balance ? `<div class="choice line"><span>${esc(p.balance.label)} · ${esc(p.balance.value)}</span>${balancePin(p)}</div>` : ""}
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
  if (page === "detail" && !provider(current)) page = homePage();
  if (page === "mini" && miniMode === "ai" && !view.providers.length && !view.higgsfield?.enabled) miniMode = deviceManager.available() ? "fleet" : "pc";
  document.documentElement.dataset.platform = prefs.platform || "windows";
  document.documentElement.dataset.theme = display.theme;
  document.documentElement.dataset.palette = paletteNow();
  document.documentElement.dataset.finish = display.solid || solidQuery.matches ? "solid" : "glass";
  glance.stop();
  devicePanel.visible(visible && (page === "devices" ? "devices" : page === "glance" ? "overview" : page === "mini" && miniMode !== "ai" && miniMode), page === "glance");
  const html = ({ glance: home.view, overview, widget: widgetView, mini: miniView, settings, accounts, customize, resets, devices:devicePanel.view, subscriptions:subscriptions.view,
    detail: () => detail(provider(current)) })[page]();
  if (lastDraw === html) return;
  lastDraw = html;
  const active = document.activeElement;
  const focus = active?.dataset?.focus;
  // A redraw while typing must not move the caret.
  const caret = active?.type === "text" ? [active.selectionStart, active.selectionEnd] : null;
  const scroll = document.scrollingElement.scrollTop;
  const fromBoard = !!root.querySelector(".board");
  root.dataset.page = page;
  root.innerHTML = html;
  if (root.querySelector(".board") || pageWide()) delete root.dataset.grow;
  else if (fromBoard) root.dataset.grow = "";
  glance.settle();
  home.settle();
  board.settle();
  document.scrollingElement.scrollTop = scroll;
  const next = focus && root.querySelector(`[data-focus="${CSS.escape(focus)}"]`);
  next?.focus({preventScroll:true});
  if (caret && next?.type === "text") next.setSelectionRange(...caret);
  fit();
}

// Every page is 416 wide. The Everything widget is narrower or wider than that.
const pageWide = () => Math.abs(innerWidth - 416) < 4;
function fit() {
  if (!visible || !view) return;
  const height = Math.ceil(root.getBoundingClientRect().height);
  const mode = page === "mini" && miniMode === "board" ? (display.widget_large ? "board" : "compact")
    : page === "mini" && miniMode === "overview" ? "overview"
    : page === dock ? dock : dock ? "expanded" : "tray";
  const api = mode === "widget" && !!root.querySelector(".widget-api");
  const key = mode + "-" + height + (api ? "-api" : "");
  if (!height || key === lastSize) return;
  lastSize = key;
  invoke("fit", { height, mode, api }).catch(report);
}

// A CLI installed from Terminal while Room Left stays in the menu bar can
// now be used to add an account without restarting Room Left.
async function refreshInstalled() {
  const {apps} = await invoke("get_preferences");
  for (const {id, installed} of apps) {
    const app = appInfo(id);
    if (app) app.installed = installed;
  }
  if (visible) render();
}

function go(next, id = null) {
  apiExpanded = false;
  if (next === "mini") dock = "mini";
  if (next === "detail" || next === "customize") previous = page;
  if (next === "devices") devicePanel.reset(["settings","mini"].includes(page) ? page : homePage(), id);
  page = next;
  current = id;
  historyData = [];
  historyKey = "";
  charted = null;
  period = 0;
  activityOpen = false;
  noteDraft = null;
  noteCopied = false;
  document.scrollingElement.scrollTop = 0;
  render();
  if (next === "detail") loadHistory().catch(report);
  if (onMac() && (next === "settings" || next === "accounts")) refreshInstalled().catch(report);
}

function minimize() {
  if (page === "widget") return;
  // The board is as small as it gets. There is no button to fold it into.
  if (homeMode() === "board") { suspended = null; miniMode = "board"; return go("mini"); }
  suspended = {page, scroll: document.scrollingElement.scrollTop};
  page = dock = "widget";
  render();
}

function restore() {
  if (!suspended) {
    if (windowsWidget() && (homeMode() !== "ai" || view.providers.length || view.higgsfield?.enabled)) {
      return act({act:"mini"});
    }
    return go(homePage());
  }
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
  if (page === "mini" && miniMode === "overview" && glance.leave()) return;
  if (page === "subscriptions") return subscriptions.back();
  if (page === "devices") return devicePanel.back();
  if (page === "accounts") {
    if (accountEditor) { accountEditor = null; return; }
    if (accountProvider && !accountFrom) { accountProvider = null; return go("accounts"); }
    if (!accountFrom || !provider(accountFrom)) return go("settings");
    const parent = previous;
    go("detail", accountFrom);
    previous = parent;
    return;
  }
  if (page === "detail" && noteDraft) {
    const editing = noteFor(provider(current));
    noteDraft = null;
    if (editing) return;
  }
  if (page === "widget" || (page === homePage() && !dock)) return invoke("hide");
  if (page === "mini") return minimize();
  if (page === homePage()) return collapse();
  go(page === "customize" || page === "detail" ? previous : homePage());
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

// Opening the browser dismisses the flyout. A quick return via the menu
// bar should go straight to the right paste field, even for a saved balance.
let pendingPaste = null;
async function openConsole(target) {
  if (target === "plan_usage") resetError = "";
  if (onMac() && target !== "usage") {
    pendingPaste = {kind:target === "billing" ? "credits" : "resets", until:Date.now() + 120_000};
  }
  try {
    await invoke("open_claude_console", {page:target});
  } catch (error) {
    pendingPaste = null;
    throw error;
  }
}

function act(d) {
  pendingPaste = null;
  if (["higgsfield-connect", "higgsfield-login", "higgsfield-refresh", "higgsfield-disconnect"].includes(d.act)) {
    updateHiggsfield(d.act.slice("higgsfield-".length)).catch(report);
    return;
  }
  if (d.act?.startsWith("device-")) return devicePanel.act(d);
  if (d.act?.startsWith("subscription-") || d.act === "edit-subscription") return subscriptions.act(d);
  if (d.console) return openConsole(d.console);
  if (d.act === "sync-resets" || d.act === "clear-resets") {
    updateResets(d.act === "clear-resets").catch(report);
    return;
  }
  if (["sync-credits","clear-credits","connect-comet","stop-comet"].includes(d.act)) {
    updateCredits(d.act).catch(report);
    return;
  }
  if (d.open || d.jump) return go("detail", d.open || d.jump);
  if (d.style) return changeDisplay(o => o.style = d.style);
  if (d.themeChoice) return changeDisplay(o => o.theme = d.themeChoice);
  // With a separate light palette, the choice applies to the appearance on screen.
  if (d.paletteChoice) return changeDisplay(o => {
    if (o.palette_light && !isDark()) o.palette_light = d.paletteChoice;
    else o.palette = d.paletteChoice;
  });
  if (d.move) return changeDisplay(o => {
    const ids = ordered(view.providers, "provider").map(p => p.provider);
    const i = Number(d.index), j = i + Number(d.move);
    [ids[i], ids[j]] = [ids[j], ids[i]];
    o.order = ids;
  });
  if (d.balance) return changeDisplay(o => {
    o.widget_balance = o.widget_balance === d.balance ? null : d.balance;
  });
  if (d.pin) return changeDisplay(o => {
    const same = o.tray?.provider === d.provider && o.tray.limit === d.pin;
    o.tray = same ? null : {provider: d.provider, limit: d.pin};
    if (!same) o.widget_balance = null;
  });
  switch (d.act) {
    case "accounts":
      accountFrom = page === "detail" ? current : null;
      accountProvider = accountFrom ? brand(accountFrom) : null;
      accountEditor = null;
      return go("accounts");
    case "manage-provider":
      accountProvider = d.provider;
      return go("accounts");
    case "add-account": return editAccount();
    case "rename-account": return editAccount(d.provider);
    case "remove-account": return editAccount(d.provider, true);
    case "cancel-account": accountEditor = null; return;
    case "save-account": return saveAccount();
    case "confirm-remove": return removeAccount();
    case "login-account": signIn(d.provider).catch(report); return;
    case "refresh-account": return invoke("check_now", {provider:d.provider});
    case "save-note": {
      const field = root.querySelector("#place-note");
      const text = (field?.value ?? noteDraft?.value ?? "").trim();
      if (!text) return field?.focus();
      return saveNote(text);
    }
    case "clear-note": return saveNote("");
    case "cancel-note": noteDraft = null; return;
    case "edit-note":
      noteDraft = {id:current, value:noteFor(provider(current))?.text || ""};
      render();
      root.querySelector("#place-note")?.select();
      return;
    case "copy-note": return copyText(noteFor(provider(current))?.text || "").then(() => { noteCopied = true; });
    case "toggle-strip": return changeDisplay(o => o.widget_strip = !o.widget_strip);
    case "focus-quotas": return changeDisplay(o => o.focus_quotas = !o.focus_quotas);
    case "time-mode": return changeDisplay(o => o.reset_clock = !o.reset_clock);
    case "manage-api":
      apiExpanded = !apiExpanded;
      return;
    case "glance-zoom": return glance.zoom(d.id);
    case "glance-out": glance.leave(); return;
    case "home-day": return home.pick(d.id);
    case "home-top": document.scrollingElement.scrollTop = 0; return;
    case "glance-refresh":
      if (page === "mini" && miniMode === "board" ? board.busy() : glance.busy()) return;
      devicePanel.act({act:"device-refresh"});
      return invoke("check_now", {provider:null});
    case "mini-ai": case "mini-devices": case "mini-fleet": case "mini-overview": case "mini":
      suspended = null;
      miniMode = d.act === "mini" ? homeMode() : d.act === "mini-devices" ? "pc" : d.act.slice(5);
      return go("mini");
    case "devices": return go("devices", d.id);
    case "settings": case "customize": case "resets": return go(d.act);
    case "minimize": return minimize();
    case "restore": return restore();
    case "open-api":
      suspended = null;
      go("detail", "claude");
      apiExpanded = true;
      render();
      root.querySelector(".console-links")?.scrollIntoView({block:"start"});
      return;
    case "done": case "expand": return go(homePage());
    case "overview": return go("overview");
    case "back": return back();
    case "check-one": case "check": return invoke("check_now", {provider: d.act === "check" ? null : current});
    case "fold": activityOpen = !activityOpen; return;
    case "board-zoom": return changeDisplay(o => o.widget_large = !o.widget_large);
    case "hide": case "quit":
      tucked = d.act === "hide" && page === "mini" && miniMode === "board";
      return invoke(d.act);
    case "unpin": return changeDisplay(o => o.tray = null);
    case "defaults": return changeDisplay(o => Object.assign(o, {style:"bars", overrides:{}, hidden:[], order:[], tray:null, widget_balance:null, claude_widget:"off", focus_quotas:false, reset_clock:false}));
  }
}

async function change(el) {
  const { id, value, checked, dataset: d } = el;
  if (id === "period") period = Number(value);
  if (id === "share-capacity") return devicePanel.share(checked);
  if (id === "devices-auto") {
    await invoke("set_devices_auto", {enabled: checked});
    prefs.devices_auto = checked;
    return;
  }
  if (id === "chart") charted = value;
  if (id === "claude-widget") return changeDisplay(o => o.claude_widget = value);
  if (id === "home") return changeDisplay(o => o.home = value);
  if (id === "glass") return changeDisplay(o => o.solid = !checked);
  if (id === "split-palette") return changeDisplay(o => o.palette_light = checked ? paletteNow() : null);
  if (id === "widget-layout") return changeDisplay(o => {
    if (windowsWidget()) o.widget_home = ["everything", "overview", "devices"].includes(value) ? value : "ai";
    if (value === "card" || value === "strip") o.widget_strip = value === "strip";
  });
  if (id === "alerts") return changeDisplay(o => {
    o.alerts_off = value === "off";
    o.alerts = Number(value) || null;
  });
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
// Consume only an explicit plain-text paste into one of the two controls.
// Never insert the original rows into the DOM or retain them in a draft.
root.addEventListener("paste", e => {
  const kind = e.target.dataset.import;
  if (!onMac() || !kind) return;
  e.preventDefault();
  pendingPaste = null;
  const text = e.clipboardData?.getData("text/plain");
  if (!text) return report("Copy the labelled rows first, then paste them here.");
  if (text.length > 8192) return report("Copy just the totals or the Limit resets section and paste again.");
  if (kind === "credits") updateCredits("import-credits", text).catch(report);
  if (kind === "resets") updateResets(false, text).catch(report);
});
root.addEventListener("beforeinput", e => {
  if (e.target.dataset.import) e.preventDefault();
});
root.addEventListener("input", e => {
  if (page === "subscriptions") subscriptions.input(e.target);
  if (page === "devices") deviceManager.input(e.target);
  if (page === "devices" && e.target.id === "app-search" && appInspector.input(e.target)) render();
  if (e.target.dataset.import) e.target.value = "";
  if (e.target.id === "account-name" && accountEditor) accountEditor.value = e.target.value;
  if (e.target.id === "place-note") noteDraft = {id:current, value:e.target.value};
});
root.addEventListener("change", e => {
  if (!["account-name", "place-note", "device-name", "device-search", "app-search"].includes(e.target.id)) dispatch(() => change(e.target));
});
for (const type of ["pointerover", "pointermove", "focusin"]) root.addEventListener(type, e => glance.peek(e.target, e));
root.addEventListener("pointerleave", () => glance.peek());
root.addEventListener("focusout", e => { if (!e.relatedTarget) glance.peek(); });
// The board has no title bar. Drag it by any part. A press that doesn't move is a click.
let pressed = null, dropped = false;
// Hidden from its own header, the board is what the next tray click brings back.
let tucked = false;
root.addEventListener("pointerdown", e => { pressed = e.button === 0 && e.target.closest(".board") ? {x:e.clientX, y:e.clientY} : null; });
root.addEventListener("pointermove", e => {
  // Save the new place as soon as the drag ends, not at the next resize.
  if (dropped && !e.buttons) { dropped = false; lastSize = ""; fit(); }
  if (!pressed || !(e.buttons & 1) || Math.hypot(e.clientX - pressed.x, e.clientY - pressed.y) < 5) return;
  pressed = null;
  dropped = true;
  invoke("drag").catch(report);
});
root.addEventListener("mousedown", e => {
  if (e.button === 0 && e.target.closest(".grip")) invoke("drag").catch(report);
});
document.addEventListener("keydown", e => {
  if (!view || !visible || e.isComposing) return;
  const command = onMac() && e.metaKey && !e.altKey && !e.ctrlKey && !e.shiftKey;
  const key = e.key.toLowerCase();
  if (command && (key === "," || key === "w")) {
    e.preventDefault();
    if (!e.repeat) dispatch(() => act({act:key === "," ? "settings" : "hide"}));
    return;
  }
  if (e.target.id === "device-name" && e.key === "Enter") {
    e.preventDefault();
    if (!e.repeat) dispatch(() => act({act:"device-save"}));
    return;
  }
  if (e.target.id === "subscription-date" && e.key === "Enter") {
    e.preventDefault();
    if (!e.repeat) dispatch(() => act({act:"subscription-save"}));
    return;
  }
  if (e.target.id === "account-name" && e.key === "Enter") {
    e.preventDefault();
    dispatch(saveAccount);
  }
  if (e.target.id === "place-note" && e.key === "Enter") {
    e.preventDefault();
    dispatch(() => act({act:"save-note"}));
  }
  if (e.key === "Escape") dispatch(back);
  if (e.key === "F5" || ((command || e.ctrlKey) && key === "r")) {
    e.preventDefault();
    if (!e.repeat) dispatch(() => act({act: page === "glance" || (page === "mini" && ["overview", "board"].includes(miniMode)) ? "glance-refresh"
      : page === "devices" || (page === "mini" && miniMode !== "ai")
      ? "device-refresh" : page === "detail" ? "check-one" : "check"}));
  }
});
document.addEventListener("contextmenu", e => {
  if (e.target.closest(".higgsfield-help code")) return;
  if (!onMac() || !e.target.closest('input[type="text"], .note, .mac-setup code')) e.preventDefault();
});

window.addEventListener("resize", () => { if (pageWide()) delete root.dataset.grow; });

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
  if (target === "overview" && tucked && !visible) target = "widget";
  tucked = false;
  if (target === "overview") target = homePage();
  const paste = target === homePage() && pendingPaste?.until > Date.now() ? pendingPaste.kind : null;
  pendingPaste = null;
  if (!visible) dock = null;
  glance.leave();
  visible = true;
  if (target === "overview-widget" && windowsWidget()) {
    target = dock = "mini";
    miniMode = "overview";
  }
  if (target === "widget" && homeMode() === "board") { target = dock = "mini"; miniMode = "board"; }
  if (target === "widget") dock = "widget";
  if (target === "devices") devicePanel.reset(homePage());
  page = paste ? "resets" : target;
  apiExpanded = paste === "credits";
  suspended = null;
  historyKey = "";
  document.scrollingElement.scrollTop = 0;
  if (onMac() && page === "settings") refreshInstalled().catch(report);
  return refresh().then(() => {
    if (!paste || !visible || page !== "resets") return;
    const input = root.querySelector(`[data-import="${paste}"]`);
    input?.focus({preventScroll:true});
    input?.scrollIntoView({block:"center"});
  });
}

async function start() {
  let earlyConsole;
  await Promise.all([
    listen("roomleft://changed", refresh),
    listen("roomleft://console", ({payload}) => {
      if (!prefs) { earlyConsole = payload; return; }
      applyConsole(payload);
      if (visible) render();
    }),
    listen("roomleft://hidden", () => { visible = false; glance.stop(); devicePanel.visible(false); }),
    listen("roomleft://collapse", collapse),
    listen("roomleft://shown", ({payload}) => openPage(payload)),
  ]);
  prefs = await invoke("get_preferences");
  if (earlyConsole) applyConsole(earlyConsole);
  display = prefs.display;
  if (prefs.opening || visible) await openPage(prefs.opening || page);
  new ResizeObserver(fit).observe(root);
  // Following the system appearance can change which palette applies.
  darkQuery.addEventListener("change", () => { lastDraw = ""; render(); });
  solidQuery.addEventListener("change", render);
  // Device pages only need to age the on-screen timestamp. Reading fresh
  // counters and polling the network are controlled separately in devicePanel.
  setInterval(() => {
    if (!visible) return;
    if (page === "devices" || (page === "mini" && ["pc","fleet"].includes(miniMode))) render();
    else refresh();
  }, 30000);
}
start().catch(report);
