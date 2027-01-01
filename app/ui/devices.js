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
  let refreshRequested = false, fleetPage = 0, direct = false, expiry;
  let hosts, hostError = "", hostTicket = 0;
  const {available: managed, showAll, localLabel} = deviceManager;
  const busy = () => localBusy || activityBusy || networkBusy || savingLink;
  const windows = () => prefs.platform === "windows";
  let inspecting = false, inspectTop = 0, previous, load = null, pulse = null;

  function reset(from, id) {
    parent = from;
    inspecting = windows() && id?.inspect === true;
    if (inspecting) appInspector.reset(id.sort);
    deviceManager.close();
    // A device opened from a widget or from its row on Home goes straight back there.
    direct = (from === "mini" || from === "glance") && !!id;
    selectedId = inspecting ? null : id || null;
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
      if (windows()) previous = local;
      local = reading;
      localError = "";
      track(LOCAL, local);
    } catch (error) {
      if (start === generation) localError = String(error);
    } finally {
      if (start === generation) { localBusy = false; render(); }
    }
  }

  // One number for a view that shows this computer's load. Two readings make
  // an interval, so the first one after a pause only starts the clock.
  async function readLoad() {
    const start = generation;
    try {
      const percent = await invoke("get_load");
      if (start !== generation) return;
      // Home writes the figure into the row that is already there. The widget redraws.
      if (Number.isFinite(percent)) { load = {at:Date.now(), percent}; if (!pulse) render(); }
      else if (!load || Date.now() - load.at > 15_000) setTimeout(() => (active === "board" || pulse) && start === generation && readLoad(), 700);
    } catch { if (start === generation) load = null; }
    if (pulse && start === generation) home.load();
  }

  // The app list is local to this WebView. It is never stored or shared with peers.
  async function readActivity() {
    if (!active || activityBusy || !managed()) return;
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

  const peers = () => managed() ? deviceManager.peers(network) : network?.peers || [];
  const shared = () => network ? network.link : prefs.devices;
  const hasRemote = () => !managed() || (!!shared() && (showAll() || deviceManager.saved().length > 0));

  async function readNetwork(refresh = false, configuring = false) {
    // A server can remain connected with its card removed. Only the full
    // dashboard can request an upload in manual mode.
    if (!configuring && !hasRemote() && !(refresh && shared()?.share)) return;
    if (!active || networkBusy || savingLink) return;
    const start = generation;
    networkBusy = true;
    try {
      const next = await invoke("get_devices", configuring ? {refresh:false, setup:true} : {refresh});
      if (start !== generation) return;
      if (managed() && !showAll()) {
        const ids = new Set(deviceManager.saved().map(d => d.id));
        next.peers = next.peers.filter(p => ids.has(p.id));
      }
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
      if (!next.error) next.checkedAt = Date.now();
      network = next;
      prefs.devices = next.link;
    } catch {
      if (start === generation) network = {link:prefs.devices, ...network, peers:[], error:"Couldn't refresh Tailscale. Try again."};
    } finally {
      if (start === generation) {
        networkBusy = refreshRequested = false;
        render();
      }
    }
  }

  function sample() {
    readHere();
    if (active === "board") return readLoad();
    // Overview only needs capacity. Keep process enumeration in Devices.
    if (active !== "overview") readActivity();
  }

  // Home shows this computer's load beside its memory. It is a local counter,
  // so it stays current while the page is open, however devices are checked.
  function watch(on) {
    if (!!pulse === on) return;
    clearInterval(pulse);
    pulse = on ? setInterval(readLoad, 3000) : null;
    if (on) readLoad();
  }

  // Navigating or restoring a widget never initiates a manual check.
  // Reuse the last snapshot in memory until it expires or the app exits.
  function visible(on, load = false) {
    watch(!!on && load);
    // The board is always open and has nothing to click, so it keeps itself
    // current: this computer from local counters, the others by reading the
    // server. It never uploads and never checks a subscription.
    const board = on === "board", auto = !!on && (board || !!prefs.devices_auto);
    if (!on || on === "overview") clearTimeout(expiry);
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
    if (active === "devices" && inspecting) readActivity();
    else if (active !== "devices" || (!setup && !deviceManager.active())) {
      sample();
      if (active !== "pc") readNetwork();
    }
    let tick = 0;
    if (board) {
      const peersEvery = prefs.devices_auto ? 5 : 10;
      timer = setInterval(() => {
        if (savingLink) return;
        tick++;
        readLoad();
        if (tick % 2 === 0) readHere();
        if (tick % peersEvery === 0) readNetwork();
      }, 3000);
      return;
    }
    timer = setInterval(() => {
      if (savingLink || (setup || deviceManager.active()) && active === "devices") return;
      if (active === "devices" && inspecting) { readActivity(); return; }
      sample();
      if (active !== "pc" && ++tick % 2 === 0) readNetwork();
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
      if (showAll() && link?.id !== prefs.devices?.id) delete prefs.device_list.showAll;
      prefs.devices = link;
      // Drop any response still in flight for a previous connection.
      generation++;
      networkBusy = localBusy = activityBusy = refreshRequested = false;
      for (const id of points.keys()) if (id !== LOCAL) points.delete(id);
      network = {...network, link, peers:(network?.peers || []).map(p => ({...p, sample:null})),
        error:null, serverAddress:null, sentAt:null, shareError:null, checkedAt:null};
      filter = "all";
      selectedId = null;
    } catch (e) {
      if (start === generation) connectionError = String(e);
    } finally {
      savingLink = false;
      pendingLink = null;
      if (active) { render(); readNetwork(false, managed() && !!link); }
    }
  }

  function share(on) {
    const link = network ? network.link : prefs.devices;
    if (link) updateLink({...link, share:on});
  }

  const here = () => ({
    ...(managed() ? deviceManager.local(network) : {id:LOCAL, local:true, name:network?.name || "This PC", os:"linux"}), online:true, sample:local
  });
  // Keep the network identity separate from the local display name.
  const nodeName = d => d.alias && d.tailscaleName !== d.name ? d.tailscaleName : "";
  const fullName = d => nodeName(d) ? d.name + " · Tailscale · " + nodeName(d) : d.name;
  function displayName(d, detail = false) {
    const node = nodeName(d);
    return `<b dir="auto" title="${esc(fullName(d))}">${esc(d.name)}</b>` +
      (node ? `<small class="node-name" dir="ltr" title="Tailscale · ${esc(node)}">${detail ? "Tailscale · " : ""}${esc(node)}</small>` : "");
  }
  function liveAt(d, now) {
    const age = now - d.sample?.at;
    return d.online && !(d.local ? localError : network?.error) && age >= -1000 && age <= LIVE_MS;
  }
  const live = d => liveAt(d, Date.now());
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
  // One figure has to stand for a computer's storage. A nearly full USB stick
  // is not it, unless the stick is all there is.
  function builtIn(s) {
    const inside = s?.disks.filter(d => !/^Removable\b/.test(d.name));
    return scarcest(inside?.length ? {disks:inside} : s);
  }
  const pressure = d => live(d) && !!(severity(d.sample.memory, true) || severity(scarcest(d.sample)));
  const {symbol, iconButton} = deviceManager;
  const personalized = d => d.icon || d.color;
  const platform = d => [labels[d.os] || "Device", d.local ? "This computer" : d.id === network?.link?.id ? "Server" : ""].filter(Boolean).join(" · ");
  const status = d => d.missing ? (network?.checkedAt ? "Unavailable" : "Unchecked") : !d.online ? "Offline" : live(d) ? (prefs.devices_auto ? "Live" : "Recent") : d.sample ? "Last reading"
    : d.local ? (localError ? "Unavailable" : localBusy ? "Reading…" : "Unchecked") : "Online";
  function badge(d) {
    const state = live(d) ? "now" : d.online && !d.sample ? "waiting" : "past";
    return `<span class="device-badge ${state}"><i></i>${status(d)}</span>`;
  }
  // Use a single scale per table. Keep the available and reserved portions
  // distinct even on volumes with per-user quotas or a root reserve.
  const used = m => m.total - (m.free ?? m.available);
  const reserved = m => (m.free ?? m.available) - m.available;
  const amount = n => {
    const value = n / 1024 ** 3;
    if (value > 0 && value < 0.01) return "<0.01";
    return Number(value.toFixed(value >= 100 ? 0 : value >= 10 ? 1 : 2)).toLocaleString();
  };
  const volume = disk => disk.name === "/" ? "Root" : disk.name;
  function values(m) {
    return `${size(used(m))} used · ${size(m.available)} free · ${size(m.total)} total` +
      (reserved(m) ? ` · ${size(reserved(m))} reserved` : "");
  }
  function bar(m, label, ram, fresh, swap = false) {
    const tone = fresh ? swap ? "" : severity(m, ram) : "old";
    return `<span class="space-track ${tone}" role="meter" aria-label="${esc(label)} available" aria-valuemin="0"
      aria-valuemax="100" aria-valuenow="${ratio(m).toFixed(2)}" aria-valuetext="${esc(values(m))}">
      <i style="width:${ratio(m).toFixed(3)}%"></i></span>`;
  }
  function capacityLine(m, label, ram, fresh) {
    if (!m) return `<span class="capacity-line"><span>${label}</span><small>No reading</small></span>`;
    const tone = fresh ? severity(m, ram) : "old";
    const title = [label, m.format, values(m)].filter(Boolean).join(" · ");
    return `<span class="capacity-line ${tone} ${ram ? "ram" : "disk"}" title="${esc(title)}" aria-label="${esc(title)}">
      <span class="measure-label">${esc(label)}</span>
      <span class="gauge-pair">${bar(m,label,ram,fresh)}<b>${esc(percent(m))}</b></span>
      <span>${esc(amount(used(m)))}</span><strong>${esc(amount(m.available))}</strong><span>${esc(amount(m.total))}</span>
    </span>`;
  }

  function deviceRow(d) {
    const s = d.sample, fresh = live(d);
    const attrs = `data-act="device-open" data-id="${esc(d.id)}" data-focus="machine-${esc(d.id)}"`;
    const name = displayName(d);
    if (!s) {
      const hint = d.missing ? !shared() ? "Connect a server" : network?.checkedAt ? "No matching device" : "Refresh for a reading"
        : !d.online ? (d.lastSeen ? `Seen ${age(d.lastSeen)}` : "Disconnected")
        : d.local ? localError || "Reading counters…" : network?.link ? "Waiting for a report" : "Set up readings";
      return `<button class="device-row inactive" ${attrs}>
        <span class="device-title">${symbol(d)}<span>${name}<small>${esc(platform(d))} · ${esc(hint)}</small></span>${badge(d)}${icon("next")}</span>
      </button>`;
    }
    const lowRam = severity(s.memory, true), lowDisk = severity(scarcest(s));
    const warning = pressure(d) ? `<span class="device-warning">${icon("low")}${lowRam && lowDisk ? "Low" : lowRam ? "Low RAM" : "Low disk"}</span>` : "";
    const withCpu = managed() && d.local;
    const sub = [withCpu ? cpuLabel(d) + " · " + labels[d.os] : platform(d), fresh ? "" : age(s.at)].filter(Boolean).join(" · ");
    return `<button class="device-row sampled panel ${withCpu ? "home-card" : ""} ${fresh ? "" : "inactive"}" ${attrs}>
      <span class="device-title">${withCpu ? cpuRing(d) : symbol(d)}<span>${name}<small>${esc(sub)}</small></span>
        ${warning}${badge(d)}${icon("next")}</span>
      <span class="device-readings capacity-overview">
        <span class="capacity-line capacity-legend"><span>GiB</span><span>Free %</span><span>Used</span><span>Free</span><span>Total</span></span>
        ${capacityLine(s.memory,"RAM",true,fresh)}
        ${s.disks.map(disk => capacityLine(disk,volume(disk),false,fresh)).join("")}
        ${!s.disks.length ? `<small>${d.os === "iOS" ? "Storage on device only" : "No drives reported"}</small>` : ""}
      </span>
      ${d.local && localError ? `<small class="device-error">${esc(localError)}</small>` : ""}
    </button>`;
  }

  const cpuText = value => !Number.isFinite(value) ? "—" : value > 0 && value < 0.1 ? "<0.1%" : Number(value.toFixed(1)) + "%";
  const shortStamp = at => at ? new Date(at).toLocaleTimeString([], {hour:"2-digit",minute:"2-digit",second:"2-digit"}) : "";
  const latest = () => Math.max(active !== "pc" && network?.checkedAt || 0, local?.at || 0, activity?.checkedAt || 0);
  const readingTime = (compact = false) => {
    if (busy() && (refreshRequested || !latest() || !prefs.devices_auto)) return "Checking…";
    if (active === "fleet" && localError) return onMac() ? "Mac unavailable" : "PC unavailable";
    if (active === "fleet" && hasRemote() && network?.error) return "Server unavailable";
    // App checks have their own clock. Keep the header tied to capacity.
    const at = (windows() && local?.at) || latest();
    if (!at) return prefs.devices_auto ? "Automatic" : "Manual";
    const saved = localError || (active !== "pc" && hasRemote() && network?.error) || Date.now() - at > LIVE_MS;
    const label = saved ? "Saved" : prefs.devices_auto ? "Auto" : "Manual";
    const time = compact ? new Date(at).toLocaleTimeString([], {hour:"2-digit",minute:"2-digit"}) : shortStamp(at);
    return label + " · " + time;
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
    const processor = managed() ? dial("CPU used", Number.isFinite(cpu) ? Math.round(cpu) + "%" : "—",
      activityBusy && !activity ? "Measuring…" : Number.isFinite(cpu) ? "All cores" : "Unavailable", cpu,
      !activity || Date.now()-activity.checkedAt > LIVE_MS ? "old" : cpu >= 90 ? "tight" : "processor") : "";
    const title = disk?.name && d.sample.disks.length > 1 ? disk.name + " free" : "Disk free";
    return `<span class="capacity-overview">${processor}${space("RAM free",memory,true)}${space(title,disk,false)}</span>`;
  }

  function appList() {
    if (!managed()) return "";
    if (!activity?.apps.length) return activityBusy ? '<p class="hint">Measuring app activity…</p>' :
      `<p class="hint">${activityError ? "App activity unavailable." : `Refresh Devices to see top apps on ${localDevice()}.`}</p>`;
    const byCPU = sortBy === "cpu";
    const value = a => (byCPU ? a.cpuPercent : a.memoryBytes) ?? -1;
    const apps = appInspector.ranked(activity.apps, byCPU);
    const peak = Math.max(1,value(apps[0]));
    const sort = (id,label) => `<button data-act="device-sort" data-id="${id}" data-focus="sort-${id}"
      aria-pressed="${sortBy === id}" title="Show highest ${label} first">${sortBy === id ? icon("down") : ""}${label}</button>`;
    const stamp = Date.now() - activity.checkedAt > LIVE_MS ? "Saved " + shortStamp(activity.checkedAt) : localLabel();
    const memoryLabel = onMac() ? "Memory footprint" : activity.privateMemory ? "Private RAM" : "Shared RAM included";
    return `<section class="panel activity-panel" aria-label="App activity">
      <div class="activity-cols activity-title">${windows()
        ? `<button class="inspect-all" data-act="device-inspect" data-id="${sortBy}" data-focus="inspect-all"
            title="Search running apps on this PC">Top apps ${icon("search")}</button>`
        : "<h2>Top apps</h2>"}${sort("memory","Memory")}${sort("cpu","CPU")}</div>
      ${apps.slice(0, more ? 12 : 3).map(a => {
        const bar = Math.max(0,value(a)/peak*100).toFixed(1);
        const hint = `${a.name} · ${a.processes} process${a.processes === 1 ? "" : "es"}`;
        return `<div class="activity-row activity-cols" title="${esc(hint)}">
          <span><b>${esc(a.name)}</b>${a.processes > 1 ? `<small aria-label="${a.processes} processes">×${a.processes}</small>` : ""}
            <i style="width:${bar}%"></i></span>
          <span class="${byCPU ? "" : "sorted"}">${a.memoryBytes == null ? "—" : size(a.memoryBytes)}</span>
          <span class="${byCPU ? "sorted" : ""}">${esc(cpuText(a.cpuPercent))}</span></div>`;
      }).join("")}
      <div class="app-foot"><small>${stamp} · ${memoryLabel}</small>
      ${apps.length > 3 ? `<button class="link" data-act="device-more" data-focus="device-more" aria-expanded="${more}">${more ? "Show fewer" : "Show " + Math.min(12,apps.length)}</button>` : ""}
      ${selectedId ? "" : `<button class="link" data-act="device-tool" data-id="memory" data-focus="task-manager">${onMac() ? "Activity Monitor" : "Task Manager"} ${icon("external")}</button>`}</div>
    </section>`;
  }

  function startHere(compact) {
    const share = prefs.devices?.share && !prefs.devices_auto;
    const hint = compact ? "Check this computer only." : share
      ? `Check your devices and share CPU, RAM and disk use once. App names stay on ${localDevice()}.`
      : managed() && !hasRemote() ? `See memory, drives and top apps on ${localDevice()}.` : "Read this computer and your selected devices.";
    return `<div class="device-intro${compact ? " compact" : " panel"}">
      ${managed() ? iconButton(here()) : icon("system")}<span><b>${managed() ? "CPU, memory and storage" : "Memory and storage"}</b>
      <small>${busy() ? "Checking this computer…" : localError ? esc(localError) : hint}</small></span>
      <button class="action" data-act="device-check" data-focus="device-check" ${disabled(busy())}>Check now</button></div>`;
  }

  function mini() {
    expire();
    return local || activity ? `<button class="capacity-mini" data-act="devices" data-focus="device-mini-open" title="Open Devices">${gauges(here())}</button>`
      : startHere(true);
  }

  const machines = () => [here(), ...peers()];
  // Stable saved order, independent of the pressure sorting in Devices. The
  // combined widget schedules a single redraw for its next AI or device change.
  function overview(now = Date.now()) {
    prune(now);
    return machines().map(d => {
      const s = d.sample, disk = builtIn(s) || null;
      const error = d.local ? localError : network?.error;
      const state = !s && error ? "Unavailable"
        : d.missing ? (network?.checkedAt ? "Unavailable" : "Check now")
        : !d.online ? "Offline"
        : !s ? (d.local ? "Check now" : "No report")
        : liveAt(d, now) ? "" : "Saved";
      return {
        id:d.id, name:d.name, icon:symbol(d), ram:s?.memory || null, disk,
        diskName:disk ? volume(disk) : "",
        state, at:s?.at, sample:s || null, offline:state === "Offline", expiresAt:s ? s.at + (state ? RETENTION_MS : LIVE_MS + 1) : null
      };
    });
  }

  const rank = d => d.local ? 0 : pressure(d) ? 1 : live(d) ? 2 : d.sample ? 3 : d.online ? 4 : 5;
  const least = d => Math.min(...[d.sample?.memory, scarcest(d.sample)].filter(Boolean).map(ratio), 100);
  const orderedDevices = () => machines().sort((a,b) => rank(a) - rank(b) || (pressure(a) ? least(a) - least(b) : 0));
  const reported = () => orderedDevices().filter(d => d.sample);

  // Keep the local computer in place while paging. All capacity bars show space left.
  const PAGE_SIZE = 3;
  const widgetPeers = () => orderedDevices().filter(d => !d.local);
  function cpuLabel(d) {
    return personalized(d) ? cpuText(activity?.cpuPercent) + " CPU used" : "CPU used";
  }
  function cpuRing(d) {
    const cpu = activity?.cpuPercent;
    const value = Number.isFinite(cpu) ? Math.max(0,Math.min(100,cpu)) : null;
    const stale = !activity || Date.now()-activity.checkedAt > LIVE_MS;
    const text = value == null ? "—" : Math.round(value) + "%";
    return `<span class="cpu-ring ${stale ? "old" : value >= 90 ? "tight" : ""}" title="${stale ? "Last CPU sample" : "CPU used across all cores"}">
      <svg viewBox="0 0 44 44" aria-hidden="true">
        <circle cx="22" cy="22" r="19"/><circle cx="22" cy="22" r="19" pathLength="100" stroke-dasharray="${value || 0} 100"/>
      </svg>${personalized(d) ? symbol(d) : `<b>${text}</b>`}</span>`;
  }

  function freeMeter(m, ram, fresh, featured) {
    if (!m) return '<span class="fleet-number">—</span>';
    const label = ram ? "RAM" : volume(m);
    const name = label.replace(/^Removable /,"Ext ").replace(/^Volume /,"Vol ");
    const title = label + " · " + values(m);
    return `<span class="fleet-number ${fresh ? severity(m,ram) : "old"} ${ram ? "ram" : ""}" title="${esc(title)}">
      ${featured ? `<small>${esc(name)} free</small>` : ""}
      <span class="fleet-amount">
        ${!featured && !ram ? `<small>${esc(name)}</small>` : ""}
        <b>${esc(amount(m.available))}</b> / ${esc(amount(m.total))}
      </span>${bar(m,label,ram,fresh)}
    </span>`;
  }

  function widgetRow(d) {
    const s = d.sample, fresh = live(d), disk = scarcest(s);
    const note = d.missing ? status(d) : !d.online ? "Offline" : !s ? "Waiting for report" : !fresh ? "Saved" : "";
    const hint = [fullName(d), status(d), shortStamp(s?.at), d.local && activity && "CPU " + cpuText(activity.cpuPercent),
      s?.memory && "RAM · " + values(s.memory), disk && volume(disk) + " · " + values(disk)].filter(Boolean).join("\n");
    return `<button class="fleet-line fleet-device ${d.local ? "fleet-home" : ""} ${fresh ? "" : "inactive"}"
      data-act="devices" data-id="${esc(d.id)}" data-focus="fleet-${esc(d.id)}" title="${esc(hint)}" aria-label="${esc(hint)}">
      <span class="fleet-name">
        ${d.local ? cpuRing(d) : symbol(d)}
        <span>${displayName(d)}${d.local ? `<small>${esc(cpuLabel(d))}</small>` : ""}</span>
        ${!d.local && pressure(d) ? icon("critical") : ""}
        ${!d.local && s && note ? `<small>${note}</small>` : ""}
      </span>
      ${s ? freeMeter(s.memory,true,fresh,d.local) + freeMeter(disk,false,fresh,d.local)
        : `<small class="fleet-waiting">${esc(note)}${icon("next")}</small>`}
    </button>`;
  }

  // The same reading powers both the widget and dashboard. Only compare
  // snapshots of the same physical memory, within the local retention window.
  function memoryChange(compact = false) {
    if (!local?.memory || previous?.memory?.total !== local.memory.total ||
        !live(here()) || previous.at >= local.at) return "";
    const delta = local.memory.available - previous.memory.available;
    if (Math.abs(delta) < 1024 ** 2) return "";
    if (compact) return `Free RAM ${delta > 0 ? "+" : "−"}${size(Math.abs(delta))}`;
    return `${size(Math.abs(delta))} ${delta > 0 ? "more" : "less"} RAM free since ${shortStamp(previous.at)}`;
  }

  function machineMeter(m, ram, fresh) {
    const label = ram ? "RAM" : m ? volume(m) : "Disk";
    if (!m) return `<span class="machine-meter old"><small>${label}</small><b>—</b></span>`;
    const tone = fresh ? severity(m,ram) : "old";
    const delta = ram && memoryChange();
    const hint = [label, values(m), delta].filter(Boolean).join(" · ");
    const text = amount(m.available), total = amount(m.total);
    const long = text.length + total.length > 8;
    return `<span class="machine-meter ${ram ? "ram" : "disk"} ${tone}" title="${esc(hint)}">
      <span class="machine-caption"><span>${fresh && tone ? icon("critical") : ""}${esc(label)} free</span><strong>${esc(percent(m))}</strong></span>
      <span class="machine-value${long ? " smaller" : ""}"><b>${esc(text)}</b> / ${esc(total)} GiB</span>
      ${bar(m,label,ram,fresh)}</span>`;
  }

  function leaders(dense, twoRows) {
    const stale = activity && Date.now() - activity.checkedAt > LIVE_MS;
    if (!activity?.apps.length) {
      const hint = activityBusy ? "Measuring apps…" : activityError ? "App activity unavailable" : "No app readings";
      return `<span class="machine-no-apps">${hint}</span>`;
    }
    function lead(byCPU) {
      const [first,second] = appInspector.ranked(activity.apps, byCPU);
      const value = app => byCPU ? app.cpuPercent : app.memoryBytes;
      const format = app => byCPU ? cpuText(value(app)) : size(value(app));
      const metric = byCPU ? "CPU" : "RAM";
      const label = value(first) > 0 ? first.name : value(first) === 0 ? "No usage" : "Unavailable";
      const usage = value(first) == null ? "—" : format(first);
      const next = twoRows && second && value(second) > 0;
      const description = [stale && "Saved", "Top " + metric, label + " " + usage,
        next && second.name + " " + format(second), "Inspect running apps"].filter(Boolean).join(" · ");
      const key = byCPU ? "cpu" : "memory";
      return `<button data-act="device-inspect" data-id="${key}" data-focus="inspect-${key}"
          title="${esc(description)}" aria-label="${esc(description)}">
        <span>${stale ? icon("clock") : ""}${dense ? metric : byCPU ? "Most CPU" : "Most memory"}</span>
        <bdi>${esc(label)}</bdi><strong>${esc(usage)}</strong>${icon("next")}
        ${next ? `<bdi>${esc(second.name)}</bdi><small>${esc(format(second))}</small>` : ""}</button>`;
    }
    return `<div class="machine-leaders${stale ? " saved" : ""}${twoRows ? " two-rows" : ""}" role="group" aria-label="Top apps on this PC">
      ${lead(false)}${lead(true)}</div>`;
  }

  function machine(d, dense, twoRows) {
    const s = d.sample, disk = scarcest(s), fresh = live(d);
    const cpu = activity?.cpuPercent;
    const savedCPU = activity && Date.now() - activity.checkedAt > LIVE_MS;
    const warnCPU = !savedCPU && cpu >= 90;
    const cpuHint = activity && `CPU ${cpuText(cpu)} · ${shortStamp(activity.checkedAt)}`;
    const hint = [fullName(d), status(d), shortStamp(s.at), cpuHint,
      s.memory && "RAM · " + values(s.memory), disk && volume(disk) + " · " + values(disk), memoryChange()]
      .filter(Boolean).join("\n");
    return `<div class="machine-panel">
      <button class="fleet-device fleet-home machine-head ${fresh ? "" : "inactive"}"
        data-act="devices" data-id="${LOCAL}" data-focus="fleet-${LOCAL}" title="${esc(hint)}" aria-label="${esc(hint)}">
        <span class="machine-name fleet-name">${cpuRing(d)}
          <span>${displayName(d)}
            <small class="machine-state${warnCPU ? " warning" : ""}" title="${esc(cpuHint || "No CPU reading")}">
              ${savedCPU ? icon("clock") : ""}CPU ${personalized(d) ? `<strong>${esc(cpuText(cpu))}</strong>` : "used"}</small></span>
        </span>
        ${machineMeter(s.memory,true,fresh)}${machineMeter(disk,false,fresh)}
      </button>${leaders(dense,twoRows)}</div>`;
  }

  function extraDrives() {
    if (!local || local.disks.length < 2) return "";
    const primary = scarcest(local), fresh = live(here());
    return local.disks.filter(d => d !== primary).slice(0,3).map((d,i) => {
      const label = volume(d);
      return `<button class="local-drive ${fresh ? severity(d) : "old"}" data-act="devices" data-id="${LOCAL}"
        title="${esc(label + " · " + values(d))}" data-focus="local-drive-${i}">
        <span>${icon("drive")}${esc(label)} free</span>${bar(d,label,false,fresh)}
        <span><b>${esc(amount(d.available))}</b> / ${esc(amount(d.total))}${windows() ? " GiB" : ""}</span></button>`;
    }).join("");
  }

  function fleet() {
    expire();
    const rows = widgetPeers();
    const pages = Math.ceil(rows.length / PAGE_SIZE);
    fleetPage = Math.max(0,Math.min(fleetPage,pages-1));
    const nav = pages > 1 ? `<span class="fleet-pages">
      ${button("device-prev","Previous devices","next")}${fleetPage+1} / ${pages}${button("device-next","More devices","next")}
    </span>` : "";
    const dense = rows.length > 1 || !rows.length && local?.disks.length > 2;
    const twoRows = !rows.length && local?.disks.length <= 1 && activity?.apps.length > 1;
    const home = local ? (windows() ? machine(here(), dense, twoRows) : widgetRow(here())) : `<div class="device-intro compact">${iconButton(here())}<span>
      ${displayName(here())}
      <small>${busy() ? "Checking devices…" : localError ? esc(localError) : windows() ?
        "CPU, free RAM, storage and top apps" : "CPU, memory and drive space"}</small></span>
      <button class="action" data-act="device-check" data-focus="device-check" ${disabled(busy())}>Check now</button></div>
      ${windows() && activity?.apps.length ? leaders(dense,false) : ""}`;
    const manage = label => `<button class="link" data-act="device-manage" data-focus="widget-manage"
      title="Manage devices" aria-label="Manage devices">${icon("sliders")}${label}</button>`;
    const delta = windows() && !rows.length && memoryChange(true);
    return `<div class="fleet-body${windows() ? " windows-fleet" + (dense ? " dense" : "") : ""}">${home}
      ${rows.length ? `<div class="fleet-line fleet-legend"><span>${manage(pages > 1 ? "" : "My devices")}${nav}</span>
        <span>RAM free · GiB</span><span>Disk free · GiB</span></div>
        ${rows.slice(fleetPage*PAGE_SIZE, (fleetPage+1)*PAGE_SIZE).map(widgetRow).join("")}` :
        `${extraDrives()}<div class="fleet-foot">${manage("My devices")}
          ${delta ? `<span class="free-change" title="${esc(memoryChange())}">${esc(delta)}</span>` : ""}
          ${windows() && activity?.apps.length
          ? `<button class="link" data-act="device-inspect" data-id="memory" data-focus="inspect-footer">${icon("search")} Inspect apps</button>`
          : `<span>${local ? "Free / total · GiB" : "Choose what appears here"}</span>`}</div>`}
    </div>`;
  }

  function manageLine(count) {
    return `<div class="manage-line"><button class="link" data-act="device-manage" data-focus="manage-devices">
      ${icon("sliders")} My devices ${showAll() ? "" : `<b>${count+1}</b>`}</button>
      <button class="link" data-act="device-add" data-focus="add-shortcut">${icon("plus")} ${showAll() ? "Choose devices" : "Add device"}</button></div>`;
  }

  function header(title, subtitle, controls = true) {
    const upload = !setup && !prefs.devices_auto && shared()?.share;
    const label = upload ? `Refresh and share ${localDevice()}’s capacity once` : setup && onMac() ? "Refresh Tailscale" : "Refresh devices";
    const refresh = button("device-refresh", label + (onMac() ? " (⌘R)" : " (F5)"),
      "check", disabled(refreshRequested || savingLink));
    return heading(esc(title), subtitle, (controls ? button("device-setup","Tailscale and sharing","network") +
      button(managed() ? "mini-fleet" : "mini-devices","Show devices widget","mini") : "") + refresh);
  }

  function list() {
    const all = orderedDevices(), peers = all.filter(d => !d.local);
    const counts = {all:all.length, live:all.filter(live).length, low:all.filter(pressure).length,
      offline:peers.filter(d => !d.online && !d.missing).length};
    const linked = shared() && !network?.error;
    const names = {all:"All", live:prefs.devices_auto ? "Live" : "Recent", low:"Low", offline:"Offline"};
    const sorted = all.filter(d => filter === "offline" ? !d.online && !d.missing : filter === "low" ? pressure(d) : filter === "live" ? live(d) : true);
    const measured = sorted.filter(d => d.sample || d.local && localError);
    const rows = sorted.filter(d => !d.sample && !d.local);
    const showLocal = sorted.some(d => d.local);
    const showApps = showLocal && (local || activity);
    const first = windows() && measured[0]?.local;
    const others = first ? measured.slice(1) : measured;
    const change = first && memoryChange();
    return header("Devices", readingTime()) + `
      ${showLocal && !local && !localError ? startHere(false) : ""}
      ${managed() ? manageLine(peers.length) : ""}
      ${!managed() && !network && !networkBusy ? local ?
        '<button class="device-link link" data-act="device-check" data-focus="load-peers">Check all devices</button>' :
        '<button class="device-link link" data-act="device-setup" data-focus="setup-link">Tailscale and sharing</button>' : ""}
      ${network?.shareError ? `<p class="device-error" role="status">${esc(network.shareError)}</p>` : ""}
      ${(managed() ? peers.length || network?.error : network) && !linked ? `<button class="device-connect" data-act="device-setup" data-focus="device-connect">
        ${icon("network")}<span><b>${network?.error ? "Check Tailscale" : "Connect a Room Left server"}</b>
        <small>${esc(network?.error || "Get readings from your other devices")}</small></span>${icon("next")}</button>` : ""}
      ${peers.length ? `<div class="switcher device-filters" role="group" aria-label="Filter devices">
        ${Object.entries(names).map(([id,name]) => `<button data-act="device-filter" data-id="${id}" data-focus="show-${id}"
          aria-pressed="${id === filter}">${name} <b>${counts[id]}</b></button>`).join("")}
      </div>` : ""}
      ${first ? `<section class="device-samples" aria-label="This computer">${deviceRow(measured[0])}</section>
        ${change ? `<p class="machine-delta">${icon("memory")}${esc(change)}</p>` : ""}` : ""}
      ${windows() && showApps ? appList() : ""}
      ${others.length ? `<section class="device-samples" aria-label="Capacity readings">
        ${others.map(deviceRow).join("")}</section>` : ""}
      ${!windows() && showApps ? appList() : ""}
      ${rows.length ? `<div class="device-caption"><span>No readings yet · ${rows.length}</span><span>Tailscale</span></div>
        <section class="panel device-others" aria-label="Devices without readings">${rows.map(deviceRow).join("")}</section>` : ""}
      ${!sorted.length ? `<p class="device-empty">${filter === "low" ? (counts.live ? "No low readings on recent devices." : "Check devices for current readings.")
        : filter === "offline" ? "No offline devices." : "No recent readings yet."}</p>` : ""}
      ${peers.length ? '<p class="hint device-foot">Only readings from the last 45 seconds count toward Low. Look for 10% or less RAM free or 15% or less space on any drive.</p>' : ""}`;
  }

  function cpuDetail() {
    const cpu = activity?.cpuPercent;
    if (!Number.isFinite(cpu)) return "";
    const stale = Date.now() - activity.checkedAt > LIVE_MS;
    const tone = stale ? "old" : cpu >= 90 ? "tight" : "";
    return `<section class="panel space-card cpu-detail ${tone}">
      <div class="line"><h2>CPU used</h2><small>${stale ? "Last sample · " + shortStamp(activity.checkedAt) : "Across all cores"}</small>
        <b>${esc(cpuText(cpu))}</b></div>
      <span class="space-track ${tone}" role="meter" aria-label="CPU used across all cores"
        aria-valuemin="0" aria-valuemax="100" aria-valuenow="${cpu}"><i style="width:${cpu}%"></i></span>
    </section>`;
  }

  function metric(m, name, kind, fresh, extra = "") {
    const ram = kind === "memory", warn = fresh && kind !== "swap" && severity(m, ram);
    const taken = used(m);
    const held = reserved(m);
    return `<section class="panel space-card ${warn || ""}" aria-label="${esc(name)}">
      <div class="line">${icon(ram ? "memory" : kind === "swap" ? "swap" : "drive")}
        <h2>${esc(name)}</h2><small>${esc(extra)}</small><b>${warn ? icon("low") : ""}${esc(percent(m))} left</b></div>
      ${bar(m, name, ram, fresh, kind === "swap")}
      <div class="space-counters">
        ${[["Available",m.available], ["Used",taken], ["Total",m.total]].map(([title,n]) =>
          `<span title="${n.toLocaleString()} bytes"><small>${title}</small><strong>${size(n)}</strong></span>`).join("")}
      </div>
      ${held > 0 ? `<small>${size(held)} reserved or unavailable to this user.</small>` : ""}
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
    if (!shared()) return "Connect your Linux server here first. Then turn on sharing in Room Left on this device.";
    if (d.id === shared()?.id) return "The Linux server is connected but could not read its own counters. Check the server’s local drives.";
    if (d.os === "linux") return "Run the Room Left reporter with --once on this device to share a reading.";
    if (d.os === "iOS") return "Open Room Left on this iPhone or iPad, connect to the same server and turn on Share RAM. Keep the app open. Check storage on the device itself.";
    if (d.os === "android") return "Open Devices in Room Left on Android. Connect to the same server, turn on sharing and tap Check now.";
    return "Open Devices in Room Left on that computer, connect to the same server and turn on sharing. Refresh Devices there to send one report.";
  }

  function devicePicker(d) {
    const rows = reported(), index = rows.findIndex(item => item.id === d.id);
    if (index < 0 || rows.length < 2) return "";
    const step = (n, label) => {
      const next = rows[(index + n + rows.length) % rows.length];
      const title = esc(label + " device · " + fullName(next));
      return `<button class="icon" data-act="device-switch" data-focus="switch-${label}" data-id="${esc(next.id)}"
        title="${title}" aria-label="${title}">${icon("next")}</button>`;
    };
    return `<div class="device-picker">${step(-1,"Previous")}<span>${index+1} / ${rows.length}</span>${step(1,"Next")}</div>`;
  }

  function detail(d) {
    if (!d && !network) return header("Device details", "Checking Tailscale…");
    if (!d) return header("Device unavailable", "No longer listed by Tailscale") +
      `<p class="hint">Check that both devices are signed in to the same Tailscale account.</p>`;
    const s = d.sample, fresh = live(d);
    const when = s ? ` · ${new Date(s.at).toLocaleTimeString([], {hour:"2-digit",minute:"2-digit",second:"2-digit"})}` : "";
    const explanation = d.local ? localError || "Refresh to check this computer again." : network?.error ||
      (s && d.online && !prefs.devices_auto ? "Refresh to see the latest report." : "") ||
      (d.missing ? !shared() ? instructions(d) : "Refresh Devices to check for this computer on Tailscale." :
      !d.online ? "Reconnect this device to Tailscale to resume readings." : instructions(d));
    const note = d.os === "macOS" || d.os === "iOS"
      ? "Available RAM is an estimate from free and inactive memory." : "Available RAM includes memory the system can reclaim.";
    const editable = managed() && (d.local || !showAll());
    return header("Device details", platform(d)) +
      `<div class="device-identity">${editable ? iconButton(d) : symbol(d)}
        <span class="identity-name">${displayName(d,true)}</span>
        ${editable ? button("device-rename","Edit name and icon for " + fullName(d),"pencil",`data-id="${esc(d.id)}"`) : ""}
        ${devicePicker(d)}</div>
      ${!d.local && showAll() ? '<button class="link" data-act="device-add" data-focus="select-devices">Choose devices to customize</button>' : ""}
      <p class="device-stamp">${badge(d)} ${s ? `${fresh ? "Updated" : "Last reading"} ${age(s.at)}${esc(when)}` :
        d.lastSeen ? `Last seen ${age(d.lastSeen)}` : ""}</p>
      ${!fresh ? `<section class="panel device-guide"><p>${esc(explanation)}</p>
        ${!d.local ? `<button class="link" data-act="device-setup" data-focus="setup-guide">Tailscale and sharing ${icon("next")}</button>` : ""}</section>` : ""}
      ${d.local ? cpuDetail() : ""}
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

  async function loadHosts() {
    const request = ++hostTicket;
    hosts = null;
    hostError = "";
    render();
    try {
      const found = await invoke("discover_devices");
      if (request !== hostTicket) return;
      hosts = found.filter(p => p.canHost);
      if (shared() && !networkBusy) readNetwork(false, true);
    } catch (e) {
      if (request !== hostTicket) return;
      hosts = [];
      hostError = String(e);
    }
    render();
  }

  function settings() {
    const link = shared();
    const servers = managed() ? hosts || [] : (network?.peers || []).filter(p => p.canHost);
    const server = servers.find(d => d.id === link?.id);
    const card = managed() && link && peers().find(d => d.id === link.id);
    const host = server?.name || card?.tailscaleName;
    const sharing = savingLink ? pendingLink?.share : link?.share, error = connectionError || hostError || network?.error;
    return header("Tailscale", "Connection and sharing", false) +
      `${error ? `<p class="device-error" role="alert">${esc(error)}</p>` : ""}
      ${link ? `<section class="panel">
        <div class="setting">${card && personalized(card) ? symbol(card) : icon("network")}<span>
          ${displayName({name:card?.alias || host || "Room Left server", alias:card?.alias, tailscaleName:host})}
          <small>${!network ? "Checking…" : network.error ? "Unavailable" : "Connected over Tailscale"}</small></span>
          <button class="link" data-act="device-disconnect" data-focus="disconnect" ${disabled(savingLink)}>Disconnect</button></div>
        ${network?.serverAddress ? `<button class="setting" data-act="device-copy-web" data-focus="copy-web">
          <span><b>${copied === "web" ? "Dashboard link copied" : "Copy dashboard link"}</b><small>View readings in a browser over Tailscale</small></span>${icon("next")}</button>
          <button class="setting" data-act="device-copy" data-focus="copy-address">
          <span><b>${copied === "address" ? "Address copied" : "Copy server address"}</b><small>For the Android, iPhone or iPad app</small></span>${icon("next")}</button>` : ""}
        <label class="setting"><span><b>Share ${localDevice()}'s capacity</b>
          <small>${prefs.devices_auto ? "Send CPU, memory and disk figures every 15 seconds while Room Left runs." : "Send CPU, memory and disk figures only when you refresh Devices."} App names stay here.</small></span>
          <input type="checkbox" role="switch" id="share-capacity" data-focus="share-capacity" ${checked(sharing)} ${disabled(savingLink)}></label>
        ${savingLink ? '<p class="device-send" role="status">Saving changes…</p>' :
          sharing ? `<p class="device-send">${esc(network?.shareError || (network?.sentAt ? `Last sent ${age(network.sentAt)}` : prefs.devices_auto ? "Waiting for first upload…" : "Refresh Devices to share a reading."))}</p>` : ""}
      </section>` : `<section class="panel device-servers"><h2>Choose your Linux server</h2>
        <p>Select the computer running the Room Left sync service. Connecting only reads capacity.</p>
        ${servers.map(d => `<button class="setting" data-act="device-connect" data-id="${esc(d.id)}" data-focus="connect-${esc(d.id)}" ${disabled(!d.online || savingLink)}>
          ${icon("drive")}<span><b>${esc(d.name)}</b><small>${d.online ? "Linux · Online" : "Linux · Offline"}</small></span>${icon("next")}</button>`).join("") ||
            `<p>${(managed() ? hosts : network) ? "No compatible Linux devices found." : "Looking for Tailscale devices…"}</p>`}
        ${savingLink ? '<p role="status">Checking the server…</p>' : ""}
      </section>`}
      <section class="panel device-guide"><h2>${link ? "Send a reading from another device" : "Set up the service"}</h2>
        <p>${link ? "On each device, open Room Left, connect to this server and enable sharing. On Android, tap Check now after enabling sharing." :
          "Install the Room Left Linux service with --devices-only, or use --upgrade on your existing server. Sign in to Tailscale with the same account on each device."}</p>
        ${link && managed() ? "<p>Select that device under Devices → Add device to see its readings here.</p>" : ""}
        ${server && network?.serverAddress ? `<p class="reporter-hint">For a single reading from a Mac or Linux computer without the app, run this command from the folder with RoomLeft-Reporter.pyz.</p>
          <button class="link" data-act="device-copy-reporter" data-focus="copy-reporter">${copied === "reporter" ? "Command copied" : "Copy reporter command"} ${icon("next")}</button>` : ""}
      </section>
      <p class="hint device-foot">Only your untagged Tailscale devices appear here. The server keeps each latest reading in memory for up to 24 hours. Sharing excludes files, disk labels, processes and AI accounts.</p>`;
  }

  function back() {
    if (inspecting) {
      inspecting = false;
      appInspector.reset("memory");
      if (direct && !selectedId) return go(parent);
      render();
      document.scrollingElement.scrollTop = inspectTop;
      return;
    }
    if (!setup && deviceManager.active()) return deviceManager.back();
    if (!setup && (!selectedId || direct)) return go(parent);
    if (setup) setup = false;
    else selectedId = null;
    connectionError = copied = "";
    render();
    document.scrollingElement.scrollTop = selectedId ? 0 : listTop;
  }

  async function manage(action) {
    const changed = await deviceManager.act(action, network);
    if (!changed || changed.action === "rename") return;
    filter = "all";
    if (changed.action === "add" && !showAll()) {
      const ids = new Set(deviceManager.saved().map(d => d.id));
      if (network) network.peers = network.peers.filter(p => ids.has(p.id));
      for (const id of points.keys()) if (id !== LOCAL && !ids.has(id)) points.delete(id);
      if (selectedId !== LOCAL && !ids.has(selectedId)) selectedId = null;
    }
    if (changed.action === "remove") {
      if (network) network.peers = network.peers.filter(p => p.id !== changed.id);
      points.delete(changed.id);
      if (selectedId === changed.id) selectedId = null;
    }
  }

  function act({act, id}) {
    if (windows() && act === "device-inspect") {
      if (active === "fleet") return go("devices", {inspect:true, sort:id});
      inspectTop = document.scrollingElement.scrollTop;
      inspecting = true;
      appInspector.reset(id === "cpu" ? "cpu" : "memory");
      document.scrollingElement.scrollTop = 0;
      return;
    }
    if (inspecting && act.startsWith("device-app-")) return appInspector.act({act,id});
    if (managed() && (act === "device-manage" || act === "device-add" && !deviceManager.active())) {
      if (active === "fleet" || active === "overview") go("devices");
      deviceManager.open();
      if (act === "device-add") return manage({act});
      return;
    }
    // The local computer can be personalized before its first manual reading.
    if (managed() && act === "device-customize" && id === LOCAL && active === "fleet") {
      go("devices");
      return manage({act,id,fromWidget:true});
    }
    const renameDetail = managed() && (act === "device-customize" || (act === "device-rename" && selectedId === id));
    if (active === "devices" && !setup && (deviceManager.active() || renameDetail) && act !== "device-setup") {
      return manage({act,id});
    }
    switch (act) {
      case "device-check":
      case "device-refresh":
        if (!active || savingLink || refreshRequested) return;
        if (active === "devices" && inspecting) { readActivity(); return; }
        // A refresh in connection settings is for discovery only. Even with
        // manual sharing enabled, only the Devices dashboard sends a sample.
        if (setup && active === "devices") return managed() ? loadHosts() : readNetwork(false, true);
        sample();
        if (active !== "pc" && !networkBusy) {
          const refresh = active === "devices";
          if (hasRemote() || (refresh && shared()?.share)) {
            refreshRequested = true;
            readNetwork(refresh);
          }
        }
        return;
      case "device-prev":
      case "device-next": {
        const pages = Math.max(1, Math.ceil(peers().length / PAGE_SIZE));
        fleetPage = (fleetPage + (act === "device-next" ? 1 : -1) + pages) % pages;
        return;
      }
      case "device-switch":
        selectedId = id;
        if (direct) fleetPage = Math.max(0, Math.floor(widgetPeers().findIndex(d => d.id === id) / PAGE_SIZE));
        document.scrollingElement.scrollTop = 0;
        return;
      case "device-sort": sortBy = id; return;
      case "device-more": more = !more; return;
      case "device-setup":
      case "device-open":
        if (!selectedId) listTop = document.scrollingElement.scrollTop;
        if (act === "device-setup") {
          setup = true;
          if (managed()) loadHosts();
          else if (!network) readNetwork();
        }
        else { direct = false; selectedId = id; }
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
          return copyText(`python3 -I RoomLeft-Reporter.pyz --once ${machine}`).then(() => { copied = "reporter"; });
        }
        return;
      }
      case "device-tool": return invoke("manage_capacity", {tool:id});
    }
  }

  function prune(now) {
    // Enforce the same retention limit while the server is unreachable.
    const expired = s => s && (now - s.at >= RETENTION_MS || s.at > now + 1000);
    if (expired(local)) { local = null; points.delete(LOCAL); }
    if (expired(previous)) previous = null;
    if (activity && (now - activity.checkedAt >= RETENTION_MS || activity.checkedAt > now + 1000)) activity = null;
    for (const d of network?.peers || []) {
      if (expired(d.sample)) { d.sample = null; points.delete(d.id); }
    }
  }

  function expire() {
    prune(Date.now());
    // Age visible warnings without polling devices or starting a provider.
    clearTimeout(expiry);
    if (active && !timer) {
      const due = machines().filter(d => d.sample).map(d => d.sample.at + (live(d) ? LIVE_MS + 1 : RETENTION_MS));
      // The CPU sample finishes after capacity, so it needs its own deadline.
      if (activity) {
        const staleAt = activity.checkedAt + LIVE_MS + 1;
        due.push(staleAt > Date.now() ? staleAt : activity.checkedAt + RETENTION_MS);
      }
      if (due.length) expiry = setTimeout(render, Math.max(1, Math.min(...due) - Date.now()));
    }
  }
  function view() {
    expire();
    if (inspecting) {
      const stale = !activity || Date.now() - activity.checkedAt > LIVE_MS;
      const stamp = activityBusy ? "Checking apps…" : activity
        ? (stale ? "Saved" : "Checked") + " · " + shortStamp(activity.checkedAt) : "This PC only";
      return heading("Running apps", stamp, button("device-refresh", "Refresh apps on this PC (F5)",
        "check", disabled(activityBusy))) + appInspector.view({activity, loading:activityBusy, error:activityError,
          stale, localName:here().name, size, cpuText});
    }
    if (setup) return settings();
    if (deviceManager.active()) return deviceManager.view(network);
    if (selectedId) return detail(machines().find(d => d.id === selectedId));
    return list();
  }
  const asked = () => refreshRequested;
  const cpu = () => load && Date.now() - load.at < 15_000 ? load.percent : null;
  return {view, reset, visible, share, act, back, mini, fleet, overview, readingTime, busy, asked, cpu};
})();
