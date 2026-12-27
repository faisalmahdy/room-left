"use strict";

// Live measurements never start provider checks. Keep the local and network
// clocks separate so an unreachable server cannot delay this computer.
const devicePanel = (() => {
  const LIVE_MS = 45_000;
  const RETENTION_MS = 86_400_000;
  const LOCAL = "this-computer";
  const labels = {macOS:"macOS", android:"Android", windows:"Windows", linux:"Linux", iOS:"iOS"};
  const points = new Map();
  let active = false, generation = 0, timer, local, localError, network;
  let activity, activityError, activityBusy = false, sortBy = "memory", more = false;
  let localBusy = false, networkBusy = false, savingLink = false, pendingLink, connectionError = "";
  let selectedId, filter, setup, parent, listTop, copied;
  let refreshRequested = false;
  const windows = () => prefs.platform === "windows";
  const busy = () => localBusy || activityBusy || networkBusy || savingLink;

  function reset(from) {
    parent = from;
    selectedId = null;
    filter = "all";
    setup = false;
    more = false;
    listTop = 0;
    copied = connectionError = "";
  }

  function track(id, sample) {
    if (!sample?.memory || Date.now() - sample.at > LIVE_MS) return;
    const series = (points.get(id) || []).filter(p => p.at > Date.now() - 300_000);
    const key = sample.serverAt ?? sample.at;
    if (!series.length || (series.at(-1).key !== key && series.at(-1).at < sample.at)) {
      if (series.length && sample.at - series.at(-1).at > LIVE_MS) series.length = 0;
      series.push({key, at:sample.at, available:sample.memory.available, total:sample.memory.total});
    }
    points.set(id, series.slice(-60));
  }

  async function readHere() {
    if (!active || localBusy) return;
    localBusy = true;
    const start = generation;
    try {
      const reading = await invoke("get_capacity");
      if (start !== generation) return;
      local = reading;
      localError = "";
      track(LOCAL, local);
    } catch (error) {
      if (start === generation) localError = String(error);
    } finally {
      if (start === generation) { localBusy = false; render(); }
    }
  }

  // The app list is local to this WebView. It is never stored or shared with peers.
  async function readActivity() {
    if (!active || activityBusy || !windows()) return;
    const start = generation;
    activityBusy = true;
    try {
      const result = await invoke("get_activity");
      if (start !== generation) return;
      activity = result;
      activityError = false;
    } catch {
      if (start === generation) {
        activity = null;
        activityError = true;
      }
    } finally {
      if (start === generation) { activityBusy = false; render(); }
    }
  }

  async function readNetwork(refresh = false) {
    if (!active || networkBusy || savingLink) return;
    const start = generation;
    networkBusy = true;
    try {
      const next = await invoke("get_devices", {refresh});
      if (start !== generation) return;
      const same = next.link && next.link.id === network?.link?.id;
      // Retain a failed server's last reading only for peers still recognized
      // by this computer. An error always takes away the Live badge.
      for (const d of next.peers) {
        if (next.error && same) d.sample = network.peers.find(p => p.id === d.id)?.sample;
        if (!next.error && d.online) track(d.id, d.sample);
      }
      for (const id of points.keys()) {
        if (id !== LOCAL && !next.peers.some(p => p.id === id && p.sample)) points.delete(id);
      }
      network = next;
      prefs.devices = next.link;
    } catch {
      if (start === generation) network = {...network, peers:[], error:"Couldn't refresh Tailscale. Try again."};
    } finally {
      if (start === generation) {
        networkBusy = refreshRequested = false;
        render();
      }
    }
  }

  function sample() {
    readHere();
    readActivity();
  }

  // Navigating or restoring a widget never initiates a manual check.
  // Reuse the last snapshot in memory until it expires or the app exits.
  function visible(on) {
    const auto = on && !!prefs.devices_auto;
    if (active === on && !!timer === auto) return;
    // A manual check may finish after the user closes the panel. Keep that
    // snapshot without starting new work or losing a slow network response.
    if (!auto && !timer) { active = on; return; }
    active = on;
    generation++;
    clearInterval(timer);
    timer = null;
    localBusy = activityBusy = networkBusy = refreshRequested = false;
    if (!auto) return;
    sample();
    if (active === "devices") readNetwork();
    let tick = 0;
    timer = setInterval(() => {
      if (savingLink || setup && active === "devices") return;
      sample();
      if (active === "devices" && ++tick % 2 === 0) readNetwork();
    }, 5000);
  }

  async function updateLink(link) {
    if (savingLink) return;
    const start = generation;
    savingLink = true;
    pendingLink = link;
    connectionError = copied = "";
    render();
    try {
      await invoke("connect_devices", {link});
      prefs.devices = link;
      // Drop any response still in flight for a previous connection.
      generation++;
      networkBusy = localBusy = activityBusy = refreshRequested = false;
      for (const id of points.keys()) if (id !== LOCAL) points.delete(id);
      network = {...network, link, peers:(network?.peers || []).map(p => ({...p, sample:null})),
        error:null, serverAddress:null, sentAt:null, shareError:null};
      filter = "all";
      selectedId = null;
    } catch (e) {
      if (start === generation) connectionError = String(e);
    } finally {
      savingLink = false;
      pendingLink = null;
      if (active) { render(); readNetwork(); }
    }
  }

  function share(on) {
    const link = network ? network.link : prefs.devices;
    if (link) updateLink({...link, share:on});
  }

  const here = () => ({id:LOCAL, local:true, name:network?.name || (onMac() ? "This Mac" : "This PC"),
    os:onMac() ? "macOS" : prefs?.platform === "linux" ? "linux" : "windows", online:true, sample:local});
  const live = d => {
    const age = Date.now() - d.sample?.at;
    return d.online && !(d.local ? localError : network?.error) && age >= -1000 && age <= LIVE_MS;
  };
  function age(at) {
    if (!at) return "";
    const s = Math.max(0, Math.floor((Date.now() - at) / 1000));
    return s < 5 ? "just now" : s < 60 ? `${s}s ago` : s < 3600 ? `${Math.floor(s / 60)}m ago`
      : s < 86400 ? `${Math.floor(s / 3600)}h ago` : `${Math.floor(s / 86400)}d ago`;
  }
  function size(n) {
    if (!n) return "0 B";
    const index = Math.min(5, Math.floor(Math.log2(n) / 10));
    const v = n / 1024 ** index;
    const digits = v >= 100 || Number.isInteger(v) ? 0 : v >= 10 ? 1 : 2;
    return `${Number(v.toFixed(digits))} ${["B","KiB","MiB","GiB","TiB","PiB"][index]}`;
  }
  const ratio = m => 100 * m.available / m.total;
  function percent(m) {
    const p = ratio(m);
    return p > 0 && p < 1 ? "<1%" : p > 99 && p < 100 ? ">99%" : `${Math.round(p)}%`;
  }
  const severity = (m, ram) => !m ? "" : ratio(m) <= 5 ? "urgent" : ratio(m) <= (ram ? 10 : 15) ? "tight" : "";
  const scarcest = s => s?.disks.reduce((a, d) => !a || ratio(d) < ratio(a) ? d : a, null);
  const pressure = d => live(d) && !!(severity(d.sample.memory, true) || severity(scarcest(d.sample)));
  const symbol = d => icon(["android", "iOS"].includes(d.os) ? "phone" : d.os === "linux" ? "drive" : "system");
  const platform = d => [labels[d.os] || "Device", d.local ? "This computer" : d.id === network?.link?.id ? "Server" : ""].filter(Boolean).join(" · ");
  const status = d => !d.online ? "Offline" : live(d) ? (prefs.devices_auto ? "Live" : "Recent") : d.sample ? "Last reading"
    : d.local ? (localError ? "Unavailable" : localBusy ? "Reading…" : "Unchecked") : "Online";
  function badge(d) {
    const state = live(d) ? "now" : d.online && !d.sample ? "waiting" : "past";
    return `<span class="device-badge ${state}"><i></i>${status(d)}</span>`;
  }
  function gauge(m, label, tone) {
    return `<span class="space-track ${tone}" role="meter" aria-label="${esc(label)} available" aria-valuemin="0"
      aria-valuemax="100" aria-valuenow="${ratio(m).toFixed(2)}" aria-valuetext="${esc(size(m.available))} of ${esc(size(m.total))} available">
      <i style="width:${ratio(m).toFixed(3)}%"></i></span>`;
  }
  function meterLine(m, label, ram, fresh) {
    if (!m) return `<span class="device-unavailable" title="${esc(label)} unavailable">—</span>`;
    const tone = fresh ? severity(m, ram) : "old";
    return `<span class="device-brief ${tone}" title="${esc(label)} · ${esc(percent(m))} · ${size(m.available)} of ${size(m.total)} available">
      <strong>${size(m.available)}</strong>${gauge(m, label, tone)}</span>`;
  }

  function deviceRow(d) {
    const sample = d.sample, disk = scarcest(sample), fresh = live(d);
    const hint = !d.online ? (d.lastSeen ? `Seen ${age(d.lastSeen)}` : "Disconnected")
      : d.local ? localError || "Reading counters…" : network?.link ? "Waiting for a report" : "Set up readings";
    const warning = pressure(d) ? `<span class="device-warning">${icon("low")}Low</span>` : "";
    const title = `<b title="${esc(d.name)}">${esc(d.name)}</b>`;
    return `<button class="device-row ${sample ? "sampled" : ""} ${fresh ? "" : "inactive"}" data-act="device-open" data-id="${esc(d.id)}" data-focus="machine-${esc(d.id)}">
      ${sample ? `<span class="device-title">${symbol(d)}<span>${title}<span class="peer-status">${badge(d)}${warning}
          ${fresh ? "" : `<small>${age(sample.at)}</small>`}</span></span></span>
        <span class="device-readings">${meterLine(sample.memory, "RAM", true, fresh)}
          ${meterLine(disk, disk?.name || "Disk", false, fresh)}</span>${icon("next")}`
        : `<span class="device-title">${symbol(d)}<span>${title}<small>${esc(platform(d))} · ${esc(hint)}</small></span>${badge(d)}${icon("next")}</span>`}
    </button>`;
  }

  const cpuText = value => !Number.isFinite(value) ? "—" : value > 0 && value < 0.1 ? "<0.1%" : Number(value.toFixed(1)) + "%";
  const shortStamp = at => at ? new Date(at).toLocaleTimeString([], {hour:"2-digit",minute:"2-digit",second:"2-digit"}) : "";
  const latest = () => local?.at || activity?.checkedAt;
  const readingTime = () => {
    if (refreshRequested || (!latest() && busy())) return "Checking…";
    const at = latest();
    if (!at) return prefs.devices_auto ? "Automatic" : "Manual";
    return (localError || Date.now()-at > LIVE_MS ? "Saved · " : prefs.devices_auto ? "Auto · " : "Manual · ") + shortStamp(at);
  };

  function dial(title, value, caption, amount, tone) {
    const fill = Number.isFinite(amount) ? Math.min(100, Math.max(0,amount)) : 0;
    return `<span class="capacity-dial ${tone}">
      <span class="capacity-label">${esc(title)}</span>
      <span class="capacity-face">
        <svg viewBox="0 0 100 78" aria-hidden="true">
          <path pathLength="100" d="M12.76 71a43 43 0 1 1 74.48 0"/>
          ${fill ? `<path pathLength="100" d="M12.76 71a43 43 0 1 1 74.48 0" stroke-dasharray="${fill.toFixed(2)} 100"/>` : ""}
        </svg>
        <strong>${esc(value)}</strong>
      </span><small>${esc(caption)}</small></span>`;
  }

  // Show the most constrained drive rather than summing volumes that may share storage.
  function gauges(d) {
    const memory = d.sample?.memory, disk = scarcest(d.sample);
    const cpu = activity?.cpuPercent;
    const space = (label,m,ram) => dial(label, m ? percent(m) : "—",
      m ? size(m.available) : "Unavailable", m ? ratio(m) : null, live(d) ? severity(m,ram) : "old");
    const processor = windows() ? dial("CPU used", Number.isFinite(cpu) ? Math.round(cpu) + "%" : "—",
      activityBusy && !activity ? "Measuring…" : Number.isFinite(cpu) ? "All cores" : "Unavailable", cpu,
      !activity || Date.now()-activity.checkedAt > LIVE_MS ? "old" : cpu >= 90 ? "tight" : "processor") : "";
    const title = disk?.name && d.sample.disks.length > 1 ? disk.name + " free" : "Disk free";
    return `<span class="capacity-overview">${processor}${space("RAM free",memory,true)}${space(title,disk,false)}</span>`;
  }

  function summary(d) {
    return `<button class="device-row capacity-card panel" data-act="device-open" data-id="${LOCAL}" data-focus="machine-local">
      <span class="device-title">${symbol(d)}<span><b>${esc(d.name)}</b><small>${d.sample?.disks.length > 1 ?
        "Fullest of " + d.sample.disks.length + " drives shown" : esc(platform(d))}</small></span>
        ${pressure(d) ? `<span class="device-warning">${icon("low")}Low</span>` : ""}${badge(d)}${icon("next")}
      </span>
      ${gauges(d)}
      ${localError ? `<small class="device-error">${esc(localError)}</small>` : ""}
    </button>`;
  }

  function appList() {
    if (!windows()) return "";
    if (!activity?.apps.length) return activityBusy ? '<p class="hint">Measuring app activity…</p>' :
      `<p class="hint">${activityError ? "App activity unavailable." : "No app readings."}</p>`;
    const byCPU = sortBy === "cpu";
    const value = a => (byCPU ? a.cpuPercent : a.memoryBytes) ?? -1;
    const apps = [...activity.apps].sort((a,b) => value(b)-value(a) || b.memoryBytes-a.memoryBytes || a.name.localeCompare(b.name));
    const peak = Math.max(1,value(apps[0]));
    const sort = (id,label) => `<button data-act="device-sort" data-id="${id}" data-focus="sort-${id}"
      aria-pressed="${sortBy === id}" title="Show highest ${label} first">${sortBy === id ? icon("down") : ""}${label}</button>`;
    const stamp = Date.now() - activity.checkedAt > LIVE_MS ? "Saved " + shortStamp(activity.checkedAt) : "This PC";
    return `<section class="panel activity-panel" aria-label="App activity">
      <div class="activity-cols activity-title"><h2>Top apps</h2>${sort("memory","Memory")}${sort("cpu","CPU")}</div>
      ${apps.slice(0, more ? 12 : 3).map(a => {
        const bar = Math.max(0,value(a)/peak*100).toFixed(1);
        const hint = `${a.name} · ${a.processes} process${a.processes === 1 ? "" : "es"}`;
        return `<div class="activity-row activity-cols" title="${esc(hint)}">
          <span><b>${esc(a.name)}</b>${a.processes > 1 ? `<small aria-label="${a.processes} processes">×${a.processes}</small>` : ""}
            <i style="width:${bar}%"></i></span>
          <span class="${byCPU ? "" : "sorted"}">${a.memoryBytes == null ? "—" : size(a.memoryBytes)}</span>
          <span class="${byCPU ? "sorted" : ""}">${esc(cpuText(a.cpuPercent))}</span></div>`;
      }).join("")}
      <div class="app-foot"><small>${stamp} · ${activity.privateMemory ? "Private RAM" : "Shared RAM included"}</small>
      ${apps.length > 3 ? `<button class="link" data-act="device-more" data-focus="device-more" aria-expanded="${more}">${more ? "Show fewer" : "Show " + Math.min(12,apps.length)}</button>` : ""}
      ${selectedId ? "" : `<button class="link" data-act="device-tool" data-id="memory" data-focus="task-manager">Task Manager ${icon("external")}</button>`}</div>
    </section>`;
  }

  function startHere(compact) {
    const share = prefs.devices?.share && !prefs.devices_auto;
    const hint = compact ? "Check this computer only." : share
      ? "Check your devices and share RAM and disk space once. App names stay on this PC."
      : "Check this computer and your Tailscale devices. Refresh whenever you need a new reading.";
    return `<div class="device-intro${compact ? " compact" : " panel"}">
      ${icon("system")}<span><b>${windows() ? "CPU, memory and storage" : "Memory and storage"}</b>
      <small>${busy() ? "Checking this computer…" : localError ? esc(localError) : hint}</small></span>
      <button class="action" data-act="device-check" data-focus="device-check" ${disabled(busy())}>Check now</button></div>`;
  }

  function mini() {
    expire();
    return local || activity ? `<button class="capacity-mini" data-act="devices" data-focus="device-mini-open" title="Open Devices">${gauges(here())}</button>`
      : startHere(true);
  }

  function header(title, subtitle, controls = true) {
    const refresh = button("device-refresh", onMac() ? "Refresh devices (⌘R)" : "Refresh devices (F5)",
      "check", disabled(refreshRequested || savingLink));
    return heading(esc(title), subtitle, (controls ? button("device-setup","Tailscale and sharing","network") +
      button("mini-devices","Show computer widget","mini") : "") + refresh);
  }

  function list() {
    const peers = network?.peers || [], all = [here(), ...peers];
    const counts = {all:all.length, live:all.filter(live).length, low:all.filter(pressure).length,
      offline:peers.filter(d => !d.online).length};
    const linked = network?.link && !network?.error;
    const subtitle = readingTime();
    const names = {all:"All", live:prefs.devices_auto ? "Live" : "Recent", low:"Low", offline:"Offline"};
    const show = d => filter === "offline" ? !d.online : filter === "low" ? pressure(d) : filter === "live" ? live(d) : true;
    const rank = d => d.local ? 0 : pressure(d) ? 1 : live(d) ? 2 : d.sample ? 3 : d.online ? 4 : 5;
    const sorted = all.filter(show).sort((a,b) => rank(a)-rank(b));
    const measured = sorted.filter(d => !d.local && d.sample);
    const rows = sorted.filter(d => !d.sample && !d.local);
    return header("Devices", subtitle) + `
      ${sorted.some(d => d.local) ? local || activity || localError ? summary(here()) + appList() : startHere(false) : ""}
      ${!network && !networkBusy ? local ?
        '<button class="device-link link" data-act="device-check" data-focus="load-peers">Check all devices</button>' :
        '<button class="device-link link" data-act="device-setup" data-focus="setup-link">Tailscale and sharing</button>' : ""}
      ${network?.shareError ? `<p class="device-error" role="status">${esc(network.shareError)}</p>` : ""}
      ${network && !linked ? `<button class="device-connect" data-act="device-setup" data-focus="device-connect">
        ${icon("network")}<span><b>${network.error ? "Check Tailscale" : "Connect a Room Left server"}</b>
        <small>${esc(network.error || `Get readings from your other devices · ${peers.filter(p => p.online).length} online`)}</small></span>${icon("next")}</button>` : ""}
      ${peers.length ? `<div class="switcher device-filters" role="group" aria-label="Filter devices">
        ${Object.entries(names).map(([id,name]) => `<button data-act="device-filter" data-id="${id}" data-focus="show-${id}"
          aria-pressed="${id === filter}">${name} <b>${counts[id]}</b></button>`).join("")}
      </div>` : ""}
      ${measured.length ? `<section class="device-samples panel" aria-label="Capacity readings">
        <div class="peer-labels"><span>Other devices</span><span>RAM free</span><span title="Free space on the fullest drive">Disk free</span></div>
        ${measured.map(deviceRow).join("")}</section>` : ""}
      ${rows.length ? `<div class="device-caption"><span>${filter === "offline" ? "Offline devices" : "No readings yet"}</span><span>Tailscale</span></div>
        <section class="panel device-others" aria-label="Devices without readings">${rows.map(deviceRow).join("")}</section>` : ""}
      ${!sorted.length ? `<p class="device-empty">${filter === "low" ? (counts.live ? "No low readings on live devices." : "Waiting for live readings.")
        : filter === "offline" ? "No offline devices." : "No live readings yet."}</p>` : ""}
      ${peers.length ? '<p class="hint device-foot">Low means 10% or less RAM or 15% or less disk space free in the last 45 seconds.</p>' : ""}`;
  }

  function metric(m, name, kind, fresh, extra = "") {
    const ram = kind === "memory", warn = fresh && kind !== "swap" && severity(m, ram);
    const used = m.total - (m.free ?? m.available);
    const reserved = (m.free ?? m.available) - m.available;
    return `<section class="panel space-card ${warn || ""}" aria-label="${esc(name)}">
      <div class="line">${icon(ram ? "memory" : kind === "swap" ? "swap" : "drive")}
        <h2>${esc(name)}</h2><small>${esc(extra)}</small><b>${warn ? icon("low") : ""}${esc(percent(m))} left</b></div>
      ${gauge(m, name, fresh ? warn || "" : "old")}
      <div class="space-counters">
        ${[["Available",m.available], ["Used",used], ["Total",m.total]].map(([title,n]) =>
          `<span title="${n.toLocaleString()} bytes"><small>${title}</small><strong>${size(n)}</strong></span>`).join("")}
      </div>
      ${reserved > 0 ? `<small>${size(reserved)} reserved or unavailable to this user.</small>` : ""}
    </section>`;
  }

  function trend(d) {
    const series = (points.get(d.id) || []).filter(p => Date.now() - p.at <= 300_000);
    if (!live(d) || series.length < 3) return "";
    const start = series[0].at, span = series.at(-1).at - start;
    if (span < 5000 || series.some((p,i) => i > 0 && p.at - series[i-1].at > LIVE_MS)) return "";
    const coords = series.map(p => `${(300 * (p.at - start) / span).toFixed(2)},${(42 - 40 * p.available / p.total).toFixed(2)}`).join(" ");
    const min = Math.min(...series.map(p => p.available));
    return `<section class="panel device-trend"><div class="line"><h2>Available RAM</h2><small>Last ${Math.round(span / 1000)}s</small></div>
      <svg viewBox="0 0 300 44" role="img" aria-label="Lowest available memory ${size(min)}">
        <path d="M0 2H300M0 22H300M0 42H300" stroke="var(--line)"/>
        <polygon points="0,42 ${coords} 300,42" fill="var(--accent-soft)"/>
        <polyline points="${coords}" fill="none" stroke="var(--accent)" stroke-width="1.8" stroke-linejoin="round"/>
      </svg><small>Low point · ${size(min)} available</small></section>`;
  }

  function instructions(d) {
    if (!network?.link) return "Connect your Linux server here first. Then turn on sharing in Room Left on this device.";
    if (d.id === network.link.id) return "The Linux server is connected but could not read its own counters. Check the server’s local drives.";
    if (d.os === "linux") return "Run the Room Left capacity reporter on this device, using the name of your connected server.";
    if (d.os === "iOS") return "Open Room Left on this iPhone or iPad, connect to the same server and turn on Share RAM. Keep the app open. Check storage on the device itself.";
    if (d.os === "android") return "Open Devices in Room Left on Android. Connect to the same server and enable sharing. Keep Devices open for live readings.";
    return "Open Devices in Room Left on that computer, connect to the same server and turn on sharing.";
  }

  function detail(d) {
    if (!d && !network) return header("Device details", "Checking Tailscale…");
    if (!d) return header("Device unavailable", "No longer listed by Tailscale") +
      `<p class="hint">Check that both devices are signed in to the same Tailscale account.</p>`;
    const s = d.sample, fresh = live(d);
    const when = s ? ` · ${new Date(s.at).toLocaleTimeString([], {hour:"2-digit",minute:"2-digit",second:"2-digit"})}` : "";
    const explanation = d.local ? localError || "Refresh to check this computer again." : network?.error ||
      (s && d.online && !prefs.devices_auto ? "Refresh to see the latest report." : "") ||
      (!d.online ? "Reconnect this device to Tailscale to resume readings." : instructions(d));
    const note = d.os === "macOS" || d.os === "iOS"
      ? "Available RAM is an estimate from free and inactive memory." : "Available RAM includes memory the system can reclaim.";
    return header("Device details", platform(d)) +
      `<div class="device-identity">${symbol(d)}<b>${esc(d.name)}</b>${badge(d)}</div>
      <p class="device-stamp">${s ? `${fresh ? "Updated" : "Last reading"} ${age(s.at)}${esc(when)}` :
        d.lastSeen ? `Last seen ${age(d.lastSeen)}` : ""}</p>
      ${!fresh ? `<section class="panel device-guide"><p>${esc(explanation)}</p>
        ${!d.local ? `<button class="link" data-act="device-setup" data-focus="setup-guide">Tailscale and sharing ${icon("next")}</button>` : ""}</section>` : ""}
      ${s ? `<div class="${fresh ? "" : "past-sample"}">
        ${s.memory ? metric(s.memory,"RAM","memory",fresh) : '<p class="hint">Memory unavailable</p>'}
        ${s.disks.map(disk => metric(disk, disk.name === "/" ? "Root (/)" : disk.name, "disk", fresh,
          [disk.format, disk.removable && !disk.name.startsWith("Removable ") && "Removable"].filter(Boolean).join(" · "))).join("")
          || `<p class="hint">${d.os === "iOS" ? "Check storage on this iPhone or iPad. Only RAM is shared over Tailscale." : "Storage unavailable"}</p>`}
        ${s.swap ? metric(s.swap,"Swap","swap",fresh) : ""}
        ${s.memory ? trend(d) + `<p class="hint">${note}</p>` : ""}
      </div>` : ""}
      ${d.local ? appList() : ""}
      ${d.local && d.os !== "linux" ? `<footer class="device-tools">
        <button class="action" data-act="device-tool" data-id="memory" data-focus="manage-ram">${onMac() ? "Activity Monitor" : "Task Manager"}${icon("external")}</button>
        <button class="action" data-act="device-tool" data-id="storage" data-focus="manage-storage">Storage settings${icon("external")}</button>
      </footer>` : ""}`;
  }

  function settings() {
    const link = network ? network.link : prefs.devices, hosts = (network?.peers || []).filter(p => p.canHost);
    const server = hosts.find(d => d.id === link?.id);
    const sharing = savingLink ? pendingLink?.share : link?.share, error = connectionError || network?.error;
    return header("Tailscale", "Connection and sharing", false) +
      `${error ? `<p class="device-error" role="alert">${esc(error)}</p>` : ""}
      ${link ? `<section class="panel">
        <div class="setting">${icon("network")}<span><b>${esc(server?.name || "Room Left server")}</b><small>${!network ? "Checking…" : network.error ? "Unavailable" : "Connected over Tailscale"}</small></span>
          <button class="link" data-act="device-disconnect" data-focus="disconnect" ${disabled(savingLink)}>Disconnect</button></div>
        ${network?.serverAddress ? `<button class="setting" data-act="device-copy-web" data-focus="copy-web">
          <span><b>${copied === "web" ? "Dashboard link copied" : "Copy dashboard link"}</b><small>View readings in a browser over Tailscale</small></span>${icon("next")}</button>
          <button class="setting" data-act="device-copy" data-focus="copy-address">
          <span><b>${copied === "address" ? "Address copied" : "Copy server address"}</b><small>For the Android, iPhone or iPad app</small></span>${icon("next")}</button>` : ""}
        <label class="setting"><span><b>Share ${localDevice()}'s capacity</b>
          <small>${prefs.devices_auto ? "Send memory and disk figures every 15 seconds while Room Left runs." : "Send memory and disk figures only when you refresh Devices."} App names stay here.</small></span>
          <input type="checkbox" role="switch" id="share-capacity" data-focus="share-capacity" ${checked(sharing)} ${disabled(savingLink)}></label>
        ${savingLink ? '<p class="device-send" role="status">Saving changes…</p>' :
          sharing ? `<p class="device-send">${esc(network?.shareError || (network?.sentAt ? `Last sent ${age(network.sentAt)}` : prefs.devices_auto ? "Waiting for first upload…" : "Refresh Devices to share a reading."))}</p>` : ""}
      </section>` : `<section class="panel device-servers"><h2>Choose your Linux server</h2>
        <p>Select the computer running the Room Left sync service. Connecting only reads capacity.</p>
        ${hosts.map(d => `<button class="setting" data-act="device-connect" data-id="${esc(d.id)}" data-focus="connect-${esc(d.id)}" ${disabled(!d.online || savingLink)}>
          ${icon("drive")}<span><b>${esc(d.name)}</b><small>${d.online ? "Linux · Online" : "Linux · Offline"}</small></span>${icon("next")}</button>`).join("") ||
            `<p>${network ? "No compatible Linux devices found." : "Looking for Tailscale devices…"}</p>`}
        ${savingLink ? '<p role="status">Checking the server…</p>' : ""}
      </section>`}
      <section class="panel device-guide"><h2>${link ? "Add another device" : "Set up the service"}</h2>
        <p>${link ? "On each device, open Room Left, connect to this server and enable sharing. Keep the mobile app open for live readings." :
          "Install the Room Left Linux service with --devices-only, or use --upgrade on your existing server. Sign in to Tailscale with the same account on each device."}</p>
        ${server && network.serverAddress ? `<p class="reporter-hint">For a Mac or Linux computer without the app, run this command from the folder with RoomLeft-Reporter.pyz.</p>
          <button class="link" data-act="device-copy-reporter" data-focus="copy-reporter">${copied === "reporter" ? "Command copied" : "Copy reporter command"} ${icon("next")}</button>` : ""}
      </section>
      <p class="hint device-foot">Only your untagged Tailscale devices appear here. The server keeps each latest reading in memory for up to 24 hours. Sharing excludes files, disk labels, processes and AI accounts.</p>`;
  }

  function back() {
    if (!setup && !selectedId) return go(parent);
    if (setup) setup = false;
    else selectedId = null;
    connectionError = copied = "";
    render();
    document.scrollingElement.scrollTop = selectedId ? 0 : listTop;
  }

  function act({act, id}) {
    switch (act) {
      case "device-check":
      case "device-refresh":
        if (!active || savingLink || refreshRequested) return;
        sample();
        if (active === "devices" && !networkBusy) {
          refreshRequested = true;
          readNetwork(true);
        }
        return;
      case "device-sort": sortBy = id; return;
      case "device-more": more = !more; return;
      case "device-setup":
      case "device-open":
        if (!selectedId) listTop = document.scrollingElement.scrollTop;
        if (act === "device-setup") {
          setup = true;
          if (!network) readNetwork();
        }
        else selectedId = id;
        document.scrollingElement.scrollTop = 0;
        return;
      case "device-filter": filter = id; return;
      case "device-connect": updateLink({id, share:false}); return;
      case "device-disconnect": updateLink(null); return;
      case "device-copy-web":
        if (network?.serverAddress) return copyText(`https://${network.serverAddress}/devices`).then(() => { copied = "web"; });
        return;
      case "device-copy":
        if (network?.serverAddress) return copyText(network.serverAddress).then(() => { copied = "address"; });
        return;
      case "device-copy-reporter": {
        const machine = network?.serverAddress?.split(".")[0];
        if (/^[a-z0-9][a-z0-9-]{0,62}$/.test(machine || "")) {
          return copyText(`python3 -I RoomLeft-Reporter.pyz ${machine}`).then(() => { copied = "reporter"; });
        }
        return;
      }
      case "device-tool": return invoke("manage_capacity", {tool:id});
    }
  }

  function expire() {
    // Enforce the same retention limit while the server is unreachable.
    const expired = s => s && (Date.now() - s.at >= RETENTION_MS || s.at > Date.now() + 1000);
    if (expired(local)) { local = null; points.delete(LOCAL); }
    if (activity && (Date.now() - activity.checkedAt >= RETENTION_MS || activity.checkedAt > Date.now() + 1000)) activity = null;
    for (const d of network?.peers || []) {
      if (expired(d.sample)) { d.sample = null; points.delete(d.id); }
    }
  }
  function view() {
    expire();
    if (setup) return settings();
    if (selectedId) return detail(selectedId === LOCAL ? here() : network?.peers.find(p => p.id === selectedId));
    return list();
  }
  return {view, reset, visible, share, act, back, mini, readingTime, busy};
})();
