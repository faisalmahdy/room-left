// Room Left's flyout is a view over the same Rust snapshot in every layout.
// Hidden quotas change the overview only. They never change availability.
"use strict";
const { core: { invoke }, event: { listen } } = window.__TAURI__;
const root = document.querySelector("#app");
const styles = { bars: "Bars", blocks: "Blocks", rings: "Rings", compact: "Compact" };
const themes = { system: "System", light: "Light", dark: "Dark" };
const icons = {
  plus: '<path d="M12 5v14M5 12h14"/>',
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
  drag: '<path stroke-width="3" d="M9 5h0m6 0h0M9 12h0m6 0h0M9 19h0m6 0h0"/>',
  up: '<path d="M12 20V4m-6 6 6-6 6 6"/>', down: '<path d="M12 4v16m-6-6 6 6 6-6"/>',
  pin: '<path d="m15 3 6 6-2 1-4 4-1 5-9-9 5-1 4-4ZM9 15l-6 6"/>',
  bars: '<path stroke-width="4" d="M3 7h17M3 16h10"/>',
  blocks: '<path stroke-width="3.5" d="M4 6v12M10 6v12m6-12v12"/><path opacity=".35" stroke-width="3" d="M22 6v12"/>',
  rings: '<circle cx="12" cy="12" r="8.6" stroke-width="3.7" opacity=".28"/><path stroke-width="3.7" d="M12 3.4a8.6 8.6 0 1 1-8.6 8.6"/>',
  compact: '<path d="M4 6h9M4 12h9M4 18h9M18 6h2m-2 6h2m-2 6h2"/>',
};
// The Room Left mark and provider logos are local. The labels carry the names.
const logos = { logo: "tide.svg", claude: "claude.svg", codex: "codex.png", grok: "grok.png", antigravity: "antigravity.svg" };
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

function switcher(iconsOnly = false) {
  return `<div class="switcher" role="group" aria-label="Quota design">${Object.entries(styles).map(([key, name]) =>
    `<button data-style="${key}" data-focus="style-${key}" title="${name}" aria-label="${name}" aria-pressed="${display.style === key}">${icon(key)}${iconsOnly ? "" : name}</button>`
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
function resetTime(limit) {
  if (limit.state === "expired") return "Updating";
  const at = Date.parse(limit.resets_at);
  if (!display.reset_clock || !Number.isFinite(at)) return limit.countdown ?? "—";
  const now = new Date(view.now || Date.now()), date = new Date(at);
  if (date.toDateString() === now.toDateString()) return shortTime.format(date);
  // Use local calendar boundaries, even on days with a clock change.
  const week = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 7);
  return date < week ? weekday.format(date) + " " + shortTime.format(date) : calendar.format(date);
}

function overviewLimit(l, p, style) {
  const pinned = matches(display.tray, p, l);
  return `<span class="quota ${l.state} ${l.severity || ""}" title="${esc([l.label, l.value, l.reset, l.pace].filter(Boolean).join(' · '))}">
    <span class="qname">${pinned ? icon("pin") : ""}${esc(shortLabel(l))}</span>
    ${meter(l, style)}
    <strong>${esc(l.value.replace(" left", ""))}</strong>
    <span class="reset">${esc(resetTime(l))}</span>
  </span>`;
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

function summaryExpiry(c) {
  const at = c.grants?.[0]?.expires_at || c.expiries?.[0]?.at;
  if (!at) return c.grants ? grantExpiry(c.grants[0]) : expiryLabel(c);
  const date = new Date(at);
  const prefix = c.count === 1 ? "Expires" : "Next expires";
  if (display.reset_clock) return prefix + " " + calendar.format(date) + " · " + shortTime.format(date);
  if (!c.grants) return expiryLabel(c);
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
  return `<span class="credit-summary" title="${esc(creditHint(p))}">${icon("ticket")}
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
    ${saved ? `<div class="line reset-stamp"><small>${older ? "Last saved" : "Checked"} · <time datetime="${esc(saved.synced_at)}">${creditDate.format(Date.parse(saved.synced_at))}</time></small>
      <button class="link" data-act="clear-resets" data-focus="clear-resets" ${disabled(resetBusy)}
        title="Remove this saved reading from Room Left">Clear</button></div>` : ""}
    ${resetError ? `<p role="alert" class="reset-error">${esc(resetError)}</p>`
      : sync.usage_open ? "<p>Keep Limit resets visible in the separate Comet window. Sync here before closing it.</p>"
      : needsWindow && (!saved || older) ? "<p>Open Usage in Room Left’s Comet window and sign in if needed. Syncing won’t use a reset.</p>"
      : !saved ? "<p>Open Usage and keep Limit resets in view. Syncing won’t use a reset.</p>"
      : older ? "<p>Sync again to update the widget.</p>" : ""}
    <div class="line reset-actions">
      <button class="link" data-console="plan_usage" data-focus="plan-usage" ${disabled(resetBusy || openingBlocked)}
        title="${dedicated ? "Open Claude Settings → Usage in Room Left’s separate Comet window" : "Open Claude Settings → Usage in your browser"}">${sync.usage_open ? "Show Comet" : "Open Usage"} ${icon("external")}</button>
      <button class="action" data-act="sync-resets" data-focus="sync-resets" ${disabled(resetBusy || needsWindow)}
        title="${needsWindow ? "Open Usage in Room Left’s Comet window first" : "Read Limit resets from the visible Claude Usage page"}">
        ${icon("check")}${resetBusy ? "Checking…" : "Sync resets"}</button>
    </div>
  </section>`;
}

async function updateResets(clear) {
  if (resetBusy) return;
  resetBusy = true;
  resetError = "";
  render();
  try {
    prefs.claude_resets = await invoke(clear ? "clear_claude_resets" : "sync_claude_resets");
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
    "Last sync " + creditDate.format(at), sync.message].filter(Boolean).join(" · ");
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
    : `<div><b>API credits left</b>${!sync.enabled && !notice
        ? "<p>Keep Billing visible for a one-time sync.</p>" : ""}</div>`;
  return `<section class="panel console-links" aria-label="Claude Console">
    <div class="line">${icon("claude")}<h2>Claude Console</h2>
      <button class="link" data-console="usage" data-focus="claude-usage"
        title="Open API usage in your browser">API usage ${icon("external")}</button>
      <button class="link" data-console="billing" data-focus="claude-billing"
        title="Open Billing for credit balances and expiry dates">Billing ${icon("external")}</button>
      ${balance && page === "detail" ? button("manage-api","Collapse API credits","up") : ""}
    </div>
    <div class="console-balance" aria-live="polite">
      ${contents}
      ${setup || sync.phase === "signin" ? "" : `<button class="action" data-act="sync-credits" data-focus="sync-credits"
        title="${sync.enabled ? "Check credits in the background with Comet" : "Read visible API balances from your open Claude Billing tab"}"
        ${disabled(creditAction || checking || sync.phase === "paused")}>
        ${icon("check")}${checking ? "Syncing…" : "Sync"}</button>`}
    </div>
    ${balance ? `<div class="line sync-stamp"><small>Last sync · <time datetime="${esc(balance.synced_at)}">${creditDate.format(Date.parse(balance.synced_at))}</time></small>
      <button class="link" data-act="clear-credits" data-focus="clear-credits"
        title="${sync.enabled ? "Stop automatic checks and remove this saved balance" : "Remove the saved API balance from this PC"}"
        ${disabled(creditAction)}>${sync.enabled ? "Clear &amp; stop" : "Clear"}</button></div>` : ""}
    ${balance || display.claude_widget !== "off" ? consoleWidgetSetting() : ""}
    ${cometControls(sync)}
    ${notice ? `<p class="${warning ? "sync-error" : "sync-note"}" role="${warning ? "alert" : "status"}">${esc(notice)}</p>` : ""}
  </section>`;
}

function applyConsole({sync, balance}) {
  prefs.console_sync = sync;
  prefs.console_balance = balance;
  creditError = "";
}

// Navigation and quota checks remain available while Comet is working.
async function updateCredits(action) {
  if (creditAction) return;
  apiExpanded = true;
  creditAction = action;
  creditError = "";
  render();
  try {
    if (action === "clear-credits") {
      await invoke("clear_claude_credits");
      applyConsole({balance:null, sync:{available:prefs.console_sync.available, enabled:false, phase:"off"}});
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

function providerRow(p) {
  const style = styleOf(p);
  const limits = overviewQuotas(p);
  const status = accountStatus(p) || (p.checking && !p.observed_at ? "Checking…" : p.availability === "ready" ? "Ready" : p.status);
  const detail = [p.plan, p.status].filter(Boolean).join(" · ");
  return `<button class="provider ${p.availability} layout-${style}" ${details(p)}>
    <span class="line">
      ${icon(p.provider)}<b title="${esc([p.name,detail].filter(Boolean).join(" · "))}">${esc(p.name)}</b>
      ${p.plan && p.availability === "ready" ? `<span class="plan" title="${esc(p.plan)}">${esc(p.plan)}</span>` : ""}
      <span class="status" title="${esc(detail)}">${esc(status)}</span>
      ${balanceSummary(p)}${icon("next")}
    </span>
    ${p.failure ? `<span class="problem">${esc(p.failure.title)}</span>` : ""}
    ${limits.map(l => overviewLimit(l,p,style)).join("")}
    ${!limits.length && p.limits.length ? '<span class="muted">Quotas hidden · Open for details</span>' : ""}
    ${creditSummary(p)}
  </button>`;
}

// A single useful next action, in order of urgency. A regular quota refill
// doesn't imply that a blocked provider will be usable again.
function nextEvent() {
  const apps = view.providers;
  const failed = apps.find(p => p.failure);
  if (failed) return {app:failed, text:failed.name + " needs attention"};
  const back = view.resets.find(r => r.restores && provider(r.provider)?.availability === "blocked");
  const next = back || view.resets.find(r => {
    const app = provider(r.provider);
    return app && app.availability !== "unknown";
  });
  const low = apps.flatMap(app => app.limits
    .filter(l => l.state === "live" && !l.reached && ["critical","low"].includes(l.severity))
    .map(limit => ({app,limit}))).sort((a,b) => a.limit.left - b.limit.left)[0];
  if (low && !back) {
    const {app,limit} = low;
    return {app, text:`${app.name} ${shortLabel(limit)} · ${limit.value}`, glyph:"focus"};
  }
  if (next) {
    const app = provider(next.provider);
    const limit = app.limits.find(l => l.resets_at === next.at);
    const when = limit?.countdown ? "in " + limit.countdown : next.when.split(" · ")[0];
    return {app, text:`${app.name} ${back ? "back" : "resets"} ${when}`};
  }
  return {text:view.subline || "View credits & resets"};
}

function overview() {
  const apps = view.providers;
  const checking = apps.some(p => p.checking);
  const ready = apps.filter(p => ["ready", "partial"].includes(p.availability)).length;
  const uninstalled = view.not_set_up.join(", ");
  const loading = apps.every(p => !p.observed_at && !p.failure);
  const headline = loading && !checking && prefs.interval_secs === 0 ? "Refresh to see usage"
    : loading ? "Checking apps…" : !ready ? (apps.some(p => p.availability === "unknown") ? "Status unknown" : "All limits reached")
    : ready === apps.length && ready > 1 ? `All ${ready} ready` : `${ready} of ${apps.length} ready`;
  const next = nextEvent();
  const focus = display.focus_quotas, clock = display.reset_clock;
  const pace = apps.some(p => overviewQuotas(p).some(l => l.tick != null) && ["blocks","bars"].includes(styleOf(p)));
  return `<div class="horizon">
    <header>
      ${icon("logo")}<h1>Room Left</h1>
      ${button("check", "Refresh all (F5)", "check", disabled(checking))}
      ${button("mini", "Show floating widget", "mini", disabled(!apps.length))}
      ${button("settings", "Settings")}
      ${minimizeButton()}
    </header>
    ${apps.length ? `<div class="tally" aria-live="polite">${esc(headline)}</div>
      <button class="summary" ${next.app ? `data-jump="${next.app.provider}"` : 'data-act="resets"'} data-focus="next-event"
        title="${esc(next.text)}">${icon(next.glyph || "clock")}<span>${esc(next.text)}</span>${icon("arrow")}</button>` : ""}
  </div>
  ${apps.length ? `<div class="columns">
      <button data-act="focus-quotas" data-focus="focus-quotas" aria-pressed="${!!focus}"
        title="${focus ? "Show all visible quotas" : "Show only the lowest live quota for each app"}">
        ${icon("focus")}${focus ? "Lowest only" : "All quotas"}</button>
      <span title="${pace ? "A vertical line marks the remaining quota at an even pace" : "Remaining quota"}">Left</span>
      <button data-act="time-mode" data-focus="time-mode" aria-pressed="${!!clock}"
        title="${clock ? "Show time until each reset" : "Show local reset times"}">${clock ? "Resets at" : "Resets in"}${icon("swap")}</button>
    </div>
    <section class="list">${ordered(apps,"provider").map(providerRow).join("")}</section>
    ${uninstalled ? `<p class="missing">Not set up · ${esc(uninstalled)}</p>` : ""}
    <footer>
      <button class="link" data-act="resets" data-focus="resets" title="View balances, saved resets and scheduled resets">${icon("ticket")}Credits &amp; resets</button>
      ${switcher(true)}
      <button class="link" data-act="customize" data-focus="customize">${icon("sliders")}Customize</button>
    </footer>` :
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
  const label = esc([...info, balanceHint(p, false), creditHint(p, false)].filter(Boolean).join(" · "));
  const logo = icon(p.provider);
  const dial = display.widget_strip ? logo : `<span class="dial">${meter({left:l?.left ?? 0}, "rings")}${logo}</span>`;
  const clock = blocked && l?.countdown && !display.widget_strip ? icon("clock") : "";
  const nickname = nicknameFor(p.provider) || p.name;
  return `<button class="mini-item ${blocked ? "critical" : l?.severity || "unavailable"}" ${details(p)}
    aria-label="${label}" title="${label}">${dial}<strong>${clock}${esc(value)}</strong>
    ${showLabels ? `<small>${esc(nickname)}</small>` : ""}</button>`;
}

function miniView() {
  const apps = ordered(view.providers, "provider");
  const strip = display.widget_strip;
  const named = apps.some(p => nicknameFor(p.provider));
  const items = apps.map(p => miniItem(p, !strip || named)).join("");
  const columns = Math.ceil(apps.length / 2);
  const actions = button("toggle-strip", strip ? "Show quota card" : "Show slim strip", strip ? "rings" : "slim")
    + button("expand", "Open overview") + minimizeButton() + hideButton();
  if (strip) {
    const rows = apps.length > 4;
    return `<div class="strip${rows ? " two-rows" : ""}">${grip()}
      <div class="strip-items" style="--columns:${rows ? columns : apps.length}">${items}</div>${actions}</div>`;
  }
  const times = apps.map(p => Date.parse(p.observed_at)).filter(Number.isFinite);
  const stamp = !times.length ? "" : shortTime.format(Math.min(...times));
  const status = apps.some(p => p.checking) ? "Checking…"
    : apps.some(p => p.availability === "unknown" || p.failure) ? "Check status"
    : stamp ? "Updated " + stamp : "";
  return `<div class="dial-card">
    <header>${grip()}${icon("logo")}<h1>Room Left</h1><span class="muted">${esc(status)}</span>${actions}</header>
    <div class="dials${apps.length > 5 ? " two-rows" : ""}" style="--columns:${columns}">${items}</div>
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
    ${widgetApi()}${hideButton()}</div>`;
}

function pinButton(p, l) {
  const pinned = matches(display.tray, p, l);
  const label = pinned ? "Show app availability instead" : "Show this percentage in the tray and widget";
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
  return heading(`${icon(p.provider)}<span>${esc(p.name)} <small>${esc(p.plan)}</small></span>`, accountStatus(p) || checked,
      button("accounts", "Manage " + providerName(p.provider) + " accounts")
      + button("check-one", "Check " + p.name + " now","check",disabled(p.checking || login)))
    + trouble + lead + balancePanel(p) + (p.provider === "claude" && prefs.console_balance ? claudeConsole() : "")
    + creditPanel(p) + (limits ? `<section class="panel">${limits}</section>` : "")
    + (p.provider === "claude" && !prefs.console_balance ? claudeConsole() : "")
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
  const apps = ordered(view.providers, "provider");
  const balances = apps.filter(p => p.balance || (p.provider === "claude" && prefs.console_balance));
  const funds = balances.length ? `<section class="panel"><h2>Balances</h2>
    ${balances.map(p => p.provider === "claude" && prefs.console_balance ? apiRow() : `<button class="line reset-row balance-row" data-open="${p.provider}" data-focus="funds-${p.provider}">
      ${icon(p.provider)}<span><b>${esc(p.name)}</b><small>${esc(p.balance.label)}</small></span>
      <strong>${esc(p.balance.exact)}</strong>${icon("next")}
    </button>`).join("")}</section>` : "";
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
  return heading("Credits &amp; resets", "Expiry and reset times are local")
    + funds + (provider("claude") ? claudeConsole() + claudeResets() : "") + credits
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
    <p>This removes its Room Left login on this PC. Your subscription and phone stay active.</p>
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
    return heading("Accounts", `${extras} of 4 extra accounts on this PC`)
      + `<section class="panel provider-list">${rows}</section>` + phone;
  }
  const apps = accountsFor(accountProvider);
  const primary = appInfo(accountProvider);
  const note = accountProvider === "antigravity" ? "Use agy 1.5.16 or newer to keep logins separate."
    : accountProvider === "claude" ? "Claude Console credits and saved limit resets appear on the default account only." : "";
  return heading(`${icon(accountProvider)} ${esc(providerName(accountProvider))} accounts`, primary.cli + " on this PC")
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

function settings() {
  return heading("Settings") + `<section class="panel appearance">
    <h2>Appearance</h2>
    <div class="switcher" role="group" aria-label="Theme">
      ${Object.entries(themes).map(([key, label]) =>
        `<button data-theme-choice="${key}" data-focus="theme-${key}" aria-pressed="${display.theme === key}">${icon(key)}${label}</button>`
      ).join("")}
    </div>
    <label class="setting">Glass background
      <input type="checkbox" role="switch" id="glass" data-focus="glass" ${checked(!display.solid)}></label>
    <label class="setting">Floating widget<select id="widget-layout" data-focus="widget-layout">
      <option value="card" ${selected(!display.widget_strip)}>Quota card</option>
      <option value="strip" ${selected(display.widget_strip)}>Slim strip</option>
    </select></label>
    <button class="setting" data-act="customize" data-focus="customize"><span><b>Customize quotas</b>
      <small>Meter style, app order and tray percentage</small></span>${icon("next")}</button>
  </section>
  <section class="panel"><h2 class="line tracked-heading">Apps to track
    <button class="link" data-act="accounts" data-focus="accounts">Accounts ${icon("next")}</button></h2>
    ${ordered(prefs.apps,"id").map(a => `<label class="setting">${icon(a.id)}<span><b>${esc(a.name)}</b>
      <small>${esc(a.cli)}${a.installed ? "" : " · Not installed"}</small></span>
      <input type="checkbox" role="switch" data-app="${a.id}" data-focus="app-${a.id}" ${checked(a.tracked)}></label>`).join("")}
  </section>
  <section class="panel">
    <label class="setting"><span>Refresh${prefs.interval_secs === 0
      ? "<small>Press F5 to check quotas. Use Sync for Claude API credits.</small>" : ""}</span>
      <select id="interval" data-focus="interval" aria-label="Refresh">
      <option value="0" ${selected(prefs.interval_secs===0)}>Manual</option>
      ${[2,5,15].map(n => `<option value="${n*60}" ${selected(prefs.interval_secs===n*60)}>Every ${n} minutes</option>`).join("")}
    </select></label>
    <label class="setting"><span>Quota alerts<small>Low, critical (5%) and refilled after empty. Requires the installed Windows app.</small></span>
      <select id="alerts" data-focus="alerts">${[0,10,20,30].map(n => `<option value="${n}" ${selected(n===(display.alerts||0))}>${n ? n + "% left" : "Off"}</option>`).join("")}</select></label>
    <label class="setting">Start with Windows<input type="checkbox" role="switch" id="autostart" data-focus="autostart" ${checked(prefs.autostart)}></label>
  </section>
  <footer><span>Room Left ${esc(prefs.version)} · GPL-3.0</span><button class="link" data-act="quit" data-focus="quit">Quit Room Left</button></footer>`;
}

function customize() {
  const pin = display.tray;
  const balanceName = prefs.apps.find(a => a.id === display.widget_balance)?.name;
  const apps = ordered(view.providers,"provider");
  const pinned = pin && provider(pin.provider)?.limits.find(l => matches(pin,provider(pin.provider),l));
  return heading("Customize quotas") + switcher() + `<section class="panel">
    <div class="setting"><span><b>${balanceName ? "Tray" : "Tray and widget"}</b><small>${pin ?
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
  if (page === "detail" && !provider(current)) page = "overview";
  if (page === "mini" && !view.providers.length) {
    page = dock = "widget";
    suspended = null;
  }
  document.documentElement.dataset.theme = display.theme;
  document.documentElement.dataset.finish = display.solid ? "solid" : "glass";
  const html = ({ overview, widget: widgetView, mini: miniView, settings, accounts, customize, resets,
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
  const api = mode === "widget" && !!root.querySelector(".widget-api");
  const key = mode + "-" + height + (api ? "-api" : "");
  if (!height || key === lastSize) return;
  lastSize = key;
  invoke("fit", { height, mode, api }).catch(report);
}

function go(next, id = null) {
  apiExpanded = false;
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
  if (page === "accounts") {
    if (accountEditor) { accountEditor = null; return; }
    if (accountProvider && !accountFrom) { accountProvider = null; return go("accounts"); }
    if (!accountFrom || !provider(accountFrom)) return go("settings");
    const parent = previous;
    go("detail", accountFrom);
    previous = parent;
    return;
  }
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
  if (d.console === "plan_usage") resetError = "";
  if (d.console) return invoke("open_claude_console", {page: d.console});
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
    case "toggle-strip": return changeDisplay(o => o.widget_strip = !o.widget_strip);
    case "focus-quotas": return changeDisplay(o => o.focus_quotas = !o.focus_quotas);
    case "time-mode": return changeDisplay(o => o.reset_clock = !o.reset_clock);
    case "manage-api":
      apiExpanded = !apiExpanded;
      return;
    case "settings": case "customize": case "resets": case "mini": return go(d.act);
    case "minimize": return minimize();
    case "restore": return restore();
    case "open-api":
      suspended = null;
      go("detail", "claude");
      apiExpanded = true;
      render();
      root.querySelector(".console-links")?.scrollIntoView({block:"start"});
      return;
    case "done": case "expand": return go("overview");
    case "back": return back();
    case "check-one": case "check": return invoke("check_now", {provider: d.act === "check" ? null : current});
    case "fold": activityOpen = !activityOpen; return;
    case "hide": case "quit": return invoke(d.act);
    case "unpin": return changeDisplay(o => o.tray = null);
    case "defaults": return changeDisplay(o => Object.assign(o, {style:"bars", overrides:{}, hidden:[], order:[], tray:null, widget_balance:null, claude_widget:"off", focus_quotas:false, reset_clock:false}));
  }
}

async function change(el) {
  const { id, value, checked, dataset: d } = el;
  if (id === "period") period = Number(value);
  if (id === "chart") charted = value;
  if (id === "claude-widget") return changeDisplay(o => o.claude_widget = value);
  if (id === "glass") return changeDisplay(o => o.solid = !checked);
  if (id === "widget-layout") return changeDisplay(o => o.widget_strip = value === "strip");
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
root.addEventListener("input", e => {
  if (e.target.id === "account-name" && accountEditor) accountEditor.value = e.target.value;
});
root.addEventListener("change", e => {
  if (e.target.id !== "account-name") dispatch(() => change(e.target));
});
root.addEventListener("mousedown", e => {
  if (e.button === 0 && e.target.closest(".grip")) invoke("drag").catch(report);
});
document.addEventListener("keydown", e => {
  if (!view) return;
  if (e.target.id === "account-name" && e.key === "Enter" && !e.isComposing) {
    e.preventDefault();
    dispatch(saveAccount);
  }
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
  apiExpanded = false;
  suspended = null;
  historyKey = "";
  document.scrollingElement.scrollTop = 0;
  return refresh();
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
    listen("roomleft://hidden", () => { visible = false; }),
    listen("roomleft://collapse", collapse),
    listen("roomleft://shown", ({payload}) => openPage(payload)),
  ]);
  prefs = await invoke("get_preferences");
  if (earlyConsole) applyConsole(earlyConsole);
  display = prefs.display;
  if (prefs.opening || visible) await openPage(prefs.opening || page);
  new ResizeObserver(fit).observe(root);
  setInterval(refresh, 30000);
}
start().catch(report);
