// The flyout. It draws whatever the app's engine last decided may be shown
// (`get_view`), and formats times itself so they follow the system locale and
// keep counting down between readings. It never talks to Claude Code.

const tauri = window.__TAURI__;
const invoke = tauri ? tauri.core.invoke : demoInvoke;
const app = document.getElementById("app");

let view = null;
let prefs = null;
let screen = "usage";
let period = 0;
/** Last drawn fill width per limit, so a meter can glide to its new value. */
const drawn = new Map();

const ICONS = {
  check: '<svg viewBox="0 0 16 16"><path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9"/><path d="M13.5 2.5v3h-3"/></svg>',
  settings:
    '<svg viewBox="0 0 16 16"><path d="M2.5 4.5h6m3 0h2M2.5 11.5h2m3 0h6"/><circle cx="10" cy="4.5" r="1.5"/><circle cx="6" cy="11.5" r="1.5"/></svg>',
  back: '<svg viewBox="0 0 16 16"><path d="M9.5 3.5 5 8l4.5 4.5"/></svg>',
};

const INTERVALS = [
  [120, "2 min"],
  [300, "5 min"],
  [900, "15 min"],
];

// ---------------------------------------------------------------- formatting

const esc = (text) =>
  String(text).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/** Whole percent left, rounded down so it never overstates. */
function percent(left) {
  if (left <= 0) return "0";
  if (left < 1) return "<1";
  return String(Math.floor(left));
}

function countdown(ms) {
  const minutes = Math.floor(ms / 60000);
  if (minutes < 1) return "<1m";
  const days = Math.floor(minutes / 1440);
  const hours = Math.floor((minutes % 1440) / 60);
  const mins = minutes % 60;
  if (days > 0) return hours > 0 ? `${days}d ${hours}h` : `${days}d`;
  if (hours > 0) return `${hours}h ${String(mins).padStart(2, "0")}m`;
  return `${mins}m`;
}

function age(ms) {
  const secs = Math.floor(ms / 1000);
  if (secs < 60) return "just now";
  if (secs < 3600) return `${Math.floor(secs / 60)}m ago`;
  if (secs < 86400) return `${Math.floor(secs / 3600)}h ago`;
  return `${Math.floor(secs / 86400)}d ago`;
}

const timeOf = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
const dayOf = new Intl.DateTimeFormat(undefined, { weekday: "short" });
const dateOf = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

/** "16:30" today, "Mon 11:00" within a week, "Dec 14 11:00" beyond. */
function clock(at, now) {
  const midnight = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((midnight(at) - midnight(now)) / 86400000);
  if (days === 0) return timeOf.format(at);
  if (days > 0 && days < 7) return `${dayOf.format(at)} ${timeOf.format(at)}`;
  return `${dateOf.format(at)} ${timeOf.format(at)}`;
}

// ------------------------------------------------------------------- drawing

function render() {
  if (!view) return;
  app.innerHTML = screen === "settings" ? settingsScreen() : usageScreen();
  glideMeters();
  fit();
}

function usageScreen() {
  const now = new Date();
  const checking = view.providers.some((p) => p.checking);
  return `
    <header class="top">
      <h1>Usage</h1>
      <button class="icon" data-act="check" title="Check now" aria-label="Check now" ${checking ? "disabled" : ""}>${ICONS.check}</button>
      <button class="icon" data-act="settings" title="Settings" aria-label="Settings">${ICONS.settings}</button>
    </header>
    ${view.providers.map((p) => providerCard(p, now)).join("")}`;
}

function providerCard(p, now) {
  let status = "";
  if (p.checking) status = "Checking…";
  else if (p.observed_at) {
    const since = age(now - new Date(p.observed_at));
    status = p.status === "live" ? since : `Last reading ${since}`;
  }

  let body = "";
  if (p.failure) {
    body += `
      <div class="trouble">
        <strong>${esc(p.failure.title)}</strong>
        <p>${esc(p.failure.hint)}</p>
        <button class="button" data-act="check" ${p.checking ? "disabled" : ""}>Check again</button>
      </div>`;
  } else if (p.status === "pending") {
    body += `<p class="quiet">${p.checking ? "Reading your limits from Claude Code…" : "No reading yet"}</p>`;
  }
  if (p.blocked) {
    const until = p.blocked_until ? ` · back ${clock(new Date(p.blocked_until), now)}` : "";
    body += `<div class="blocked">Limit reached${until}</div>`;
  }
  body += p.limits.map((l) => limitRow(l, now)).join("");
  if (p.limits.some(hasTick)) {
    body += `<div class="legend"><i></i>Where an even pace would leave you</div>`;
  }
  body += activity(p);

  return `
    <section class="card">
      <div class="head">
        <span class="mark"></span>
        <span class="name">${esc(p.name)}</span>
        ${p.plan ? `<span class="plan">${esc(p.plan)}</span>` : ""}
        <span class="status">${esc(status)}</span>
      </div>
      ${body}
    </section>`;
}

/** The tick is left out at the very ends, where it would only smudge the track. */
const hasTick = (l) => l.pace && l.pace.even_left > 1 && l.pace.even_left < 99;

function limitRow(l, now) {
  const expired = l.state === "expired";
  const value = expired ? "—" : `<b>${percent(l.left)}%</b> left`;
  const width = expired ? 0 : Math.max(0, Math.min(100, l.left));

  let reset;
  if (expired) {
    reset = "Reset time passed · waiting for a new reading";
  } else if (l.resets_at) {
    const at = new Date(l.resets_at);
    const lead = l.reached ? "Limit reached · resets" : "Resets";
    // A session is hours away, so lead with the countdown. A week leads with the day.
    reset =
      l.kind === "session"
        ? `${lead} in ${countdown(at - now)} · ${clock(at, now)}`
        : `${lead} ${clock(at, now)} · in ${countdown(at - now)}`;
  } else {
    reset = l.reached ? "Limit reached · reset time unavailable" : "Reset time unavailable";
  }

  const tip = l.pace
    ? `An even pace would leave ${Math.round(l.pace.even_left)}% now. You have ${percent(l.left)}%.`
    : "";
  const faster = l.pace && !l.pace.early && l.pace.standing === "faster";

  return `
    <div class="limit ${l.state} ${l.severity ? `sev-${l.severity}` : ""}">
      <div class="row">
        <span class="label">${esc(l.label)}</span>
        <span class="value">${value}</span>
      </div>
      <div class="meter" title="${esc(tip)}" role="img" aria-label="${esc(tip || l.label)}">
        <div class="fill" data-key="${esc(l.id)}|${esc(l.resets_at || "")}" style="width:${width}%"></div>
        ${hasTick(l) ? `<i class="tick" style="left:${l.pace.even_left}%"></i>` : ""}
      </div>
      <div class="sub">${esc(reset)}</div>
      ${faster ? `<div class="sub pace">Using faster than an even pace</div>` : ""}
    </div>`;
}

function activity(p) {
  if (!p.activity.length) return "";
  const index = Math.min(period, p.activity.length - 1);
  const current = p.activity[index];
  const tabs =
    p.activity.length > 1
      ? `<span class="segs">${p.activity
          .map(
            (a, i) =>
              `<button class="seg ${i === index ? "on" : ""}" data-period="${i}">${esc(a.label.replace(/^last\s+/i, ""))}</button>`,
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
    <div class="activity">
      <div class="row">
        <span class="section">What it went on</span>
        ${tabs}
      </div>
      ${counts ? `<div class="counts">${esc(counts)}</div>` : ""}
      ${items || tops ? `<ul>${items}${tops}</ul>` : ""}
      ${p.activity_note ? `<p class="note">${esc(p.activity_note)}</p>` : ""}
    </div>`;
}

function settingsScreen() {
  const interval = prefs ? prefs.interval_secs : 300;
  return `
    <header class="top">
      <button class="icon" data-act="back" title="Back" aria-label="Back">${ICONS.back}</button>
      <h1>Settings</h1>
    </header>
    <section class="card">
      <div class="setting">
        <div>
          <div>Check every</div>
          <p class="quiet">A check is a free status read. It uses no tokens.</p>
        </div>
        <span class="segs">${INTERVALS.map(
          ([secs, label]) =>
            `<button class="seg ${secs === interval ? "on" : ""}" data-interval="${secs}">${label}</button>`,
        ).join("")}</span>
      </div>
      <div class="setting">
        <label for="autostart">Start Sisa when I sign in to Windows</label>
        <input class="switch" id="autostart" type="checkbox" role="switch" ${prefs && prefs.autostart ? "checked" : ""} />
      </div>
    </section>
    <section class="card about">
      <p><strong>Sisa${prefs ? ` ${esc(prefs.version)}` : ""}</strong> reads your limits from the official Claude Code
      app on this PC. It never signs in for you, and nothing leaves this computer.</p>
      <p>Free software under the GPL-3.0. Based on Headroom by Kyle Zantos.</p>
    </section>
    <div class="foot"><button class="button" data-act="quit">Quit Sisa</button></div>`;
}

/**
 * A meter glides from its last drawn width, but only between two readings of
 * the same window. Across a reset it snaps: the old figure belonged to an
 * allowance that no longer exists.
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
  if (screen === "usage") {
    drawn.clear();
    for (const [key, width] of seen) drawn.set(key, width);
  }
}

let fitted = 0;
function fit() {
  const height = Math.ceil(app.getBoundingClientRect().height);
  if (height !== fitted) {
    fitted = height;
    invoke("fit", { height });
  }
}

// -------------------------------------------------------------------- wiring

async function load() {
  view = await invoke("get_view");
  render();
}

app.addEventListener("click", async (event) => {
  const target = event.target.closest("[data-act],[data-period],[data-interval]");
  if (!target || target.disabled) return;
  if (target.dataset.period != null) {
    period = Number(target.dataset.period);
    render();
  } else if (target.dataset.interval != null) {
    prefs.interval_secs = Number(target.dataset.interval);
    render();
    await invoke("set_interval", { secs: prefs.interval_secs });
  } else if (target.dataset.act === "check") {
    await invoke("check_now");
  } else if (target.dataset.act === "settings") {
    prefs = await invoke("get_preferences");
    screen = "settings";
    render();
  } else if (target.dataset.act === "back") {
    screen = "usage";
    render();
  } else if (target.dataset.act === "quit") {
    await invoke("quit");
  }
});

app.addEventListener("change", async (event) => {
  if (event.target.id !== "autostart") return;
  try {
    prefs.autostart = await invoke("set_autostart", { enabled: event.target.checked });
  } catch {
    prefs.autostart = !event.target.checked;
  }
  render();
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    if (screen === "settings") {
      screen = "usage";
      render();
    } else {
      invoke("hide");
    }
  } else if (event.key === "F5" || (event.ctrlKey && event.key.toLowerCase() === "r")) {
    event.preventDefault();
    invoke("check_now");
  }
});

// The page is not a document: no context menu, no text dragging.
document.addEventListener("contextmenu", (event) => event.preventDefault());

if (tauri) {
  tauri.event.listen("sisa://changed", load);
  tauri.event.listen("sisa://shown", () => {
    screen = "usage";
    load();
  });
}
// Countdowns and ages move on their own; so do staleness and passed resets.
setInterval(load, 30000);
load();

// ---------------------------------------------------------------------- demo

/** Stands in for the app when the page is opened in a plain browser. */
async function demoInvoke(command) {
  if (command === "get_preferences") return { interval_secs: 300, autostart: true, version: "0.1.0" };
  if (command !== "get_view") return null;
  const now = Date.now();
  const reset = new Date(now + 38.3 * 3600e3).toISOString();
  const limit = (id, label, scope, left, severity, evenLeft) => ({
    id,
    label,
    kind: "weekly",
    scope,
    state: "live",
    left,
    severity,
    reached: false,
    resets_at: reset,
    pace: { elapsed: 1 - evenLeft / 100, even_left: evenLeft, gap: left - evenLeft, standing: "slower", early: false },
  });
  return {
    now: new Date(now).toISOString(),
    revision: 1,
    summary: {},
    tray: {},
    providers: [
      {
        provider: "claude",
        name: "Claude",
        plan: null,
        status: "live",
        checking: false,
        paused: false,
        observed_at: new Date(now - 2 * 60e3).toISOString(),
        failure: null,
        limits: [
          limit("weekly", "Weekly · All models", { type: "account" }, 38, "healthy", 22.8),
          limit("weekly:fable", "Weekly · Fable", { type: "model", name: "Fable" }, 23, "low", 22.8),
        ],
        blocked: false,
        blocked_until: null,
        activity: [
          {
            label: "Last 24h",
            requests: 187,
            sessions: 3,
            items: [
              { share: 66, text: "Start fresh when you switch tasks · run /clear" },
              { share: 16, text: "Ask Read for less · up to 15k tokens, 5 times" },
              { share: 13, text: "See what fills your context · run /context" },
            ],
            tops: [{ label: "Top subagents", entries: [{ share: 50, text: "fork" }, { share: 15, text: "general-purpose" }] }],
          },
          { label: "Last 7d", requests: 1204, sessions: 12, items: [{ share: 68, text: "Start fresh when you switch tasks · run /clear" }], tops: [] },
        ],
        activity_note: "Approximate · sessions on this machine only · shares overlap",
      },
    ],
  };
}
