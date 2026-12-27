//! Credit-only subscription, using the official CLI's active billing workspace.
//! The CLI owns authentication. Never persist its report, email or credentials.
use super::{check_elapsed, Engine, Inner, MISSING_INTERVAL};
use crate::exec;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    time::{Duration, Instant},
};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Subscription {
    reading: Option<Balance>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Balance {
    // The CLI's balance is single precision. Keep its shortest decimal form
    // instead of displaying binary rounding noise after JSON conversion.
    credits: f32,
    plan: Option<String>,
    checked_at: DateTime<Utc>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Off,
    #[default]
    Idle,
    Loading,
    Login,
    Ready,
    Missing,
    SignedOut,
    ChooseWorkspace,
    Failed,
}

#[derive(Serialize)]
pub struct Status {
    enabled: bool,
    phase: Phase,
    reading: Option<Balance>,
}

#[derive(Default)]
pub(super) struct Tracker {
    phase: Phase,
    generation: u64,
    last_check: Option<(Instant, DateTime<Utc>)>,
}

impl Tracker {
    fn busy(&self) -> bool {
        matches!(self.phase, Phase::Loading | Phase::Login)
    }

    pub(super) fn request(&mut self, login: bool) {
        if !self.busy() {
            self.phase = if login { Phase::Login } else { Phase::Loading };
        }
    }

    fn delay(&self, interval: u64) -> Option<Duration> {
        if self.busy() {
            return Some(Duration::ZERO);
        }
        if interval == 0 {
            return None;
        }
        let mut period = Duration::from_secs(interval);
        if matches!(self.phase, Phase::Missing | Phase::SignedOut | Phase::ChooseWorkspace) {
            period = period.max(MISSING_INTERVAL);
        }
        Some(self.last_check.map_or(Duration::ZERO, |(instant, wall)| {
            period.saturating_sub(check_elapsed(instant.elapsed(), Utc::now() - wall))
        }))
    }
}

impl Inner {
    fn subscription_status(&self) -> Status {
        let subscription = self.settings.higgsfield.as_ref();
        Status {
            enabled: subscription.is_some(),
            phase: if subscription.is_some() { self.higgsfield.phase } else { Phase::Off },
            reading: subscription.and_then(|s| s.reading.clone()),
        }
    }
}

pub enum Action {
    Connect,
    Refresh,
    Login,
    Disconnect,
}

impl Engine {
    pub fn higgsfield_status(&self) -> Status {
        self.inner.lock().unwrap().subscription_status()
    }

    pub fn higgsfield_action(&self, action: Action) -> Result<Status, String> {
        let mut inner = self.inner.lock().unwrap();
        match action {
            Action::Disconnect => {
                self.change_locked(&mut inner, |s| {
                    s.higgsfield = None;
                    s.subscriptions.remove("higgsfield");
                })?;
                let generation = inner.higgsfield.generation.wrapping_add(1);
                inner.higgsfield = Tracker { generation, ..Tracker::default() };
            }
            Action::Connect | Action::Refresh | Action::Login => {
                if inner.settings.higgsfield.is_none() {
                    if !matches!(action, Action::Connect) {
                        return Err("Connect Higgsfield first.".into());
                    }
                    self.change_locked(&mut inner, |s| s.higgsfield = Some(Subscription::default()))?;
                }
                inner.higgsfield.request(matches!(action, Action::Login));
            }
        }
        self.wake.send_replace(());
        Ok(inner.subscription_status())
    }

    // A single worker handles scheduled checks, Refresh all and account actions.
    // Neither the flyout's redraw timer nor a widget redraw ever starts the CLI.
    pub(super) async fn watch_higgsfield(&self, changed: &(dyn Fn() + Send + Sync)) {
        let mut wake = self.wake.subscribe();
        loop {
            let (delay, manual, login, generation) = {
                let mut inner = self.inner.lock().unwrap();
                let interval = inner.settings.interval_secs;
                let delay = inner.settings.higgsfield.as_ref().and_then(|_| inner.higgsfield.delay(interval));
                let tracker = &mut inner.higgsfield;
                let manual = tracker.busy();
                if delay == Some(Duration::ZERO) {
                    tracker.request(false);
                }
                (delay, manual, tracker.phase == Phase::Login, tracker.generation)
            };
            match delay {
                None => {
                    let _ = wake.changed().await;
                }
                Some(Duration::ZERO) => {
                    changed();
                    let cwd = self.data_dir.join("workspace");
                    let result = tokio::select! {
                        biased;
                        _ = self.higgsfield_cancelled(generation, manual) => None,
                        result = read(&cwd, login) => Some(result),
                    };
                    self.finish_higgsfield(generation, result);
                    changed();
                }
                Some(wait) => tokio::select! {
                    _ = wake.changed() => {}
                    _ = tokio::time::sleep(wait) => {}
                },
            }
        }
    }

    async fn higgsfield_cancelled(&self, generation: u64, manual: bool) {
        let mut events = self.wake.subscribe();
        loop {
            {
                let inner = self.inner.lock().unwrap();
                if inner.higgsfield.generation != generation || (!manual && inner.settings.manual_only()) {
                    return;
                }
            }
            let _ = events.changed().await;
        }
    }

    fn finish_higgsfield(&self, generation: u64, result: Option<Result<Balance, Phase>>) {
        let mut inner = self.inner.lock().unwrap();
        // A disconnect followed by a reconnect must also drop the old result.
        if inner.higgsfield.generation != generation || inner.settings.higgsfield.is_none() {
            return;
        }
        let Some(result) = result else {
            inner.higgsfield.phase = Phase::Idle;
            return;
        };
        inner.higgsfield.last_check = Some((Instant::now(), Utc::now()));
        let phase = match result {
            Ok(balance) => {
                match self.change_locked(&mut inner, |s| {
                    s.higgsfield = Some(Subscription { reading: Some(balance) })
                }) {
                    Ok(()) => Phase::Ready,
                    Err(_) => Phase::Failed,
                }
            }
            Err(phase @ (Phase::SignedOut | Phase::ChooseWorkspace)) => {
                // Never carry the previous account across an identity change.
                let _ = self.change_locked(&mut inner, |s| s.higgsfield = Some(Subscription::default()));
                phase
            }
            Err(other) => other,
        };
        inner.higgsfield.phase = phase;
    }
}

async fn read(cwd: &Path, login: bool) -> Result<Balance, Phase> {
    let cli = exec::find_higgsfield().ok_or(Phase::Missing)?;
    if login && !exec::higgsfield_login(&cli, cwd).await {
        return Err(Phase::SignedOut);
    }
    let output = exec::higgsfield_status(&cli, cwd).await.map_err(|_| Phase::Failed)?;
    parse(&output)
}

fn parse(output: &exec::Output) -> Result<Balance, Phase> {
    if output.code != Some(0) {
        let message = output.stderr.to_ascii_lowercase();
        return Err(
            if message.contains("auth login")
                || message.contains("unauthorized")
                || message.contains("not authenticated")
            {
                Phase::SignedOut
            } else {
                Phase::Failed
            },
        );
    }
    #[derive(Deserialize)]
    struct Workspace {
        is_selected: bool,
        credits: Option<f32>,
        plan_type: Option<String>,
    }
    let rows: Vec<Workspace> = serde_json::from_str(&output.stdout).map_err(|_| Phase::Failed)?;
    let current = match rows.as_slice() {
        [] => return Err(Phase::ChooseWorkspace),
        [only] => only,
        _ => {
            let mut selected = rows.iter().filter(|row| row.is_selected);
            let current = selected.next().ok_or(Phase::ChooseWorkspace)?;
            if selected.next().is_some() {
                return Err(Phase::ChooseWorkspace);
            }
            current
        }
    };
    let credits = current.credits.filter(|n| n.is_finite() && *n >= 0.0).ok_or(Phase::Failed)?;
    let plan = current
        .plan_type
        .as_deref()
        .map(str::trim)
        .filter(|p| {
            (1..=48).contains(&p.len())
                && p.bytes().all(|c| c.is_ascii_alphanumeric() || b" _+-".contains(&c))
        })
        .map(|p| {
            let mut plan = p.replace('_', " ");
            plan[..1].make_ascii_uppercase();
            plan
        });
    Ok(Balance { credits, plan, checked_at: Utc::now() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::Scratch;
    use roomleft_core::ProviderId;
    use std::fs;

    fn report(raw: &str) -> exec::Output {
        exec::Output { stdout: raw.into(), stderr: String::new(), code: Some(0) }
    }

    #[test]
    fn only_credits_and_plan_are_retained() {
        let balance = parse(&report(r#"[{"is_selected":false,"email":"private@example.test","id":"private","credits":10.25,"plan_type":"plus"}]"#)).unwrap();
        assert_eq!(balance.credits, 10.25);
        assert_eq!(balance.plan.as_deref(), Some("Plus"));
        let saved = serde_json::to_value(&balance).unwrap();
        assert_eq!(saved.as_object().unwrap().len(), 3);
        assert!(!saved.to_string().contains("private"));
        let empty =
            parse(&report(r#"[{"is_selected":false,"credits":0,"plan_type":"private@example.test"}]"#))
                .unwrap();
        assert_eq!(empty.credits, 0.0);
        assert!(empty.plan.is_none());
    }

    #[test]
    fn no_default_zero_or_balance_from_failed_exit() {
        for bad in [
            "{}",
            "null",
            r#"[{"is_selected":false,"credits":-1}]"#,
            r#"[{"is_selected":false,"credits":null}]"#,
            r#"[{"is_selected":false,"credits":"n/a"}]"#,
            r#"[{"is_selected":false,"credits":1e999}]"#,
            r#"[{"is_selected":false,"credits":true}]"#,
            r#"{"workspaces":[{"credits":2}]}"#,
        ] {
            assert_eq!(parse(&report(bad)).unwrap_err(), Phase::Failed);
        }
        let mut failed = report(r#"[{"is_selected":false,"credits":5}]"#);
        failed.code = Some(4);
        assert_eq!(parse(&failed).unwrap_err(), Phase::Failed);
        failed.stderr = "Run: higgsfield auth login".into();
        assert_eq!(parse(&failed).unwrap_err(), Phase::SignedOut);
    }

    #[test]
    fn uses_one_workspace_and_never_adds_team_and_personal_credits() {
        let selected = parse(&report(
            r#"[{"is_selected":false,"credits":10},{"is_selected":true,"credits":12.34000015258789}]"#,
        ))
        .unwrap();
        assert!(serde_json::to_string(&selected).unwrap().contains(r#""credits":12.34,"#));
        for invalid in [
            "[]",
            r#"[{"is_selected":false,"credits":10},{"is_selected":false,"credits":20}]"#,
            r#"[{"is_selected":true,"credits":10},{"is_selected":true,"credits":20}]"#,
        ] {
            assert_eq!(parse(&report(invalid)).unwrap_err(), Phase::ChooseWorkspace);
        }
    }

    #[test]
    fn opt_in_survives_restart_and_manual_checks_are_scoped() {
        let scratch = Scratch::new();
        let engine = Engine::load(scratch.0.clone());
        engine.set_interval(0).unwrap();
        engine.check_now(None);
        assert_eq!(engine.higgsfield_status().phase, Phase::Off);
        let count = engine.view().providers.len();
        assert_eq!(engine.higgsfield_action(Action::Connect).unwrap().phase, Phase::Loading);
        engine.finish_higgsfield(0, Some(parse(&report(r#"[{"is_selected":false,"credits":2.5}]"#))));
        assert_eq!(engine.view().providers.len(), count);
        assert_eq!(engine.higgsfield_status().phase, Phase::Ready);
        let reloaded = Engine::load(scratch.0.clone());
        assert_eq!(reloaded.higgsfield_status().reading.unwrap().credits, 2.5);
        assert_eq!(reloaded.higgsfield_status().phase, Phase::Idle);
        reloaded.check_now(Some(ProviderId::Codex));
        assert_eq!(reloaded.higgsfield_status().phase, Phase::Idle);
        reloaded.check_now(None);
        assert_eq!(reloaded.higgsfield_status().phase, Phase::Loading);
        reloaded.finish_higgsfield(0, Some(Err(Phase::Failed)));
        assert!(reloaded.higgsfield_status().reading.is_some());
        reloaded.finish_higgsfield(0, Some(Err(Phase::SignedOut)));
        assert!(reloaded.higgsfield_status().reading.is_none());
    }

    #[test]
    fn disconnect_forgets_the_balance_and_invalidates_late_results() {
        let scratch = Scratch::new();
        let engine = Engine::load(scratch.0.clone());
        engine.higgsfield_action(Action::Connect).unwrap();
        engine.finish_higgsfield(0, Some(parse(&report(r#"[{"is_selected":false,"credits":1024}]"#))));
        engine.higgsfield_action(Action::Refresh).unwrap();
        engine.higgsfield_action(Action::Disconnect).unwrap();
        assert!(!fs::read_to_string(scratch.0.join("settings.json")).unwrap().contains("higgsfield"));
        engine.higgsfield_action(Action::Connect).unwrap();
        engine.finish_higgsfield(0, Some(parse(&report(r#"[{"is_selected":false,"credits":1024}]"#))));
        assert!(engine.higgsfield_status().reading.is_none());
        assert_eq!(engine.higgsfield_status().phase, Phase::Loading);
    }

    #[test]
    fn manual_mode_parks_and_refresh_does_not_replace_sign_in() {
        let mut tracker = Tracker::default();
        assert_eq!(tracker.delay(0), None);
        assert_eq!(tracker.delay(300), Some(Duration::ZERO));
        tracker.request(true);
        tracker.request(false);
        assert_eq!(tracker.phase, Phase::Login);
        assert_eq!(tracker.delay(0), Some(Duration::ZERO));
        tracker.phase = Phase::Ready;
        tracker.last_check = Some((Instant::now(), Utc::now()));
        assert!(tracker.delay(300).unwrap() > Duration::from_secs(290));
        assert_eq!(tracker.delay(0), None);
    }
}
