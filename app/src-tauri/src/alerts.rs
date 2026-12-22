//! Local desktop notifications. The first confirmed reading of each quota sets a
//! silent baseline. A timer reaching zero is never evidence of a refill.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use roomleft_core::view::{Availability, LimitState, ProviderView, Severity, View};
use roomleft_core::ProviderId;
use tauri_plugin_notification::NotificationExt;

/// What the person asked to hear about. Reaching a limit and getting it back
/// are the two moments that change what you can do, so they are on unless
/// turned off. Warnings on the way down are opt-in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    Off,
    #[default]
    Limits,
    /// Also warn at this percentage left, and again when nearly out.
    Warn(u8),
}

impl Mode {
    pub fn of(off: bool, threshold: Option<u8>) -> Self {
        match (off, threshold) {
            (true, _) => Self::Off,
            (false, Some(threshold @ (10 | 20 | 30))) => Self::Warn(threshold),
            (false, _) => Self::Limits,
        }
    }
}

#[derive(Default)]
pub struct Alerts {
    mode: Mode,
    providers: HashMap<ProviderId, LastReading>,
}

#[derive(Default)]
struct LastReading {
    observed_at: Option<DateTime<Utc>>,
    /// Whether the last reading that could say so had the app blocked.
    blocked: bool,
    quotas: HashMap<String, Quota>,
}

struct Quota {
    level: Level,
    reset: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Normal,
    Low,
    Critical,
    Empty,
}

impl Quota {
    fn observe(&mut self, at: DateTime<Utc>, next: Self) -> Option<&'static str> {
        use Level::*;
        let event = match (self.level, next.level) {
            (Empty, Normal | Low | Critical) => Some("Quota refilled"),
            (Normal, Low) => Some("Low"),
            (Normal | Low, Critical) => Some("Nearly out"),
            // Even after a warning, the moment of stopping carries the time it ends.
            (Normal | Low | Critical, Empty) => Some("Limit reached"),
            _ => None,
        };
        // Don't repeat a warning if a provider revises the estimate upwards
        // and back down in the same window. A real refill rearms it.
        if next.level >= self.level || self.level == Empty || self.reset.is_none_or(|t| at >= t) {
            *self = next;
        }
        event
    }
}

impl Alerts {
    /// `returned` lists the notes handed back by this view (see `place`).
    pub fn update(
        &mut self,
        app: &tauri::AppHandle,
        view: &View,
        mode: Mode,
        returned: &[(ProviderId, String)],
    ) {
        if !cfg!(any(windows, target_os = "macos")) {
            return;
        }
        for (title, body) in self.changes(view, mode, returned) {
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }

    fn changes(
        &mut self,
        view: &View,
        mode: Mode,
        returned: &[(ProviderId, String)],
    ) -> Vec<(String, String)> {
        let mut messages = Vec::new();
        if self.mode != mode {
            self.providers.clear();
            self.mode = mode;
        }
        let warn_at = match mode {
            Mode::Off => return messages,
            Mode::Limits => None,
            Mode::Warn(threshold) => Some(f64::from(threshold)),
        };
        // A disabled provider must start over if the user enables it again.
        self.providers
            .retain(|id, _| view.providers.iter().any(|p| p.provider == *id));
        for provider in &view.providers {
            let mut message = self.observe(provider, warn_at);
            // A note left at the moment of stopping is a request to be told. It
            // is answered even when Room Left did not see the limit run out, and
            // it leads, because it is the line the person wrote for themselves.
            if let Some((_, note)) = returned.iter().find(|(id, _)| *id == provider.provider) {
                let (_, mut lines) = message.take().unwrap_or_default();
                lines.insert(0, format!("You were here: {note}"));
                message = Some((format!("{} is back", provider.name), lines));
            }
            if let Some((title, lines)) = message {
                messages.push((title, lines.join("\n")));
            }
        }
        messages
    }

    /// What one provider's newest reading changed, as a title and its lines.
    fn observe(
        &mut self,
        provider: &ProviderView,
        warn_at: Option<f64>,
    ) -> Option<(String, Vec<String>)> {
        let at = provider.observed_at?;
        if provider.paused || provider.failure.is_some() {
            return None;
        }
        let last = self.providers.entry(provider.provider).or_default();
        if last.observed_at.is_some_and(|seen| at <= seen) {
            return None;
        }
        let first = last.observed_at.is_none();
        last.observed_at = Some(at);
        last.quotas
            .retain(|id, _| provider.limits.iter().any(|limit| limit.id == *id));

        // One notification per provider, even when several limits change.
        let mut lines = Vec::new();
        let mut reset = None;
        for limit in &provider.limits {
            let Some(left) = limit.left.filter(|_| limit.state == LimitState::Live) else {
                continue;
            };
            // Nearly out is the same 10% the interface marks, not a second threshold.
            let level = if limit.reached {
                Level::Empty
            } else if warn_at.is_some() && Severity::of(left) == Severity::Critical {
                Level::Critical
            } else if warn_at.is_some_and(|threshold| left <= threshold) {
                Level::Low
            } else {
                Level::Normal
            };
            let next = Quota {
                level,
                reset: limit.resets_at,
            };
            let Some(previous) = last.quotas.get_mut(&limit.id) else {
                last.quotas.insert(limit.id.clone(), next);
                continue;
            };
            if let Some(event) = previous.observe(at, next) {
                if !limit.reached && limit.resets_at.is_some() {
                    reset = Some(&limit.reset);
                }
                let detail = if limit.reached && limit.resets_at.is_some() {
                    limit.reset.clone()
                } else {
                    format!("{event} · {}", limit.value)
                };
                lines.push(format!("{} · {detail}", limit.label));
            }
        }

        // The headline is about the app, and only when the app itself changed:
        // a model limit refilling must not claim that the app is back.
        let was_blocked = last.blocked;
        let usable = matches!(
            provider.availability,
            Availability::Ready | Availability::Partial
        );
        let blocked = provider.availability == Availability::Blocked;
        if blocked || usable {
            last.blocked = blocked;
        }
        if lines.is_empty() {
            return None;
        }
        let title = if blocked && !was_blocked && !first {
            if let Some(advice) = provider.lead.get(2) {
                lines.push(advice.clone());
            }
            match &provider.back_at {
                Some(when) => format!("{} is out until {when}", provider.name),
                None => format!("{} is out", provider.name),
            }
        } else if usable && was_blocked {
            format!("{} is back", provider.name)
        } else {
            format!("{} · Quota update", provider.name)
        };
        if let (1, Some(reset)) = (lines.len(), reset) {
            lines.push(reset.clone());
        }
        Some((title, lines))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Offset, TimeZone};
    use roomleft_core::view::present;
    use roomleft_core::{
        Failure, FailureKind, LimitWindow, ProviderState, Reading, Scope, Snapshot, WindowKind,
    };

    fn sample(minute: i64, left: f64) -> Snapshot {
        let start = Utc.with_ymd_and_hms(2026, 2, 2, 8, 0, 0).unwrap();
        let mut provider = ProviderState::new(ProviderId::Codex);
        let window = LimitWindow {
            id: "weekly".into(),
            kind: WindowKind::Weekly,
            scope: Scope::Account,
            used: 100.0 - left,
            resets_at: Some(start + Duration::minutes(60 + minute / 60 * 60)),
            length_secs: Some(604800),
        };
        provider.reading = Some(Reading::new(
            start + Duration::minutes(minute),
            vec![window],
        ));
        Snapshot {
            revision: 1,
            providers: vec![provider],
        }
    }

    fn view(sample: &Snapshot) -> View {
        let now = sample.providers[0].reading.as_ref().unwrap().observed_at;
        present(sample, now, Utc.fix())
    }

    #[test]
    fn warns_once_per_level_without_replaying_old_readings() {
        let mut alerts = Alerts::default();
        let mut check =
            |minute, left| alerts.changes(&view(&sample(minute, left)), Mode::Warn(20), &[]);
        assert!(check(0, 20.1).is_empty());
        assert!(check(1, 20.0)[0].1.contains("Low · 20% left"));
        assert!(check(1, 20.0).is_empty());
        assert!(check(2, 21.0).is_empty());
        assert!(check(3, 18.0).is_empty());
        // Nearly out is the 10% the interface marks. It is said once.
        let nearly = check(4, 9.0);
        assert!(nearly[0].1.contains("Nearly out · 9% left"));
        assert_eq!(nearly[0].0, "Codex · Quota update");
        assert!(check(3, 18.0).is_empty());
        assert!(check(5, 5.0).is_empty());
        // A warning does not replace the moment of stopping, which names when it ends.
        let out = check(6, 0.0);
        assert_eq!(out[0].0, "Codex is out until 09:00");
        assert!(out[0].1.contains("Weekly · Limit reached"));
        assert!(check(7, 0.0).is_empty());
        let back = check(8, 94.0);
        assert_eq!(back[0].0, "Codex is back");
        assert!(back[0].1.contains("Quota refilled"));
        assert!(check(9, 19.0)[0].1.contains("Low"));
    }

    #[test]
    fn reaching_a_limit_and_getting_it_back_are_said_by_default() {
        assert_eq!(Mode::of(false, None), Mode::default());
        assert_eq!(Mode::of(false, Some(20)), Mode::Warn(20));
        assert_eq!(Mode::of(false, Some(99)), Mode::Limits);
        assert_eq!(Mode::of(true, Some(20)), Mode::Off);
        let mut alerts = Alerts::default();
        let mut check =
            |minute, left| alerts.changes(&view(&sample(minute, left)), Mode::Limits, &[]);
        // The first reading is a silent baseline, and the way down is quiet.
        for (minute, left) in [(0, 40.0), (1, 12.0), (2, 4.0)] {
            assert!(check(minute, left).is_empty());
        }
        assert_eq!(check(3, 0.0)[0].0, "Codex is out until 09:00");
        assert!(check(4, 0.0).is_empty());
        assert_eq!(check(5, 100.0)[0].0, "Codex is back");
        let mut silent = Alerts::default();
        for (minute, left) in [(0, 40.0), (1, 0.0), (2, 100.0)] {
            assert!(silent
                .changes(&view(&sample(minute, left)), Mode::Off, &[])
                .is_empty());
        }
        // An app that was already out when Room Left started is not announced.
        let mut late = Alerts::default();
        assert!(late
            .changes(&view(&sample(0, 0.0)), Mode::Limits, &[])
            .is_empty());
        assert_eq!(
            late.changes(&view(&sample(1, 60.0)), Mode::Limits, &[])[0].0,
            "Codex is back"
        );
    }

    #[test]
    fn a_note_left_at_the_stop_leads_the_toast_that_ends_it() {
        let note = [(ProviderId::Codex, "step 3 of the migration".to_string())];
        let mut alerts = Alerts::default();
        assert!(alerts
            .changes(&view(&sample(0, 40.0)), Mode::Limits, &[])
            .is_empty());
        let out = alerts.changes(&view(&sample(1, 0.0)), Mode::Limits, &[]);
        assert_eq!(out[0].0, "Codex is out until 09:00");
        let back = alerts.changes(&view(&sample(2, 90.0)), Mode::Limits, &note);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].0, "Codex is back");
        assert!(back[0]
            .1
            .starts_with("You were here: step 3 of the migration\n"));
        assert!(back[0].1.contains("Quota refilled"));
        // Room Left was not running when the limit ran out. The first reading is
        // a silent baseline, and the note is still handed back.
        let mut late = Alerts::default();
        let first = late.changes(&view(&sample(0, 90.0)), Mode::Limits, &note);
        let expected = (
            "Codex is back".to_string(),
            "You were here: step 3 of the migration".to_string(),
        );
        assert_eq!(first, [expected]);
        // Alerts that are switched off stay off.
        assert!(Alerts::default()
            .changes(&view(&sample(0, 90.0)), Mode::Off, &note)
            .is_empty());
    }

    #[test]
    fn waits_for_confirmation_through_expiry_staleness_and_errors() {
        let mut alerts = Alerts::default();
        let mut check = |v: &View| alerts.changes(v, Mode::Warn(10), &[]);
        assert!(check(&view(&sample(1, 0.0))).is_empty());
        let data = sample(2, 90.0);
        let at = view(&data).now;
        for minutes in [20, 60] {
            let v = present(&data, at + Duration::minutes(minutes), Utc.fix());
            assert!(check(&v).is_empty());
        }
        let mut paused = sample(63, 90.0);
        paused.providers[0].paused = true;
        assert!(check(&view(&paused)).is_empty());
        let mut failed = sample(64, 90.0);
        failed.providers[0].failure = Some(Failure {
            kind: FailureKind::TimedOut,
            detail: String::new(),
            at,
        });
        assert!(check(&view(&failed)).is_empty());
        let back = check(&view(&sample(65, 80.0)));
        assert!(back[0].1.contains("Quota refilled"));
        assert_eq!(
            back[0].0, "Codex is back",
            "stale and expired readings never cleared the block"
        );
        assert!(check(&view(&sample(66, 80.0))).is_empty());
    }

    #[test]
    fn toggles_and_threshold_changes_rebaseline_silently() {
        let mut alerts = Alerts::default();
        assert!(alerts
            .changes(&view(&sample(0, 90.0)), Mode::Warn(10), &[])
            .is_empty());
        assert!(alerts
            .changes(&view(&sample(1, 25.0)), Mode::Warn(30), &[])
            .is_empty());
        assert!(alerts
            .changes(&view(&sample(2, 2.0)), Mode::Off, &[])
            .is_empty());
        assert!(alerts
            .changes(&view(&sample(3, 0.0)), Mode::Limits, &[])
            .is_empty());
        assert!(alerts
            .changes(&view(&sample(4, 0.0)), Mode::Warn(30), &[])
            .is_empty());
        let mut disabled = view(&sample(5, 0.0));
        disabled.providers.clear();
        assert!(alerts.changes(&disabled, Mode::Warn(30), &[]).is_empty());
        assert!(alerts
            .changes(&view(&sample(6, 90.0)), Mode::Warn(30), &[])
            .is_empty());
        assert!(
            alerts.changes(&view(&sample(7, 29.0)), Mode::Warn(30), &[])[0]
                .1
                .contains("Low")
        );
    }

    #[test]
    fn independent_quotas_share_one_toast_and_do_not_claim_app_access() {
        let mut alerts = Alerts::default();
        let mut check = |minute, left, model_left| {
            let mut data = sample(minute, left);
            let windows = &mut data.providers[0].reading.as_mut().unwrap().windows;
            windows.push(LimitWindow {
                id: "weekly:model".into(),
                scope: Scope::Model("Model".into()),
                used: 100.0 - model_left,
                ..windows[0].clone()
            });
            alerts.changes(&view(&data), Mode::Warn(20), &[])
        };
        assert!(check(0, 40.0, 30.0).is_empty());
        let messages = check(1, 20.0, 0.0);
        assert_eq!(messages.len(), 1);
        assert!(messages[0].1.contains("Low · 20% left"));
        assert!(messages[0].1.contains("Model · Limit reached"));
        // One model running out leaves the app usable, so the headline stays neutral.
        assert_eq!(messages[0].0, "Codex · Quota update");
        let messages = check(2, 0.0, 100.0);
        assert!(messages[0].1.contains("Model · Quota refilled"));
        assert!(!messages[0].0.contains("ready") && !messages[0].0.contains("back"));
        assert!(messages[0].0.starts_with("Codex is out until"));
        // The model coming back while the account is still out must not say the app is back.
        assert!(check(3, 0.0, 0.0)[0].1.contains("Model · Limit reached"));
        let messages = check(4, 0.0, 80.0);
        assert_eq!(messages[0].0, "Codex · Quota update");
    }
}
