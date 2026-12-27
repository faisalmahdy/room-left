"use strict";

// Billing dates are local calendar days entered by the user. The provider's
// quota clock, credit expiries and sign-in lifetime are unrelated.
const subscriptions = (() => {
  const day = 86400000;
  const iso = ms => new Date(ms).toISOString().slice(0,10);
  const format = options => new Intl.DateTimeFormat("en-US",{timeZone:"UTC",...options});
  const short = format({month:"short",day:"numeric"});
  const full = format({month:"short",day:"numeric",year:"numeric"});
  const monthTitle = format({month:"long",year:"numeric"});
  // Do day arithmetic in UTC after taking the local calendar date. A DST
  // transition must never turn tomorrow into today or skip a billing day.
  function today() {
    const now = new Date(view.now);
    return Date.UTC(now.getFullYear(),now.getMonth(),now.getDate());
  }
  function shift(ms, offset, anchor = 1) {
    const base = new Date(ms), year = base.getUTCFullYear(), month = base.getUTCMonth() + offset;
    return Math.min(Date.UTC(year,month,anchor),Date.UTC(year,month+1,0));
  }
  function event(schedule) {
    if (!schedule?.date) return null;
    const now = today(), monthly = schedule.kind === "monthly";
    let at = Date.parse(schedule.date);
    if (!Number.isFinite(at)) return null;
    if (monthly && at < now) {
      const anchor = new Date(at).getUTCDate();
      at = shift(now,0,anchor);
      if (at < now) at = shift(now,1,anchor);
    }
    const days = (at-now) / day;
    const verb = monthly ? "Renews" : days < 0 ? "Ended" : "Ends";
    const relative = days === 0 ? "Today" : days === 1 ? "Tomorrow" : days === -1 ? "Yesterday"
      : days < 0 ? `${-days} days ago` : `In ${days} days`;
    return {at,days,monthly,verb,relative,date:iso(at),label:verb+" "+full.format(at)+" · "+relative};
  }
  const next = id => event(prefs.subscriptions?.[id]);
  function stamp(id, compact = false) {
    const e = next(id);
    if (!e) return "";
    const text = compact ? (e.monthly ? icon("repeat") : e.verb + " ") + short.format(e.at) : e.label;
    return `<time class="plan-stamp${e.days <= 3 ? " near" : ""}" datetime="${e.date}" title="${e.label}">${text}</time>`;
  }
  function link(id) {
    const date = next(id);
    return `<button class="plan-link" data-act="edit-subscription" data-id="${esc(id)}" data-focus="date-${esc(id)}">
      ${icon("calendar")}${date ? stamp(id) : "Set subscription date"}${icon("next")}</button>`;
  }

  let origin, draft;
  function open(id) {
    origin = {page, current, previous, scroll:document.scrollingElement.scrollTop, direct:!!id};
    draft = null;
    if (id) edit(id);
    go("subscriptions");
  }
  function edit(id) {
    const schedule = prefs.subscriptions?.[id];
    const anchor = schedule?.date || "";
    draft = {id, kind:schedule?.kind || "monthly", date:anchor,
      month:shift(event(schedule)?.at ?? today(),0), error:""};
    document.scrollingElement.scrollTop = 0;
  }
  function back() {
    if (draft && !origin.direct) {
      draft = null;
      render();
      document.scrollingElement.scrollTop = 0;
      return;
    }
    draft = null;
    const from = origin;
    go(from.page,from.current);
    previous = from.previous;
    document.scrollingElement.scrollTop = from.scroll;
  }
  function name(id) {
    return id === "higgsfield" ? "Higgsfield" : appInfo(id)?.name || provider(id)?.name || id;
  }
  function list() {
    const ids = ordered(prefs.apps,"id").filter(a => a.tracked).map(a => a.id);
    if (view.higgsfield?.enabled) ids.push("higgsfield");
    const rows = ids.map(id => ({id,e:next(id)}));
    const upcoming = rows.filter(r => r.e && r.e.days >= 0).sort((a,b) => a.e.at-b.e.at);
    const ended = rows.filter(r => r.e?.days < 0).sort((a,b) => b.e.at-a.e.at);
    function group(label, items) {
      if (!items.length) return "";
      return `<section class="panel plan-group"><h2>${label}</h2>${items.map(({id,e}) => {
        const plan = id === "higgsfield" ? higgsfieldReading().amount : provider(id)?.plan;
        return `<button class="plan-entry" data-act="edit-subscription" data-id="${esc(id)}" data-focus="date-${esc(id)}">
          ${icon(id)}<span><b>${esc(name(id))}</b>${plan ? `<small>${esc(plan)}</small>` : ""}</span>
          ${e ? `<span class="plan-when${e.days <= 3 ? " near" : ""}"><time datetime="${e.date}">${e.verb} ${full.format(e.at)}</time><small>${e.relative}</small></span>`
            : '<span class="plan-add">Set date</span>'}${icon("next")}</button>`;
      }).join("")}</section>`;
    }
    return heading("Subscription dates","Monthly renewals and end dates")
      + group("Upcoming",upcoming) + group("No date set",rows.filter(r => !r.e)) + group("Ended",ended)
      + `<p class="hint">${ids.length ? "Dates you enter stay on this computer. Quota resets and credit expiries are separate." : "Turn on a subscription in Settings to track a date."}</p>`;
  }

  function calendar() {
    const {month,date} = draft;
    const count = (shift(month,1)-month)/day, offset = new Date(month).getUTCDay();
    const turn = (delta,label) => `<button class="icon" data-act="subscription-month" data-id="${delta}"
      data-focus="month-${delta}" title="${label}" aria-label="${label}"
      ${disabled(shift(month,delta) < Date.UTC(2000,0) || shift(month,delta) >= Date.UTC(2200,0))}>${icon(delta < 0 ? "back" : "next")}</button>`;
    const now = today(), scheduled = event(draft)?.date;
    return `<div class="plan-month">
      <div class="line">${turn(-1,"Previous month")}<b aria-live="polite">${monthTitle.format(month)}</b>${turn(1,"Next month")}</div>
      <div class="plan-days">${["Su","Mo","Tu","We","Th","Fr","Sa"].map(d => `<small>${d}</small>`).join("")}
        ${Array.from({length:count},(_,i) => {
          const ms = month + i * day, key = iso(ms);
          return `<button data-act="subscription-day" data-focus="day-${key}" data-id="${key}" aria-label="${full.format(ms)}"
            aria-pressed="${(scheduled || date) === key}" ${ms === now ? 'aria-current="date"' : ""} ${i === 0 ? `style="grid-column:${offset+1}"` : ""}>${i+1}</button>`;
        }).join("")}
      </div></div>`;
  }
  function editor() {
    const {id,kind,date,error} = draft;
    const monthly = kind === "monthly";
    const status = id === "higgsfield" ? higgsfieldReading() : null;
    const caption = status ? [status.amount || status.prompt, status.saved && status.amount && "Saved"].filter(Boolean).join(" · ") : provider(id)?.plan;
    const chosen = event(draft);
    return heading("Subscription date","Saved on this computer")
      + `<section class="panel plan-editor">
        <div class="line plan-identity">${icon(id)}<b>${esc(name(id))}</b><small>${esc(caption || "")}</small></div>
        <div class="switcher" role="group" aria-label="Subscription schedule">
          <button data-act="subscription-kind" data-id="monthly" data-focus="monthly" aria-pressed="${monthly}">Renews monthly</button>
          <button data-act="subscription-kind" data-id="ends" data-focus="ends" aria-pressed="${!monthly}">Fixed end date</button>
        </div>
        <label class="line plan-date">${monthly ? "Renewal date" : "End date"}
          <input id="subscription-date" type="date" min="2000-01-01" max="2199-12-31" data-focus="subscription-date" value="${esc(date)}">
        </label>
        ${calendar()}
        <p class="plan-hint" role="status">${error ? esc(error) : chosen ? chosen.label : "Select the date shown on your subscription."}</p>
        <p>${monthly ? "Repeats on this day each month, or the last day of a shorter month." : "This date stays fixed. It won’t cancel your subscription."}</p>
        <div class="line plan-buttons">
          ${prefs.subscriptions?.[id] ? '<button class="link" data-act="subscription-clear">Clear date</button>' : ""}
          <button class="link" data-act="subscription-cancel">Cancel</button>
          <button class="action" data-act="subscription-save" data-focus="date-save">Save date</button>
        </div></section>`;
  }
  function input(field) {
    if (!draft || field.id !== "subscription-date") return;
    draft.date = field.value;
    draft.error = "";
    if (field.value && field.validity.valid) draft.month = shift(Date.parse(field.value),0);
  }
  async function save(clear) {
    const {id,kind,date} = draft;
    if (!clear && (!event(draft) || date < "2000-01-01" || date > "2199-12-31")) {
      draft.error = "Choose a valid date between 2000 and 2199.";
      return;
    }
    prefs.subscriptions = await invoke("set_subscription_date",{id,schedule:clear ? null : {date,kind}});
    if (page === "subscriptions") back();
  }
  function act({act,id}) {
    switch (act) {
      case "subscription-dates": return open();
      case "edit-subscription": return page === "subscriptions" ? edit(id) : open(id);
      case "subscription-cancel": return back();
      case "subscription-kind": draft.kind = id; break;
      case "subscription-month": draft.month = shift(draft.month,Number(id)); break;
      case "subscription-day": draft.date = id; draft.error = ""; break;
      case "subscription-save": return save(false);
      case "subscription-clear": return save(true);
    }
  }
  return {next,stamp,link,view:() => draft ? editor() : list(),act,back,input};
})();
