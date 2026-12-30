"use strict";

// Everything, always open: each subscription, this computer and the others, in
// one small table. Nothing has to be clicked or pointed at. This computer
// updates every few seconds and the others every minute (see devices.js).
// Subscriptions keep the refresh setting the person chose.
const board = (() => {
  const FRESH = 15 * 60_000, LOCAL = "this-computer";
  const busy = () => view.providers.some(p => p.checking) || ["loading", "login"].includes(view.higgsfield?.phase) || devicePanel.asked();
  const about = (...facts) => esc(facts.flat().filter(Boolean).join("\n"));

  function subscription(i) {
    // Two accounts share a logo, so each carries the first letter of its name.
    const twin = i.p && accountsFor(brand(i.id)).length > 1 ? i.label[0].toUpperCase() : "";
    const value = i.kind === "credit" ? i.value : i.level == null ? (i.value === "Ended" ? "End" : "—") : i.level > 0 && i.level < 1 ? "<1" : String(Math.floor(i.level));
    const tip = about(i.title, i.facts);
    return `<button class="sub${i.tone ? " " + i.tone : ""}${i.known ? "" : " blank"}" ${i.attrs || details(i.p)} title="${tip}" aria-label="${tip}">
      <span class="face">${i.mark}${twin ? `<i>${esc(twin)}</i>` : ""}</span><b>${esc(value)}</b></button>`;
  }

  function machine(i, now) {
    const mine = i.id === LOCAL, {ram, disk, sample} = i.d, cpu = mine ? devicePanel.cpu() : null;
    const free = c => `${glance.gib(c.available)} of ${glance.gib(c.total)} GB free`;
    const drives = (sample?.disks || []).filter(c => c.total > 0).map(c => (c.name === "/" ? "Disk" : c.name) + " " + free(c));
    const tip = about(i.name, i.offline && "Offline", cpu != null && "CPU " + Math.round(cpu) + "% busy", ram && "RAM " + free(ram), drives,
      !mine && Number.isFinite(i.checked) && "Read " + glance.ago(i.checked, now));
    const cell = (c, low) => c ? `<b class="${low ? "warn" : ""}">${glance.gib(c.available)}</b>` : "<small>–</small>";
    const row = i.offline ? '<small class="note">Offline</small>'
      : !i.known && !mine ? `<small class="note">${esc(i.d.state === "No report" ? "No report" : "–")}</small>`
      : `${cpu != null ? `<b class="${cpu >= 90 ? "warn" : ""}">${Math.round(cpu)}%</b>` : "<small>–</small>"}${cell(ram, i.tightRam)}${cell(disk, i.tightDisk)}`;
    return `<button class="pc${mine ? " mine" : ""}${i.offline || (!mine && i.old) ? " past" : ""}" data-act="devices" data-id="${esc(i.id)}" data-focus="board-${esc(i.id)}"
      title="${tip}" aria-label="${tip}"><span dir="auto">${mine ? (onMac() ? "This Mac" : "This PC") : esc(i.name)}</span>${row}</button>`;
  }

  function render() {
    const now = Date.now(), large = !!display.widget_large, {ai, devices} = glance.gather(now);
    const times = ai.map(i => i.kind === "ai" ? i.checked : NaN).filter(Number.isFinite), oldest = Math.min(...times);
    // The one thing that can be out of date says how old it is.
    const age = busy() ? "Checking…" : !times.length ? (ai.length ? "AI not checked" : "") : now - oldest > FRESH ? "AI " + glance.ago(oldest, now) : "";
    // Small spends no line on a computer that has nothing to say.
    const shown = large ? devices : devices.filter(i => !i.offline), away = devices.length - shown.length;
    const subs = ai.map(subscription).join("");
    return `<div class="board ${large ? "large" : "small"}${busy() ? " checking" : ""}">
      <header><button class="name" data-act="expand" data-focus="expand" title="Open Room Left">${esc(age || "Room Left")}</button>
        ${button("glance-refresh", "Check subscriptions and devices (F5)", "check", disabled(busy()))}
        ${button("board-zoom", large ? "Make it smaller" : "Make it larger", large ? "zoomout" : "zoomin")}
        ${button("hide", "Hide. Click the tray icon to bring it back", "minimize")}
        ${button("quit", "Close Room Left", "close")}</header>
      <section class="subs" aria-label="Subscriptions, percent left">${subs || '<button class="link" data-act="settings">Choose subscriptions</button>'}</section>
      <div class="cols"><small title="${away ? about(devices.filter(i => i.offline).map(i => i.name + " is offline")) : ""}">GB free${away ? ` · ${away} offline` : ""}</small><small>CPU</small><small>RAM</small><small>Disk</small></div>
      <section aria-label="Computers">${shown.map(i => machine(i, now)).join("")}</section></div>`;
  }
  // Six full plans, or a wide typeface, need a tighter row. Measure, don't guess.
  function settle() {
    const row = root.querySelector(".board .subs");
    if (row && row.scrollWidth > row.clientWidth) row.classList.add("tight");
  }
  return {render, settle, busy};
})();
