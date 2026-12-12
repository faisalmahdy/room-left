//! Decides what may be shown for a snapshot at a given moment.
//!
//! One rule above the others: never show a confident number that is not true.
//! A reading whose check failed, or that has aged out, is stale and says so.
//! A number whose reset time has passed is hidden, because the allowance it
//! described no longer exists.

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::format;
use crate::model::*;
use crate::pace::{pace, Pace};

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
    pub severity: Option<Severity>,
    /// Nothing left, by a live reading.
    pub reached: bool,
    pub resets_at: Option<DateTime<Utc>>,
    pub pace: Option<Pace>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderStatus {
    /// Never read, and nothing has failed yet.
    Pending,
    Live,
    /// There is a reading, but it is old or the latest check failed.
    Stale,
    /// No reading at all, and the latest check failed.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FailureView {
    pub kind: FailureKind,
    pub title: String,
    pub hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProviderView {
    pub provider: ProviderId,
    pub name: String,
    pub plan: Option<String>,
    pub status: ProviderStatus,
    pub checking: bool,
    pub paused: bool,
    pub observed_at: Option<DateTime<Utc>>,
    pub failure: Option<FailureView>,
    pub limits: Vec<LimitView>,
    /// An account-wide limit is exhausted, so nothing can be used until it resets.
    pub blocked: bool,
    /// When the block lifts. `None` while blocked means the reset time is unknown.
    pub blocked_until: Option<DateTime<Utc>>,
    pub activity: Vec<ActivityPeriod>,
    pub activity_note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryKind {
    /// Nothing has been read yet.
    Waiting,
    /// An account-wide limit is exhausted.
    Blocked,
    /// The lowest remaining figure among live limits.
    Lowest,
    /// No trustworthy reading: something needs a look.
    Attention,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub kind: SummaryKind,
    pub provider: Option<ProviderId>,
    pub limit: Option<String>,
    pub left: Option<f64>,
    pub severity: Option<Severity>,
    pub resets_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrayState {
    Loading,
    Level,
    /// Nothing left.
    Empty,
    Stale,
    Attention,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Tray {
    pub state: TrayState,
    pub left: Option<f64>,
    pub severity: Option<Severity>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub now: DateTime<Utc>,
    pub revision: u64,
    pub summary: Summary,
    pub tray: Tray,
    pub providers: Vec<ProviderView>,
}

pub fn present(snapshot: &Snapshot, now: DateTime<Utc>) -> View {
    let providers: Vec<ProviderView> =
        snapshot.providers.iter().map(|state| provider_view(state, now)).collect();
    let summary = summarise(&providers);
    let tray = tray(&summary, &providers);
    View { now, revision: snapshot.revision, summary, tray, providers }
}

fn provider_view(state: &ProviderState, now: DateTime<Utc>) -> ProviderView {
    let reading = state.reading.as_ref();
    let aged =
        reading.is_some_and(|r| (now - r.observed_at).num_seconds() > STALE_AFTER_SECS);
    let stale = state.failure.is_some() || aged;
    let status = match (reading, &state.failure) {
        (None, None) => ProviderStatus::Pending,
        (None, Some(_)) => ProviderStatus::Failed,
        (Some(_), _) if stale => ProviderStatus::Stale,
        (Some(_), _) => ProviderStatus::Live,
    };

    let windows = reading.map(|r| r.windows.as_slice()).unwrap_or(&[]);
    let has_model_limits = windows.iter().any(|w| matches!(w.scope, Scope::Model(_)));
    let limits: Vec<LimitView> =
        windows.iter().map(|w| limit_view(w, stale, has_model_limits, now)).collect();

    // Blocked: a live, account-wide limit with nothing left. It lifts at the
    // latest such reset; if one of them has no known reset, neither does the block.
    let blocking: Vec<&LimitView> = limits
        .iter()
        .filter(|l| l.reached && l.scope == Scope::Account && l.state == LimitState::Live)
        .collect();
    let blocked = !blocking.is_empty();
    let blocked_until = if blocking.iter().all(|l| l.resets_at.is_some()) {
        blocking.iter().filter_map(|l| l.resets_at).max()
    } else {
        None
    };

    ProviderView {
        provider: state.provider,
        name: state.provider.name().to_string(),
        plan: reading.and_then(|r| r.plan.clone()),
        status,
        checking: state.checking,
        paused: state.paused,
        observed_at: reading.map(|r| r.observed_at),
        failure: state.failure.as_ref().map(|f| FailureView {
            kind: f.kind,
            title: format::failure_title(f.kind).to_string(),
            hint: format::failure_hint(f),
        }),
        limits,
        blocked,
        blocked_until,
        activity: reading.map(|r| r.activity.clone()).unwrap_or_default(),
        activity_note: reading.and_then(|r| r.activity_note.clone()),
    }
}

fn limit_view(
    window: &LimitWindow,
    stale: bool,
    has_model_limits: bool,
    now: DateTime<Utc>,
) -> LimitView {
    let expired = window.resets_at.is_some_and(|at| at <= now);
    let state = if expired {
        LimitState::Expired
    } else if stale {
        LimitState::Stale
    } else {
        LimitState::Live
    };
    let left = (!expired).then(|| (100.0 - window.used).clamp(0.0, 100.0));
    let live = state == LimitState::Live;
    LimitView {
        id: window.id.clone(),
        label: format::limit_label(window.kind, &window.scope, has_model_limits),
        kind: window.kind,
        scope: window.scope.clone(),
        state,
        left,
        // Colour means "low", and only a live reading can say that.
        severity: left.filter(|_| live).map(Severity::of),
        reached: live && left.is_some_and(|l| l <= 0.0),
        resets_at: window.resets_at,
        pace: match (live, window.resets_at, window.length_secs) {
            (true, Some(at), Some(length)) => pace(window.used, at, length, now),
            _ => None,
        },
    }
}

/// What the header and the tray lead with, in priority order: a block, then the
/// lowest live figure, then whatever needs attention.
fn summarise(providers: &[ProviderView]) -> Summary {
    if let Some(p) = providers.iter().find(|p| p.blocked) {
        let limit = p
            .limits
            .iter()
            .filter(|l| l.reached && l.scope == Scope::Account && l.state == LimitState::Live)
            .max_by_key(|l| l.resets_at);
        return Summary {
            kind: SummaryKind::Blocked,
            provider: Some(p.provider),
            limit: limit.map(|l| l.label.clone()),
            left: Some(0.0),
            severity: Some(Severity::Critical),
            resets_at: p.blocked_until,
        };
    }

    let lowest = providers
        .iter()
        .flat_map(|p| p.limits.iter().map(move |l| (p, l)))
        .filter(|(_, l)| l.state == LimitState::Live)
        .filter_map(|(p, l)| l.left.map(|left| (p, l, left)))
        .min_by(|a, b| a.2.total_cmp(&b.2));
    if let Some((p, l, left)) = lowest {
        return Summary {
            kind: SummaryKind::Lowest,
            provider: Some(p.provider),
            limit: Some(l.label.clone()),
            left: Some(left),
            severity: l.severity,
            resets_at: l.resets_at,
        };
    }

    let troubled = providers.iter().find(|p| p.status != ProviderStatus::Pending);
    Summary {
        kind: if troubled.is_some() { SummaryKind::Attention } else { SummaryKind::Waiting },
        provider: troubled.map(|p| p.provider),
        limit: None,
        left: None,
        severity: None,
        resets_at: None,
    }
}

fn tray(summary: &Summary, providers: &[ProviderView]) -> Tray {
    let state = match summary.kind {
        SummaryKind::Waiting => TrayState::Loading,
        SummaryKind::Blocked => TrayState::Empty,
        SummaryKind::Lowest if summary.left.is_some_and(|l| l <= 0.0) => TrayState::Empty,
        SummaryKind::Lowest => TrayState::Level,
        // An old number is still better than a bare warning, but it is drawn as old.
        SummaryKind::Attention
            if providers.iter().any(|p| p.limits.iter().any(|l| l.state == LimitState::Stale)) =>
        {
            TrayState::Stale
        }
        SummaryKind::Attention => TrayState::Attention,
    };
    Tray { state, left: summary.left, severity: summary.severity }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn now() -> DateTime<Utc> {
        "2026-12-12T12:00:00Z".parse().unwrap()
    }

    fn window(id: &str, scope: Scope, used: f64, resets_in: Option<i64>) -> LimitWindow {
        LimitWindow {
            id: id.into(),
            kind: if id == "session" { WindowKind::Session } else { WindowKind::Weekly },
            scope,
            used,
            resets_at: resets_in.map(|s| now() + Duration::seconds(s)),
            length_secs: Some(if id == "session" { 18_000 } else { 604_800 }),
        }
    }

    fn snapshot(windows: Vec<LimitWindow>, age_secs: i64) -> Snapshot {
        let reading = Reading {
            observed_at: now() - Duration::seconds(age_secs),
            plan: None,
            windows,
            activity: vec![],
            activity_note: None,
        };
        Snapshot {
            revision: 1,
            providers: vec![ProviderState {
                provider: ProviderId::Claude,
                reading: Some(reading),
                failure: None,
                checking: false,
                paused: false,
            }],
        }
    }

    fn fable() -> Scope {
        Scope::Model("Fable".into())
    }

    #[test]
    fn a_fresh_reading_leads_with_the_lowest_limit() {
        let view = present(
            &snapshot(
                vec![
                    window("weekly", Scope::Account, 62.0, Some(140_000)),
                    window("weekly:fable", fable(), 77.0, Some(140_000)),
                ],
                60,
            ),
            now(),
        );
        let claude = &view.providers[0];
        assert_eq!(claude.status, ProviderStatus::Live);
        assert_eq!(claude.limits[0].label, "Weekly · All models");
        assert_eq!(claude.limits[0].left, Some(38.0));
        assert_eq!(claude.limits[0].severity, Some(Severity::Healthy));
        assert_eq!(claude.limits[1].label, "Weekly · Fable");
        assert_eq!(claude.limits[1].severity, Some(Severity::Low));
        assert!(claude.limits[0].pace.is_some());
        assert!(!claude.blocked);

        assert_eq!(view.summary.kind, SummaryKind::Lowest);
        assert_eq!(view.summary.limit.as_deref(), Some("Weekly · Fable"));
        assert_eq!(view.summary.left, Some(23.0));
        assert_eq!(view.tray.state, TrayState::Level);
        assert_eq!(view.tray.severity, Some(Severity::Low));
    }

    #[test]
    fn a_lone_weekly_limit_is_just_weekly() {
        let view = present(&snapshot(vec![window("weekly", Scope::Account, 5.0, None)], 0), now());
        assert_eq!(view.providers[0].limits[0].label, "Weekly");
        assert_eq!(view.providers[0].limits[0].pace, None);
    }

    #[test]
    fn severity_uses_the_unrounded_figure() {
        assert_eq!(Severity::of(30.4), Severity::Healthy);
        assert_eq!(Severity::of(30.0), Severity::Low);
        assert_eq!(Severity::of(10.2), Severity::Low);
        assert_eq!(Severity::of(10.0), Severity::Critical);
        assert_eq!(Severity::of(0.0), Severity::Critical);
    }

    #[test]
    fn an_exhausted_account_limit_blocks_until_its_reset() {
        let view = present(
            &snapshot(
                vec![
                    window("session", Scope::Account, 100.0, Some(3_500)),
                    window("weekly", Scope::Account, 31.0, Some(500_000)),
                ],
                30,
            ),
            now(),
        );
        let claude = &view.providers[0];
        assert!(claude.blocked);
        assert_eq!(claude.blocked_until, Some(now() + Duration::seconds(3_500)));
        assert_eq!(view.summary.kind, SummaryKind::Blocked);
        assert_eq!(view.summary.limit.as_deref(), Some("5-hour session"));
        assert_eq!(view.tray.state, TrayState::Empty);
    }

    #[test]
    fn an_exhausted_model_limit_does_not_block_the_account() {
        let view = present(
            &snapshot(
                vec![
                    window("weekly", Scope::Account, 40.0, Some(100_000)),
                    window("weekly:fable", fable(), 100.0, Some(100_000)),
                ],
                30,
            ),
            now(),
        );
        assert!(!view.providers[0].blocked);
        assert!(view.providers[0].limits[1].reached);
        assert_eq!(view.summary.kind, SummaryKind::Lowest);
        assert_eq!(view.tray.state, TrayState::Empty);
    }

    #[test]
    fn a_block_with_an_unknown_reset_has_no_end_time() {
        let view = present(
            &snapshot(
                vec![
                    window("session", Scope::Account, 100.0, Some(3_500)),
                    window("weekly", Scope::Account, 100.0, None),
                ],
                30,
            ),
            now(),
        );
        assert!(view.providers[0].blocked);
        assert_eq!(view.providers[0].blocked_until, None);
    }

    #[test]
    fn a_number_past_its_reset_is_hidden() {
        // Read a minute before the reset, looked at a minute after: the PC may be
        // off, the phone may be offline, and the old figure must still not show.
        let mut snap = snapshot(vec![window("session", Scope::Account, 96.0, Some(-60))], 120);
        let view = present(&snap, now());
        let limit = &view.providers[0].limits[0];
        assert_eq!(limit.state, LimitState::Expired);
        assert_eq!(limit.left, None);
        assert_eq!(limit.severity, None);
        assert!(!limit.reached);
        assert_eq!(view.summary.kind, SummaryKind::Attention);
        assert_eq!(view.tray.state, TrayState::Attention);

        // An exhausted limit stops blocking the moment its reset passes.
        snap.providers[0].reading.as_mut().unwrap().windows[0].used = 100.0;
        assert!(!present(&snap, now()).providers[0].blocked);
    }

    #[test]
    fn an_old_reading_is_stale_and_carries_no_colour() {
        let view = present(
            &snapshot(vec![window("weekly", Scope::Account, 95.0, Some(100_000))], 16 * 60),
            now(),
        );
        let claude = &view.providers[0];
        assert_eq!(claude.status, ProviderStatus::Stale);
        assert_eq!(claude.limits[0].state, LimitState::Stale);
        assert_eq!(claude.limits[0].left, Some(5.0));
        assert_eq!(claude.limits[0].severity, None);
        assert_eq!(claude.limits[0].pace, None);
        assert_eq!(view.summary.kind, SummaryKind::Attention);
        assert_eq!(view.tray.state, TrayState::Stale);
    }

    #[test]
    fn a_failed_check_makes_the_last_reading_stale_at_once() {
        let mut snap = snapshot(vec![window("weekly", Scope::Account, 20.0, Some(100_000))], 30);
        snap.providers[0].failure =
            Some(Failure { kind: FailureKind::TimedOut, detail: String::new(), at: now() });
        let view = present(&snap, now());
        assert_eq!(view.providers[0].status, ProviderStatus::Stale);
        assert_eq!(view.providers[0].limits[0].state, LimitState::Stale);
        assert!(view.providers[0].failure.is_some());
    }

    #[test]
    fn nothing_read_yet() {
        let view = present(&Snapshot::default(), now());
        assert_eq!(view.providers[0].status, ProviderStatus::Pending);
        assert_eq!(view.summary.kind, SummaryKind::Waiting);
        assert_eq!(view.tray.state, TrayState::Loading);
    }

    #[test]
    fn a_failure_with_no_reading_needs_attention() {
        let mut snap = Snapshot::default();
        snap.providers[0].failure =
            Some(Failure { kind: FailureKind::SignedOut, detail: String::new(), at: now() });
        let view = present(&snap, now());
        assert_eq!(view.providers[0].status, ProviderStatus::Failed);
        assert_eq!(view.providers[0].failure.as_ref().unwrap().title, "Sign in to Claude Code");
        assert_eq!(view.summary.kind, SummaryKind::Attention);
        assert_eq!(view.tray.state, TrayState::Attention);
    }
}
