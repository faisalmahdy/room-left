"use strict";

// Glance answers what to use now and where to run it. Every subscription and
// device is a column of water in a fixed place. Its logo floats at the level
// that is left, so high means go and on the floor means stop. One column is lit:
// the one to use first. Clicking a column zooms into the same picture.
// Nothing in here runs a provider or samples a device.
const glance = (() => {
  const minute = 60_000, hour = 60 * minute, day = 24 * hour, FRESH = 15 * minute;
  const LOW_AI = 10, LOW_DEVICE = 20;
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  let expiry, sentence, zoomed = null, levels = new Map();

  const busy = () => devicePanel.busy() || view.providers.some(p => p.checking)
    || ["loading", "login"].includes(view.higgsfield?.phase);
  const stop = () => clearTimeout(expiry);
  const percent = n => n > 0 && n < 1 ? "<1%" : Math.floor(n) + "%";
  const noon = date => new Date(date + "T12:00:00");
  const list = names => names.length < 3 ? names.join(" and ") : names.slice(0, -1).join(", ") + " and " + names.at(-1);
  const gib = bytes => {
    const n = bytes / 2 ** 30;
    return n > 0 && n < .1 ? "<0.1" : String(n >= 10 ? Math.round(n) : Math.round(n * 10) / 10);
  };
  function ago(at, now) {
    const m = Math.floor((now - at) / minute);
    return m < 1 ? "just now" : m < 60 ? m + "m ago" : m < 1440 ? Math.floor(m / 60) + "h ago" : Math.floor(m / 1440) + "d ago";
  }
  function away(at, now) {
    const m = Math.max(1, Math.ceil((at - now) / minute));
    return m < 60 ? m + "m" : m < 1440 ? Math.floor(m / 60) + "h" : Math.floor(m / 1440) + "d";
  }
  const daysTo = (at, now) => Math.round((new Date(at).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / day);
  function dayName(at, now) {
    const d = daysTo(at, now);
    return d === 0 ? "at " + shortTime.format(at) : d === 1 ? "tomorrow" : d < 7 ? weekday.format(at) : calendar.format(at);
  }

  function accountName(p) {
    const label = nicknameFor(p.provider);
    return label ? providerName(p.provider) + " " + label : p.name;
  }
  // "Studio (Editing desk)" is a full name. Under a column, "Studio" is enough.
  function shortNames(names) {
    const short = names.map(n => { const s = n.split(/ [-–(]/)[0].trim(); return s.length > 2 ? s : n; });
    return short.map((s, i) => short.indexOf(s) === short.lastIndexOf(s) ? s : names[i]);
  }

  // The limit that decides whether this account can be used now. Claude keeps
  // to its account week, so a nearly empty model window never stands in for it.
  const counts = (p, l) => !isHidden(p, l) && Number.isFinite(l.left);
  function deciding(p, now) {
    const usable = p.limits.filter(l => counts(p, l)
      && (brand(p.provider) === "claude" ? l.scope.type === "account" && l.kind === "weekly" : l.scope.type !== "model"));
    const past = l => l.state === "expired" || Date.parse(l.resets_at) <= now;
    const current = usable.filter(l => !past(l));
    const blocking = p.availability === "blocked" && current.find(l => l.reached && l.resets_at === p.blocked_until);
    return {limit:blocking || current.sort((a, b) => a.left - b.left)[0], turned:usable.some(past)};
  }

  // Room that would go to waste: a long window with far more left than the time
  // to its reset. At an even pace both shrink together.
  function spare(p, now) {
    return p.limits.filter(l => counts(p, l) && l.state === "live" && !l.reached && l.scope.type !== "model" && l.kind !== "session"
      && windowMinutes[l.kind] && Date.parse(l.resets_at) > now)
      .map(l => ({left:l.left, at:Date.parse(l.resets_at), over:l.left - (Date.parse(l.resets_at) - now) / minute / windowMinutes[l.kind] * 100}))
      .sort((a, b) => b.over - a.over)[0];
  }

  function subscription(p, now) {
    const name = accountName(p), {limit, turned} = deciding(p, now);
    const checked = Date.parse(p.observed_at), plan = subscriptions.next(p.provider);
    const ended = plan?.days < 0;
    const back = limit?.reached ? Date.parse(limit.resets_at) : NaN;
    const known = !!limit && Number.isFinite(checked) && !ended;
    const old = known && (now - checked > FRESH || !!p.failure || turned || limit.state === "stale");
    const out = known && !!limit.reached, low = known && !out && limit.left < LOW_AI;
    const value = ended ? "Ended" : !known ? (turned ? "Reset" : "—") : out ? (Number.isFinite(back) ? "in " + away(back, now) : "Out") : percent(limit.left);
    const status = ended ? plan.label : !known ? (turned ? "Reset since the last check" : p.failure?.title || p.status)
      : out ? (Number.isFinite(back) ? "Back " + localTime(back) : "Limit reached")
      : percent(limit.left) + " left" + (limit.resets_at ? " until " + localTime(limit.resets_at) : limit.kind === "weekly" ? " this week" : "");
    const balance = p.balance && Number(p.balance.value.replace(/[^\d.]/g, "")) > 0 && p.balance.value.replace(/\.\d+$/, "") + " " + p.balance.unit;
    const dates = plan && !ended && plan.verb + " " + calendar.format(noon(plan.date));
    return {id:p.provider, kind:"ai", p, name, label:nicknameFor(p.provider) || p.name, mark:icon(p.provider),
      value, level:known ? limit.left : null, old, out, low, back, known, limit, plan, checked,
      spare:known && !out && !low && !p.failure ? spare(p, now) : null,
      tone:out || low ? "bad" : "", title:name, status, balance, facts:[status, balance, dates].filter(Boolean)};
  }

  // Credits have no known full mark, so they stand beside the water, not in it.
  function credits() {
    const {reading, saved, value, control, date} = creditTile();
    return {id:"higgsfield", checked:Date.parse(reading?.checked_at), kind:"credit", name:"Higgsfield", label:"Higgsfield", mark:icon("higgsfield"),
      attrs:`data-act="${control}" data-id="higgsfield" data-focus="open-higgsfield"`,
      value:reading ? value.replace(/ cr$/, "").replace(/\.\d+$/, "") : value, level:null, old:saved, known:!!reading, plan:date, tone:"",
      title:"Higgsfield", facts:[reading ? creditNumber.format(reading.credits) + " credits left" : value,
        date && date.verb + " " + calendar.format(noon(date.date))].filter(Boolean)};
  }

  const readable = c => c?.total > 0 && c.available >= 0 && c.available <= c.total ? c : null;
  const share = c => c.available / c.total * 100;
  const scarce = c => c.available * 100 < c.total * LOW_DEVICE;
  function device(d, label, now) {
    const ram = readable(d.ram), disk = readable(d.disk), age = now - d.at, gone = d.offline || !(ram || disk);
    // Memory moves by the minute, so an old reading of it is no warning. A full disk stays full.
    const tightRam = !!ram && !d.offline && age <= FRESH && scarce(ram);
    const tightDisk = !!disk && !d.offline && scarce(disk);
    const worst = tightRam && (!tightDisk || share(ram) < share(disk)) ? "memory" : tightDisk ? "disk" : "";
    const free = (c, what) => c && `${gib(c.available)} of ${gib(c.total)} GiB ${what}`;
    return {id:d.id, kind:"device", d, name:d.name, label, mark:d.icon,
      value:gone ? (d.offline ? "Offline" : "—") : worst === "disk" ? gib(disk.available) + " disk" : gib((ram || disk).available),
      level:ram ? share(ram) : null, disk:disk ? share(disk) : null, tightRam, tightDisk, memory:gone || !ram ? 0 : ram.available,
      old:!gone && age > FRESH || d.offline, offline:d.offline, known:!gone, worst, tone:worst ? "warn" : "", checked:d.at,
      share:worst ? share(worst === "disk" ? disk : ram) : 100, title:d.name,
      facts:[d.offline ? "Offline" : gone ? d.state : "", ram || disk ? [free(ram, "memory"), free(disk, "disk")].filter(Boolean).join(" · ") + " free" : ""].filter(Boolean)};
  }

  function gather(now) {
    const ai = ordered(view.providers, "provider").map(p => subscription(p, now));
    if (view.higgsfield?.enabled) ai.push(credits());
    const found = devicePanel.overview(now), labels = shortNames(found.map(d => d.name));
    const devices = found.map((d, i) => device(d, labels[i], now));
    // Use first: the most room about to be lost. Run on: clearly the most memory free.
    const first = ai.filter(i => i.spare?.over >= 25 && now - i.checked < day).sort((a, b) => b.spare.over - a.spare.over)[0];
    const roomy = devices.filter(d => d.memory && !d.worst).sort((a, b) => b.memory - a.memory);
    const host = roomy.length > 1 && roomy[0].memory >= roomy[1].memory * 1.25 ? roomy[0] : null;
    if (first) first.lit = true;
    if (host) host.lit = true;
    return {ai, devices, first, host};
  }

  // Trouble, in the order it can still be acted on. An account that is out for
  // days is already known, so it comes last.
  function news({ai, devices}, now) {
    const items = [], say = (rank, item, text, key, tone = "bad", note = text) => items.push({rank, item, text, key, tone, note});
    for (const i of ai) {
      if (i.kind !== "ai") continue;
      if (i.p.failure) { say(0, i, `${i.name} needs a look`, "needs a look", "warn"); continue; }
      if (i.out) {
        const soon = i.back - now < day;
        say(soon ? 1 + (i.back - now) / day / 10 : 7, i, !Number.isFinite(i.back) ? `${i.name} is out` : soon ? `${i.name} is back at ${localTime(i.back)}`
          : `${i.name} is out until ${localTime(i.back)}`, soon ? localTime(i.back) : "out");
      } else if (i.low) say(2 + i.limit.left / 100, i, `${i.name} ${i.old ? "was" : "is"} down to ${percent(i.limit.left)}`, percent(i.limit.left), "bad",
        `${i.name} ${i.old ? "was" : "is"} at ${percent(i.limit.left)}`);
      else if (i.known && !i.old && !i.lit) {
        const l = i.p.limits.filter(l => l.state === "live" && !l.reached && l.left > 0 && l.scope.type !== "model" && !isHidden(i.p, l)
          && Date.parse(l.resets_at) > now && Date.parse(l.resets_at) - now <= hour).sort((a, b) => a.resets_at.localeCompare(b.resets_at))[0];
        if (l) say(5, i, `${i.name} resets in ${away(Date.parse(l.resets_at), now)}, ${percent(l.left)} unused`, percent(l.left) + " unused", "good");
      }
      if (i.plan?.days >= 0 && i.plan.days <= 7 && !i.plan.monthly) say(6, i, `${i.name} ends ${i.plan.days < 2 ? i.plan.relative.toLowerCase() : weekday.format(noon(i.plan.date))}`, "ends", "warn");
    }
    for (const d of devices) if (d.worst) say(3 + d.share / 100, d, `${d.label} is low on ${d.worst}`, `low on ${d.worst}`, "warn");
    items.sort((a, b) => a.rank - b.rank);
    return items;
  }
  // Both kinds get a voice before either gets a second one.
  function mixed(items, kind) {
    const rest = items.slice(), other = rest.findIndex(i => (i.item.kind === "device") !== (kind === "device") && i.rank < 7);
    if (other > 0) rest.unshift(...rest.splice(other, 1));
    return rest;
  }
  function fitting(start, items, room) {
    const said = start ? [start] : [];
    for (const {note} of items) {
      if (said.length && [...said, note].join(". ").length > room) break;
      said.push(note);
    }
    return said;
  }

  function answer(all, now) {
    const items = news(all, now), everything = [...all.ai, ...all.devices], known = everything.filter(i => i.known);
    const offline = all.devices.filter(d => d.offline).length, unread = all.devices.filter(d => !d.known && !d.offline).length;
    if (!known.length) return {title:busy() ? "Checking…" : "Refresh to see your room", sub:"Subscriptions and devices, in one look."};
    const paint = (text, key, tone) => esc(text).replace(esc(key), `<em class="${tone}">${esc(key)}</em>`);
    const end = said => said.map(s => s + ".").join(" ");
    if (all.first) {
      const {spare:s, name, old} = all.first, text = `Use ${name} first`;
      const why = `Refills ${dayName(s.at, now)}, ${old ? "was " : ""}${s.left >= 70 ? "mostly" : "partly"} unused`;
      return {title:text, html:paint(text, name, "good"), item:all.first, short:why + ".", sub:end(fitting(why, items.filter(i => `${why}. ${i.note}`.length <= 62).slice(0, 1), 62))};
    }
    // Only claim room for what has actually been read.
    const others = unread && unread === all.devices.length - offline ? "Devices need a check."
      : unread ? `${unread} ${unread === 1 ? "device needs" : "devices need"} a check.` : `The rest ${aged(all, now) ? "had" : "has"} room${offline ? `, ${offline} offline` : ""}.`;
    if (!items.length) {
      const next = view.resets.find(r => Date.parse(r.at) > now && provider(r.provider));
      return {title:"Plenty of room", sub:unread ? others : next ? `Next reset is ${accountName(provider(next.provider))}, ${localTime(next.at)}.` : "Nothing needs you."};
    }
    const [top, ...rest] = items, said = fitting("", mixed(rest, top.item.kind), 62);
    const tail = said.length === rest.length && [...said, others].join(". ").length <= 66 ? others : "";
    return {title:top.text, html:paint(top.text, top.key, top.tone), item:top.item, short:said.length ? said[0] + "." : "", sub:[end(said), tail].filter(Boolean).join(" ")};
  }

  function water(i) {
    if (i.kind === "credit") return `<span class="tank dry">${i.mark}</span>`;
    const known = i.level != null;
    return `<span class="tank${known ? "" : " unknown"}"${i.pace != null ? ` data-pace style="--pace:${i.pace.toFixed(1)}%"` : ""}>${known ? '<i class="water"></i>' : ""}
      ${i.disk != null ? `<i class="gauge${i.tightDisk ? " low" : ""}" style="--disk:${i.disk.toFixed(1)}%"></i>` : ""}<span class="buoy">${i.mark}</span></span>`;
  }
  function column(i) {
    const label = [i.title, ...i.facts].join(" · "), key = (zoomed || "") + "/" + i.id;
    const attrs = i.attrs || `data-act="glance-zoom" data-id="${esc(i.id)}" data-focus="glance-${esc(i.id)}"`;
    const flags = [i.kind, i.tone, i.lit && "lit", i.old && "old", i.out && "out", !i.known && "blank", i.tightRam === false && i.tightDisk && "disk-low"].filter(Boolean).join(" ");
    return `<${i.window ? "span tabindex=\"0\"" : "button"} class="column ${flags}" ${i.window ? "" : attrs} data-peek="${esc(i.id)}" data-key="${esc(key)}" data-level="${(i.level ?? 0).toFixed(1)}"
      style="--left:${(i.level ?? 0).toFixed(1)}%" aria-label="${esc(label)}">${water(i)}<strong>${esc(i.value)}</strong><span class="who" dir="auto">${esc(i.label)}</span></${i.window ? "span" : "button"}>`;
  }
  const columnsFor = n => n > 6 ? Math.ceil(n / 2) : n;

  // Zoomed in, the columns are the limits of one account or the drives of one
  // device. Same water, same scale. A notch marks where an even pace would be.
  function inside(i, now) {
    if (i.kind === "device") {
      const s = i.d.sample, disks = (s?.disks || []).filter(readable);
      const parts = [readable(s?.memory) && {id:"memory", label:"Memory", c:s.memory, warn:i.tightRam},
        ...disks.map(c => ({id:"disk:" + c.name, label:c.name === "/" ? "Disk" : c.name, c, warn:!i.offline && scarce(c)}))].filter(Boolean).slice(0, 4);
      return {columns:parts.map(({id, label, c, warn}) => ({id, window:true, kind:"device", label, mark:icon(id === "memory" ? "memory" : "drive"), value:gib(c.available), level:share(c),
          tone:warn ? "warn" : "", old:i.old, known:true, title:`${i.name} · ${label}`, facts:[`${gib(c.available)} of ${gib(c.total)} GiB free`]})),
        notes:[i.offline ? "Offline" : i.known ? "Online" : i.facts[0], Number.isFinite(i.checked) && "Read " + ago(i.checked, now)],
        more:`data-act="devices" data-id="${esc(i.id)}"`};
    }
    const limits = i.p.limits.filter(l => counts(i.p, l)).slice(0, 4), week = limits.filter(l => l.pace || l.budget).sort((a, b) => Math.abs(b.left - (b.tick ?? b.left)) - Math.abs(a.left - (a.tick ?? a.left)))[0];
    return {columns:limits.map(l => {
        const at = Date.parse(l.resets_at), reached = l.reached && l.state === "live", past = at <= now || l.state === "expired";
        const pool = l.scope.type === "account" ? "" : l.scope.name.replace("Claude and GPT", "Claude+GPT");
        const span = {session:"5h", weekly:"7d", monthly:"1mo"}[l.kind];
        return {id:l.id, window:true, kind:"ai", label:pool || (span ? {session:"5 hours", weekly:"Week", monthly:"Month"}[l.kind] : l.label), mark:span ? `<b>${span}</b>` : i.mark,
          value:past ? "Reset" : reached ? "in " + away(at, now) : percent(l.left), level:past ? null : l.left, pace:past || reached ? null : l.tick,
          tone:!past && (reached || l.left < LOW_AI) ? "bad" : "", out:reached, old:i.old, known:!past, title:l.label,
          facts:[percent(l.left) + " left", at > now ? "resets " + localTime(at) : "no reset scheduled", l.pace?.split(" · ")[0]].filter(Boolean)};
      }),
      notes:[i.balance, i.plan && i.plan.verb + " " + calendar.format(noon(i.plan.date)), (week?.pace || week?.budget || "").split(" · ")[0]], notch:limits.some(l => l.tick != null && !l.reached),
      more:`data-open="${esc(i.id)}"`};
  }

  function shelf(items, kind, widest, now) {
    const target = items.find(i => i.id === zoomed);
    if (!target) return `<section class="shelf ${kind}" style="--columns:${widest}" aria-label="${kind === "ai" ? "Subscriptions" : "Devices"}">${items.map(column).join("")
      || '<button class="link" data-act="settings">Choose subscriptions</button>'}</section>`;
    const {columns, notes, more, notch} = inside(target, now);
    return `<section class="shelf ${kind} zoom" style="--columns:6" aria-label="${esc(target.name)}">${columns.map(column).join("")}
      <div class="notes" style="grid-column:${columns.length + 1} / -1">${notes.filter(Boolean).map(n => `<span>${esc(n)}</span>`).join("")}
        <span class="foot"><button class="link" ${more} data-focus="glance-more">Details</button>${notch ? "<small><i></i>even pace</small>" : ""}</span></div></section>`;
  }
  function shelves(all, now) {
    const widest = Math.max(4, ...[all.ai, all.devices].map(s => columnsFor(s.length)));
    const stamps = all.devices.filter(d => d.known && Number.isFinite(d.checked)).map(d => d.checked);
    const measured = stamps.length ? Math.min(...stamps) : 0, checked = checkedAt(all);
    const apart = measured && Math.abs(measured - checked) > FRESH ? ago(measured, now) : "";
    return `${shelf(all.ai, "ai", widest, now)}
      <div class="shelf-head"><button data-act="devices" data-focus="devices">Devices</button>${apart ? `<span>${apart}</span>` : ""}
        ${all.devices.some(d => d.id === zoomed) ? '<span class="unit">GiB free</span>' : '<span class="unit">GiB of memory free</span><span class="unit"><i></i>disk</span>'}</div>
      ${shelf(all.devices, "devices", widest, now)}`;
  }
  // The oldest subscription reading speaks for the card. Without one, the devices do.
  function checkedAt({ai, devices}) {
    const times = items => items.map(i => i.checked).filter(Number.isFinite);
    const own = times(ai.filter(i => i.kind === "ai"));
    return Math.min(...(own.length ? own : times(devices)));
  }
  function stamp(all, now) {
    const at = checkedAt(all);
    return busy() ? "Checking…" : Number.isFinite(at) ? `Checked ${ago(at, now)}` : "Not checked yet";
  }
  const aged = (all, now) => now - checkedAt(all) > FRESH;
  // Two rows of anything makes the water shallower, so the card still fits its window.
  const state = (all, now) => (busy() ? " checking" : aged(all, now) ? " aged" : "") + (Math.max(all.ai.length, all.devices.length) > 6 ? " dense" : "");

  let peeks = new Map(), peeking, held = false;
  function lines(all, now, extra = []) {
    const items = [...all.ai, ...all.devices], target = items.find(i => i.id === zoomed);
    if (zoomed && (!target || target.kind === "credit")) zoomed = null;
    const a = answer(all, now);
    sentence = target ? {title:esc(target.title), sub:esc(target.facts[0] || "")}
      : {title:a.html || esc(a.title), sub:esc(a.sub), short:esc(a.short || a.sub)};
    peeks = new Map([...items, ...(target ? inside(target, now).columns : []), ...extra].map(i => [i.id, {title:esc(i.title), sub:esc(i.facts.join(" · "))}]));
    peeking = undefined;
    return `<div class="answer" aria-live="polite">${target ? button("glance-out", "Back to everything (Esc)", "back") + `<span class="face">${target.mark}</span>` : ""}<div><h2>${sentence.title}</h2><p>${sentence.sub}</p></div></div>`;
  }

  // Pointing at a column borrows the sentence. The card never changes size.
  // After a zoom the pointer happens to rest on something. Hold the new title
  // until the person really moves or tabs.
  function peek(target, event) {
    if (held) {
      if (event?.type !== "focusin" && !(event?.type === "pointermove" && (event.movementX || event.movementY))) return;
      held = false;
    }
    const id = target?.closest?.("[data-peek]")?.dataset.peek, box = root.querySelector(".answer");
    if (!box || id === peeking) return;
    peeking = id;
    const {title, sub} = peeks.get(id) || sentence;
    box.querySelector("h2").innerHTML = title;
    box.querySelector("p").innerHTML = sub;
    // The column already announces itself. Only the sentence is news.
    box.setAttribute("aria-live", id ? "off" : "polite");
  }

  // After each paint: water moves from the last level it was seen at, a wide
  // typeface drops the closing clause, and a pointer keeps what it points at.
  function settle() {
    if (!root.querySelector(".glance")) { if (page === "widget" || !visible) levels.clear(); return; }
    const line = root.querySelector(".answer p");
    if (line.scrollWidth > line.clientWidth + 1 && sentence.short) line.innerHTML = sentence.sub = sentence.short;
    const moved = [];
    for (const c of root.querySelectorAll(".column[data-key]")) {
      const {key, level} = c.dataset, from = levels.get(key) ?? "0";
      if (from !== level && !still.matches) { c.style.transition = "none"; c.style.setProperty("--left", from + "%"); moved.push([c, level]); }
      levels.set(key, level);
    }
    if (moved.length) {
      void root.offsetWidth;
      moved.forEach(([c, level], n) => { c.style.transition = ""; c.style.transitionDelay = n * 28 + "ms"; c.style.setProperty("--left", level + "%"); });
    }
    peek(root.querySelector("[data-peek]:is(:hover, :focus-visible)"));
  }

  function zoom(id) { held = true; zoomed = zoomed === id ? null : id; for (const key of [...levels.keys()]) if (!key.startsWith("/")) levels.delete(key); }
  function leave() { const was = zoomed; held = !!was; zoomed = null; return !!was; }

  // Repaint when a reading ages or a reset passes. Never fetch on a timer.
  function schedule(all, now) {
    const times = all.ai.flatMap(i => [i.checked + FRESH + 1, i.back]).concat(all.devices.map(d => d.checked + FRESH + 1)).filter(t => t > now);
    const next = Math.min(...times);
    stop();
    if (visible && next - now < 30_000) expiry = setTimeout(() => visible && ["glance", "mini", "widget"].includes(page) && refresh(), next - now);
  }

  function widget() {
    const now = Date.now(), all = gather(now);
    schedule(all, now);
    return `<div class="glance${state(all, now)}${zoomed ? " into" : ""}">
      <header><span class="chrome">${grip()}</span><span class="stamp">${esc(stamp(all, now))}</span>
        ${button("glance-refresh", "Check subscriptions and devices (F5)", "check", disabled(busy()))}
        <span class="chrome">${button("expand", "Open Room Left", "expand")}${minimizeButton()}${hideButton()}</span></header>
      ${lines(all, now)}${shelves(all, now)}</div>`;
  }

  // The next two weeks as one ribbon. Refills sit on the line. A plan that ends is flagged.
  function ahead(all, now) {
    const days = Array.from({length:15}, (_, n) => ({n, at:new Date(now).setHours(12, 0, 0, 0) + n * day, refill:[], renew:[], end:[]}));
    const add = (at, kind, i) => { const d = days[daysTo(at, now)]; if (d && at > now && !d[kind].includes(i)) d[kind].push(i); };
    for (const i of all.ai) {
      for (const l of i.p?.limits || []) if (l.kind !== "session" && l.scope.type !== "model" && l.resets_at) add(Date.parse(l.resets_at), "refill", i);
      if (i.plan?.days >= 0) add(Date.parse(i.plan.date + "T23:59:00"), i.plan.monthly ? "renew" : "end", i);
    }
    const said = d => ["refill", "renew", "end"].filter(k => d[k].length).map(k => list(d[k].map(i => i.name)) + " " + k + (d[k].length === 1 ? "s" : ""));
    const busyDays = days.filter(d => said(d).length);
    if (!busyDays.length) return {html:"", peeks:[]};
    const when = d => d.n === 0 ? "Today" : d.n === 1 ? "Tomorrow" : weekday.format(d.at) + " " + calendar.format(d.at);
    const ends = days.filter(d => d.end.length).map(d => `${esc(list(d.end.map(i => i.name)))} <em class="warn">${d.end.length === 1 ? "ends" : "end"}</em> ${esc(calendar.format(d.at))}.`);
    return {peeks:busyDays.map(d => ({id:"day-" + d.n, title:when(d), facts:[said(d).join(". ") + "."]})),
      html:`<section class="ahead" aria-label="Next two weeks"><div class="ribbon">${days.map(d => {
        const marks = [...new Set([...d.end, ...d.refill, ...d.renew].map(i => brand(i.id)))], label = said(d);
        return `<span class="date${d.end.length ? " ends" : ""}${label.length ? "" : " idle"}"${label.length ? ` tabindex="0" data-peek="day-${d.n}" aria-label="${esc(when(d) + " · " + label.join(". "))}"` : ""}>
          <span class="marks">${marks.map(icon).join("")}</span><i></i><small>${d.n === 0 ? "Now" : new Date(d.at).getDate()}</small></span>`;
      }).join("")}</div>${ends.length ? `<p>${ends.join(" ")}</p>` : ""}</section>`};
  }

  function home() {
    const now = Date.now(), all = gather(now), next = ahead(all, now);
    schedule(all, now);
    return `<div class="glance home${state(all, now)}${zoomed ? " into" : ""}">
      <header>${icon("logo")}<span class="stamp">${esc(stamp(all, now))}</span>
        ${button("glance-refresh", onMac() ? "Check everything (⌘R)" : "Check everything (F5)", "check", disabled(busy()))}
        <span class="chrome">${button("mini", "Show floating widget", "mini")}${button("settings", onMac() ? "Settings (⌘,)" : "Settings")}${minimizeButton()}</span></header>
      ${lines(all, now, next.peeks)}${shelves(all, now)}${next.html}
      <footer><button class="link" data-act="overview" data-focus="overview">All limits</button>
        <button class="link" data-act="resets" data-focus="resets">Credits &amp; resets</button>
        <button class="link" data-act="subscription-dates" data-focus="subscription-dates">Plan dates</button></footer></div>`;
  }

  // The same water at its smallest, and the one thing to know: the app to use
  // first, or else the figure that needs a look.
  function pill() {
    zoomed = null;
    const now = Date.now(), all = gather(now), a = answer(all, now), top = news(all, now)[0];
    schedule(all, now);
    const bar = i => {
      const low = i.kind === "device" && i.worst === "disk", left = low ? i.disk : i.level;
      return `<i class="${left == null ? "unknown" : [i.tone, i.lit && "lit", i.old && "old"].filter(Boolean).join(" ")}" style="--left:${(left || 0).toFixed(0)}%"></i>`;
    };
    const tell = all.first ? all.first.mark : !top ? icon("ok") : top.item.kind === "device" ? Math.floor(top.item.share) + "%" : esc(top.item.value);
    const label = esc("Open Room Left · " + a.title + ". " + a.sub);
    return `<div class="widget pill">${grip()}<button class="restore" data-act="restore" data-focus="restore" title="${label}" aria-label="${label}">
      <span class="bars">${all.ai.filter(i => i.kind === "ai").map(bar).join("")}<b></b>${all.devices.map(bar).join("")}</span>
      <strong class="${all.first ? "pick" : top?.tone || "good"}">${tell}</strong></button>${hideButton()}</div>`;
  }
  return {widget, home, pill, peek, zoom, leave, settle, busy, stop, gather, gib, ago, schedule};
})();
