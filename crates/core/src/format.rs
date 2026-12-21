//! The small pieces of wording every sentence is built from: names, numbers,
//! countdowns and clock times. Sentences themselves are put together in `view`.

use chrono::{DateTime, Datelike, FixedOffset, Utc};

use crate::model::*;

/// A limit's name. `siblings` says whether the provider also reports narrower
/// limits beside an account-wide one, in which case that one is "All models".
pub fn limit_label(window: &LimitWindow, siblings: bool) -> String {
    let span = match window.kind {
        WindowKind::Session => "5-hour".to_string(),
        WindowKind::Weekly => "Weekly".to_string(),
        WindowKind::Monthly => "Monthly".to_string(),
        WindowKind::Other => match window.length_secs {
            Some(secs) if secs < 48 * 3600 => format!("{}-hour", (secs as f64 / 3600.0).round()),
            Some(secs) => format!("{}-day", (secs as f64 / 86_400.0).round()),
            None => "Limit".to_string(),
        },
    };
    match &window.scope {
        Scope::Account if window.kind == WindowKind::Session => "5-hour session".into(),
        Scope::Account if siblings => format!("{span} · All models"),
        Scope::Account => span,
        Scope::Model(name) => format!("{span} · {name}"),
        Scope::Pool(name) => format!("{name} · {span}"),
    }
}

pub fn failure_title(provider: ProviderId, kind: FailureKind) -> String {
    let cli = provider.cli();
    match kind {
        FailureKind::CliMissing => format!("{cli} not found"),
        FailureKind::SignedOut => format!("Sign in to {cli}"),
        FailureKind::TimedOut => format!("{cli} took too long to answer"),
        FailureKind::Unreadable => format!("Couldn't read {cli}'s usage report"),
        FailureKind::SpentTokens => format!("{} checks paused", provider.name()),
        FailureKind::Failed => format!("Couldn't check {}", provider.name()),
    }
}

pub fn failure_hint(provider: ProviderId, failure: &Failure) -> String {
    let cli = provider.cli();
    match failure.kind {
        FailureKind::CliMissing => format!("Install {cli} and sign in, then check again."),
        FailureKind::SignedOut if provider.key().is_some() => {
            "Open Settings → Accounts to sign in to this subscription.".into()
        }
        FailureKind::SignedOut => {
            format!("Run \"{}\" in a terminal, then check again.", provider.sign_in())
        }
        FailureKind::TimedOut => "The check timed out. Try again in a moment.".into(),
        FailureKind::SpentTokens => format!(
            "The last check used tokens, and reading usage should be free. Room Left has stopped checking {} on its own. Update {cli}, then check again.",
            provider.name()
        ),
        FailureKind::Unreadable | FailureKind::Failed if failure.detail.is_empty() => {
            "Try checking again in a moment.".into()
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

/// 60846 -> "60,846".
pub fn grouped(value: i64) -> String {
    let digits = value.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if value < 0 {
        out.insert(0, '-');
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn now() -> DateTime<Utc> {
        // A Saturday, 19:00 in Bangkok.
        "2026-12-12T12:00:00Z".parse().unwrap()
    }

    fn bangkok() -> FixedOffset {
        FixedOffset::east_opt(7 * 3600).unwrap()
    }

    fn window(kind: WindowKind, scope: Scope, length_secs: Option<i64>) -> LimitWindow {
        LimitWindow { id: "x".into(), kind, scope, used: 0.0, resets_at: None, length_secs }
    }

    #[test]
    fn limit_names() {
        let label = |kind, scope, siblings| limit_label(&window(kind, scope, None), siblings);
        assert_eq!(label(WindowKind::Session, Scope::Account, true), "5-hour session");
        assert_eq!(label(WindowKind::Weekly, Scope::Account, false), "Weekly");
        assert_eq!(label(WindowKind::Weekly, Scope::Account, true), "Weekly · All models");
        assert_eq!(label(WindowKind::Weekly, Scope::Model("Fable".into()), true), "Weekly · Fable");
        assert_eq!(label(WindowKind::Session, Scope::Pool("Gemini".into()), true), "Gemini · 5-hour");
        assert_eq!(label(WindowKind::Monthly, Scope::Account, false), "Monthly");
        let odd = window(WindowKind::Other, Scope::Account, Some(3 * 86_400));
        assert_eq!(limit_label(&odd, false), "3-day");
    }

    #[test]
    fn failures_name_the_app_and_the_fix() {
        let failure = |kind| Failure { kind, detail: String::new(), at: now() };
        assert_eq!(failure_title(ProviderId::Codex, FailureKind::CliMissing), "Codex CLI not found");
        assert_eq!(failure_title(ProviderId::Grok, FailureKind::SignedOut), "Sign in to Grok CLI");
        assert_eq!(
            failure_hint(ProviderId::Codex, &failure(FailureKind::SignedOut)),
            "Run \"codex login\" in a terminal, then check again."
        );
        assert_eq!(failure_title(ProviderId::Claude, FailureKind::SpentTokens), "Claude checks paused");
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
    fn grouping() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(60_846), "60,846");
        assert_eq!(grouped(1_234_567), "1,234,567");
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
        let monday: DateTime<Utc> = "2026-12-14T04:00:00Z".parse().unwrap();
        assert_eq!(clock(monday, now(), bangkok()), "Mon 11:00");
        let far: DateTime<Utc> = "2027-01-02T02:00:00Z".parse().unwrap();
        assert_eq!(clock(far, now(), bangkok()), "Jan 2 09:00");
    }
}
