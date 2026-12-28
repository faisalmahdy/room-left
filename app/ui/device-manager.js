"use strict";

// Local display preferences only. Discovery is explicit and returns no readings.
// The native side checks stable node IDs again before accepting a new device.
const deviceManager = (() => {
  const LOCAL = "this-computer";
  const available = () => onMac() || prefs.platform === "windows";
  // Before personal lists, linked Macs showed every eligible device. Only an
  // explicit selection should start saving peer names and filtering the list.
  const showAll = () => onMac() && !!prefs.device_list?.showAll;
  const localLabel = () => onMac() ? "This Mac" : "This PC";
  const saved = () => prefs.device_list?.peers || [];
  const local = network => ({
    id:LOCAL, local:true, os:onMac() ? "macOS" : "windows", alias:prefs.device_list?.localName,
    icon:prefs.device_list?.localIcon, color:prefs.device_list?.localColor,
    name:prefs.device_list?.localName || localLabel(), tailscaleName:network?.name
  });
  const os = d => ({windows:"Windows", linux:"Linux", android:"Android", macOS:"macOS", iOS:"iOS"})[d.os] || "Device";
  // Only bundled drawings and palette keys can enter the markup. Neither the
  // icon nor the color changes the device's OS, network ID or capabilities.
  const shapes = {
    laptop: ["Laptop", '<rect x="4" y="4" width="16" height="12" rx="1.8"/><path d="M4 16 2 19q0 1 1.5 1h17q1.5 0 1.5-1l-2-3"/>'],
    desktop: ["Desktop"],
    tower: ["Tower", '<rect x="6" y="2" width="12" height="20" rx="2"/><path d="M9.5 6h5m-5 3.5h5"/><circle cx="12" cy="17" r="1.2"/>'],
    mini: ["Mini PC", '<path d="M2 13 4.8 6.5Q5.2 5 7 5h10q1.8 0 2.2 1.5L22 13"/><rect x="2" y="12" width="20" height="7" rx="2.5"/><path d="M6 15.5h3m8 0h.1"/>'],
    server: ["Server", '<rect x="3" y="3" width="18" height="8" rx="2"/><rect x="3" y="13" width="18" height="8" rx="2"/><path d="M7 7h.1M7 17h.1m6-10H17m-4 10h4"/>'],
    drive: ["Storage", '<rect x="5" y="2" width="14" height="20" rx="2.5"/><circle cx="12" cy="10" r="4"/><path d="m12 10 3 3M9 18h2m4 0h.1"/>'],
    cloud: ["Cloud", '<path d="M7 19a5 5 0 0 1-1.2-9.85 6.6 6.6 0 0 1 12.9 1A4.5 4.5 0 0 1 18 19Z"/>'],
    phone: ["Phone"],
    tablet: ["Tablet", '<rect x="4" y="2" width="16" height="20" rx="2.5"/><path d="M10 18.5h4"/>'],
    terminal: ["Terminal", '<rect x="2" y="4" width="20" height="16" rx="3"/><path d="m6 9 3 3-3 3m6 0h5"/>'],
    chip: ["Chip", '<rect x="5" y="5" width="14" height="14" rx="2"/><path d="M9 9h6v6H9zM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3"/>'],
    gamepad: ["Gaming", '<path d="M8 6h8q4 0 5 5l1 6c0 3-3 3-5 1l-2-2H9l-2 2c-2 2-5 2-5-1l1-6q1-5 5-5Z"/><path d="M6 11h4M8 9v4m7-1h.1m2.4-2h.1"/>'],
    home: ["Home", '<path d="m2 11 10-8 10 8M5 9v12h5v-7h4v7h5V9"/>'],
    work: ["Work", '<rect x="2" y="6" width="20" height="15" rx="2"/><path d="M9 6V3h6v3M2 12q10 4 20 0m-10 1v3"/>']
  };
  const colors = {blue:"Blue", violet:"Violet", rose:"Rose", orange:"Orange", green:"Green", graphite:"Graphite"};
  function symbol(d) {
    const automatic = ["android","iOS"].includes(d.os) ? "phone" : d.os === "linux" ? "drive" : d.local && onMac() ? "laptop" : "desktop";
    const key = Object.hasOwn(shapes,d.icon) ? d.icon : automatic;
    const color = Object.hasOwn(colors,d.color) ? d.color : "auto";
    const drawing = key === "drive" && !d.icon ? icons.drive
      : shapes[key][1] || (key === "desktop" ? icons.system : icons.phone);
    return `<svg class="ico device-symbol" data-device-icon="${key}" data-device-color="${color}" viewBox="0 0 24 24" aria-hidden="true">${drawing}</svg>`;
  }
  function iconButton(d) {
    const label = esc("Change icon for " + d.name);
    return `<button class="edit-symbol" data-act="device-customize" data-id="${esc(d.id)}" data-focus="customize-${esc(d.id)}"
      title="${label}" aria-label="${label}">${symbol(d)}</button>`;
  }
  let step, target, draft, query, choices, error, returnTo, pending = null, ticket = 0;

  function peers(network) {
    if (showAll()) return network?.peers || [];
    const readings = new Map(network?.peers.map(p => [p.id,p]));
    return saved().map(d => {
      const reading = readings.get(d.id);
      const state = reading || {id:d.id, os:d.os, missing:true, online:false};
      const tailscaleName = reading?.name || d.name;
      return {...state, alias:d.alias, icon:d.icon, color:d.color, name:d.alias || tailscaleName, tailscaleName};
    });
  }

  function open(next = "manage", item = null, fromWidget = false) {
    ticket++;
    returnTo = fromWidget ? "mini" : (next === "manage" || !step) ? "devices" : "manage";
    step = next;
    target = item;
    draft = {alias:item?.alias || "", icon:item?.icon || "", color:item?.color || ""};
    choices = null;
    query = error = "";
    document.scrollingElement.scrollTop = 0;
  }
  const close = () => open(null);
  function back() {
    if (returnTo === "manage") return open();
    const widget = returnTo === "mini";
    close();
    if (widget) go("mini");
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
    if (field.id === "device-name") draft.alias = field.value;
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

  function list(network) {
    const rows = [local(network), ...(showAll() ? [] : peers(network))];
    return heading("My devices", "Saved on " + localDevice(), button("device-setup","Tailscale and sharing","network")) +
      `<button class="device-add" data-act="device-add" data-focus="add-device">
        ${icon("plus")} ${showAll() ? "Choose devices from Tailscale" : "Add from Tailscale"}${icon("next")}</button>
      ${showAll() ? '<p class="hint">You can still see your previous Tailscale devices. Choose which ones to keep here to customize them.</p>' : ""}
      <section class="panel roster" aria-label="My devices">${rows.map(d => {
        const name = d.name;
        const original = d.tailscaleName || (d.local ? localLabel() : "");
        const attrs = `data-id="${esc(d.id)}"`;
        return `<div class="roster-row">
          ${iconButton(d)}<span class="roster-name"><b dir="auto">${esc(name)}</b>
          <small>${[os(d), original !== name && original, d.id === prefs.devices?.id && "Server"].filter(Boolean).map(esc).join(" · ")}</small></span>
          <button class="icon" data-act="device-rename" ${attrs} data-focus="rename-${esc(d.id)}"
            title="Edit name and icon" aria-label="Edit name and icon for ${esc(name)}">${icon("pencil")}</button>
          ${d.id === LOCAL ? '<small class="fixed-label">Local</small>' :
            `<button class="icon remove" data-act="device-remove" ${attrs} data-focus="remove-${esc(d.id)}"
              title="Remove from Room Left" aria-label="Remove ${esc(name)} from Room Left">${icon("remove")}</button>`}
        </div>`;
      }).join("")}</section>
      <p class="hint device-foot">Names, icons and colors stay on ${localDevice()}. Removing a device leaves Tailscale and sharing settings unchanged.</p>`;
  }

  function picker() {
    const title = heading("Add devices", "From your Tailscale account",
      button("device-add","Refresh Tailscale list","check",disabled(!choices || pending)));
    if (!choices) return title + '<p class="device-empty" role="status">Looking for your devices…</p>';
    const selected = new Map(saved().map(d => [d.id,d]));
    let matches = 0;
    const items = choices.map(d => {
      const entry = selected.get(d.id), alias = entry?.alias;
      const terms = [d.name,os(d),alias].join(" ").toLowerCase();
      const added = selected.has(d.id);
      const visible = terms.includes(query.trim().toLowerCase());
      if (visible) matches++;
      return `<button class="roster-row device-option" data-act="device-pick" data-focus="pick-${esc(d.id)}"
        data-id="${esc(d.id)}" data-terms="${esc(terms)}" ${visible ? "" : "hidden"}
        ${disabled(added || pending)}>
        ${symbol(entry || d)}<span class="roster-name"><b dir="auto">${esc(alias || d.name)}</b>
        <small>${alias && alias !== d.name ? esc(d.name) + " · " : ""}${esc(os(d))} · ${d.online ? "Online" : "Offline"}${d.id === prefs.devices?.id ? " · Server" : ""}</small></span>
        ${added || pending === d.id ? `<span class="added">${added ? "Added" : "Adding…"}</span>` : `<span class="pick-label">${icon("plus")} Add</span>`}
      </button>`;
    });
    return title + alertMessage() + `
      ${showAll() ? '<p class="hint">Adding a device starts a personal list. Only devices you add will appear alongside this Mac. Your server and sharing settings stay the same.</p>' : ""}
      <div class="picker-tools">
      <label>${icon("search")}<input type="text" id="device-search" data-focus="device-search" aria-label="Find a device" maxlength="80" placeholder="Find a device" value="${esc(query)}" autocomplete="off" spellcheck="false"></label>
      <button class="action" data-act="device-cancel" data-focus="picker-done">Done</button></div>
      ${items.length ? `<section class="panel roster">${items.join("")}
        <p id="device-no-match" class="device-empty" ${matches ? "hidden" : ""}>No matching devices.</p></section>`
      : !error ? '<p class="device-empty">No other devices found. Check your Tailscale account and try again.</p>' : ""}
      <p class="hint device-foot">Only personal, untagged devices on your account are eligible. Each device needs to send a reading to your Room Left server.</p>`;
  }

  function appearance() {
    const choice = (kind, id, label, content) => {
      const key = id || "auto";
      return `<button data-act="device-${kind}" data-id="${key}" data-focus="${kind}-${key}"
        title="${label}" aria-label="${label}" aria-pressed="${draft[kind] === id}" ${disabled(pending)}>${content}</button>`;
    };
    return `<div class="device-appearance" role="group" aria-label="Device icon">
      <div class="appearance-label">Icon <small>${shapes[draft.icon]?.[0] || "Automatic"}</small>
        ${choice("icon","","Automatic icon","Auto")}</div>
      <div class="icon-grid">${Object.entries(shapes).map(([id,[label]]) =>
        choice("icon",id,label,symbol({icon:id}))).join("")}</div>
    </div>
    <div class="device-appearance" role="group" aria-label="Icon color">
      <div class="appearance-label">Color <small>${colors[draft.color] || "Theme"}</small>
        ${choice("color","","Use theme color","Theme")}</div>
      <div class="color-grid">${Object.entries(colors).map(([id,label]) =>
        choice("color",id,label,`<span data-device-color="${id}"></span>`)).join("")}</div>
    </div>`;
  }

  function editor() {
    const remove = step === "remove";
    const original = target.local ? localLabel() : target.tailscaleName;
    return heading(remove ? "Remove device?" : "Edit device", "Only in Room Left on " + localDevice()) + alertMessage() +
      `<section class="panel account-editor roster-editor">
        <div class="node-reference">${symbol({...target,...draft})}<span>
          <small>${target.tailscaleName ? "Tailscale name" : "Local device"}</small>
          <b dir="ltr">${esc(target.tailscaleName || original)}</b></span></div>
        ${remove ? `<p>Remove <strong>${esc(target.name)}</strong> and its customizations from this list? You can add it again at any time.</p>
          <p>${target.id === prefs.devices?.id ? "Your server stays connected. " : ""}This only changes Room Left on ${localDevice()}.</p>` :
          `<label for="device-name">Display name</label>
          <input id="device-name" type="text" data-focus="device-name" autocomplete="off" spellcheck="false" dir="auto"
            placeholder="${esc(original)}" value="${esc(draft.alias)}" maxlength="64" aria-describedby="device-name-help">
          <p id="device-name-help">Up to 32 characters. Leave blank to use ${target.local ? localLabel() : "the Tailscale name"}.</p>
          ${appearance()}`}
        <div class="line"><button class="link" data-act="device-cancel" data-focus="device-cancel">Cancel</button>
          <button class="action ${remove ? "remove" : "primary"}" data-act="${remove ? "device-confirm" : "device-save"}"
          data-focus="device-submit" ${disabled(pending)}>${remove ? "Remove" : "Save changes"}</button></div>
      </section>`;
  }

  const alertMessage = () => error ? `<p class="device-error" role="alert">${esc(error)}</p>` : "";
  const view = network => step === "manage" ? list(network) : step === "add" ? picker() : editor();

  async function save(action, id) {
    if (pending) return;
    const request = ticket;
    const edit = action === "rename" ? {...draft, alias:draft.alias.trim()} : {alias:""};
    error = "";
    if (Array.from(edit.alias).length > 32) { error = "Choose a name up to 32 characters."; return; }
    pending = id;
    render();
    try {
      prefs.device_list = await invoke("edit_device_list", {action,id,...edit});
      if (request === ticket && action !== "add") back();
      return {action,id};
    } catch (e) {
      if (request === ticket) error = String(e);
    } finally {
      pending = null;
    }
  }

  function act({act, id, fromWidget}, network) {
    switch (act) {
      case "device-add": discover(); break;
      case "device-cancel": back(); break;
      case "device-icon":
      case "device-color": {
        if (step !== "rename" || pending) return;
        const shape = act === "device-icon";
        if (id === "auto" || Object.hasOwn(shape ? shapes : colors,id)) {
          draft[shape ? "icon" : "color"] = id === "auto" ? "" : id;
        }
        break;
      }
      case "device-customize":
      case "device-rename":
      case "device-remove": {
        const item = id === LOCAL ? local(network) : peers(network).find(d => d.id === id);
        if (!item || id === LOCAL && act === "device-remove") return;
        open(act === "device-remove" ? "remove" : "rename", item, fromWidget);
        render();
        if (act === "device-customize") {
          root.querySelector('[data-act="device-icon"][aria-pressed="true"]')?.focus();
        } else {
          const field = root.querySelector("#device-name");
          field?.focus();
          field?.select();
        }
        break;
      }
      case "device-pick":
        if (step === "add" && choices?.some(d => d.id === id)) return save("add", id);
        break;
      case "device-confirm": if (step === "remove") return save("remove", target.id); break;
      case "device-save": if (step === "rename") return save("rename", target.id); break;
    }
  }

  return {available, showAll, localLabel, active:() => !!step, open, close, back, input, view, act, saved, local, peers, symbol, iconButton};
})();
