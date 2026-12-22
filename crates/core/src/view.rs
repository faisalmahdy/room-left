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
    /// Compact relative reset time for the overview.
    pub countdown: Option<String>,
    /// Where an even burn would leave this limit now, in percent. The meter's tick.
    pub tick: Option<f64>,
    /// "On pace · 21% left, 22% expected", "Rest 1d 11h to be back on pace · 18% left, 39% expected".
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

/// A labelled figure on the detail screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fact {
    pub label: String,
    pub value: String,
    pub lines: Vec<String>,
}

/// Keep currency and provider-specific credits labelled, even in small layouts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BalanceView {
    pub label: &'static str,
    pub unit: &'static str,
    pub value: String,
    pub exact: String,
}

fn balance_view(balance: CreditBalance) -> Option<BalanceView> {
    let (label, unit, value, exact) = match balance {
        CreditBalance::Usage(amount) => {
            if !amount.is_finite() || !(0.0..=9_007_199_254_740_991.0).contains(&amount) {
                return None;
            }
            let whole = format::grouped(amount as i64);
            let raw = amount.to_string();
            let fraction = raw.split_once('.').map_or("", |(_, digits)| digits);
            let decimal = |digits: &str| {
                if digits.is_empty() {
                    whole.clone()
                } else {
                    format!("{whole}.{digits}")
                }
            };
            // Truncate the decimal string so e.g. 1.15 never becomes 1.14 or
            // 1.999 becomes 2. A small positive balance must not read as zero.
            let short = if amount > 0.0 && amount < 0.01 {
                "<0.01".into()
            } else {
                decimal(fraction.get(..2).unwrap_or(fraction).trim_end_matches('0'))
            };
            ("Usage credits left", "credits", short, decimal(fraction))
        }
        CreditBalance::Unlimited => {
            ("Usage credits", "credits", "Unlimited".into(), "Unlimited".into())
        }
        CreditBalance::PrepaidUsdCents(cents) => {
            let amount = format!("${}.{:02}", format::grouped((cents / 100) as i64), cents % 100);
            ("Prepaid balance (USD)", "prepaid", amount.clone(), amount)
        }
    };
    Some(BalanceView { label, unit, value, exact })
}

/// Money beyond the plan: what was spent, what caps it, what the usage runs on.
/// Its own shelf, never added to a percentage or to a credit balance.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpendView {
    /// "Additional usage", "Your spend limit", "Usage runs on".
    pub label: String,
    /// "$3.20 spent", "Reached", "Your subscription".
    pub value: String,
    pub lines: Vec<String>,
    /// Worth a line on the overview: money is being spent, or a cap stops use.
    pub notable: bool,
}

fn usd(cents: u64) -> String {
    format!("${}.{:02}", format::grouped((cents / 100) as i64), cents % 100)
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn spend_views(reading: &Reading, at: Moment) -> Vec<SpendView> {
    let mut shelf = Vec::new();
    if let Some(source) = &reading.runs_on {
        shelf.push(SpendView {
            label: "Usage runs on".into(),
            value: capitalised(source),
            lines: vec![],
            // Anything but the subscription is worth knowing about at a glance.
            notable: !source.to_lowercase().contains("subscription"),
        });
    }
    if let Some(extra) = &reading.extra {
        let state = extra.state.as_deref().map(capitalised);
        let mut lines = Vec::new();
        let value = match (extra.spent_usd_cents, &state, extra.enabled) {
            (Some(cents), ..) => {
                lines.extend(state.iter().map(|state| format!("Status · {state}")));
                if extra.enabled == Some(false) {
                    lines.push("Switched off now".into());
                }
                format!("{} spent", usd(cents))
            }
            (None, Some(state), _) => state.clone(),
            (None, None, Some(false)) => "Off".to_string(),
            (None, None, Some(true)) => "On".to_string(),
            (None, None, None) => "Capped".to_string(),
        };
        lines.extend(extra.cap_usd_cents.map(|cap| format!("Cap · {}", usd(cap))));
        if let Some(reset) = extra.resets_at.filter(|reset| *reset > at.now) {
            lines.push(format!("Count restarts {}", at.when(reset)));
        }
        if extra.saved_payment {
            lines.push("Top-ups use a saved payment method".into());
        }
        shelf.push(SpendView {
            label: "Additional usage".into(),
            value,
            lines,
            notable: extra.spent_usd_cents.is_some_and(|cents| cents > 0) || state.is_some(),
        });
    }
    if let Some(limit) = reading.spend_limit {
        let value = match (limit.reached, limit.left) {
            (true, _) => "Reached".to_string(),
            (false, Some(left)) => format!("{}% left", percent(left)),
            (false, None) => "Set by your workspace".to_string(),
        };
        let lines = if limit.reached {
            vec!["Your workspace caps what one person can spend. Its owner can raise it.".into()]
        } else {
            vec![]
        };
        shelf.push(SpendView { label: "Your spend limit".into(), value, lines, notable: limit.reached });
    }
    if let Some(refusal) = reading.refusal {
        let (value, line) = match refusal {
            Refusal::OwnerCredits => ("Credits used up", "Add credits in your workspace settings."),
            Refusal::MemberCredits => ("Credits used up", "Ask your workspace owner to add credits."),
            Refusal::OwnerUsageLimit => {
                ("Usage limit reached", "Raise the limit in your workspace settings.")
            }
            Refusal::MemberUsageLimit => {
                ("Usage limit reached", "Ask your workspace owner to raise the limit.")
            }
        };
        shelf.push(SpendView {
            label: "Workspace".into(),
            value: value.into(),
            lines: vec![line.into()],
            notable: true,
        });
    }
    shelf
}

/// Credits that can be used manually, separate from scheduled quota refills.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResetCreditsView {
    pub count: u32,
    pub undated: u32,
    pub expiries: Vec<CreditExpiry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CreditExpiry {
    pub at: DateTime<Utc>,
    pub count: u32,
    pub countdown: String,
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
    /// The detail screen's opening lines when something needs saying.
    pub lead: Vec<String>,
    /// Every limit, for the detail screen.
    pub limits: Vec<LimitView>,
    /// None means unreported or unconfirmed. A reported zero is meaningful.
    pub reset_credits: Option<ResetCreditsView>,
    pub balance: Option<BalanceView>,
    /// Money beyond the plan. Empty when the provider says nothing about it.
    pub spend: Vec<SpendView>,
    pub facts: Vec<Fact>,
    /// When a block lifts. `None` while blocked means the reset time is unknown.
    pub blocked_until: Option<DateTime<Utc>>,
    /// The same moment as a local clock time for a headline: "19:58", "Mon 11:00".
    pub back_at: Option<String>,
    pub activity: Vec<ActivityPeriod>,
    pub activity_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResetEntry {
    pub provider: ProviderId,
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
    present_named(snapshot, now, offset, |id| id.name().to_owned())
}

/// Apply user-chosen labels before computing the reset list, headline and tray.
pub fn present_named(
    snapshot: &Snapshot,
    now: DateTime<Utc>,
    offset: FixedOffset,
    name: impl Fn(ProviderId) -> String,
) -> View {
    let at = Moment { now, offset };
    let mut providers = Vec::new();
    let mut not_set_up = Vec::new();
    for state in &snapshot.providers {
        // A CLI that was never there is not a fault to report. It is just not set up.
        let missing = state.failure.as_ref().is_some_and(|f| f.kind == FailureKind::CliMissing);
        if missing && state.reading.is_none() {
            not_set_up.push(name(state.provider));
        } else {
            let mut row = provider_view(state, at);
            row.name = name(state.provider);
            providers.push(row);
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

fn reset_credits(spare: &SpareResets, at: Moment) -> Option<ResetCreditsView> {
    // A clock tick can invalidate a credit before the next successful poll.
    let elapsed = spare.expiries.partition_point(|expiry| *expiry <= at.now);
    let undated = spare.count.saturating_sub(spare.expiries.len() as u32);
    if elapsed > 0 && undated > 0 {
        // Older snapshots only know the first expiry. Others may have expired with it.
        return None;
    }
    let mut expiries = Vec::new();
    for group in spare.expiries[elapsed..].chunk_by(|a, b| a == b) {
        expiries.push(CreditExpiry {
            at: group[0],
            count: group.len() as u32,
            countdown: countdown((group[0] - at.now).num_seconds()),
        });
    }
    Some(ResetCreditsView { count: spare.count.saturating_sub(elapsed as u32), undated, expiries })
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
    let account_expired =
        limits.iter().any(|l| l.scope == Scope::Account && l.state == LimitState::Expired);
    let refused =
        !stale && !account_expired && reading.is_some_and(|r| r.usage_allowed == Some(false));
    let account_reached: Vec<&&LimitView> =
        live.iter().filter(|l| l.reached && l.scope == Scope::Account).collect();
    let pools = pool_names(&limits);
    let pool_open = |pool: &str| {
        limits
            .iter()
            .filter(|l| matches!(&l.scope, Scope::Pool(name) if name == pool))
            .all(|l| l.state == LimitState::Live && !l.reached)
    };
    let open_pools: Vec<&String> = pools.iter().filter(|p| pool_open(p)).collect();
    let narrower_reached = live.iter().any(|l| l.reached && l.scope != Scope::Account);

    let all_pools_blocked = !pools.is_empty()
        && pools.iter().all(|pool| {
            live.iter().any(|l| l.reached && matches!(&l.scope, Scope::Pool(name) if name == pool))
        });
    let availability = if live.is_empty() {
        Availability::Unknown
    } else if refused || !account_reached.is_empty() || all_pools_blocked {
        Availability::Blocked
    } else if account_expired || (!pools.is_empty() && open_pools.is_empty()) {
        Availability::Unknown
    } else if narrower_reached || open_pools.len() < pools.len() {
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
                    .filter(|l| l.reached && matches!(&l.scope, Scope::Pool(name) if name == pool))
                    .map(|l| l.resets_at)
                    .collect::<Option<Vec<_>>>()
                    .and_then(|all| all.into_iter().max())
            })
            .min()
    } else {
        // A refusal without a corresponding reached limit has no reliable end time.
        None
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
    } else if availability == Availability::Unknown {
        if limits.iter().any(|l| l.state == LimitState::Expired) {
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

    let fresh = reading.filter(|_| !stale && !state.paused);
    let balance = fresh.and_then(|r| r.credits).and_then(balance_view);
    let reset_credits =
        fresh.and_then(|r| r.spare_resets.as_ref()).and_then(|s| reset_credits(s, at));
    let spend = fresh.map(|r| spend_views(r, at)).unwrap_or_default();
    // A workspace that is out of credits is not waiting for a window to refill.
    let refusal = fresh.and_then(|r| r.refusal).filter(|_| availability == Availability::Blocked);

    let mut lead = Vec::new();
    if availability == Availability::Blocked {
        let what = match refusal {
            Some(Refusal::OwnerCredits | Refusal::MemberCredits) => {
                "Workspace credits used up".to_string()
            }
            Some(Refusal::OwnerUsageLimit | Refusal::MemberUsageLimit) => {
                "Workspace usage limit reached".to_string()
            }
            None => account_reached
                .iter()
                .max_by_key(|l| l.resets_at)
                .map(|l| format!("{} limit reached", short_label(l)))
                .unwrap_or_else(|| "Limit reached".into()),
        };
        lead.push(what);
        lead.push(match blocked_until {
            Some(until) => format!("Resets {}", at.when(until)),
            None => "Reset time unavailable".into(),
        });
        if let (Some(credits), Some(until)) = (&reset_credits, blocked_until) {
            if let Some(first) = credits.expiries.first() {
                if first.at < until {
                    lead.push("A reset credit expires before your quota refills.".into());
                } else if first.at > until && credits.undated == 0 {
                    lead.push("Your quota refills before any reset credits expire.".into());
                }
            }
        }
    }

    let mut facts = Vec::new();
    if let Some(reading) = reading.filter(|r| !r.split.is_empty() && !stale) {
        let shares: Vec<String> =
            reading.split.iter().map(|s| format!("{} {}%", s.text, s.share.round())).collect();
        facts.push(Fact {
            label: "Share of use".into(),
            value: String::new(),
            lines: vec![shares.join(" · ")],
        });
    }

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
        lead,
        limits,
        reset_credits,
        balance,
        spend,
        facts,
        blocked_until,
        back_at: blocked_until.map(|until| clock(until, at.now, at.offset)),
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
    let pace_text = standing
        .filter(|p| !p.early)
        .zip(left)
        .zip(window.length_secs)
        .map(|((p, left), length)| pace_sentence(p, left, length));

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
        countdown: window
            .resets_at
            .filter(|_| !expired)
            .map(|t| countdown((t - at.now).num_seconds())),
        tick: standing.map(|p| p.even_left).filter(|even| (1.0..=99.0).contains(even)),
        pace: pace_text,
        budget,
    }
}

/// The gap from an even burn in the window's own time, because hours are
/// something a person can act on and percentage points are not.
fn pace_sentence(pace: Pace, left: f64, length_secs: i64) -> String {
    let time = countdown((pace.gap.abs() / 100.0 * length_secs as f64) as i64);
    let lead = match pace.standing {
        Standing::Slower => format!("{time} to spare"),
        Standing::Even => "On pace".to_string(),
        Standing::Faster => format!("Rest {time} to be back on pace"),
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
    let tally =
        if tracked == 0 { String::new() } else { format!("{} of {tracked} ready", ready.len()) };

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

/// How much general-purpose room an app has. An account-wide limit decides it.
/// Pools are alternatives, so without one the best pool counts.
fn room(provider: &ProviderView) -> Option<f64> {
    let live = || {
        provider
            .limits
            .iter()
            .filter(|l| l.state == LimitState::Live)
            .filter_map(|l| l.left.map(|left| (l, left)))
    };
    let account = live().filter(|(l, _)| l.scope == Scope::Account).map(|(_, left)| left);
    if let Some(tightest) = account.reduce(f64::min) {
        return Some(tightest);
    }
    let mut pools: Vec<(&str, f64)> = Vec::new();
    for (limit, left) in live() {
        if let Scope::Pool(name) = &limit.scope {
            match pools.iter_mut().find(|(pool, _)| pool == name) {
                Some(pool) => pool.1 = pool.1.min(left),
                None => pools.push((name, left)),
            }
        }
    }
    let best_pool = pools.into_iter().map(|(_, left)| left).reduce(f64::max);
    best_pool.or_else(|| live().map(|(_, left)| left).reduce(f64::max))
}

/// One line for a shell prompt or a status bar: each tracked app with the
/// figure that decides whether it can be used. Plain ASCII, so it survives any
/// console code page. "?" keeps the rule that an old reading proves nothing.
pub fn status_line(view: &View) -> String {
    if view.providers.is_empty() {
        return "Room Left: no apps tracked".into();
    }
    let apps: Vec<String> = view
        .providers
        .iter()
        .map(|p| {
            let figure = match (p.availability, &p.back_at, room(p)) {
                (Availability::Blocked, Some(back), _) => format!("back {back}"),
                (Availability::Blocked, None, _) => "out".to_string(),
                (Availability::Ready | Availability::Partial, _, Some(left)) => {
                    let mark = if Severity::of(left) == Severity::Critical { "!" } else { "" };
                    format!("{}%{mark}", percent(left))
                }
                _ => "?".to_string(),
            };
            format!("{} {figure}", p.name.replace(" · ", "/"))
        })
        .collect();
    apps.join(" | ")
}

/// A limit's name in the list of resets, where the provider is already named.
fn reset_name(limit: &LimitView) -> String {
    match &limit.scope {
        Scope::Account => span(limit.kind).to_string(),
        Scope::Model(name) if limit.kind == WindowKind::Weekly => name.clone(),
        Scope::Model(_) => limit.label.clone(),
        Scope::Pool(name) => format!("{name} {}", span(limit.kind).to_lowercase()),
    }
}

/// Every reset still ahead, soonest first. Simultaneous resets of one provider share a line.
fn resets(providers: &[ProviderView], at: Moment) -> Vec<ResetEntry> {
    let mut entries: Vec<ResetEntry> = Vec::new();
    for p in providers {
        for l in p.limits.iter().filter(|l| l.state == LimitState::Live) {
            let Some(reset) = l.resets_at else { continue };
            let restores = l.reached && p.blocked_until == Some(reset);
            let existing = entries.iter_mut().find(|e| e.at == reset && e.provider == p.provider);
            match existing {
                Some(entry) => {
                    entry.what = format!("{} + {}", entry.what, reset_name(l));
                    entry.restores |= restores;
                }
                None => entries.push(ResetEntry {
                    provider: p.provider,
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
        format!("Room Left · {}", parts.join(" · "))
    } else {
        format!("Room Left · {headline}")
    }];

    if let Some(broken) = providers.iter().find(|p| p.failure.is_some()) {
        lines.push(broken.failure.as_ref().map(|f| f.title.clone()).unwrap_or_default());
        if let Some(seen) = broken.observed_at {
            lines.push(format!("Last reading {}", age((at.now - seen).num_seconds())));
        }
    } else if let Some(next) =
        blocked.iter().filter(|p| p.blocked_until.is_some()).min_by_key(|p| p.blocked_until)
    {
        let until = next.blocked_until.unwrap();
        if ready == 0 {
            lines.push(format!("Next reset · {} {}", next.name, at.until(until)));
            if let Some(last) =
                blocked.iter().filter(|p| p.blocked_until.is_some()).max_by_key(|p| p.blocked_until)
            {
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
        reading.credits = Some(CreditBalance::Usage(60_846.2));
        reading.spare_resets =
            Some(SpareResets::new(2, vec![now() + Duration::hours(10), now() + Duration::days(3)]));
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

    #[test]
    fn pace_is_worded_as_time_a_person_can_act_on() {
        const WEEK: i64 = 604_800;
        // 61% of the week gone with 18% left is 21 points short, or 1d 11h of a week.
        let fable = window("weekly:fable", Scope::Model("Fable".into()), 82.0, Some(WEEK * 39 / 100));
        let session = window("session", Scope::Account, 32.0, Some(18_000 * 37 / 100));
        let view = show(vec![state(ProviderId::Claude, vec![session, fable], 60)]);
        let limits = &view.providers[0].limits;
        assert_eq!(limits[0].pace.as_deref(), Some("1h 33m to spare · 68% left, 37% expected"));
        assert_eq!(
            limits[1].pace.as_deref(),
            Some("Rest 1d 11h to be back on pace · 18% left, 39% expected")
        );
        // The header names the tight limit with the same advice.
        assert_eq!(view.subline, "Fable · 18% left · Rest 1d 11h to be back on pace");
    }

    /// A mix of usable and blocked accounts.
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
        assert_eq!(codex.back_at.as_deref(), Some("19:58"));
        assert_eq!(claude.back_at, None);
        assert_eq!(codex.lead[2], "Your quota refills before any reset credits expire.");
        assert_eq!(codex.limits[0].countdown.as_deref(), Some("58m"));
        assert_eq!(codex.limits[1].value, "69% left");
        let credits = codex.reset_credits.as_ref().unwrap();
        assert_eq!(credits.count, 2);
        assert_eq!(credits.expiries[0].countdown, "10h 00m");
        assert_eq!(credits.expiries[1].countdown, "3d");
        assert_eq!(codex.balance.as_ref().unwrap().value, "60,846.2");
    }

    #[test]
    fn balances_keep_their_units_and_precision() {
        let usage = |n| balance_view(CreditBalance::Usage(n)).unwrap();
        let small = usage(0.00054);
        assert_eq!(small.value, "<0.01");
        assert_eq!(small.exact, "0.00054");
        assert_eq!(usage(0.0).value, "0");
        assert_eq!(usage(1.15).value, "1.15");
        assert_eq!(usage(1.99999).value, "1.99");
        assert_eq!(usage(1000.001).exact, "1,000.001");
        assert_eq!(usage(1234.5678).value, "1,234.56");
        assert!(balance_view(CreditBalance::Usage(f64::INFINITY)).is_none());
        assert_eq!(balance_view(CreditBalance::Unlimited).unwrap().value, "Unlimited");
        let usd = balance_view(CreditBalance::PrepaidUsdCents(123405)).unwrap();
        assert_eq!(usd.value, "$1,234.05");
        assert_eq!(usd.exact, usd.value);
        assert_eq!(usd.unit, "prepaid");
        assert_eq!(balance_view(CreditBalance::PrepaidUsdCents(0)).unwrap().value, "$0.00");
    }

    #[test]
    fn money_beyond_the_plan_has_its_own_shelf_and_is_notable_only_when_it_moves() {
        let mut grok = grok_blocked();
        let reading = grok.reading.as_mut().unwrap();
        reading.credits = Some(CreditBalance::PrepaidUsdCents(1250));
        reading.extra = Some(ExtraUsage {
            spent_usd_cents: Some(0),
            cap_usd_cents: None,
            enabled: None,
            resets_at: Some(now() + Duration::days(20)),
            state: None,
            saved_payment: true,
        });
        let mut claude = claude();
        claude.reading.as_mut().unwrap().runs_on = Some("your subscription".into());
        let view = show(vec![grok.clone(), claude.clone()]);
        let shelf = &view.providers[0].spend;
        assert_eq!(shelf.len(), 1);
        assert_eq!((shelf[0].label.as_str(), shelf[0].value.as_str()), ("Additional usage", "$0.00 spent"));
        assert_eq!(shelf[0].lines, ["Count restarts Jan 1 19:00 · in 20d", "Top-ups use a saved payment method"]);
        assert!(!shelf[0].notable);
        // Dollars spent stay apart from the prepaid dollars that are left.
        assert_eq!(view.providers[0].balance.as_ref().unwrap().value, "$12.50");
        let runs = &view.providers[1].spend[0];
        assert_eq!((runs.label.as_str(), runs.value.as_str(), runs.notable), ("Usage runs on", "Your subscription", false));

        let extra = grok.reading.as_mut().unwrap().extra.as_mut().unwrap();
        extra.spent_usd_cents = Some(123_456);
        extra.state = Some("limit reached".into());
        extra.resets_at = Some(now() - Duration::minutes(1));
        claude.reading.as_mut().unwrap().runs_on = Some("extra usage".into());
        let view = show(vec![grok.clone(), claude]);
        let paid = &view.providers[0].spend[0];
        assert_eq!(paid.value, "$1,234.56 spent");
        assert_eq!(paid.lines, ["Status · Limit reached", "Top-ups use a saved payment method"]);
        assert!(paid.notable && view.providers[1].spend[0].notable);
        // A cap is named beside what was spent. Off, with nothing spent, is one quiet word.
        let extra = grok.reading.as_mut().unwrap().extra.as_mut().unwrap();
        *extra = ExtraUsage { cap_usd_cents: Some(5000), enabled: Some(false), state: None, ..extra.clone() };
        let capped = &show(vec![grok.clone()]).providers[0].spend[0];
        assert_eq!(capped.lines[..2], ["Switched off now", "Cap · $50.00"]);
        let extra = grok.reading.as_mut().unwrap().extra.as_mut().unwrap();
        *extra = ExtraUsage { spent_usd_cents: None, cap_usd_cents: None, saved_payment: false, ..extra.clone() };
        let off = &show(vec![grok.clone()]).providers[0].spend[0];
        assert_eq!((off.value.as_str(), off.lines.len(), off.notable), ("Off", 0, false));
        // Like a balance, it is not shown from a reading that can no longer be trusted.
        grok.reading.as_mut().unwrap().observed_at = now() - Duration::minutes(16);
        assert!(show(vec![grok]).providers[0].spend.is_empty());
    }

    #[test]
    fn a_workspace_reason_replaces_the_limit_that_did_not_run_out() {
        let mut codex = codex_blocked();
        let reading = codex.reading.as_mut().unwrap();
        reading.windows[0].used = 40.0;
        reading.refusal = Some(Refusal::MemberCredits);
        reading.spend_limit = Some(SpendLimit { reached: true, left: None });
        let view = show(vec![codex.clone()]);
        let app = &view.providers[0];
        assert_eq!(app.availability, Availability::Blocked);
        assert_eq!(app.lead[..2], ["Workspace credits used up", "Reset time unavailable"]);
        let shelf: Vec<(&str, &str, bool)> =
            app.spend.iter().map(|s| (s.label.as_str(), s.value.as_str(), s.notable)).collect();
        assert_eq!(shelf, [("Your spend limit", "Reached", true), ("Workspace", "Credits used up", true)]);
        assert_eq!(app.spend[1].lines, ["Ask your workspace owner to add credits."]);
        // The reason explains a block. It never causes one.
        codex.reading.as_mut().unwrap().usage_allowed = Some(true);
        codex.reading.as_mut().unwrap().spend_limit = Some(SpendLimit { reached: false, left: Some(40.6) });
        let app = &show(vec![codex]).providers[0];
        assert_eq!(app.availability, Availability::Ready);
        assert!(app.lead.is_empty());
        assert_eq!(app.spend[0].value, "40% left");
    }

    #[test]
    fn cached_balances_round_trip_and_hide_after_a_failure_or_timeout() {
        let mut provider = codex_blocked();
        for raw in [
            serde_json::json!(12.5),
            serde_json::json!({"prepaid_usd_cents": 50}),
            serde_json::json!("unlimited"),
        ] {
            let value: CreditBalance = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(serde_json::to_value(value).unwrap(), raw);
        }
        let view = show(vec![provider.clone(), claude()]);
        assert!(view.providers[0].balance.is_some());
        assert!(view.providers[1].balance.is_none());
        assert_eq!(view.providers[0].availability, Availability::Blocked);
        provider.paused = true;
        assert!(show(vec![provider.clone()]).providers[0].balance.is_none());
        provider.paused = false;
        provider.failure =
            Some(Failure { kind: FailureKind::TimedOut, detail: String::new(), at: now() });
        assert!(show(vec![provider.clone()]).providers[0].balance.is_none());
        provider.failure = None;
        provider.reading.as_mut().unwrap().observed_at = now() - Duration::minutes(16);
        assert!(show(vec![provider]).providers[0].balance.is_none());
    }

    #[test]
    fn credits_expire_in_groups_without_changing_access_or_the_reset_schedule() {
        let mut provider = codex_blocked();
        let first = now() + Duration::minutes(1);
        let last = first + Duration::minutes(2);
        provider.reading.as_mut().unwrap().spare_resets =
            Some(SpareResets::new(3, vec![last, first, first]));
        let snapshot = Snapshot { revision: 1, providers: vec![provider] };
        let at = |time| present(&snapshot, time, bangkok());
        let view = at(now());
        let codex = &view.providers[0];
        let credits = codex.reset_credits.as_ref().unwrap();
        assert_eq!(credits.count, 3);
        assert_eq!(credits.expiries.len(), 2);
        assert_eq!(credits.expiries[0].count, 2);
        assert_eq!(credits.expiries[0].at, first);
        assert_eq!(codex.lead[2], "A reset credit expires before your quota refills.");
        assert_eq!(view.resets.len(), 2);
        assert_eq!(view.resets[0].at, now() + Duration::minutes(58));
        assert_eq!(view.tray.state, TrayState::Empty);
        let after = at(first);
        let remaining = after.providers[0].reset_credits.as_ref().unwrap();
        assert_eq!(remaining.count, 1);
        assert_eq!(remaining.expiries[0].countdown, "2m");
        let empty = at(last);
        let codex = &empty.providers[0];
        assert_eq!(codex.reset_credits.as_ref().unwrap().count, 0);
        assert_eq!(codex.lead.len(), 2);
        assert_eq!(codex.availability, Availability::Blocked);
    }

    #[test]
    fn undated_credits_do_not_promise_a_deadline_or_outlive_an_uncertain_reading() {
        let mut provider = codex_blocked();
        let first = now() + Duration::minutes(1);
        provider.reading.as_mut().unwrap().spare_resets = Some(SpareResets::new(2, vec![first]));
        let snapshot = Snapshot { revision: 1, providers: vec![provider] };
        let view = present(&snapshot, now(), bangkok());
        assert_eq!(view.providers[0].reset_credits.as_ref().unwrap().undated, 1);
        assert_eq!(present(&snapshot, first, bangkok()).providers[0].reset_credits, None);
        let mut provider = codex_blocked();
        provider.reading.as_mut().unwrap().spare_resets = Some(SpareResets::new(2, vec![]));
        let view = show(vec![provider.clone(), claude()]);
        assert_eq!(view.providers[0].reset_credits.as_ref().unwrap().undated, 2);
        assert_eq!(view.providers[0].lead.len(), 2);
        assert!(view.providers[1].reset_credits.is_none());
        provider.paused = true;
        assert!(show(vec![provider.clone()]).providers[0].reset_credits.is_none());
        provider.paused = false;
        provider.failure =
            Some(Failure { kind: FailureKind::TimedOut, detail: String::new(), at: now() });
        assert!(show(vec![provider.clone()]).providers[0].reset_credits.is_none());
        provider.failure = None;
        provider.reading.as_mut().unwrap().observed_at = now() - Duration::minutes(16);
        assert!(show(vec![provider]).providers[0].reset_credits.is_none());
    }

    #[test]
    fn one_set_of_limits_drives_every_layout() {
        let view = show(vec![claude(), antigravity()]);
        assert_eq!(view.providers[0].limits[0].label, "Weekly · All models");
        assert_eq!(view.providers[0].limits[1].label, "Weekly · Fable");
        let agy = &view.providers[1];
        assert_eq!(agy.limits.len(), 4);
        assert_eq!(agy.limits[2].countdown, None);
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
        assert!(!both.resets[0].restores);
        assert!(both.resets[1].restores);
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
        assert_eq!(
            view.tooltip,
            "Room Left · All limits reached\nNext reset · Codex in 58m\nLast back · Grok Tue 19:00"
        );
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
            "Room Left · 1 ready · 1 unknown\nSign in to Claude Code\nLast reading just now"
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
        assert_eq!(view.tooltip, "Room Left · Checking your apps…");
        assert_eq!(view.providers[0].status, "No reading yet");
    }

    #[test]
    fn all_ready() {
        let fine = |id| state(id, vec![window("weekly", Scope::Account, 20.0, Some(3 * DAY))], 120);
        let view =
            show(vec![fine(ProviderId::Claude), fine(ProviderId::Codex), fine(ProviderId::Grok)]);
        assert_eq!(view.headline, "All 3 ready");
        assert_eq!(view.subline, "Checked 2m ago");
        assert_eq!(view.tooltip, "Room Left · All 3 ready\nClaude · Codex · Grok\nChecked 2m ago");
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
    fn the_status_line_is_one_plain_line_that_never_overstates() {
        let mut grok = state(ProviderId::Grok, vec![window("weekly", Scope::Account, 91.0, Some(DAY))], 30);
        let view = show(vec![claude(), codex_blocked(), grok.clone(), antigravity()]);
        // Claude's account week, not its tighter Fable limit. Antigravity's best pool.
        assert_eq!(status_line(&view), "Claude 36% | Codex back 19:58 | Grok 9%! | Antigravity 100%");
        assert!(status_line(&view).is_ascii());
        // A nickname keeps the line in ASCII. An old reading is a question mark, not a number.
        grok.reading.as_mut().unwrap().observed_at = now() - Duration::minutes(16);
        let named = present_named(
            &Snapshot { revision: 1, providers: vec![grok_blocked(), grok] },
            now(),
            bangkok(),
            |_| "Grok · Work".to_string(),
        );
        assert_eq!(status_line(&named), "Grok/Work back Tue 19:00 | Grok/Work ?");
        let unknown_reset = show(vec![state(
            ProviderId::Codex,
            vec![window("weekly", Scope::Account, 100.0, None)],
            30,
        )]);
        assert_eq!(status_line(&unknown_reset), "Codex out");
        assert_eq!(status_line(&show(vec![])), "Room Left: no apps tracked");
    }

    #[test]
    fn severity_uses_the_unrounded_figure() {
        assert_eq!(Severity::of(30.4), Severity::Healthy);
        assert_eq!(Severity::of(30.0), Severity::Low);
        assert_eq!(Severity::of(10.2), Severity::Low);
        assert_eq!(Severity::of(10.0), Severity::Critical);
    }

    #[test]
    fn extra_limits_remain_selectable() {
        let view = show(vec![state(
            ProviderId::Claude,
            vec![
                window("session", Scope::Account, 10.0, Some(9_000)),
                window("weekly", Scope::Account, 64.0, Some(2 * DAY)),
                window("weekly:fable", fable(), 79.0, Some(2 * DAY)),
            ],
            30,
        )]);
        assert_eq!(view.providers[0].limits.len(), 3);
        assert_eq!(view.providers[0].limits[2].id, "weekly:fable");
    }

    #[test]
    fn a_passed_session_reset_cannot_claim_the_whole_app_is_ready() {
        let v = show(vec![state(
            ProviderId::Codex,
            vec![
                window("session", Scope::Account, 100.0, Some(-1)),
                window("weekly", Scope::Account, 60.0, Some(DAY)),
            ],
            30,
        )]);
        assert_eq!(v.providers[0].availability, Availability::Unknown);
        assert_eq!(v.providers[0].limits[0].countdown, None);
        assert_eq!(v.providers[0].limits[1].value, "40% left");
    }
}
