//! Wording shared by every surface, and the strings the tray tooltip needs.
//! The flyout formats its own clock times and countdowns so they follow the
//! system locale and keep ticking between readings.

use chrono::{DateTime, Datelike, FixedOffset, Utc};

use crate::model::*;
use crate::view::{LimitState, ProviderStatus, SummaryKind, View};

pub fn limit_label(kind: WindowKind, scope: &Scope, has_model_limits: bool) -> String {
    match (kind, scope) {
        (WindowKind::Session, Scope::Account) => "5-hour session".into(),
        (WindowKind::Session, Scope::Model(model)) => format!("5-hour session · {model}"),
        (WindowKind::Weekly, Scope::Account) if has_model_limits => "Weekly · All models".into(),
        (WindowKind::Weekly, Scope::Account) => "Weekly".into(),
        (WindowKind::Weekly, Scope::Model(model)) => format!("Weekly · {model}"),
    }
}

pub fn failure_title(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::CliMissing => "Claude Code not found",
        FailureKind::SignedOut => "Sign in to Claude Code",
        FailureKind::TimedOut => "Claude Code took too long to answer",
        FailureKind::Unreadable => "Couldn't read Claude Code's usage report",
        FailureKind::SpentTokens => "Checks paused",
        FailureKind::Failed => "Couldn't check Claude usage",
    }
}

pub fn failure_hint(failure: &Failure) -> String {
    match failure.kind {
        FailureKind::CliMissing => {
            "Install Claude Code and sign in, then check again.".into()
        }
        FailureKind::SignedOut => {
            "Run \"claude auth login\" in a terminal, then check again.".into()
        }
        FailureKind::TimedOut => "Sisa tries again on its next check.".into(),
        FailureKind::SpentTokens => {
            "The last check used tokens, and reading usage should be free. Sisa has stopped checking on its own. Update Claude Code, then check again."
                .into()
        }
        FailureKind::Unreadable | FailureKind::Failed if failure.detail.is_empty() => {
            "Sisa tries again on its next check.".into()
        }
        FailureKind::Unreadable | FailureKind::Failed => failure.detail.clone(),
    }
}

/// Whole percent left, rounded down so it never overstates. "<1" for a sliver.
pub fn percent(left: f64) -> String {
    if left <= 0.0 {
        "0".into()
    } else if left < 1.0 {
        "<1".into()
    } else {
        format!("{}", left.floor() as i64)
    }
}

/// "1d 14h", "2h 08m", "12m", "<1m".
pub fn countdown(secs: i64) -> String {
    if secs < 60 {
        return "<1m".into();
    }
    let minutes = secs / 60;
    let (days, hours, mins) = (minutes / 1440, (minutes % 1440) / 60, minutes % 60);
    if days > 0 {
        if hours > 0 { format!("{days}d {hours}h") } else { format!("{days}d") }
    } else if hours > 0 {
        format!("{hours}h {mins:02}m")
    } else {
        format!("{mins}m")
    }
}

/// "just now", "4m ago", "2h ago", "3d ago".
pub fn age(secs: i64) -> String {
    if secs < 60 {
        "just now".into()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
    }
}

/// "16:30" today, "Mon 11:00" within a week, "Dec 14 11:00" beyond.
pub fn clock(at: DateTime<Utc>, now: DateTime<Utc>, offset: FixedOffset) -> String {
    let (at, now) = (at.with_timezone(&offset), now.with_timezone(&offset));
    let days = (at.date_naive() - now.date_naive()).num_days();
    if days == 0 {
        at.format("%H:%M").to_string()
    } else if (1..7).contains(&days) {
        at.format("%a %H:%M").to_string()
    } else {
        format!("{} {} {}", at.format("%b"), at.day(), at.format("%H:%M"))
    }
}

/// "Resets Mon 11:00 · in 1d 14h".
pub fn reset_line(at: DateTime<Utc>, now: DateTime<Utc>, offset: FixedOffset) -> String {
    format!("Resets {} · in {}", clock(at, now, offset), countdown((at - now).num_seconds()))
}

/// The tray tooltip. Windows cuts a tooltip at 127 characters, so this stays short.
pub fn tooltip(view: &View, offset: FixedOffset) -> String {
    let now = view.now;
    let provider = view
        .summary
        .provider
        .and_then(|id| view.providers.iter().find(|p| p.provider == id));
    let name = provider.map(|p| p.name.as_str()).unwrap_or("Sisa");
    let limit = view.summary.limit.as_deref().unwrap_or("");

    let mut lines: Vec<String> = Vec::new();
    match view.summary.kind {
        SummaryKind::Waiting => lines.push("Sisa · Checking Claude…".into()),
        SummaryKind::Blocked => {
            lines.push(format!("{name} · {limit} limit reached"));
            match view.summary.resets_at {
                Some(at) => lines.push(reset_line(at, now, offset)),
                None => lines.push("Reset time unavailable".into()),
            }
        }
        SummaryKind::Lowest => {
            let left = view.summary.left.unwrap_or(0.0);
            lines.push(format!("{name} · {limit} · {}% left", percent(left)));
            if let Some(at) = view.summary.resets_at {
                lines.push(reset_line(at, now, offset));
            }
        }
        SummaryKind::Attention => {
            let Some(p) = provider else { return "Sisa".into() };
            match &p.failure {
                Some(failure) => lines.push(format!("{name} · {}", failure.title)),
                None if p.limits.iter().all(|l| l.state == LimitState::Expired) => {
                    lines.push(format!("{name} · Waiting for a new reading"))
                }
                None => lines.push(format!("{name} · No current reading")),
            }
        }
    }
    if let Some(p) = provider {
        if let Some(at) = p.observed_at {
            let age = age((now - at).num_seconds());
            lines.push(if p.status == ProviderStatus::Live {
                format!("Updated {age}")
            } else {
                format!("Last reading {age}")
            });
        }
    }
    let mut text = lines.join("\n");
    if text.chars().count() > 127 {
        text = text.chars().take(126).collect::<String>() + "…";
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::present;
    use chrono::Duration;

    fn now() -> DateTime<Utc> {
        // A Saturday, 19:00 in Bangkok.
        "2026-12-12T12:00:00Z".parse().unwrap()
    }

    fn bangkok() -> FixedOffset {
        FixedOffset::east_opt(7 * 3600).unwrap()
    }

    #[test]
    fn percent_never_overstates() {
        assert_eq!(percent(38.9), "38");
        assert_eq!(percent(1.0), "1");
        assert_eq!(percent(0.4), "<1");
        assert_eq!(percent(0.0), "0");
        assert_eq!(percent(100.0), "100");
    }

    #[test]
    fn countdowns() {
        assert_eq!(countdown(30), "<1m");
        assert_eq!(countdown(12 * 60), "12m");
        assert_eq!(countdown(2 * 3600 + 8 * 60), "2h 08m");
        assert_eq!(countdown(38 * 3600 + 20 * 60), "1d 14h");
        assert_eq!(countdown(48 * 3600), "2d");
    }

    #[test]
    fn ages() {
        assert_eq!(age(5), "just now");
        assert_eq!(age(125), "2m ago");
        assert_eq!(age(2 * 3600 + 5), "2h ago");
        assert_eq!(age(3 * 86_400), "3d ago");
    }

    #[test]
    fn clock_names_the_day_only_when_it_is_not_today() {
        assert_eq!(clock(now() + Duration::hours(2), now(), bangkok()), "21:00");
        // Monday 11:00 Bangkok.
        let monday: DateTime<Utc> = "2026-12-14T04:00:00Z".parse().unwrap();
        assert_eq!(clock(monday, now(), bangkok()), "Mon 11:00");
        let far: DateTime<Utc> = "2027-01-02T02:00:00Z".parse().unwrap();
        assert_eq!(clock(far, now(), bangkok()), "Jan 2 09:00");
    }

    #[test]
    fn tooltip_for_a_live_reading() {
        let fixture = include_str!("../tests/fixtures/claude-usage-2.1.346.json");
        let read_at = now() - Duration::minutes(2);
        let reading = crate::claude::read(fixture, "", read_at, bangkok()).unwrap();
        let mut snapshot = Snapshot::default();
        snapshot.providers[0].reading = Some(reading);
        let text = tooltip(&present(&snapshot, now()), bangkok());
        assert_eq!(
            text,
            "Claude · Weekly · Fable · 23% left\nResets Mon 11:00 · in 1d 16h\nUpdated 2m ago"
        );
        assert!(text.chars().count() <= 127);
    }

    #[test]
    fn tooltip_before_the_first_reading() {
        assert_eq!(tooltip(&present(&Snapshot::default(), now()), bangkok()), "Sisa · Checking Claude…");
    }
}
