"use strict";

// One compact Windows view of the same subscription and device snapshots.
// Nothing in the render path runs a provider or takes another device sample.
const overviewWidget = (() => {
  const minute = 60_000, hour = 60 * minute, freshFor = 15 * minute;
  const busy = () => devicePanel.busy() || view.providers.some(p => p.checking)
    || ["loading", "login"].includes(view.higgsfield?.phase);
  let expiry;
  const stop = () => clearTimeout(expiry);
  const percent = n => n > 0 && n < 1 ? "<1%" : Math.floor(n) + "%";
  const freePercent = n => n > 0 && n < 1 ? "<1%" : Math.round(n) === 20 ? "<20%" : Math.round(n) + "%";
  const title = text => `title="${esc(text)}" aria-label="${esc(text)}"`;
  const open = id => `data-act="devices" data-id="${esc(id)}"`;
  const focus = key => `data-focus="overview-${esc(key)}"`;
  const size = bytes => {
    const gib = bytes / 2 ** 30;
    if (gib > 0 && gib < .1) return "<0.1";
    return String(gib >= 100 ? Math.round(gib) : Math.round(gib * 10) / 10);
  };
  function accountName(p) {
    const label = nicknameFor(p.provider);
    if (!label) return p.name;
    const family = brand(p.provider);
    const duplicate = accountsFor(family).some(a => a.id !== p.provider && nicknameFor(a.id) === label);
    return duplicate ? p.name : providerName(family) + " " + label;
  }

  function subscription(p, now, change, reminders) {
    const weekly = brand(p.provider) === "claude";
    const name = accountName(p) + (weekly ? " · Weekly" : "");
    const checked = Date.parse(p.observed_at);
    const date = subscriptions.next(p.provider);
    // Never silently substitute Claude's Fable window for its account week.
    const windows = p.limits.filter(q => !isHidden(p,q) && Number.isFinite(q.left)
      && q.left >= 0 && q.left <= 100 && (weekly ? q.scope.type === "account" && q.kind === "weekly"
        : q.scope.type !== "model"));
    const expired = q => q.state === "expired" || Date.parse(q.resets_at) <= now;
    const limit = windows.filter(q => !expired(q)).sort((a,b) => a.left - b.left)[0];
    const state = date?.days < 0 ? "Ended"
      : !Number.isFinite(checked) ? "No report"
      : p.failure || now - checked > freshFor || checked - now > minute || limit?.state === "stale" ? "Saved"
      : windows.some(expired) ? "Reset due"
      : !limit || limit.state !== "live" || p.availability === "unknown" ? "No report" : "";
    if (!state) {
      change(checked + freshFor + 1);
      for (const q of windows) {
        const at = Date.parse(q.resets_at);
        if (!Number.isFinite(at)) continue;
        change(at);
        if (q.reached || q.left <= 0 || p.availability !== "ready" || q.state !== "live") continue;
        change(at - hour);
        if (at > now && at - now <= hour) {
          const label = limit === q && q.scope.type === "account" ? name : name + " · " + shortLabel(q);
          reminders.push({p, label, q, at});
        }
      }
    }
    return {p, name, limit, state, low:!state && limit.left < 10};
  }

  function aiRow({p, name, limit, state, low}) {
    const left = limit ? percent(limit.left) : "—";
    const reset = state || resetTime(limit).replace(/ 0[mh]$/, "");
    const label = [name, limit?.label, limit && left + " left", state || limit?.reset].filter(Boolean).join(" · ");
    return `<button class="overview-ai-row${state ? " saved" : low ? " low" : ""}"
      data-id="${esc(p.provider)}" ${details(p)} ${title(label)}>
      <span>${icon(p.provider)}<span class="overview-name"><b>${esc(name)}</b>
      ${limit ? `<i style="--fill:${limit.left}%" aria-hidden="true"></i>` : ""}</span></span>
      <strong>${esc(left)}</strong><span>${esc(reset)}</span></button>`;
  }

  function creditsRow() {
    const {value, saved, title:label, control, date} = creditTile();
    const when = date ? date.verb + " " + calendar.format(new Date(date.date + "T12:00:00")) : "Set date";
    return `<button class="overview-ai-row overview-credit${saved ? " saved" : ""}" data-id="higgsfield"
      data-act="${control}" ${focus("higgsfield")} ${title(label)}>
      <span>${icon("higgsfield")}<b>Higgsfield</b></span><strong>${esc(value)}</strong>
      <span>${saved ? "Saved" : control === "edit-subscription" ? esc(when) : "—"}</span></button>`;
  }

  function devices(now, change) {
    let tightest;
    const rows = devicePanel.overview(now).map(d => {
      change(d.expiresAt);
      const labels = [d.name, d.state];
      function capacity(c, kind) {
        if (!c || !(c.total > 0) || !(c.available >= 0 && c.available <= c.total)) return "<span>—</span>";
        const ratio = c.available / c.total;
        const low = !d.state && c.available * 5 < c.total;
        if (low && (!tightest || ratio < tightest.ratio)) {
          tightest = {ratio, id:d.id, label:`${d.name} ${kind} free`};
        }
        const free = size(c.available), total = size(c.total);
        labels.push(`${kind} · ${free} of ${total} GiB free`);
        return `<span class="overview-size${low ? " low" : ""}"><strong>${esc(free)}</strong> / ${esc(total)}</span>`;
      }
      const ram = capacity(d.ram,"RAM"), disk = capacity(d.disk,d.diskName || "disk");
      return `<button class="overview-device-row${d.state ? " saved" : ""}" ${open(d.id)}
        ${focus("device-" + d.id)} ${title(labels.filter(Boolean).join(" · "))}>
        <span>${d.icon}<b dir="auto">${esc(d.name)}</b>${d.state ? `<small>${esc(d.state)}</small>` : ""}</span>
        ${ram}${disk}</button>`;
    });
    return {rows, tightest};
  }

  function attention(low, tightest, reminder, now) {
    const alert = (kind, target, value, label) =>
      `<button class="overview-alert-${kind}" ${target} ${focus("low-" + kind)} ${title(value + " " + label)}>
        <strong>${esc(value)}</strong><span>${esc(label)}</span></button>`;
    let out = "";
    if (low || tightest) {
      const quotaName = low?.limit.scope.type === "pool" ? low.name + " · " + low.limit.scope.name : low?.name;
      out += `<div class="overview-alerts">
        ${low ? alert("ai",`data-open="${esc(low.p.provider)}"`,percent(low.limit.left),quotaName + " left") : ""}
        ${tightest ? alert("device",open(tightest.id),freePercent(tightest.ratio*100),tightest.label) : ""}
        </div>`;
    }
    if (reminder) {
      const {p, label, q, at} = reminder;
      const when = display.reset_clock ? "Resets " + localTime(at) : "Resets in " + Math.ceil((at-now)/minute) + "m";
      const text = `${label} · ${percent(q.left)} left`;
      out += `<button class="overview-reminder" data-open="${esc(p.provider)}" ${focus("reset")}
        ${title(text + " · " + when)}>${icon("clock")}<b>${esc(text)}</b><span>${esc(when)}</span></button>`;
    }
    return out;
  }

  function render(apps, tabs) {
    const now = Date.now();
    let next = Infinity;
    const change = at => { if (at > now && at < next) next = at; };
    const reminders = [];
    const rows = apps.map(p => subscription(p, now, change, reminders));
    const low = rows.filter(r => r.low).sort((a,b) => a.limit.left - b.limit.left)[0];
    const reminder = reminders.filter(r => r.q !== low?.limit).sort((a,b) => a.at - b.at)[0];
    const fleet = devices(now, change);
    // Expire saved readings between regular clock repaints, never fetch on a timer.
    if (visible && next - now < 30_000) expiry = setTimeout(() => {
      if (visible && page === "mini" && miniMode === "overview") refresh();
    }, next - now);
    const checking = busy();
    const checked = freshness(apps);
    const stamp = checked.startsWith("Updated ") ? checked.slice(8) : "";
    const ai = rows.map(aiRow).join("") + (view.higgsfield?.enabled ? creditsRow() : "");
    // Reserve space for both highlights and the reminder in the 580px native
    // window. Keep the first five computers in view even with all nine plans.
    const count = rows.length + Number(!!view.higgsfield?.enabled) + Math.min(fleet.rows.length, 5);
    const height = Math.min(32, Math.floor(340 / count));
    return `<div class="mini-overview" style="--overview-row:${height}px">
      <header>${grip()}${tabs}<span class="muted" title="${esc(checked)}">${checking ? "Checking…" : esc(stamp)}</span>
        ${button("overview-refresh","Refresh AI and devices without sharing (F5)","check",disabled(checking))}
        ${button("expand","Open dashboard","expand")}${minimizeButton()}${hideButton()}</header>
      ${attention(low, fleet.tightest, reminder, now)}
      <div class="overview-columns"><h2>AI</h2><span>Left</span><span>Resets ${display.reset_clock ? "at" : "in"}</span></div>
      ${ai || '<button class="link" data-act="settings">Choose subscriptions</button>'}
      <div class="overview-columns devices"><h2>Devices ${button("device-manage","Manage devices","settings")}</h2>
        <span>RAM free <small>GiB</small></span><span>Disk free <small>GiB</small></span></div>
      <div class="overview-machines">${fleet.rows.join("")}</div>
    </div>`;
  }
  return {render, busy, stop};
})();
