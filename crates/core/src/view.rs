//! Decides what may be shown for a snapshot at a given moment, and words it.
//!
//! The view answers four questions, in this order: what can I use right now,
//! what is running low, when is the rest back, and did something break.
//!
//! One rule sits above the rest: never show a confident number that is not true.
//! A reading whose check failed, or that has aged out, is stale and says so. A
//! number whose reset time has passed is hidden, because the allowance it
//! described no longer exists. Neither can make a provider count as ready.

use chrono::{DateTime, FixedOffset, Utc};
use serde::Serialize;

use crate::format::{self, age, clock, countdown, percent};
use crate::model::*;
use crate::pace::{pace, Pace, Standing};

/// A reading older than this is stale even if nothing failed.
pub const STALE_AFTER_SECS: i64 = 15 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Healthy,
    Low,
    Critical,
}

impl Severity {
    /// Classified on the unrounded figure: above 30% is healthy, 10% or less is critical.
    pub fn of(left: f64) -> Self {
        if left <= 10.0 {
            Severity::Critical
        } else if left <= 30.0 {
            Severity::Low
        } else {
            Severity::Healthy
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitState {
    Live,
    /// Shown, dimmed, with the reading's age.
    Stale,
    /// The reset time has passed. The number is hidden.
    Expired,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LimitView {
    pub id: String,
    pub label: String,
    pub kind: WindowKind,
    pub scope: Scope,
    pub state: LimitState,
    /// Percent left, unrounded. `None` when it may not be shown.
    pub left: Option<f64>,
    /// "36% left", or "—" when hidden.
    pub value: String,
    pub severity: Option<Severity>,
    /// Nothing left, by a live reading.
    pub reached: bool,
    pub resets_at: Option<DateTime<Utc>>,
    /// "Resets Mon 11:00 · in 1d 13h".
    pub reset: String,
    /// Where an even burn would leave this limit now, in percent. The meter's tick.
    pub tick: Option<f64>,
    /// "On pace · 21% left, 22% expected".
    pub pace: Option<String>,
    /// "About 13% a day until reset".
    pub budget: Option<String>,
}

/// Can this provider be used right now?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Ready,
    /// Usable, but one of its models or pools has run out.
    Partial,
    /// Confirmed: nothing can be used until a limit resets.
    Blocked,
    /// No fresh reading, so nothing can be said either way.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FailureView {
    pub kind: FailureKind,
    pub title: String,
    pub hint: String,
}

/// One line of a provider's summary on the overview.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Row {
    Meter {
        label: String,
        value: String,
        left: f64,
        severity: Option<Severity>,
        stale: bool,
        tick: Option<f64>,
    },
    Text {
        text: String,
        /// Shown at the far end of the line.
        aside: Option<String>,
    },
}

/// A labelled figure on the detail screen: credits, spare resets, product share.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fact {
    pub label: String,
    pub value: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProviderView {
    pub provider: ProviderId,
    pub name: String,
    pub plan: Option<String>,
    pub availability: Availability,
    /// The right-hand end of the provider's line: "just now", "Limit reached".
    pub status: String,
    pub checking: bool,
    pub paused: bool,
    pub observed_at: Option<DateTime<Utc>>,
    pub failure: Option<FailureView>,
    /// The overview: the few lines that matter.
    pub rows: Vec<Row>,
    /// The detail screen's opening lines when something needs saying.
    pub lead: Vec<String>,
    /// Every limit, for the detail screen.
    pub limits: Vec<LimitView>,
    pub facts: Vec<Fact>,
    /// When a block lifts. `None` while blocked means the reset time is unknown.
    pub blocked_until: Option<DateTime<Utc>>,
    pub activity: Vec<ActivityPeriod>,
    pub activity_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResetEntry {
    pub at: DateTime<Utc>,
    /// "Codex · 5-hour session".
    pub what: String,
    /// "in 58m · 21:37".
    pub when: String,
    /// This reset lifts a block.
    pub restores: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayState {
    Loading,
    /// The vessel shows the share of tracked apps that are ready.
    Level,
    /// Every tracked app is confirmed blocked.
    Empty,
    Attention,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Tray {
    pub state: TrayState,
    /// Share of tracked apps ready, in percent.
    pub left: Option<f64>,
    pub severity: Option<Severity>,
    /// Some app's availability is not known.
    pub unsure: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub now: DateTime<Utc>,
    pub revision: u64,
    /// "Claude and Antigravity ready".
    pub headline: String,
    /// "Next reset · Codex in 58m".
    pub subline: String,
    /// "2 of 4 ready".
    pub tally: String,
    pub tray: Tray,
    pub tooltip: String,
    pub providers: Vec<ProviderView>,
    /// Apps whose CLI is not installed. Listed quietly, not counted.
    pub not_set_up: Vec<String>,
    /// Every known reset still ahead, soonest first.
    pub resets: Vec<ResetEntry>,
}

/// `offset` is the local time zone, for clock times in the wording.
pub fn present(snapshot: &Snapshot, now: DateTime<Utc>, offset: FixedOffset) -> View {
    let at = Moment { now, offset };
    let mut providers = Vec::new();
    let mut not_set_up = Vec::new();
    for state in &snapshot.providers {
        // A CLI that was never there is not a fault to report. It is just not set up.
        let missing = state.failure.as_ref().is_some_and(|f| f.kind == FailureKind::CliMissing);
        if missing && state.reading.is_none() {
            not_set_up.push(state.provider.name().to_string());
        } else {
            providers.push(provider_view(state, at));
        }
    }

    let resets = resets(&providers, at);
    let (headline, subline, tally) = summarise(&providers, at);
    let tray = tray(&providers);
    let tooltip = tooltip(&headline, &providers, at);
    View {
        now,
        revision: snapshot.revision,
        headline,
        subline,
        tally,
        tray,
        tooltip,
        providers,
        not_set_up,
        resets,
    }
}

#[derive(Clone, Copy)]
struct Moment {
    now: DateTime<Utc>,
    offset: FixedOffset,
}

impl Moment {
    /// "in 58m".
    fn until(self, at: DateTime<Utc>) -> String {
        format!("in {}", countdown((at - self.now).num_seconds()))
    }

    /// Hours away, lead with the countdown. Days away, lead with the day.
    fn when(self, at: DateTime<Utc>) -> String {
        let clock = clock(at, self.now, self.offset);
        if (at - self.now).num_hours() < 24 {
            format!("{} · {clock}", self.until(at))
        } else {
            format!("{clock} · {}", self.until(at))
        }
    }
}

fn provider_view(state: &ProviderState, at: Moment) -> ProviderView {
    let reading = state.reading.as_ref();
    let aged = reading.is_some_and(|r| (at.now - r.observed_at).num_seconds() > STALE_AFTER_SECS);
    let stale = state.failure.is_some() || aged;

    let windows = reading.map(|r| r.windows.as_slice()).unwrap_or(&[]);
    let siblings = windows.iter().any(|w| w.scope != Scope::Account);
    let limits: Vec<LimitView> =
        windows.iter().map(|w| limit_view(w, stale, siblings, at)).collect();

    let live: Vec<&LimitView> = limits.iter().filter(|l| l.state == LimitState::Live).collect();
    // The provider's own word that plan usage is refused outranks everything,
    // including a credit balance: nobody has said what credits buy.
    let refused = !stale && reading.is_some_and(|r| r.usage_allowed == Some(false));
    let account_reached: Vec<&&LimitView> =
        live.iter().filter(|l| l.reached && l.scope == Scope::Account).collect();
    let pools = pool_names(&limits);
    let pool_open = |pool: &str| {
        live.iter().any(|l| l.scope == Scope::Pool(pool.to_string()))
            && !live.iter().any(|l| l.reached && l.scope == Scope::Pool(pool.to_string()))
    };
    let open_pools: Vec<&String> = pools.iter().filter(|p| pool_open(p)).collect();
    let narrower_reached = live.iter().any(|l| l.reached && l.scope != Scope::Account);

    let availability = if live.is_empty() {
        Availability::Unknown
    } else if refused || !account_reached.is_empty() || (!pools.is_empty() && open_pools.is_empty())
    {
        Availability::Blocked
    } else if narrower_reached {
        Availability::Partial
    } else {
        Availability::Ready
    };

    // A block lifts when the last limit holding it resets. With pools, when the
    // first pool is whole again. One unknown reset makes the whole answer unknown.
    let blocked_until = if availability != Availability::Blocked {
        None
    } else if !account_reached.is_empty() {
        account_reached
            .iter()
            .map(|l| l.resets_at)
            .collect::<Option<Vec<_>>>()
            .and_then(|all| all.into_iter().max())
    } else if !pools.is_empty() {
        pools
            .iter()
            .filter_map(|pool| {
                live.iter()
                    .filter(|l| l.reached && l.scope == Scope::Pool(pool.clone()))
                    .map(|l| l.resets_at)
                    .collect::<Option<Vec<_>>>()
                    .and_then(|all| all.into_iter().max())
            })
            .min()
    } else {
        // Refused, yet no limit reads as reached: the soonest reset is the best lead.
        live.iter().filter_map(|l| l.resets_at).min()
    };

    let since = reading.map(|r| age((at.now - r.observed_at).num_seconds()));
    let status = if state.checking && reading.is_none() {
        "Checking…".to_string()
    } else if state.failure.is_some() || reading.is_none() {
        match (&since, reading) {
            (Some(since), Some(_)) => format!("Last reading {since}"),
            _ if state.failure.is_some() => String::new(),
            _ => "No reading yet".into(),
        }
    } else if live.is_empty() {
        if limits.iter().all(|l| l.state == LimitState::Expired) {
            "Awaiting new reading".into()
        } else {
            format!("Last reading {}", since.clone().unwrap_or_default())
        }
    } else {
        match availability {
            Availability::Blocked => "Limit reached".into(),
            Availability::Partial if !pools.is_empty() => {
                format!("{} available", join_names(&open_pools))
            }
            Availability::Partial => "Other models available".into(),
            _ => since.clone().unwrap_or_default(),
        }
    };

    let spare = reading.and_then(|r| r.spare_resets.as_ref()).filter(|_| !stale);
    let spare_text = spare.map(|s| {
        format!("{} full reset{} left", s.count, if s.count == 1 { "" } else { "s" })
    });

    let mut lead = Vec::new();
    if availability == Availability::Blocked {
        let what = account_reached
            .iter()
            .max_by_key(|l| l.resets_at)
            .map(|l| format!("{} limit reached", short_label(l)))
            .unwrap_or_else(|| "Limit reached".into());
        lead.push(what);
        lead.push(match blocked_until {
            Some(until) => format!("Resets {}", at.when(until)),
            None => "Reset time unavailable".into(),
        });
        if let (Some(spare), Some(until)) = (spare, blocked_until) {
            if spare.next_expiry.is_none_or(|expiry| until < expiry) {
                lead.push(format!(
                    "It resets on its own before {} expires.",
                    if spare.count == 1 { "your spare reset" } else { "either spare reset" }
                ));
            }
        }
    }

    let mut facts = Vec::new();
    if let Some(spare) = spare {
        let mut lines = vec!["Each restores the weekly and 5-hour limits.".to_string()];
        if let Some(expiry) = spare.next_expiry {
            lines.push(format!("The first expires {}", at.when(expiry)));
        }
        facts.push(Fact { label: "Full resets".into(), value: spare.count.to_string(), lines });
    }
    if let Some(credits) = reading.and_then(|r| r.credits).filter(|_| !stale) {
        facts.push(Fact {
            label: "Credits left".into(),
            value: format::grouped(credits.floor() as i64),
            lines: vec![],
        });
    }
    if let Some(reading) = reading.filter(|r| !r.split.is_empty() && !stale) {
        let shares: Vec<String> = reading
            .split
            .iter()
            .map(|s| format!("{} {}%", s.text, s.share.round()))
            .collect();
        facts.push(Fact {
            label: "Share of use".into(),
            value: String::new(),
            lines: vec![shares.join(" · ")],
        });
    }

    let rows = rows(&limits, availability, &pools, spare_text, at);

    ProviderView {
        provider: state.provider,
        name: state.provider.name().to_string(),
        plan: reading.and_then(|r| r.plan.clone()),
        availability,
        status,
        checking: state.checking,
        paused: state.paused,
        observed_at: reading.map(|r| r.observed_at),
        failure: state.failure.as_ref().map(|f| FailureView {
            kind: f.kind,
            title: format::failure_title(state.provider, f.kind),
            hint: format::failure_hint(state.provider, f),
        }),
        rows,
        lead,
        limits,
        facts,
        blocked_until,
        activity: reading.map(|r| r.activity.clone()).unwrap_or_default(),
        activity_note: reading.and_then(|r| r.activity_note.clone()),
    }
}

fn limit_view(window: &LimitWindow, stale: bool, siblings: bool, at: Moment) -> LimitView {
    let expired = window.resets_at.is_some_and(|reset| reset <= at.now);
    let state = if expired {
        LimitState::Expired
    } else if stale {
        LimitState::Stale
    } else {
        LimitState::Live
    };
    let live = state == LimitState::Live;
    let left = (!expired).then(|| (100.0 - window.used).clamp(0.0, 100.0));
    let reached = live && left.is_some_and(|l| l <= 0.0);
    let untouched = left.is_some_and(|l| l >= 100.0) && window.resets_at.is_none();

    let reset = match (expired, window.resets_at) {
        (true, _) => "Reset time passed · waiting for a new reading".to_string(),
        (false, Some(reset)) if reached => format!("Limit reached · resets {}", at.when(reset)),
        (false, Some(reset)) => format!("Resets {}", at.when(reset)),
        (false, None) if untouched => "No reset scheduled".to_string(),
        (false, None) => "Reset time unavailable".to_string(),
    };

    let standing = match (live && !reached, window.resets_at, window.length_secs) {
        (true, Some(reset), Some(length)) => pace(window.used, reset, length, at.now),
        _ => None,
    };
    let pace_text = standing.filter(|p| !p.early).zip(left).map(|(p, left)| pace_sentence(p, left));

    // What an even spend from here to the reset would allow. Worth saying for a
    // limit that lasts days; for a 5-hour window it is noise.
    let budget = match (live && !reached, left, window.resets_at) {
        (true, Some(left), Some(reset)) => {
            let days = (reset - at.now).num_seconds() as f64 / 86_400.0;
            (days >= 1.0 && left / days >= 1.0)
                .then(|| format!("About {}% a day until reset", (left / days).floor()))
        }
        _ => None,
    };

    LimitView {
        id: window.id.clone(),
        label: format::limit_label(window, siblings),
        kind: window.kind,
        scope: window.scope.clone(),
        state,
        left,
        value: left.map(|l| format!("{}% left", percent(l))).unwrap_or_else(|| "—".into()),
        // Colour means "low", and only a live reading can say that.
        severity: left.filter(|_| live).map(Severity::of),
        reached,
        resets_at: window.resets_at,
        reset,
        tick: standing.map(|p| p.even_left).filter(|even| (1.0..=99.0).contains(even)),
        pace: pace_text,
        budget,
    }
}

fn pace_sentence(pace: Pace, left: f64) -> String {
    let lead = match pace.standing {
        Standing::Slower => "Using less than an even pace",
        Standing::Even => "On pace",
        Standing::Faster => "Using faster than an even pace",
    };
    format!("{lead} · {}% left, {}% expected", percent(left), pace.even_left.round())
}

/// "5-hour", "Weekly", "Fable": the limit's name without what it shares with its neighbours.
fn short_label(limit: &LimitView) -> String {
    match &limit.scope {
        Scope::Model(name) | Scope::Pool(name) => name.clone(),
        Scope::Account => match limit.kind {
            WindowKind::Session => "5-hour".into(),
            WindowKind::Weekly => "Weekly".into(),
            WindowKind::Monthly => "Monthly".into(),
            WindowKind::Other => limit.label.clone(),
        },
    }
}

fn span(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::Session => "5-hour",
        WindowKind::Weekly => "Weekly",
        WindowKind::Monthly => "Monthly",
        WindowKind::Other => "Limit",
    }
}

fn pool_names(limits: &[LimitView]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for limit in limits {
        if let Scope::Pool(name) = &limit.scope {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    names
}

fn join_names<S: AsRef<str>>(names: &[S]) -> String {
    match names {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [first, second] => format!("{} and {}", first.as_ref(), second.as_ref()),
        _ => names.iter().map(|n| n.as_ref()).collect::<Vec<_>>().join(", "),
    }
}

/// The overview's lines for one provider: enough to act on, never a wall.
/// A blocked provider gets words, not empty meters. Otherwise at most two meters.
fn rows(
    limits: &[LimitView],
    availability: Availability,
    pools: &[String],
    spare: Option<String>,
    at: Moment,
) -> Vec<Row> {
    let shown: Vec<&LimitView> = limits.iter().filter(|l| l.state != LimitState::Expired).collect();
    if shown.is_empty() {
        return if limits.is_empty() {
            vec![]
        } else {
            vec![Row::Text { text: "Reset time passed · waiting for a new reading".into(), aside: None }]
        };
    }
    let text = |text: String| Row::Text { text, aside: None };
    let meter = |l: &LimitView, label: String| Row::Meter {
        label,
        value: l.value.clone(),
        left: l.left.unwrap_or(0.0),
        severity: l.severity,
        stale: l.state == LimitState::Stale,
        tick: l.tick,
    };
    let reset_of = |l: &LimitView| match l.resets_at {
        Some(reset) => format!("Resets {}", at.when(reset)),
        None => l.reset.clone(),
    };

    let mut rows = Vec::new();
    if availability == Availability::Blocked {
        let mut spare = spare;
        for l in &shown {
            if l.reached {
                rows.push(text(format!("{} · 0% left · {}", l.label, reset_of(l))));
            } else {
                rows.push(Row::Text {
                    text: format!("{} · {}", l.label, l.value),
                    aside: spare.take(),
                });
            }
        }
        if let (Some(spare), Some(Row::Text { aside, .. })) = (spare, rows.last_mut()) {
            *aside = Some(spare);
        }
        return rows;
    }

    if !pools.is_empty() {
        // One meter per pool: its tightest window. The other window rides along as text.
        for pool in pools {
            let mut mine: Vec<&&LimitView> =
                shown.iter().filter(|l| l.scope == Scope::Pool(pool.clone())).collect();
            if mine.is_empty() {
                continue;
            }
            if mine.iter().all(|l| l.left.is_some_and(|x| x >= 100.0)) {
                let all = if mine.len() == 2 { "both windows" } else { "every window" };
                rows.push(text(format!("{pool} · 100% left in {all}")));
                continue;
            }
            mine.sort_by(|a, b| a.left.unwrap_or(0.0).total_cmp(&b.left.unwrap_or(0.0)));
            let tightest = mine[0];
            rows.push(meter(tightest, format!("{pool} · {}", span(tightest.kind))));
            let mut tail = vec![reset_of(tightest)];
            for other in &mine[1..] {
                tail.push(format!("{} {}", span(other.kind), other.value));
            }
            rows.push(text(tail.join(" · ")));
        }
        return rows;
    }

    // Up to two meters: the tightest two, kept in their natural order.
    let mut by_need: Vec<&&LimitView> = shown.iter().collect();
    by_need.sort_by(|a, b| a.left.unwrap_or(0.0).total_cmp(&b.left.unwrap_or(0.0)));
    let keep: Vec<&str> = by_need.iter().take(2).map(|l| l.id.as_str()).collect();
    let visible: Vec<&&LimitView> = shown.iter().filter(|l| keep.contains(&l.id.as_str())).collect();
    let same_reset = visible.len() > 1 && visible.iter().all(|l| l.resets_at == visible[0].resets_at);
    for l in &visible {
        rows.push(meter(l, l.label.clone()));
        if !same_reset {
            rows.push(text(reset_of(l)));
        }
    }
    if same_reset {
        let lead = if visible.len() == 2 { "Both reset" } else { "All reset" };
        rows.push(text(match visible[0].resets_at {
            Some(reset) => format!("{lead} {}", at.when(reset)),
            None => visible[0].reset.clone(),
        }));
    }
    let hidden = shown.len() - visible.len();
    if hidden > 0 {
        rows.push(text(format!("{hidden} more limit{}", if hidden == 1 { "" } else { "s" })));
    }
    if let (Some(spare), Some(Row::Text { aside, .. })) = (spare, rows.last_mut()) {
        *aside = Some(spare);
    }
    rows
}

fn is_ready(p: &ProviderView) -> bool {
    matches!(p.availability, Availability::Ready | Availability::Partial)
}

/// The header: what is ready, then the one thing most worth knowing next.
fn summarise(providers: &[ProviderView], at: Moment) -> (String, String, String) {
    let tracked = providers.len();
    let ready: Vec<&ProviderView> = providers.iter().filter(|p| is_ready(p)).collect();
    let unknown = providers.iter().filter(|p| p.availability == Availability::Unknown).count();
    let never_read = providers.iter().all(|p| p.observed_at.is_none() && p.failure.is_none());

    let headline = if tracked == 0 {
        "Choose apps to track".to_string()
    } else if never_read {
        "Checking your apps…".to_string()
    } else if ready.is_empty() && unknown > 0 {
        "Availability unknown".to_string()
    } else if ready.is_empty() {
        "All limits reached".to_string()
    } else if ready.len() == tracked && tracked > 2 {
        format!("All {tracked} ready")
    } else if ready.len() == 1 {
        format!("{} is ready", ready[0].name)
    } else if ready.len() == 2 {
        format!("{} and {} ready", ready[0].name, ready[1].name)
    } else {
        format!("{} of {tracked} ready", ready.len())
    };
    let tally = if tracked == 0 {
        String::new()
    } else {
        format!("{} of {tracked} ready", ready.len())
    };

    // Something broken first, then the next thing to come back, then what is tight.
    let broken = providers.iter().find(|p| p.failure.is_some());
    let next_back = providers
        .iter()
        .filter(|p| p.availability == Availability::Blocked)
        .filter_map(|p| p.blocked_until.map(|until| (p, until)))
        .min_by_key(|(_, until)| *until);
    let tight = providers
        .iter()
        .flat_map(|p| p.limits.iter().map(move |l| (p, l)))
        .filter(|(_, l)| l.state == LimitState::Live && !l.reached)
        .filter(|(_, l)| matches!(l.severity, Some(Severity::Low | Severity::Critical)))
        .min_by(|a, b| a.1.left.unwrap_or(0.0).total_cmp(&b.1.left.unwrap_or(0.0)));

    let subline = if let Some(p) = broken {
        format!("{} needs attention", p.name)
    } else if let Some((p, until)) = next_back {
        format!("Next reset · {} {}", p.name, at.until(until))
    } else if let Some((p, l)) = tight {
        let pace = l.pace.as_deref().and_then(|s| s.split(" · ").next()).unwrap_or("");
        let name = match &l.scope {
            Scope::Account => format!("{} {}", p.name, span(l.kind).to_lowercase()),
            Scope::Model(name) | Scope::Pool(name) => name.clone(),
        };
        if pace.is_empty() {
            format!("{name} · {}", l.value)
        } else {
            format!("{name} · {} · {pace}", l.value)
        }
    } else {
        match providers.iter().filter_map(|p| p.observed_at).min() {
            Some(oldest) if !never_read => {
                format!("Checked {}", age((at.now - oldest).num_seconds()))
            }
            _ => String::new(),
        }
    };
    (headline, subline, tally)
}

/// A limit's name in the list of resets, where the provider is already named.
fn reset_name(limit: &LimitView) -> String {
    match &limit.scope {
        Scope::Account => span(limit.kind).to_string(),
        Scope::Model(name) => name.clone(),
        Scope::Pool(name) => format!("{name} {}", span(limit.kind).to_lowercase()),
    }
}

/// Every reset still ahead, soonest first. Simultaneous resets of one provider share a line.
fn resets(providers: &[ProviderView], at: Moment) -> Vec<ResetEntry> {
    let mut entries: Vec<ResetEntry> = Vec::new();
    for p in providers {
        for l in p.limits.iter().filter(|l| l.state == LimitState::Live) {
            let Some(reset) = l.resets_at else { continue };
            let restores = p.availability == Availability::Blocked && l.reached;
            let existing = entries
                .iter_mut()
                .find(|e| e.at == reset && e.what.starts_with(&format!("{} · ", p.name)));
            match existing {
                Some(entry) => {
                    entry.what = format!("{} + {}", entry.what, reset_name(l));
                    entry.restores |= restores;
                }
                None => entries.push(ResetEntry {
                    at: reset,
                    what: format!("{} · {}", p.name, reset_name(l)),
                    when: at.when(reset),
                    restores,
                }),
            }
        }
    }
    entries.sort_by_key(|e| e.at);
    entries
}

/// The vessel shows how many tracked apps are ready, not how full any one limit is.
fn tray(providers: &[ProviderView]) -> Tray {
    let tracked = providers.len();
    let ready = providers.iter().filter(|p| is_ready(p)).count();
    let unknown = providers.iter().filter(|p| p.availability == Availability::Unknown).count();
    let waiting = providers.iter().all(|p| p.observed_at.is_none() && p.failure.is_none());
    let state = if tracked == 0 || (ready == 0 && unknown > 0 && !waiting) {
        TrayState::Attention
    } else if waiting {
        TrayState::Loading
    } else if ready == 0 {
        TrayState::Empty
    } else {
        TrayState::Level
    };
    Tray {
        state,
        left: (tracked > 0).then(|| ready as f64 / tracked as f64 * 100.0),
        severity: (state == TrayState::Empty).then_some(Severity::Critical),
        unsure: state == TrayState::Level && unknown > 0,
    }
}

/// Windows cuts a tray tooltip at 127 characters, so this stays within three short lines.
fn tooltip(headline: &str, providers: &[ProviderView], at: Moment) -> String {
    let ready = providers.iter().filter(|p| is_ready(p)).count();
    let blocked: Vec<&ProviderView> =
        providers.iter().filter(|p| p.availability == Availability::Blocked).collect();
    let unknown = providers.iter().filter(|p| p.availability == Availability::Unknown).count();

    let mut lines = vec![if unknown > 0 && ready + blocked.len() > 0 {
        let mut parts = Vec::new();
        if ready > 0 {
            parts.push(format!("{ready} ready"));
        }
        if !blocked.is_empty() {
            parts.push(format!("{} blocked", blocked.len()));
        }
        parts.push(format!("{unknown} unknown"));
        format!("Sisa · {}", parts.join(" · "))
    } else {
        format!("Sisa · {headline}")
    }];

    if let Some(broken) = providers.iter().find(|p| p.failure.is_some()) {
        lines.push(broken.failure.as_ref().map(|f| f.title.clone()).unwrap_or_default());
        if let Some(seen) = broken.observed_at {
            lines.push(format!("Last reading {}", age((at.now - seen).num_seconds())));
        }
    } else if let Some(next) = blocked.iter().filter(|p| p.blocked_until.is_some()).min_by_key(|p| p.blocked_until) {
        let until = next.blocked_until.unwrap();
        if ready == 0 {
            lines.push(format!("Next reset · {} {}", next.name, at.until(until)));
            if let Some(last) = blocked.iter().filter(|p| p.blocked_until.is_some()).max_by_key(|p| p.blocked_until) {
                if last.provider != next.provider {
                    lines.push(format!(
                        "Last back · {} {}",
                        last.name,
                        clock(last.blocked_until.unwrap(), at.now, at.offset)
                    ));
                }
            }
        } else {
            lines.push(format!("{} · limit reached", next.name));
            lines.push(format!("Resets {}", at.until(until)));
        }
    } else if !providers.is_empty() {
        let names: Vec<&str> =
            providers.iter().filter(|p| is_ready(p)).map(|p| p.name.as_str()).collect();
        if !names.is_empty() {
            lines.push(names.join(" · "));
        }
        if let Some(oldest) = providers.iter().filter_map(|p| p.observed_at).min() {
            lines.push(format!("Checked {}", age((at.now - oldest).num_seconds())));
        }
    }

    let mut text = lines.into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    if text.chars().count() > 127 {
        text = text.chars().take(126).collect::<String>() + "…";
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn now() -> DateTime<Utc> {
        // Saturday 19:00 in Bangkok.
        "2026-12-12T12:00:00Z".parse().unwrap()
    }

    fn bangkok() -> FixedOffset {
        FixedOffset::east_opt(7 * 3600).unwrap()
    }

    fn window(id: &str, scope: Scope, used: f64, resets_in: Option<i64>) -> LimitWindow {
        let session = id.contains("session") || id.contains("5h");
        LimitWindow {
            id: id.into(),
            kind: if session { WindowKind::Session } else { WindowKind::Weekly },
            scope,
            used,
            resets_at: resets_in.map(|s| now() + Duration::seconds(s)),
            length_secs: Some(if session { 18_000 } else { 604_800 }),
        }
    }

    fn state(provider: ProviderId, windows: Vec<LimitWindow>, age_secs: i64) -> ProviderState {
        ProviderState {
            reading: Some(Reading::new(now() - Duration::seconds(age_secs), windows)),
            ..ProviderState::new(provider)
        }
    }

    fn show(providers: Vec<ProviderState>) -> View {
        present(&Snapshot { revision: 1, providers }, now(), bangkok())
    }

    fn fable() -> Scope {
        Scope::Model("Fable".into())
    }

    fn pool(name: &str) -> Scope {
        Scope::Pool(name.into())
    }

    const DAY: i64 = 86_400;

    fn claude() -> ProviderState {
        state(
            ProviderId::Claude,
            vec![
                window("weekly", Scope::Account, 64.0, Some(144_000)),
                window("weekly:fable", fable(), 79.0, Some(144_000)),
            ],
            30,
        )
    }

    fn codex_blocked() -> ProviderState {
        let mut codex = state(
            ProviderId::Codex,
            vec![
                window("session", Scope::Account, 100.0, Some(3_480)),
                window("weekly", Scope::Account, 31.0, Some(6 * DAY)),
            ],
            30,
        );
        let reading = codex.reading.as_mut().unwrap();
        reading.plan = Some("Plus".into());
        reading.usage_allowed = Some(false);
        reading.credits = Some(60_846.2);
        reading.spare_resets =
            Some(SpareResets { count: 2, next_expiry: Some(now() + Duration::hours(10)) });
        codex
    }

    fn grok_blocked() -> ProviderState {
        state(ProviderId::Grok, vec![window("weekly", Scope::Account, 100.0, Some(3 * DAY))], 30)
    }

    fn antigravity() -> ProviderState {
        state(
            ProviderId::Antigravity,
            vec![
                window("gemini-5h", pool("Gemini"), 10.0, Some(900)),
                window("gemini-weekly", pool("Gemini"), 23.0, Some(4 * DAY)),
                window("3p-5h", pool("Claude and GPT"), 0.0, None),
                window("3p-weekly", pool("Claude and GPT"), 0.0, None),
            ],
            30,
        )
    }

    /// Today's real readings: the test the redesign is judged by.
    #[test]
    fn answers_the_four_questions_at_a_glance() {
        let view = show(vec![claude(), codex_blocked(), grok_blocked(), antigravity()]);
        // Can I work now?
        assert_eq!(view.headline, "Claude and Antigravity ready");
        assert_eq!(view.tally, "2 of 4 ready");
        // When can I return to Codex?
        assert_eq!(view.subline, "Next reset · Codex in 58m");
        // Which allowance is tight?
        let claude = &view.providers[0];
        assert_eq!(claude.availability, Availability::Ready);
        let fable = &claude.limits[1];
        assert_eq!(fable.value, "21% left");
        assert_eq!(fable.severity, Some(Severity::Low));
        assert_eq!(fable.pace.as_deref(), Some("On pace · 21% left, 24% expected"));
        assert_eq!(fable.budget.as_deref(), Some("About 12% a day until reset"));
        // Do I need to spend a reset?
        let codex = &view.providers[1];
        assert_eq!(codex.availability, Availability::Blocked);
        assert_eq!(codex.status, "Limit reached");
        assert_eq!(codex.lead[0], "5-hour limit reached");
        assert_eq!(codex.lead[1], "Resets in 58m · 19:58");
        assert_eq!(codex.lead[2], "It resets on its own before either spare reset expires.");
        assert_eq!(
            codex.rows,
            vec![
                Row::Text { text: "5-hour session · 0% left · Resets in 58m · 19:58".into(), aside: None },
                Row::Text { text: "Weekly · 69% left".into(), aside: Some("2 full resets left".into()) },
            ]
        );
        assert_eq!(codex.facts[0].label, "Full resets");
        assert_eq!(codex.facts[1].value, "60,846");
    }

    #[test]
    fn the_overview_keeps_each_provider_to_a_few_lines() {
        let view = show(vec![claude(), antigravity()]);
        let claude = &view.providers[0];
        assert_eq!(claude.rows.len(), 3);
        assert!(matches!(&claude.rows[0], Row::Meter { label, value, .. }
            if label == "Weekly · All models" && value == "36% left"));
        assert!(matches!(&claude.rows[1], Row::Meter { label, .. } if label == "Weekly · Fable"));
        assert_eq!(
            claude.rows[2],
            Row::Text { text: "Both reset Mon 11:00 · in 1d 16h".into(), aside: None }
        );

        let agy = &view.providers[1];
        assert_eq!(agy.rows.len(), 3);
        assert!(matches!(&agy.rows[0], Row::Meter { label, value, .. }
            if label == "Gemini · Weekly" && value == "77% left"));
        assert_eq!(
            agy.rows[1],
            Row::Text { text: "Resets Wed 19:00 · in 4d · 5-hour 90% left".into(), aside: None }
        );
        assert_eq!(
            agy.rows[2],
            Row::Text { text: "Claude and GPT · 100% left in both windows".into(), aside: None }
        );
        assert_eq!(agy.limits[2].reset, "No reset scheduled");
        // A nearly full 5-hour window gets no daily budget; the week does.
        assert_eq!(agy.limits[0].budget, None);
        assert_eq!(agy.limits[1].budget.as_deref(), Some("About 19% a day until reset"));
        let names: Vec<&str> = view.resets.iter().map(|r| r.what.as_str()).collect();
        assert!(names.contains(&"Antigravity · Gemini 5-hour"));
        assert!(names.contains(&"Antigravity · Gemini weekly"));
    }

    #[test]
    fn one_model_running_out_does_not_take_the_provider_down() {
        let view = show(vec![state(
            ProviderId::Claude,
            vec![
                window("weekly", Scope::Account, 40.0, Some(2 * DAY)),
                window("weekly:fable", fable(), 100.0, Some(2 * DAY)),
            ],
            30,
        )]);
        let claude = &view.providers[0];
        assert_eq!(claude.availability, Availability::Partial);
        assert_eq!(claude.status, "Other models available");
        assert_eq!(view.headline, "Claude is ready");
        assert_eq!(view.tray.state, TrayState::Level);
        assert_eq!(view.tray.left, Some(100.0));
    }

    #[test]
    fn one_pool_running_out_leaves_the_other_usable() {
        let view = show(vec![state(
            ProviderId::Antigravity,
            vec![
                window("gemini-5h", pool("Gemini"), 100.0, Some(900)),
                window("gemini-weekly", pool("Gemini"), 50.0, Some(4 * DAY)),
                window("3p-5h", pool("Claude and GPT"), 20.0, Some(3_000)),
            ],
            30,
        )]);
        let agy = &view.providers[0];
        assert_eq!(agy.availability, Availability::Partial);
        assert_eq!(agy.status, "Claude and GPT available");
        assert_eq!(agy.blocked_until, None);
    }

    #[test]
    fn every_pool_empty_blocks_until_the_first_one_is_whole() {
        let view = show(vec![state(
            ProviderId::Antigravity,
            vec![
                window("gemini-5h", pool("Gemini"), 100.0, Some(900)),
                window("3p-5h", pool("Claude and GPT"), 100.0, Some(3_000)),
            ],
            30,
        )]);
        let agy = &view.providers[0];
        assert_eq!(agy.availability, Availability::Blocked);
        assert_eq!(agy.blocked_until, Some(now() + Duration::seconds(900)));
    }

    #[test]
    fn a_block_lifts_at_the_last_reset_holding_it_and_unknown_stays_unknown() {
        let both = show(vec![state(
            ProviderId::Codex,
            vec![
                window("session", Scope::Account, 100.0, Some(3_500)),
                window("weekly", Scope::Account, 100.0, Some(2 * DAY)),
            ],
            30,
        )]);
        assert_eq!(both.providers[0].blocked_until, Some(now() + Duration::seconds(2 * DAY)));

        let unknown = show(vec![state(
            ProviderId::Codex,
            vec![
                window("session", Scope::Account, 100.0, Some(3_500)),
                window("weekly", Scope::Account, 100.0, None),
            ],
            30,
        )]);
        assert_eq!(unknown.providers[0].blocked_until, None);
        assert_eq!(unknown.providers[0].lead[1], "Reset time unavailable");
    }

    #[test]
    fn everything_blocked() {
        let view = show(vec![codex_blocked(), grok_blocked()]);
        assert_eq!(view.headline, "All limits reached");
        assert_eq!(view.tray.state, TrayState::Empty);
        assert_eq!(view.tray.severity, Some(Severity::Critical));
        assert_eq!(view.tooltip, "Sisa · All limits reached\nNext reset · Codex in 58m\nLast back · Grok Tue 19:00");
    }

    #[test]
    fn a_number_past_its_reset_is_hidden_and_proves_nothing() {
        // Read a minute before the reset, looked at a minute after: the old
        // figure must not show, and must not count for or against readiness.
        let view = show(vec![state(
            ProviderId::Codex,
            vec![window("session", Scope::Account, 100.0, Some(-60))],
            120,
        )]);
        let codex = &view.providers[0];
        assert_eq!(codex.limits[0].state, LimitState::Expired);
        assert_eq!(codex.limits[0].left, None);
        assert_eq!(codex.limits[0].value, "—");
        assert_eq!(codex.availability, Availability::Unknown);
        assert_eq!(codex.status, "Awaiting new reading");
        assert_eq!(view.headline, "Availability unknown");
        assert_eq!(view.tray.state, TrayState::Attention);
    }

    #[test]
    fn an_old_reading_is_dimmed_dated_and_proves_nothing() {
        let view = show(vec![state(
            ProviderId::Claude,
            vec![window("weekly", Scope::Account, 95.0, Some(DAY))],
            16 * 60,
        )]);
        let claude = &view.providers[0];
        assert_eq!(claude.limits[0].state, LimitState::Stale);
        assert_eq!(claude.limits[0].left, Some(5.0));
        assert_eq!(claude.limits[0].severity, None);
        assert_eq!(claude.limits[0].tick, None);
        assert_eq!(claude.availability, Availability::Unknown);
        assert_eq!(claude.status, "Last reading 16m ago");
    }

    #[test]
    fn a_failed_check_keeps_the_last_reading_and_names_the_problem() {
        let mut claude = claude();
        claude.failure =
            Some(Failure { kind: FailureKind::SignedOut, detail: String::new(), at: now() });
        let view = show(vec![claude, antigravity()]);
        assert_eq!(view.headline, "Antigravity is ready");
        assert_eq!(view.subline, "Claude needs attention");
        let claude = &view.providers[0];
        assert_eq!(claude.availability, Availability::Unknown);
        assert_eq!(claude.failure.as_ref().unwrap().title, "Sign in to Claude Code");
        assert_eq!(claude.limits[0].state, LimitState::Stale);
        assert!(view.tray.unsure);
        assert_eq!(
            view.tooltip,
            "Sisa · 1 ready · 1 unknown\nSign in to Claude Code\nLast reading just now"
        );
    }

    #[test]
    fn an_app_that_is_not_installed_is_not_counted() {
        let mut grok = ProviderState::new(ProviderId::Grok);
        grok.failure =
            Some(Failure { kind: FailureKind::CliMissing, detail: String::new(), at: now() });
        let view = show(vec![claude(), grok]);
        assert_eq!(view.providers.len(), 1);
        assert_eq!(view.not_set_up, vec!["Grok".to_string()]);
        assert_eq!(view.headline, "Claude is ready");
        assert_eq!(view.tally, "1 of 1 ready");
    }

    #[test]
    fn before_the_first_reading() {
        let view = present(&Snapshot::default(), now(), bangkok());
        assert_eq!(view.headline, "Checking your apps…");
        assert_eq!(view.tray.state, TrayState::Loading);
        assert_eq!(view.tooltip, "Sisa · Checking your apps…");
        assert_eq!(view.providers[0].status, "No reading yet");
    }

    #[test]
    fn all_ready() {
        let fine = |id| state(id, vec![window("weekly", Scope::Account, 20.0, Some(3 * DAY))], 120);
        let view = show(vec![fine(ProviderId::Claude), fine(ProviderId::Codex), fine(ProviderId::Grok)]);
        assert_eq!(view.headline, "All 3 ready");
        assert_eq!(view.subline, "Checked 2m ago");
        assert_eq!(view.tooltip, "Sisa · All 3 ready\nClaude · Codex · Grok\nChecked 2m ago");
        assert!(!view.tray.unsure);
    }

    #[test]
    fn resets_are_listed_soonest_first_and_shared_ones_merge() {
        let view = show(vec![claude(), codex_blocked()]);
        let whats: Vec<&str> = view.resets.iter().map(|r| r.what.as_str()).collect();
        assert_eq!(whats, vec!["Codex · 5-hour", "Claude · Weekly + Fable", "Codex · Weekly"]);
        assert!(view.resets[0].restores);
        assert!(!view.resets[1].restores);
        assert_eq!(view.resets[0].when, "in 58m · 19:58");
    }

    #[test]
    fn severity_uses_the_unrounded_figure() {
        assert_eq!(Severity::of(30.4), Severity::Healthy);
        assert_eq!(Severity::of(30.0), Severity::Low);
        assert_eq!(Severity::of(10.2), Severity::Low);
        assert_eq!(Severity::of(10.0), Severity::Critical);
    }

    #[test]
    fn a_third_limit_is_tucked_away() {
        let view = show(vec![state(
            ProviderId::Claude,
            vec![
                window("session", Scope::Account, 10.0, Some(9_000)),
                window("weekly", Scope::Account, 64.0, Some(2 * DAY)),
                window("weekly:fable", fable(), 79.0, Some(2 * DAY)),
            ],
            30,
        )]);
        let rows = &view.providers[0].rows;
        assert!(matches!(&rows[0], Row::Meter { label, .. } if label == "Weekly · All models"));
        assert!(matches!(&rows[1], Row::Meter { label, .. } if label == "Weekly · Fable"));
        assert_eq!(rows.last(), Some(&Row::Text { text: "1 more limit".into(), aside: None }));
    }
}
