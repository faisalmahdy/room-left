"use strict";

// The inspector works on the same local sample as the widget. Only the
// current sort and filter survive a render. No second process list or timer.
const appInspector = (() => {
  let order = "memory", query = "";
  function reset(sort) {
    order = sort === "cpu" ? "cpu" : "memory";
    query = "";
  }
  // The shell preserves scroll on render. When the controls are pinned,
  // bring the first match back into view without moving the search field.
  function revealFirst() {
    const table = document.querySelector(".inspector-table");
    const search = document.querySelector(".inspector-search");
    if (!table || !search) return;
    const gap = table.getBoundingClientRect().top - search.getBoundingClientRect().bottom;
    if (gap < 0) document.scrollingElement.scrollTop += gap;
  }
  function input(field) {
    if (field.id !== "app-search" || field.value === query) return false;
    query = field.value;
    revealFirst();
    return true;
  }
  function act({act,id}) {
    if (act === "device-app-sort" && (id === "cpu" || id === "memory")) order = id;
    if (act === "device-app-clear") {
      query = "";
      document.getElementById("app-search")?.focus({preventScroll:true});
    }
    revealFirst();
  }

  const memory = app => app.memoryBytes;
  const cpu = app => app.cpuPercent;
  // Use the same tie breakers for the widget, dashboard and search results.
  function ranked(apps, byCPU) {
    const value = byCPU ? cpu : memory;
    return [...apps].sort((a,b) => (value(b) ?? -1) - (value(a) ?? -1) ||
      b.memoryBytes - a.memoryBytes || a.name.localeCompare(b.name));
  }
  function leader(apps, value, format, title) {
    const top = ranked(apps, value === cpu)[0];
    const idle = value(top) === 0;
    return `<div><small>${title}</small>
      ${value(top) > 0 ? `<strong>${esc(format(value(top)))}</strong>
        <bdi title="${esc(top.name)}">${esc(top.name)}</bdi>`
      : `<strong>—</strong><bdi>${idle ? "No usage" : "Unavailable"}</bdi>`}
    </div>`;
  }
  function column(id,label) {
    const current = order === id;
    return `<th scope="col" ${current ? 'aria-sort="descending"' : ""}>
      <button data-act="device-app-sort" data-id="${id}" data-focus="app-sort-${id}"
        title="Show highest ${label} first" aria-pressed="${current}">${current ? icon("down") : ""}${label}</button>
    </th>`;
  }
  function view({activity,loading,error,stale,localName,size,cpuText}) {
    const apps = activity?.apps || [];
    const processes = apps.reduce((n, app) => n + app.processes, 0);
    const count = n => n === 1 ? "1 app" : `${n} apps`;
    const totals = `${count(apps.length)} · ${processes} process${processes === 1 ? "" : "es"}`;
    const summary = loading ? "Measuring apps…" : !apps.length ? "Local activity" :
      (stale ? "Saved · " : "") + (apps.length === 64 ? "Top " : "") + totals;
    const source = `<div class="inspector-source">
      ${icon("system")}<div><b dir="auto" title="${esc(localName)}">${esc(localName)}</b>
      <small role="status">${summary}</small></div>
      <button class="link" data-act="device-tool" data-id="memory" data-focus="app-task-manager">
        Task Manager ${icon("external")}</button></div>`;
    if (!apps.length) {
      const message = loading ? "Reading CPU and memory usage…" : error ? "App activity unavailable." :
        activity ? "No apps were reported." : "Press F5 to check apps on this PC.";
      return source + `<p class="hint">${message}</p>`;
    }

    const value = order === "memory" ? memory : cpu;
    const filter = query.trim().toLowerCase();
    // Scale to the same top app before and after a search. Keep unknown CPU
    // samples below measured zeros, including when the active sort is CPU.
    const peak = Math.max(...apps.map(app => value(app) ?? 0));
    const rows = ranked(apps,order === "cpu").filter(app => app.name.toLowerCase().includes(filter));
    const memoryKind = activity.privateMemory ? "Private RAM" : "Shared RAM included";
    const stamp = new Date(activity.checkedAt).toLocaleString([], {month:"short",day:"numeric",
      hour:"2-digit",minute:"2-digit",second:"2-digit"});
    return `<section class="app-inspector ${stale ? "saved" : ""}" aria-label="Activity on this PC">
      ${source}
      <div class="inspector-leaders panel">
        ${leader(apps,memory,size,"Most memory")}
        ${leader(apps,cpu,cpuText,"Most CPU")}
      </div>
      <div class="inspector-search">
        <label>${icon("search")}<input id="app-search" type="text" role="searchbox" data-focus="app-search"
          placeholder="Search apps" aria-label="Search apps" maxlength="64" value="${esc(query)}"
          autocomplete="off" spellcheck="false"></label>
        ${query ? button("device-app-clear","Clear search","close") : ""}
        <small role="status">${query ? `${rows.length} of ${apps.length}` : memoryKind}</small>
      </div>
      ${!rows.length ? '<p class="hint">No matching apps.</p><p class="hint">Open Task Manager to check all processes.</p>' : `
        <table class="inspector-table" data-order="${order}" aria-label="Sampled apps" aria-describedby="app-scale">
          <thead><tr><th scope="col">App</th><th scope="col">Processes</th>
            ${column("memory","Memory")}${column("cpu","CPU")}</tr></thead>
          <tbody>${rows.map(app => {
            const width = peak && value(app) > 0 ? (100 * value(app) / peak).toFixed(2) : 0;
            return `<tr class="inspector-row">
              <th scope="row"><bdi>${esc(app.name)}</bdi>
                <span aria-hidden="true"><i style="width:${width}%"></i></span></th>
              <td>${app.processes}</td>
              <td>${app.memoryBytes == null ? "—" : esc(size(app.memoryBytes))}</td>
              <td>${esc(cpuText(app.cpuPercent))}</td>
            </tr>`;
          }).join("")}</tbody>
        </table>`}
      <p class="inspector-note" id="app-scale">Read-only sample · ${esc(stamp)} · ${memoryKind}.<br>
        ${peak ? `Bars compare ${order === "cpu" ? "CPU" : "memory"} with the highest reading in this sample.` : ""}
        ${apps.length === 64 ? "Room Left shows up to 64 apps." : ""}</p>
    </section>`;
  }
  return {reset, view, act, input, ranked};
})();
