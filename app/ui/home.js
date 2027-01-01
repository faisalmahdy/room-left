"use strict";

// Home, laid out like the Android app: one sentence on what to use first or
// what needs you, a row for every subscription and device, the next 24 hours
// on a line, the week ahead, and the five sections along the bottom.
// The readings and the sentence come from glance.js, so the floating widget
// and this page always agree. Nothing in here runs a provider or samples a device.
const home = (() => {
  const minute = 60_000, hour = 60 * minute, day = 24 * hour;
  const SHOWN = 3, DAYS = 8, LOCAL = "this-computer";
  let picked = null, sentence = null;

  const noon = date => new Date(date + "T12:00:00");
  const list = names => names.length < 3 ? names.join(" and ") : names.slice(0, -1).join(", ") + " and " + names.at(-1);
  const daysTo = (at, now) => Math.round((new Date(at).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / day);
  // 48m, 2h 34m, 3d 12h: the two units that matter, never more.
  function span(at, now) {
    const m = Math.max(1, Math.ceil((at - now) / minute));
    if (m < 60) return m + "m";
    const [big, small, a, b] = m < 1440 ? [Math.floor(m / 60), m % 60, "h", "m"] : [Math.floor(m / 1440), Math.floor(m / 60) % 24, "d", "h"];
    return big + a + (small ? " " + small + b : "");
  }
  const readable = c => c?.total > 0 && c.available >= 0 && c.available <= c.total ? c : null;
  const about = (...facts) => esc(facts.flat().filter(Boolean).join(" · "));
  const bar = (share, tone = "") => `<i class="bar${tone ? " " + tone : ""}" style="--left:${Math.min(100, Math.max(0, share)).toFixed(1)}%"></i>`;

  // Out of five, how many can be used this minute. Saved readings make no such claim.
  function ready(all, now) {
    const own = all.ai.filter(i => i.kind === "ai");
    if (!own.length || own.every(i => !i.known || i.old)) return null;
    return {count:own.filter(i => i.known && !i.out && usable(i.p) && !i.p.failure).length, total:own.length};
  }

  function subscription(i, now) {
    if (i.kind === "credit") {
      // A balance has no window, so nothing goes under "Resets in". The plan date sits by the name.
      const when = i.plan ? " · " + i.plan.verb.toLowerCase() + " " + calendar.format(noon(i.plan.date)) : "";
      return `<button class="row balance${i.old ? " old" : ""}${i.known ? "" : " blank"}" ${i.attrs} data-row="${esc(i.id)}" title="${about(i.title, i.facts)}">
        <span class="face">${i.mark}</span><span class="who"><span class="name" dir="auto">${esc(i.name)}</span><small>Credits${esc(when)}</small></span>
        <b class="left">${esc(i.value)}</b><span class="when"></span></button>`;
    }
    const l = i.limit, at = Date.parse(l?.resets_at);
    // Claude has two windows. Say which one the figure is about.
    const name = i.name + (l && brand(i.id) === "claude" ? " · " + shortLabel(l) : "");
    const left = !i.known ? i.value : i.out ? "Out" : i.value;
    const when = !i.known ? "" : i.out ? (Number.isFinite(i.back) ? span(i.back, now) : "") : at > now ? span(at, now) : "";
    // An account that ran out shows how much of the wait is behind it.
    const served = i.out && Number.isFinite(i.back) && windowMinutes[l.kind] ? 100 - (i.back - now) / minute / windowMinutes[l.kind] * 100 : 0;
    const flags = ["ai", i.tone, i.lit && "lit", i.old && "old", i.out && "out", !i.known && "blank"].filter(Boolean).join(" ");
    return `<button class="row ${flags}" data-open="${esc(i.id)}" data-focus="home-${esc(i.id)}" data-row="${esc(i.id)}" title="${about(i.title, i.facts)}" aria-label="${about(i.title, i.facts)}">
      <span class="face">${i.mark}</span>
      <span class="who"><span class="name" dir="auto">${esc(name)}</span>${i.lit ? '<em class="tag">Use first</em>' : ""}${i.known ? bar(i.out ? served : l.left, i.out ? "served" : "") : ""}</span>
      <b class="left">${esc(left)}</b><span class="when${i.out ? " back" : ""}">${esc(when)}</span></button>`;
  }

  function machine(i, now) {
    const mine = i.id === LOCAL, {ram, disk, sample} = i.d;
    // CPU says nothing once it is old.
    // This computer's own figure is filled in by load(), so a new one never redraws the page.
    const theirs = Number.isFinite(sample?.cpu) ? sample.cpu : null;
    const cpu = mine || i.old ? null : theirs;
    const cell = (c, low) => {
      const r = readable(c);
      return r ? `<span class="cap${low ? " low" : ""}"><span><b>${glance.gib(r.available)}</b> / ${glance.gib(r.total)}</span>${bar(r.available / r.total * 100, low ? "low" : "")}</span>` : '<span class="cap none">–</span>';
    };
    const flags = ["device", i.tone, i.lit && "lit", i.old && "old", i.offline && "offline", !i.known && "blank"].filter(Boolean).join(" ");
    const figures = i.offline ? '<span class="note">Offline</span>'
      : !i.known ? `<span class="note">${esc(i.d.state === "No report" ? "No report" : "Not read yet")}</span>`
      : `<span class="cpu${cpu >= 90 ? " low" : ""}"${mine ? " data-load" : ""}>${cpu != null ? Math.round(cpu) + "%" : "–"}</span>${cell(ram, i.tightRam)}${cell(disk, i.tightDisk)}`;
    const facts = about(i.title, i.facts, cpu != null && "CPU " + Math.round(cpu) + "% busy", !mine && Number.isFinite(i.checked) && "Read " + glance.ago(i.checked, now));
    return `<button class="row ${flags}" data-act="devices" data-id="${esc(i.id)}" data-focus="home-${esc(i.id)}" data-row="${esc(i.id)}" title="${facts}" aria-label="${facts}">
      <span class="face">${i.mark}</span><span class="name" dir="auto">${esc(i.label)}</span>${figures}</button>`;
  }

  // What happens at a known clock time in the next 24 hours: a window refills,
  // an account comes back, a reset credit runs out. A reset time stays true
  // after its reading ages, so a saved one counts for a day.
  function moments(all, now) {
    const found = [], soon = at => at > now && at - now <= day;
    for (const i of all.ai) {
      // A plan that ended has nothing coming back.
      if (i.kind !== "ai" || !(now - i.checked < day) || i.plan?.days < 0) continue;
      const back = i.out && Number.isFinite(i.back) ? i.back : null, groups = new Map();
      for (const l of i.p.limits) {
        const at = Date.parse(l.resets_at);
        if (isHidden(i.p, l) || l.state === "expired" || !soon(at)) continue;
        groups.set(at, [...(groups.get(at) || []), shortLabel(l)]);
      }
      for (const [at, labels] of groups) found.push({at, id:i.id, mark:i.mark,
        text:at === back ? `${i.name} is back` : `${i.name} ${labels.join(", ")} ${labels.length === 1 ? "refills" : "refill"}`});
      if (back && soon(back) && !groups.has(back)) found.push({at:back, id:i.id, mark:i.mark, text:`${i.name} is back`});
      const credits = currentCredits(i.p), counts = new Map();
      for (const e of credits?.grants ? credits.grants.map(g => ({at:g.expires_at, count:g.count})) : credits?.expiries || []) {
        const at = Date.parse(e.at);
        if (soon(at)) counts.set(at, (counts.get(at) || 0) + e.count);
      }
      for (const [at, count] of counts) found.push({at, id:i.id, mark:i.mark, warn:true,
        text:`${count} ${i.name} reset ${count === 1 ? "credit expires" : "credits expire"}`});
    }
    return found.sort((a, b) => a.at - b.at);
  }

  // The first hours matter most, so they get the most room: now, 1h, 3h, 6h, 12h, 24h.
  const place = minutes => Math.sqrt(Math.min(1440, Math.max(0, minutes)) / 1440) * 100;
  function today(all, now) {
    const events = moments(all, now), shown = events.slice(0, SHOWN), more = events.length - shown.length;
    let edge = -10;
    const pins = events.map(e => {
      // Two knots never sit on top of each other. The later one steps aside.
      const left = edge = Math.min(100, Math.max(place((e.at - now) / minute), edge + 6.5));
      return `<span class="knot${e.warn ? " warn" : ""}" style="left:${left.toFixed(2)}%">${e.mark}</span>`;
    }).join("");
    const ticks = [[0, "now"], [60, "1h"], [180, "3h"], [360, "6h"], [720, "12h"], [1440, "24h"]].map(([m, name]) =>
      `<i style="left:${place(m).toFixed(2)}%"><span>${name}</span></i>`).join("");
    const rows = shown.map(e => `<li><button data-open="${esc(e.id)}" data-focus="moment-${esc(e.id)}-${e.at}"><time>${shortTime.format(e.at)}</time>${e.mark}
      <span class="what${e.warn ? " warn" : ""}">${esc(e.text)}</span><small>${span(e.at, now)}</small></button></li>`).join("");
    return `<section class="today" aria-label="Today">
      <div class="card-head"><h3>Today</h3><span>${weekday.format(now)}, ${calendar.format(now)}</span>
        <button class="link" data-act="resets" data-focus="resets">${more > 0 ? `${more} more today` : "Credits &amp; resets"}${icon("next")}</button></div>
      <div class="dayline" aria-hidden="true"><div>${pins}${ticks}</div></div>
      ${rows ? `<ol class="moments">${rows}</ol>` : '<p class="quiet">Nothing refills or runs out in the next 24 hours.</p>'}</section>`;
  }

  // Today and the seven days after it. Long windows refill, plans renew or end.
  function week(all, now) {
    const days = Array.from({length:DAYS}, (_, n) => ({n, at:new Date(now).setHours(12, 0, 0, 0) + n * day, refill:[], renew:[], end:[]}));
    const add = (at, kind, i) => { const d = days[daysTo(at, now)]; if (d && at > now && !d[kind].includes(i)) d[kind].push(i); };
    for (const i of all.ai) {
      if (i.plan?.days < 0) continue;
      for (const l of i.p?.limits || []) if (l.kind !== "session" && l.scope.type !== "model" && l.resets_at && !isHidden(i.p, l)) add(Date.parse(l.resets_at), "refill", i);
      if (i.plan?.days >= 0) add(Date.parse(i.plan.date + "T23:59:00"), i.plan.monthly ? "renew" : "end", i);
    }
    const said = d => ["refill", "renew", "end"].filter(k => d[k].length).map(k => list(d[k].map(i => i.name)) + " " + k + (d[k].length === 1 ? "s" : ""));
    const busy = days.filter(d => said(d).length);
    const on = busy.find(d => d.n === picked) || busy[0];
    const when = d => d.n === 0 ? "Today" : d.n === 1 ? "Tomorrow" : weekday.format(d.at) + " " + calendar.format(d.at);
    const cells = days.map(d => {
      const marks = [...new Set([...d.end, ...d.refill, ...d.renew].map(i => i.id))].slice(0, 3).map(id => all.ai.find(i => i.id === id).mark).join("");
      const label = said(d), name = d.n === 0 ? "Today" : weekday.format(d.at), date = new Date(d.at).getDate();
      const body = `<span class="marks">${marks}</span><i></i><small>${name}</small><b>${date}</b>`;
      return label.length ? `<button class="date${d.end.length ? " ends" : ""}${d === on ? " on" : ""}" data-act="home-day" data-id="${d.n}" data-focus="day-${d.n}"
          aria-pressed="${d === on}" title="${esc(when(d) + " · " + label.join(". "))}" aria-label="${esc(when(d) + " · " + label.join(". "))}">${body}</button>`
        : `<span class="date idle">${body}</span>`;
    }).join("");
    // The chosen day is spelled out beside the heading.
    const told = on ? when(on) + " · " + said(on).join(". ") : "Nothing refills, renews or ends this week.";
    return `<section class="week" aria-label="Next 7 days">
      <div class="card-head"><h3>Next 7 days</h3><p class="quiet" aria-live="polite" title="${esc(told)}">${on ? `<b>${esc(when(on))}</b> · ${esc(said(on).join(". "))}` : told}</p></div>
      <div class="dates">${cells}</div></section>`;
  }

  function tabs() {
    const tab = (act, name, glyph, on = false) => `<button class="tab${on ? " on" : ""}" data-act="${act}" data-focus="tab-${act}"${on ? ' aria-current="page"' : ""}>${icon(glyph)}<span>${name}</span></button>`;
    return `<nav class="tabs" aria-label="Sections">${tab("home-top", "Glance", "eye", true)}${tab("overview", "Limits", "bars")}
      ${tab("devices", "Devices", "devices")}${tab("subscription-dates", "Dates", "calendar")}${tab("settings", "Settings", "settings")}</nav>`;
  }

  function view() {
    const now = Date.now(), all = glance.gather(now), a = glance.answer(all, now), tally = ready(all, now);
    glance.schedule(all, now);
    sentence = a;
    const busy = glance.busy(), state = busy ? " checking" : glance.aged(all, now) ? " aged" : "";
    const ai = all.ai.map(i => subscription(i, now)).join("") || '<button class="link" data-act="settings">Choose subscriptions</button>';
    const devices = all.devices.map(i => machine(i, now)).join("");
    return `<div class="home${state}">
      <header>${icon("logo")}<b class="brand">Room Left</b><span class="stamp">${esc(glance.stamp(all, now))}</span>
        ${button("glance-refresh", onMac() ? "Check everything (⌘R)" : "Check everything (F5)", "check", disabled(busy))}
        <span class="chrome">${button("mini", "Show floating widget", "mini")}${minimizeButton()}</span></header>
      <section class="verdict" aria-live="polite"><div><h2>${a.html || esc(a.title)}</h2><p>${esc(a.sub)}</p></div>
        ${tally ? `<div class="ready" aria-label="${tally.count} of ${tally.total} subscriptions ready now"><b>${tally.count} of ${tally.total}</b><span>ready now</span></div>` : ""}</section>
      <section class="rows ai" aria-label="Subscriptions">
        <div class="rows-head"><h3>AI</h3><span class="left">Left</span><span class="when">Resets in</span></div>${ai}</section>
      ${devices ? `<section class="rows devices" aria-label="Devices">
        <div class="rows-head"><h3><button data-act="devices" data-focus="devices">Devices</button><small>GiB free</small></h3><span class="cpu">CPU</span><span class="cap">RAM</span><span class="cap">Disk</span></div>${devices}</section>` : ""}
      ${today(all, now)}${week(all, now)}${tabs()}</div>`;
  }

  // This computer's load changes every few seconds. It is written into the row
  // that is already there, so a click in progress is never lost to a redraw.
  function load() {
    const cell = root.querySelector(".home [data-load]");
    if (!cell) return;
    const cpu = devicePanel.cpu();
    cell.textContent = cpu != null ? Math.round(cpu) + "%" : "–";
    cell.classList.toggle("low", cpu >= 90);
  }

  // A long sentence gets smaller letters before it takes a second line, and
  // a wide typeface drops the closing clause instead of clipping it.
  function settle() {
    load();
    const title = root.querySelector(".home .verdict h2");
    if (title) { title.classList.remove("long"); title.classList.toggle("long", title.clientHeight > 30); }
    const line = root.querySelector(".home .verdict p");
    if (line && sentence?.short && line.scrollWidth > line.clientWidth + 1) line.textContent = sentence.short;
  }
  function pick(n) { picked = Number(n); }
  return {view, settle, load, pick, moments};
})();
