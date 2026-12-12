//! Local Windows toasts. The first confirmed reading of each quota sets a
//! silent baseline. A timer reaching zero is never evidence of a refill.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use roomleft_core::view::{LimitState, View};
use roomleft_core::ProviderId;
use tauri_plugin_notification::NotificationExt;

#[derive(Default)]
pub struct Alerts {
    threshold: Option<u8>,
    providers: HashMap<ProviderId, LastReading>,
}

#[derive(Default)]
struct LastReading {
    observed_at: Option<DateTime<Utc>>,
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
            (Normal | Low, Critical) => Some("Critical"),
            (Normal | Low, Empty) => Some("Limit reached"),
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
    pub fn update(&mut self, app: &tauri::AppHandle, view: &View, threshold: Option<u8>) {
        if !cfg!(windows) {
            return;
        }
        for (title, body) in self.changes(view, threshold) {
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }

    fn changes(&mut self, view: &View, threshold: Option<u8>) -> Vec<(String, String)> {
        let mut messages = Vec::new();
        if self.threshold != threshold {
            self.providers.clear();
            self.threshold = threshold;
        }
        let Some(threshold @ (10 | 20 | 30)) = threshold else {
            return messages;
        };
        // A disabled provider must start over if the user enables it again.
        self.providers
            .retain(|id, _| view.providers.iter().any(|p| p.provider == *id));
        for provider in &view.providers {
            let Some(at) = provider.observed_at else {
                continue;
            };
            if provider.paused || provider.failure.is_some() {
                continue;
            }
            let last = self.providers.entry(provider.provider).or_default();
            if last.observed_at.is_some_and(|seen| at <= seen) {
                continue;
            }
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
                let level = if limit.reached {
                    Level::Empty
                } else if left <= 5.0 {
                    Level::Critical
                } else if left <= f64::from(threshold) {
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
            if !lines.is_empty() {
                if let (1, Some(reset)) = (lines.len(), reset) {
                    lines.push(reset.clone());
                }
                messages.push((
                    format!("{} · Quota update", provider.name),
                    lines.join("\n"),
                ));
            }
        }
        messages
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
        let mut check = |minute, left| alerts.changes(&view(&sample(minute, left)), Some(20));
        assert!(check(0, 20.1).is_empty());
        assert!(check(1, 20.0)[0].1.contains("Low · 20% left"));
        assert!(check(1, 20.0).is_empty());
        assert!(check(2, 21.0).is_empty());
        assert!(check(3, 18.0).is_empty());
        assert!(check(4, 5.0)[0].1.contains("Critical · 5% left"));
        assert!(check(3, 18.0).is_empty());
        assert!(check(5, 0.0).is_empty());
        assert!(check(6, 0.0).is_empty());
        assert!(check(7, 94.0)[0].1.contains("Quota refilled"));
        assert!(check(8, 19.0)[0].1.contains("Low"));
    }

    #[test]
    fn waits_for_confirmation_through_expiry_staleness_and_errors() {
        let mut alerts = Alerts::default();
        let mut check = |v: &View| alerts.changes(v, Some(10));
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
        assert!(check(&view(&sample(65, 80.0)))[0]
            .1
            .contains("Quota refilled"));
        assert!(check(&view(&sample(66, 80.0))).is_empty());
    }

    #[test]
    fn toggles_and_threshold_changes_rebaseline_silently() {
        let mut alerts = Alerts::default();
        assert!(alerts.changes(&view(&sample(0, 90.0)), Some(10)).is_empty());
        assert!(alerts.changes(&view(&sample(1, 25.0)), Some(30)).is_empty());
        assert!(alerts.changes(&view(&sample(2, 2.0)), None).is_empty());
        assert!(alerts.changes(&view(&sample(3, 0.0)), Some(30)).is_empty());
        let mut disabled = view(&sample(4, 0.0));
        disabled.providers.clear();
        assert!(alerts.changes(&disabled, Some(30)).is_empty());
        assert!(alerts.changes(&view(&sample(5, 90.0)), Some(30)).is_empty());
        assert!(alerts.changes(&view(&sample(6, 29.0)), Some(30))[0]
            .1
            .contains("Low"));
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
            alerts.changes(&view(&data), Some(10))
        };
        assert!(check(0, 40.0, 30.0).is_empty());
        let messages = check(1, 10.0, 0.0);
        assert_eq!(messages.len(), 1);
        assert!(messages[0].1.contains("Low · 10% left"));
        assert!(messages[0].1.contains("Model · Limit reached"));
        let messages = check(2, 0.0, 100.0);
        assert!(messages[0].1.contains("Model · Quota refilled"));
        assert!(!messages[0].0.contains("ready"));
    }
}
