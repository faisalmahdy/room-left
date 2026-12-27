"use strict";

// Local display preferences only. Discovery is explicit and returns no readings.
// The native side checks stable node IDs again before accepting a new device.
const deviceManager = (() => {
  const LOCAL = "this-computer";
  const saved = () => prefs.device_list?.peers || [];
  const localName = () => prefs.device_list?.localName || "This PC";
  const os = d => ({windows:"Windows", linux:"Linux", android:"Android", macOS:"macOS", iOS:"iOS"})[d.os] || "Device";
  const symbol = d => icon(["android","iOS"].includes(d.os) ? "phone" : d.os === "linux" ? "drive" : "system");
  let step, target, draft, query, choices, error, pending = null, ticket = 0;

  function peers(network) {
    const readings = new Map(network?.peers.map(p => [p.id,p]));
    return saved().map(d => {
      const reading = readings.get(d.id);
      const state = reading || {id:d.id, os:d.os, missing:true, online:false};
      return {...state, name:d.alias || reading?.name || d.name};
    });
  }

  function open(next = "manage", item = null) {
    ticket++;
    step = next;
    target = item;
    draft = item?.alias || "";
    choices = null;
    query = error = "";
    document.scrollingElement.scrollTop = 0;
  }
  const close = () => open(null);
  function back() {
    if (step === "manage") close();
    else open();
  }

  async function discover() {
    open("add");
    const request = ticket;
    render();
    try {
      const found = await invoke("discover_devices");
      if (request === ticket) choices = found;
    } catch (e) {
      if (request === ticket) { choices = []; error = String(e); }
    } finally {
      if (request === ticket) render();
    }
  }

  function input(field) {
    if (field.id === "device-name") draft = field.value;
    if (field.id === "device-search") {
      query = field.value;
      // Keep the native input alive during IME composition.
      const term = query.trim().toLowerCase();
      let count = 0;
      for (const row of root.querySelectorAll(".device-option")) {
        row.hidden = !row.dataset.terms.includes(term);
        if (!row.hidden) count++;
      }
      root.querySelector("#device-no-match").hidden = !!count;
    }
  }

  function list() {
    const rows = [{id:LOCAL, alias:prefs.device_list?.localName, name:"This PC", os:"windows"}, ...saved()];
    return heading("My devices", "Saved on this PC", button("device-setup","Tailscale and sharing","network")) +
      `<button class="device-add" data-act="device-add" data-focus="add-device">
        ${icon("plus")} Add from Tailscale${icon("next")}</button>
      <section class="panel roster" aria-label="My devices">${rows.map(d => {
        const name = d.alias || d.name;
        const attrs = `data-id="${esc(d.id)}"`;
        return `<div class="roster-row">
          ${symbol(d)}<span class="roster-name"><b dir="auto">${esc(name)}</b>
          <small>${esc(os(d))}${d.alias ? " · " + esc(d.name) : ""}${d.id === prefs.devices?.id ? " · Server" : ""}</small></span>
          <button class="icon" data-act="device-rename" ${attrs} data-focus="rename-${esc(d.id)}"
            title="Rename" aria-label="Rename ${esc(name)}">${icon("pencil")}</button>
          ${d.id === LOCAL ? '<small class="fixed-label">Local</small>' :
            `<button class="icon remove" data-act="device-remove" ${attrs} data-focus="remove-${esc(d.id)}"
              title="Remove from Room Left" aria-label="Remove ${esc(name)} from Room Left">${icon("remove")}</button>`}
        </div>`;
      }).join("")}</section>
      <p class="hint device-foot">Only devices you add appear here. Names and choices stay on this PC. Removing a device leaves Tailscale and sharing settings unchanged.</p>`;
  }

  function picker() {
    const title = heading("Add devices", "From your Tailscale account",
      button("device-add","Refresh Tailscale list","check",disabled(!choices || pending)));
    if (!choices) return title + '<p class="device-empty" role="status">Looking for your devices…</p>';
    const ids = new Set(saved().map(d => d.id));
    let matches = 0;
    const items = choices.map(d => {
      const terms = [d.name,os(d)].join(" ").toLowerCase();
      const added = ids.has(d.id);
      const visible = terms.includes(query.trim().toLowerCase());
      if (visible) matches++;
      return `<button class="roster-row device-option" data-act="device-pick" data-focus="pick-${esc(d.id)}"
        data-id="${esc(d.id)}" data-terms="${esc(terms)}" ${visible ? "" : "hidden"}
        ${disabled(added || pending)}>
        ${symbol(d)}<span class="roster-name"><b>${esc(d.name)}</b>
        <small>${esc(os(d))} · ${d.online ? "Online" : "Offline"}${d.id === prefs.devices?.id ? " · Server" : ""}</small></span>
        ${added || pending === d.id ? `<span class="added">${added ? "Added" : "Adding…"}</span>` : `<span class="pick-label">${icon("plus")} Add</span>`}
      </button>`;
    });
    return title + alertMessage() + `<div class="picker-tools">
      <label>${icon("search")}<input type="text" id="device-search" data-focus="device-search" aria-label="Find a device" maxlength="80" placeholder="Find a device" value="${esc(query)}" autocomplete="off" spellcheck="false"></label>
      <button class="action" data-act="device-cancel" data-focus="picker-done">Done</button></div>
      ${items.length ? `<section class="panel roster">${items.join("")}
        <p id="device-no-match" class="device-empty" ${matches ? "hidden" : ""}>No matching devices.</p></section>`
      : !error ? '<p class="device-empty">No other devices found. Check your Tailscale account and try again.</p>' : ""}
      <p class="hint device-foot">Only personal, untagged devices on your account are eligible. Each device needs to send a reading to your Room Left server.</p>`;
  }

  function editor() {
    const remove = step === "remove", name = target.alias || target.name;
    return heading(remove ? "Remove device?" : "Rename device", target.name) + alertMessage() +
      `<section class="panel account-editor roster-editor">
        ${remove ? `<p>Remove <strong>${esc(name)}</strong> and its nickname from this list? You can add it again at any time.</p>
          <p>${target.id === prefs.devices?.id ? "Your server stays connected. " : ""}This only changes Room Left on this PC.</p>` :
          `<label for="device-name">Display name</label>
          <input id="device-name" type="text" data-focus="device-name" autocomplete="off" spellcheck="false" dir="auto"
            placeholder="${esc(target.name)}" value="${esc(draft)}" maxlength="64">
          <p>Up to 32 characters. Leave blank to use the original name.</p>`}
        <div class="line"><button class="link" data-act="device-cancel" data-focus="device-cancel">Cancel</button>
          <button class="action ${remove ? "remove" : "primary"}" data-act="${remove ? "device-confirm" : "device-save"}"
          data-focus="device-submit" ${disabled(pending)}>${remove ? "Remove" : "Save name"}</button></div>
      </section>`;
  }

  const alertMessage = () => error ? `<p class="device-error" role="alert">${esc(error)}</p>` : "";
  const view = () => step === "manage" ? list() : step === "add" ? picker() : editor();

  async function save(action, id, alias = "") {
    if (pending) return;
    const request = ticket;
    error = "";
    if (Array.from(alias).length > 32) { error = "Choose a name up to 32 characters."; return; }
    pending = id;
    render();
    try {
      prefs.device_list = await invoke("edit_device_list", {action,id,alias});
      if (request === ticket && action !== "add") open();
      return {action,id};
    } catch (e) {
      if (request === ticket) error = String(e);
    } finally {
      pending = null;
    }
  }

  function act({act, id}) {
    switch (act) {
      case "device-add": discover(); break;
      case "device-cancel": back(); break;
      case "device-rename":
      case "device-remove": {
        const item = id === LOCAL ? {id, name:"This PC", alias:prefs.device_list?.localName} : saved().find(d => d.id === id);
        if (!item || id === LOCAL && act === "device-remove") return;
        open(act === "device-remove" ? "remove" : "rename", item);
        render();
        const field = root.querySelector("#device-name");
        field?.focus();
        field?.select();
        break;
      }
      case "device-pick":
        if (step === "add" && choices?.some(d => d.id === id)) return save("add", id);
        break;
      case "device-confirm": if (step === "remove") return save("remove", target.id); break;
      case "device-save": if (step === "rename") return save("rename", target.id, draft.trim()); break;
    }
  }

  return {active:() => !!step, open, close, back, input, view, act, saved, localName, peers};
})();
