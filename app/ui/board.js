"use strict";

// Everything, always open: each subscription, this computer and the others, in
// one small table. Nothing has to be clicked or pointed at. This computer
// updates every few seconds and the others twice a minute (see devices.js).
// Subscriptions keep the refresh setting the person chose.
const board = (() => {
  const FRESH = 15 * 60_000, LOCAL = "this-computer";
  const busy = () => view.providers.some(p => p.checking) || ["loading", "login"].includes(view.higgsfield?.phase) || devicePanel.asked();
  const about = (...facts) => esc(facts.flat().filter(Boolean).join("\n"));

  // Time first: in a narrow header the date is what can be spared.
  const stamp = at => shortTime.format(at) + ", " + calendar.format(at);

  function subscription(i, latest) {
    // Two accounts share a logo, so each carries the first letter of its name.
    const twin = i.p && accountsFor(brand(i.id)).length > 1 ? i.label[0].toUpperCase() : "";
    const value = i.kind === "credit" ? i.value : i.level == null ? (i.value === "Ended" ? "End" : "—") : i.level > 0 && i.level < 1 ? "<1" : String(Math.floor(i.level));
    // One time speaks for the row. A number is dimmed if its own check failed
    // or it is well behind, not because another one was checked on its own.
    const late = Number.isFinite(i.checked) && (!!i.p?.failure || latest - i.checked > 2 * FRESH);
    const tip = about(i.title, i.facts, Number.isFinite(i.checked) && (late ? "Not updated since " : "Updated ") + stamp(i.checked));
    return `<button class="sub${i.tone ? " " + i.tone : ""}${i.known ? "" : " blank"}${late ? " late" : ""}" ${i.attrs || details(i.p)} title="${tip}" aria-label="${tip}">
      <span class="face">${i.mark}${twin ? `<i>${esc(twin)}</i>` : ""}</span><b>${esc(value)}</b></button>`;
  }

  // 10.5, 208, 1.2 TB: what Windows itself would say, without a needless ".0".
  function gb(bytes) {
    const n = bytes / 2 ** 30, [v, unit] = n >= 1000 ? [n / 1024, "TB"] : [n, "GB"];
    return [String(v >= 100 ? Math.round(v) : Math.round(v * 10) / 10), unit];
  }
  // Used of total. The same split as the Devices page, so both always agree.
  const used = c => c.total - (c.free ?? c.available);
  const say = c => `${gb(used(c)).join(" ")} of ${gb(c.total).join(" ")} used, ${gb(c.available).join(" ")} free`;

  function machine(i, now) {
    const mine = i.id === LOCAL, {ram, disk, sample} = i.d;
    // CPU says nothing once it is old. A computer that never sends it needs an update.
    const theirs = Number.isFinite(sample?.cpu) ? sample.cpu : null;
    const cpu = mine ? devicePanel.cpu() : i.old ? null : theirs;
    // Only a computer can be updated to send CPU. A phone never does.
    const behind = !mine && i.known && !i.old && theirs == null && !/^(android|ios)$/i.test(i.d.os);
    const drives = (sample?.disks || []).filter(c => c.total > 0).map(c => (c.name === "/" ? "Disk" : c.name) + " · " + say(c));
    const tip = about(i.name, i.offline && "Offline", cpu != null ? "CPU · " + Math.round(cpu) + "% busy"
      : behind && "CPU · update Room Left on that computer to see it", ram && "RAM · " + say(ram), drives,
      !mine && Number.isFinite(i.checked) && "Read " + glance.ago(i.checked, now));
    // A bar fills up as the computer does, the same way for all three.
    const load = (figure, share, low) => `<span class="pc-load${low ? " low" : ""}">${figure}<i class="stripe" style="--full:${Math.round(Math.min(1, Math.max(0, share)) * 1000) / 10}%"></i></span>`;
    const cell = (c, low) => {
      if (!c) return "<small>–</small>";
      const [a, au] = gb(used(c)), [t, tu] = gb(c.total);
      return load(`<span class="use${low ? " warn" : ""}"><b>${a}</b>${au === tu ? `<i> ${au}</i>` : " " + au} / ${t} ${tu}</span>`, used(c) / c.total, low);
    };
    const row = i.offline ? '<small class="note">Offline</small>'
      : !i.known && !mine ? `<small class="note">${esc(i.d.state === "No report" ? "No report" : "–")}</small>`
      : `${cpu != null ? load(`<b class="${cpu >= 90 ? "warn" : ""}">${Math.round(cpu)}%</b>`, cpu / 100, cpu >= 90) : `<small>${behind ? "Update" : "–"}</small>`}${cell(ram, i.tightRam)}${cell(disk, i.tightDisk)}`;
    return `<button class="pc${mine ? " mine" : ""}${i.offline || (!mine && i.old) ? " past" : ""}" data-act="devices" data-id="${esc(i.id)}" data-focus="board-${esc(i.id)}"
      title="${tip}" aria-label="${tip}"><span dir="auto">${mine ? (onMac() ? "This Mac" : "This PC") : esc(i.label)}</span>${row}</button>`;
  }

  function render() {
    const now = Date.now(), large = !!display.widget_large, {ai, devices} = glance.gather(now);
    // The header says when the subscriptions were last refreshed, always. This
    // computer needs no time of its own, because it is never out of date.
    const times = kind => ai.filter(i => i.kind === kind).map(i => i.checked).filter(Number.isFinite);
    const latest = Math.max(...(times("ai").length ? times("ai") : times("credit"))), known = Number.isFinite(latest);
    const said = busy() ? "Checking…" : known ? "Updated " + stamp(latest) : ai.length ? "Not updated yet" : "Room Left";
    const full = known ? `Last refresh: ${weekday.format(latest)}, ${calendar.format(latest)} at ${shortTime.format(latest)} (${glance.ago(latest, now)})` : "";
    // Small spends no line on a computer that has nothing to say.
    const shown = large ? devices : devices.filter(i => !i.offline), away = devices.length - shown.length;
    const subs = ai.map(i => subscription(i, latest)).join("");
    return `<div class="board ${large ? "large" : "small"}${busy() ? " checking" : ""}">
      <header><button class="name" data-act="expand" data-focus="expand" data-short="${known ? esc(stamp(latest)) : ""}"
          title="${about(full, "Click to open Room Left")}">${esc(said)}</button>
        ${button("glance-refresh", "Check subscriptions and devices (F5)", "check", disabled(busy()))}
        ${button("board-zoom", large ? "Make it smaller" : "Make it larger", large ? "zoomout" : "zoomin")}
        ${button("hide", "Hide. Click the tray icon to bring it back", "minimize")}
        ${button("quit", "Close Room Left", "close")}</header>
      <section class="subs" aria-label="Subscriptions, percent left">${subs || '<button class="link" data-act="settings">Choose subscriptions</button>'}</section>
      <div class="cols"><small title="${away ? about(devices.filter(i => i.offline).map(i => i.name + " is offline")) : ""}">${away ? `${away} offline` : ""}</small><small>CPU</small><small>RAM</small><small>Disk</small></div>
      <section aria-label="Computers">${shown.map(i => machine(i, now)).join("")}</section></div>`;
  }
  // Six full plans, or a wide typeface, need a tighter row. Measure, don't guess.
  function settle() {
    const row = root.querySelector(".board .subs");
    if (row && row.scrollWidth > row.clientWidth) row.classList.add("tight");
    // A wide typeface says the unit once: 10.5 / 15.7 GB.
    const table = root.querySelector(".board");
    if (table && [...table.querySelectorAll(".use")].some(e => e.scrollWidth > e.clientWidth)) table.classList.add("terse");
    // It also gives up the word before it gives up the time.
    const name = root.querySelector(".board .name");
    if (name?.dataset.short && !busy() && name.scrollWidth > name.clientWidth) name.textContent = name.dataset.short;
  }
  return {render, settle, busy};
})();
