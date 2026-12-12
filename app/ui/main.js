// The flyout. It draws what the app's engine decided may be shown (`get_view`):
// every sentence arrives already worded, so this file is layout and nothing else.
// It never talks to a provider.
//
// Four screens share the one window: the overview (what can I use right now),
// one app in detail, every reset in order, and settings.

const tauri = window.__TAURI__;
const invoke = tauri ? tauri.core.invoke : demoInvoke;
const app = document.getElementById("app");

let view = null;
let prefs = null;
let screen = { name: "overview" };
/** Recorded readings for the app in detail, and which limit's chart is showing. */
let history = [];
let charted = null;
let period = 0;
let activityOpen = false;
let drawnHtml = "";
/** Last drawn fill width per meter, so a meter can glide to its new value. */
const drawn = new Map();

const ICONS = {
  check: '<svg viewBox="0 0 16 16"><path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9"/><path d="M13.5 2.5v3h-3"/></svg>',
  settings:
    '<svg viewBox="0 0 16 16"><path d="M2.5 4.5h6m3 0h2M2.5 11.5h2m3 0h6"/><circle cx="10" cy="4.5" r="1.5"/><circle cx="6" cy="11.5" r="1.5"/></svg>',
  back: '<svg viewBox="0 0 16 16"><path d="M9.5 3.5 5 8l4.5 4.5"/></svg>',
  open: '<svg viewBox="0 0 16 16"><path d="M6.5 3.5 11 8l-4.5 4.5"/></svg>',
};

const INTERVALS = [
  [120, "2 min"],
  [300, "5 min"],
  [900, "15 min"],
];

const esc = (text) =>
  String(text ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/** "36% left" with the figure set apart from the word. */
const figure = (value) => {
  const match = /^(\S+%) (.*)$/.exec(value);
  return match ? `<b>${esc(match[1])}</b> ${esc(match[2])}` : esc(value);
};

const iconButton = (act, label, icon, extra = "") =>
  `<button class="icon" data-act="${act}" data-focus="${act}" title="${label}" aria-label="${label}" ${extra}>${icon}</button>`;

// ------------------------------------------------------------------ overview

function overview() {
  const checking = view.providers.some((p) => p.checking);
  const quiet = view.not_set_up.length
    ? `<span class="quiet">Not set up: ${esc(view.not_set_up.join(", "))}</span>`
    : "";
  return `
    <header class="top">
      <div class="heads" aria-live="polite">
        <h1>${esc(view.headline)}</h1>
        ${view.subline ? `<p>${esc(view.subline)}</p>` : ""}
      </div>
      ${iconButton("check", "Check all now", ICONS.check, checking ? "disabled" : "")}
      ${iconButton("settings", "Settings", ICONS.settings)}
    </header>
    ${
      view.providers.length
        ? `<section class="card list">${view.providers.map(appRow).join("")}</section>`
        : `<section class="card"><p class="lone">No apps are being tracked. Turn some on in Settings.</p></section>`
    }
    <footer class="foot">
      <span>${esc(view.tally)}</span>
      ${quiet}
      ${
        view.resets.length
          ? `<button class="link" data-act="resets" data-focus="resets">All resets ${ICONS.open}</button>`
          : ""
      }
    </footer>`;
}

function appRow(p) {
  const trouble = p.failure
    ? `<div class="trouble"><strong>${esc(p.failure.title)}</strong><p>${esc(p.failure.hint)}</p></div>`
    : "";
  return `
    <button class="app ${p.availability}" data-open="${p.provider}" data-focus="app-${p.provider}">
      <div class="line">
        <span class="name">${esc(p.name)}</span>
        ${p.plan ? `<span class="plan">${esc(p.plan)}</span>` : ""}
        <span class="status">${esc(p.checking && p.observed_at ? "Checking…" : p.status)}</span>
        ${ICONS.open}
      </div>
      ${trouble}
      ${p.rows.map((row, i) => summaryRow(row, `${p.provider}-${i}`)).join("")}
    </button>`;
}

function summaryRow(row, key) {
  if (row.type === "text") {
    return `<div class="note"><span>${esc(row.text)}</span>${row.aside ? `<span class="aside">${esc(row.aside)}</span>` : ""}</div>`;
  }
  return `
    <div class="row"><span class="label">${esc(row.label)}</span><span class="value">${figure(row.value)}</span></div>
    ${meter(row.left, row.severity, row.stale, row.tick, key)}`;
}

function meter(left, severity, stale, tick, key) {
  const width = Math.max(0, Math.min(100, left ?? 0));
  return `
    <div class="meter ${stale ? "stale" : ""} ${severity ? `sev-${severity}` : ""}">
      <div class="fill" data-key="${esc(key)}" style="width:${width}%"></div>
      ${tick != null ? `<i class="tick" style="left:${tick}%"></i>` : ""}
    </div>`;
}

// -------------------------------------------------------------------- detail

function detail(p) {
  // A ready app's status is the age of its reading; the others say what is the matter.
  const checked = p.checking ? "Checking…" : p.availability === "ready" ? `Checked ${p.status}` : p.status;
  const trouble = p.failure
    ? `<div class="trouble"><strong>${esc(p.failure.title)}</strong><p>${esc(p.failure.hint)}</p>
         <button class="button" data-act="check-one" data-focus="check-one" ${p.checking ? "disabled" : ""}>Check again</button></div>`
    : "";
  const lead = p.lead.length
    ? `<div class="lead"><strong>${esc(p.lead[0])}</strong>${p.lead
        .slice(1)
        .map((line) => `<p>${esc(line)}</p>`)
        .join("")}</div>`
    : "";
  const limits = p.limits.map((l) => limitRow(l, p)).join("");
  const legend = p.limits.some((l) => l.tick != null)
    ? `<div class="legend"><i></i>Tick = where an even pace would leave you</div>`
    : "";
  const facts = p.facts.length
    ? `<section class="card facts">${p.facts
        .map(
          (f) => `
        <div class="fact">
          <div class="row"><span class="label">${esc(f.label)}</span><span class="value"><b>${esc(f.value)}</b></span></div>
          ${f.lines.map((line) => `<p>${esc(line)}</p>`).join("")}
        </div>`,
        )
        .join("")}</section>`
    : "";
  return `
    <header class="top">
      ${iconButton("back", "Back", ICONS.back)}
      <div class="heads">
        <h1>${esc(p.name)}${p.plan ? ` <span class="plan">${esc(p.plan)}</span>` : ""}</h1>
        <p>${esc(checked)}</p>
      </div>
      ${iconButton("check-one", `Check ${p.name} now`, ICONS.check, p.checking ? "disabled" : "")}
    </header>
    ${
      trouble || lead || limits
        ? `<section class="card">${trouble}${lead}${limits}${legend}</section>`
        : `<section class="card"><p class="lone">${p.checking ? "Reading your limits…" : "No reading yet."}</p></section>`
    }
    ${facts}
    ${chartCard(p)}
    ${activity(p)}`;
}

function limitRow(l, p) {
  const expired = l.state === "expired";
  return `
    <div class="limit ${l.state}">
      <div class="row"><span class="label">${esc(l.label)}</span><span class="value">${figure(l.value)}</span></div>
      ${expired ? "" : meter(l.left, l.severity, l.state === "stale", l.tick, `${p.provider}-d-${l.id}`)}
      <div class="sub">${esc(l.reset)}</div>
      ${l.pace ? `<div class="sub">${esc(l.pace)}</div>` : ""}
      ${l.budget ? `<div class="sub">${esc(l.budget)}</div>` : ""}
    </div>`;
}

/** The burn chart: what was left at each reading, across the limit's current window. */
function chartCard(p) {
  const series = history.filter((s) => p.limits.some((l) => l.id === s.limit && l.state !== "expired"));
  if (!series.length) return "";
  const current = series.find((s) => s.limit === charted) || series[0];
  const label = (id) => p.limits.find((l) => l.id === id)?.label ?? id;
  const tabs =
    series.length > 1
      ? `<span class="segs">${series
          .map(
            (s) =>
              `<button class="seg ${s === current ? "on" : ""}" data-chart="${esc(s.limit)}" data-focus="chart-${esc(s.limit)}">${esc(label(s.limit))}</button>`,
          )
          .join("")}</span>`
      : `<span class="sub">${esc(label(current.limit))}</span>`;
  const thin =
    current.points.length === 0
      ? "No readings in this window yet. History builds as Sisa checks."
      : current.points.length === 1
        ? "One reading so far. History builds as Sisa checks."
        : "";
  return `
    <section class="card history">
      <div class="row"><span class="section">History</span>${tabs}</div>
      ${chart(current)}
      ${thin ? `<p class="sub">${thin}</p>` : `<p class="sub">Solid line: what was left at each check. Dashed: an even pace.</p>`}
    </section>`;
}

function chart(series) {
  const W = 336;
  const H = 132;
  const pad = { left: 30, right: 8, top: 8, bottom: 20 };
  const start = new Date(series.start).getTime();
  const end = new Date(series.end).getTime();
  const x = (t) => pad.left + ((t - start) / (end - start)) * (W - pad.left - pad.right);
  const y = (left) => pad.top + (1 - left / 100) * (H - pad.top - pad.bottom);
  const guides = [100, 50, 0]
    .map(
      (v) =>
        `<line class="guide" x1="${pad.left}" x2="${W - pad.right}" y1="${y(v)}" y2="${y(v)}"/><text class="axis" x="${pad.left - 6}" y="${y(v) + 3.5}" text-anchor="end">${v}%</text>`,
    )
    .join("");
  const points = series.points.map((p) => [x(new Date(p.at).getTime()), y(p.left), p]);
  const line =
    points.length > 1 ? `<polyline class="burn" points="${points.map(([px, py]) => `${px.toFixed(1)},${py.toFixed(1)}`).join(" ")}"/>` : "";
  const stamp = new Intl.DateTimeFormat(undefined, { weekday: "short", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  const dots = points
    .map(
      ([px, py, p], i) =>
        `<circle class="${i === points.length - 1 ? "now" : "seen"}" cx="${px.toFixed(1)}" cy="${py.toFixed(1)}" r="${i === points.length - 1 ? 2.5 : 4}"><title>${esc(stamp.format(new Date(p.at)))} · ${Math.floor(p.left)}% left</title></circle>`,
    )
    .join("");
  return `
    <svg class="chart" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="What was left over the current window">
      ${guides}
      <line class="even" x1="${x(start)}" y1="${y(100)}" x2="${x(end)}" y2="${y(0)}"/>
      <line class="reset" x1="${x(end)}" x2="${x(end)}" y1="${pad.top}" y2="${H - pad.bottom}"/>
      ${line}${dots}
      <text class="axis" x="${pad.left}" y="${H - 5}">${esc(stamp.format(new Date(start)))}</text>
      <text class="axis" x="${W - pad.right}" y="${H - 5}" text-anchor="end">Reset ${esc(stamp.format(new Date(end)))}</text>
    </svg>`;
}

/** Claude Code's own breakdown of what the usage went on. Useful now and then, so it stays folded. */
function activity(p) {
  if (!p.activity.length) return "";
  const index = Math.min(period, p.activity.length - 1);
  const current = p.activity[index];
  const tabs =
    p.activity.length > 1
      ? `<span class="segs">${p.activity
          .map(
            (a, i) =>
              `<button class="seg ${i === index ? "on" : ""}" data-period="${i}" data-focus="period-${i}">${esc(a.label.replace(/^last\s+/i, ""))}</button>`,
          )
          .join("")}</span>`
      : "";
  const counts = [
    current.requests != null ? `${current.requests.toLocaleString()} requests` : null,
    current.sessions != null ? `${current.sessions.toLocaleString()} sessions` : null,
  ]
    .filter(Boolean)
    .join(" · ");
  const items = current.items
    .map((item) => `<li><span class="share">${Math.round(item.share)}%</span><span>${esc(item.text)}</span></li>`)
    .join("");
  const tops = current.tops
    .map(
      (top) =>
        `<li class="also"><span class="share"></span><span>${esc(top.label)}: ${top.entries
          .map((e) => `${esc(e.text)} ${Math.round(e.share)}%`)
          .join(", ")}</span></li>`,
    )
    .join("");
  return `
    <section class="card activity">
      <button class="fold" data-act="fold" data-focus="fold" aria-expanded="${activityOpen}">
        <span class="section">Activity on this PC</span>${activityOpen ? "" : ICONS.open}
      </button>
      ${
        activityOpen
          ? `<div class="row counts"><span class="sub">${esc(counts)}</span>${tabs}</div>
             ${items || tops ? `<ul>${items}${tops}</ul>` : ""}
             ${p.activity_note ? `<p class="fine">${esc(p.activity_note)}</p>` : ""}`
          : ""
      }
    </section>`;
}

// -------------------------------------------------------------------- resets

function resetsScreen() {
  const group = (title, entries) =>
    entries.length
      ? `<section class="card resets"><div class="section">${title}</div>${entries
          .map((e) => `<div class="row"><span class="label">${esc(e.what)}</span><span class="when">${esc(e.when)}</span></div>`)
          .join("")}</section>`
      : "";
  const restores = view.resets.filter((e) => e.restores);
  const others = view.resets.filter((e) => !e.restores);
  return `
    <header class="top">
      ${iconButton("back", "Back", ICONS.back)}
      <div class="heads"><h1>Resets</h1><p>Soonest first</p></div>
    </header>
    ${group("Restores access", restores)}
    ${group(restores.length ? "Other resets" : "Coming up", others)}
    ${view.resets.length ? "" : `<section class="card"><p class="lone">No reset times are known yet.</p></section>`}`;
}

// ------------------------------------------------------------------ settings

function settingsScreen() {
  const interval = prefs ? prefs.interval_secs : 300;
  const apps = (prefs ? prefs.apps : [])
    .map(
      (a) => `
      <div class="setting">
        <label for="app-${a.id}">${esc(a.name)}<p class="sub">${a.installed ? `Read through ${esc(a.cli)}` : `${esc(a.cli)} is not installed`}</p></label>
        <input class="switch" id="app-${a.id}" data-app="${a.id}" data-focus="switch-${a.id}" type="checkbox" role="switch" ${a.tracked ? "checked" : ""} />
      </div>`,
    )
    .join("");
  return `
    <header class="top">
      ${iconButton("back", "Back", ICONS.back)}
      <div class="heads"><h1>Settings</h1></div>
    </header>
    <section class="card">
      <div class="section">Apps to track</div>
      ${apps}
      <p class="fine">The tray icon fills with the share of these apps that are ready to use.</p>
    </section>
    <section class="card">
      <div class="setting">
        <div>Check every<p class="sub">A check is a free status read. It uses no tokens.</p></div>
        <span class="segs">${INTERVALS.map(
          ([secs, label]) =>
            `<button class="seg ${secs === interval ? "on" : ""}" data-interval="${secs}" data-focus="interval-${secs}">${label}</button>`,
        ).join("")}</span>
      </div>
      <div class="setting">
        <label for="autostart">Start Sisa when I sign in to Windows</label>
        <input class="switch" id="autostart" data-focus="autostart" type="checkbox" role="switch" ${prefs && prefs.autostart ? "checked" : ""} />
      </div>
    </section>
    <section class="card about">
      <p><strong>Sisa${prefs ? ` ${esc(prefs.version)}` : ""}</strong> reads your limits through each app's official
      command-line tool on this PC. It never signs in for you, and nothing is sent to anyone but the app's own provider.</p>
      <p>Free software under the GPL-3.0. Based on Headroom by Kyle Zantos.</p>
    </section>
    <div class="foot end"><button class="button" data-act="quit" data-focus="quit">Quit Sisa</button></div>`;
}

// ------------------------------------------------------------------- drawing

function render() {
  if (!view) return;
  const shown = screen.name === "detail" ? view.providers.find((p) => p.provider === screen.provider) : null;
  if (screen.name === "detail" && !shown) screen = { name: "overview" };
  const html =
    screen.name === "detail"
      ? detail(shown)
      : screen.name === "resets"
        ? resetsScreen()
        : screen.name === "settings"
          ? settingsScreen()
          : overview();
  // Most refreshes change nothing. Leaving the page alone keeps focus, hover and scroll.
  if (html === drawnHtml) return;
  drawnHtml = html;
  const focused = document.activeElement?.dataset?.focus;
  app.innerHTML = html;
  if (focused) app.querySelector(`[data-focus="${CSS.escape(focused)}"]`)?.focus({ preventScroll: true });
  glideMeters();
  fit();
}

/**
 * A meter glides from its last drawn width, but only while it shows the same
 * limit. Anything else snaps: an old figure belonged to another allowance.
 */
function glideMeters() {
  const seen = new Map();
  for (const fill of app.querySelectorAll(".fill")) {
    const key = fill.dataset.key;
    const target = fill.style.width;
    seen.set(key, target);
    const before = drawn.get(key);
    if (before && before !== target) {
      fill.style.transition = "none";
      fill.style.width = before;
      void fill.offsetWidth;
      fill.style.transition = "";
      fill.style.width = target;
    }
  }
  for (const [key, width] of seen) drawn.set(key, width);
}

let fitted = 0;
function fit() {
  const height = Math.ceil(app.getBoundingClientRect().height);
  if (height !== fitted) {
    fitted = height;
    invoke("fit", { height });
  }
}

function go(next) {
  screen = next;
  document.scrollingElement.scrollTop = 0;
  render();
}

async function openDetail(provider) {
  history = [];
  charted = null;
  activityOpen = false;
  go({ name: "detail", provider });
  history = (await invoke("get_history", { provider })) || [];
  // Lead with the tightest limit's history.
  const p = view.providers.find((x) => x.provider === provider);
  const tightest = p?.limits.filter((l) => l.left != null).sort((a, b) => a.left - b.left)[0];
  charted = history.some((s) => s.limit === tightest?.id) ? tightest.id : (history[0]?.limit ?? null);
  render();
}

// -------------------------------------------------------------------- wiring

async function load() {
  view = await invoke("get_view");
  if (screen.name === "detail") {
    history = (await invoke("get_history", { provider: screen.provider })) || history;
  }
  render();
}

app.addEventListener("click", async (event) => {
  const target = event.target.closest("[data-act],[data-open],[data-period],[data-interval],[data-chart]");
  if (!target || target.disabled) return;
  const data = target.dataset;
  if (data.open) return openDetail(data.open);
  if (data.period != null) {
    period = Number(data.period);
    return render();
  }
  if (data.chart != null) {
    charted = data.chart;
    return render();
  }
  if (data.interval != null) {
    prefs.interval_secs = Number(data.interval);
    render();
    return invoke("set_interval", { secs: prefs.interval_secs });
  }
  switch (data.act) {
    case "check":
      return invoke("check_now", { provider: null });
    case "check-one":
      return invoke("check_now", { provider: screen.provider });
    case "settings":
      prefs = await invoke("get_preferences");
      return go({ name: "settings" });
    case "resets":
      return go({ name: "resets" });
    case "back":
      return go({ name: "overview" });
    case "fold":
      activityOpen = !activityOpen;
      return render();
    case "quit":
      return invoke("quit");
  }
});

app.addEventListener("change", async (event) => {
  const target = event.target;
  if (target.id === "autostart") {
    try {
      prefs.autostart = await invoke("set_autostart", { enabled: target.checked });
    } catch {
      prefs.autostart = !target.checked;
    }
  } else if (target.dataset.app) {
    const entry = prefs.apps.find((a) => a.id === target.dataset.app);
    entry.tracked = target.checked;
    await invoke("set_tracked", { provider: entry.id, tracked: entry.tracked });
    view = await invoke("get_view");
  } else {
    return;
  }
  render();
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    if (screen.name === "overview") invoke("hide");
    else go({ name: "overview" });
  } else if (event.key === "F5" || (event.ctrlKey && event.key.toLowerCase() === "r")) {
    event.preventDefault();
    invoke("check_now", { provider: screen.name === "detail" ? screen.provider : null });
  }
});

// The page is not a document: no context menu.
document.addEventListener("contextmenu", (event) => event.preventDefault());

if (tauri) {
  tauri.event.listen("sisa://changed", load);
  // Opening the flyout always starts from the overview.
  tauri.event.listen("sisa://shown", () => {
    screen = { name: "overview" };
    load();
  });
}
// Countdowns and ages move on their own; so do staleness and passed resets.
setInterval(load, 30000);
load().then(() => {
  const wanted = new URLSearchParams(location.search).get("screen") || window.SISA_DEMO_SCREEN;
  if (!tauri && wanted === "resets") go({ name: "resets" });
  else if (!tauri && wanted === "settings") invoke("get_preferences").then((p) => ((prefs = p), go({ name: "settings" })));
  else if (!tauri && wanted) openDetail(wanted);
});

// ---------------------------------------------------------------------- demo

/** Stands in for the app when the page is opened in a plain browser. */
async function demoInvoke(command, args) {
  const now = Date.now();
  const iso = (ms) => new Date(now + ms).toISOString();
  const H = 3600e3;
  if (command === "get_preferences") {
    return {
      interval_secs: 300,
      autostart: true,
      version: "0.2.0",
      apps: [
        { id: "claude", name: "Claude", cli: "Claude Code", tracked: true, installed: true },
        { id: "codex", name: "Codex", cli: "Codex CLI", tracked: true, installed: true },
        { id: "grok", name: "Grok", cli: "Grok CLI", tracked: true, installed: true },
        { id: "antigravity", name: "Antigravity", cli: "Antigravity CLI", tracked: true, installed: true },
      ],
    };
  }
  if (command === "get_history") {
    if (args.provider !== "claude") return [];
    const start = now - 131 * H;
    const curve = [0, 4, 9, 9, 15, 22, 22, 30, 41, 47, 47, 55, 61, 64];
    const fable = [0, 6, 14, 14, 22, 30, 30, 41, 55, 62, 62, 70, 76, 79];
    const points = (used) => used.map((u, i) => ({ at: new Date(start + (i * 131 * H) / (used.length - 1)).toISOString(), left: 100 - u }));
    return [
      { limit: "weekly", start: iso(-131 * H), end: iso(37 * H), points: points(curve) },
      { limit: "weekly:fable", start: iso(-131 * H), end: iso(37 * H), points: points(fable) },
    ];
  }
  if (command !== "get_view") return null;
  const limit = (id, label, left, severity, tick, reset, extra = {}) => ({
    id,
    label,
    state: "live",
    left,
    value: `${left}% left`,
    severity,
    reached: left === 0,
    reset,
    tick,
    pace: null,
    budget: null,
    ...extra,
  });
  return {
    headline: "Claude and Antigravity ready",
    subline: "Next reset · Codex in 58m",
    tally: "2 of 4 ready",
    not_set_up: [],
    resets: [
      { what: "Antigravity · Gemini", when: "in 16m · 19:16", restores: false },
      { what: "Codex · 5-hour", when: "in 58m · 19:58", restores: true },
      { what: "Claude · Weekly · Fable", when: "Mon 11:00 · in 1d 13h", restores: false },
      { what: "Grok · Weekly", when: "Tue 20:45 · in 3d 1h", restores: true },
      { what: "Antigravity · Gemini", when: "Wed 18:05 · in 3d 23h", restores: false },
      { what: "Codex · Weekly", when: "Sat 09:57 · in 6d 14h", restores: false },
    ],
    providers: [
      {
        provider: "claude",
        name: "Claude",
        plan: null,
        availability: "ready",
        status: "just now",
        checking: false,
        observed_at: iso(-20e3),
        failure: null,
        rows: [
          { type: "meter", label: "Weekly · All models", value: "36% left", left: 36, severity: "healthy", stale: false, tick: 22 },
          { type: "meter", label: "Weekly · Fable", value: "21% left", left: 21, severity: "low", stale: false, tick: 22 },
          { type: "text", text: "Both reset Mon 11:00 · in 1d 13h", aside: null },
        ],
        lead: [],
        limits: [
          limit("weekly", "Weekly · All models", 36, "healthy", 22, "Resets Mon 11:00 · in 1d 13h", {
            pace: "Using less than an even pace · 36% left, 22% expected",
            budget: "About 23% a day until reset",
          }),
          limit("weekly:fable", "Weekly · Fable", 21, "low", 22, "Resets Mon 11:00 · in 1d 13h", {
            pace: "On pace · 21% left, 22% expected",
            budget: "About 13% a day until reset",
          }),
        ],
        facts: [],
        activity: [
          {
            label: "Last 24h",
            requests: 239,
            sessions: 3,
            items: [
              { share: 79, text: "Start fresh when you switch tasks · run /clear" },
              { share: 13, text: "See what fills your context · run /context" },
            ],
            tops: [{ label: "Top subagents", entries: [{ share: 32, text: "fork" }, { share: 9, text: "general-purpose" }] }],
          },
          { label: "Last 7d", requests: 1204, sessions: 12, items: [], tops: [] },
        ],
        activity_note: "Approximate · sessions on this machine only · shares overlap",
      },
      {
        provider: "codex",
        name: "Codex",
        plan: "Plus",
        availability: "blocked",
        status: "Limit reached",
        checking: false,
        observed_at: iso(-20e3),
        failure: null,
        rows: [
          { type: "text", text: "5-hour session · 0% left · Resets in 58m · 19:58", aside: null },
          { type: "text", text: "Weekly · 69% left", aside: "2 full resets left" },
        ],
        lead: ["5-hour limit reached", "Resets in 58m · 19:58", "It resets on its own before either spare reset expires."],
        limits: [
          limit("session", "5-hour session", 0, "critical", null, "Limit reached · resets in 58m · 19:58"),
          limit("weekly", "Weekly", 69, "healthy", null, "Resets Sat 09:57 · in 6d 14h"),
        ],
        facts: [
          { label: "Full resets", value: "2", lines: ["Each restores the weekly and 5-hour limits.", "The first expires in 9h 12m · 05:11"] },
          { label: "Credits left", value: "60,846", lines: [] },
        ],
        activity: [],
        activity_note: null,
      },
      {
        provider: "grok",
        name: "Grok",
        plan: null,
        availability: "blocked",
        status: "Limit reached",
        checking: false,
        observed_at: iso(-20e3),
        failure: null,
        rows: [{ type: "text", text: "Weekly · 0% left · Resets Tue 20:45 · in 3d 1h", aside: null }],
        lead: ["Weekly limit reached", "Resets Tue 20:45 · in 3d 1h"],
        limits: [limit("weekly", "Weekly", 0, "critical", null, "Limit reached · resets Tue 20:45 · in 3d 1h")],
        facts: [{ label: "Share of use", value: "", lines: ["Grok Bot 99% · Grok Chat 1%"] }],
        activity: [],
        activity_note: null,
      },
      {
        provider: "antigravity",
        name: "Antigravity",
        plan: null,
        availability: "ready",
        status: "just now",
        checking: false,
        observed_at: iso(-20e3),
        failure: null,
        rows: [
          { type: "meter", label: "Gemini · Weekly", value: "77% left", left: 77, severity: "healthy", stale: false, tick: 56 },
          { type: "text", text: "Resets Wed 18:05 · in 3d 23h · 5-hour 90% left", aside: null },
          { type: "text", text: "Claude and GPT · 100% left in both windows", aside: null },
        ],
        lead: [],
        limits: [
          limit("gemini-5h", "Gemini · 5-hour", 90, "healthy", null, "Resets in 16m · 19:16"),
          limit("gemini-weekly", "Gemini · Weekly", 77, "healthy", 56, "Resets Wed 18:05 · in 3d 23h"),
          limit("3p-5h", "Claude and GPT · 5-hour", 100, "healthy", null, "No reset scheduled"),
          limit("3p-weekly", "Claude and GPT · Weekly", 100, "healthy", null, "No reset scheduled"),
        ],
        facts: [],
        activity: [],
        activity_note: null,
      },
    ],
  };
}
