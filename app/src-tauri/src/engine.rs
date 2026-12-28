//! Owns the readings. The engine checks each provider on request or on a schedule, keeps the
//! last good reading when a check fails, and saves what it knows so a restart
//! starts from the last reading instead of from nothing. Providers are checked
//! independently: a slow or broken one never delays the others. All of it runs
//! whether or not the flyout is open; the window only ever looks at a snapshot.

pub mod accounts;
pub mod higgsfield;
mod history;
pub mod subscriptions;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use roomleft_core::view::{present_named, View};
use roomleft_core::{
    antigravity, claude, codex, grok, Failure, FailureKind, Provider, ProviderId, ReadError, Reading,
    Snapshot,
};
use tokio::sync::watch;

use crate::display::Display;
use crate::console::{resets::ResetSnapshot, Balance};
use crate::place;
use crate::exec::{self, ExecError, Session};
use history::History;
pub use history::Series;

pub const MIN_INTERVAL_SECS: u64 = 120;
/// The slowest CLI answers in about ten seconds. Past this, something is wrong.
const READ_DEADLINE: Duration = Duration::from_secs(60);
/// Keep a burst of manual refreshes from repeatedly launching a CLI.
const MANUAL_SPACING: Duration = Duration::from_secs(10);
const MISSING_INTERVAL: Duration = Duration::from_secs(30 * 60);
/// Give the provider a moment to roll over the limit before asking again.
const RESET_GRACE: chrono::TimeDelta = chrono::TimeDelta::seconds(5);

fn check_elapsed(monotonic: Duration, wall: chrono::TimeDelta) -> Duration {
    // Instant can stop while a Mac sleeps. Keep the monotonic lower bound
    // so turning the clock back never postpones a scheduled check.
    if cfg!(target_os = "macos") {
        monotonic.max(wall.to_std().unwrap_or_default())
    } else {
        monotonic
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Zero disables automatic checks, including the initial read on startup.
    #[serde(default)]
    pub interval_secs: u64,
    /// Providers the person has turned off.
    #[serde(default)]
    pub off: Vec<ProviderId>,
    #[serde(default, deserialize_with = "read_display")]
    pub display: Display,
    #[serde(default, deserialize_with = "read_optional")]
    pub widget_position: Option<crate::widget::Corner>,
    #[serde(default, deserialize_with = "read_optional", skip_serializing_if = "Option::is_none")]
    pub console_balance: Option<Balance>,
    #[serde(default, deserialize_with = "read_optional", skip_serializing_if = "Option::is_none")]
    pub claude_resets: Option<ResetSnapshot>,
    #[serde(default)]
    pub console_auto: bool,
    #[serde(default)]
    pub accounts: accounts::Accounts,
    #[serde(default, deserialize_with = "subscriptions::read", skip_serializing_if = "HashMap::is_empty")]
    pub subscriptions: subscriptions::Schedules,
    /// The selected server is independent of display choices and provider settings.
    #[serde(default, deserialize_with = "read_optional", skip_serializing_if = "Option::is_none")]
    pub devices: Option<crate::devices::Link>,
    /// Only selected nodes and local labels, never addresses or readings.
    #[cfg(any(windows, target_os = "macos"))]
    #[serde(default, deserialize_with = "crate::devices::list::read_list")]
    pub device_list: crate::devices::list::DeviceList,
    /// Automatic capacity checks are a separate opt-in from sharing consent.
    #[serde(default, deserialize_with = "read_or_default")]
    pub devices_auto: bool,
    /// Credit-only subscriptions don't contribute quota windows or readiness.
    #[serde(default, deserialize_with = "read_optional", skip_serializing_if = "Option::is_none")]
    pub higgsfield: Option<higgsfield::Subscription>,
    /// One line per app about what its limit interrupted. See `place`.
    #[serde(default, deserialize_with = "read_or_default", skip_serializing_if = "HashMap::is_empty")]
    pub notes: place::Notes,
}

impl Settings {
    pub fn manual_only(&self) -> bool {
        self.interval_secs == 0
    }

    fn set_interval(&mut self, secs: u64) {
        self.interval_secs = if secs == 0 { 0 } else { secs.max(MIN_INTERVAL_SECS) };
    }
}

fn read_optional<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    source: D,
) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(source)?).ok())
}

fn read_or_default<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(
    source: D,
) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(source)?).unwrap_or_default())
}

/// A new or invalid style shouldn't also discard the list of disabled apps.
fn read_display<'de, D: serde::Deserializer<'de>>(source: D) -> Result<Display, D::Error> {
    Ok(serde_json::from_value::<Display>(Value::deserialize(source)?)
        .ok()
        .filter(|display| display.validate().is_ok())
        .unwrap_or_default())
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval_secs: 0,
            off: vec![],
            display: Display::default(),
            widget_position: None,
            console_balance: None,
            claude_resets: None,
            console_auto: false,
            accounts: accounts::Accounts::default(),
            subscriptions: Default::default(),
            devices: None,
            #[cfg(any(windows, target_os = "macos"))]
            device_list: Default::default(),
            devices_auto: false,
            higgsfield: None,
            notes: place::Notes::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Request {
    TrackingEnabled,
    RefreshAll,
    RefreshOne,
}

#[derive(Default)]
struct Inner {
    snapshot: Snapshot,
    settings: Settings,
    higgsfield: higgsfield::Tracker,
    failures_in_a_row: HashMap<ProviderId, u32>,
    requested: HashMap<ProviderId, Request>,
    signing_in: Option<ProviderId>,
}

impl Inner {
    /// A manual request can resume a token-use pause only when the person
    /// explicitly picked this provider. "Refresh all" leaves it paused.
    fn request(&mut self, id: ProviderId, request: Request) -> bool {
        let Some(state) = self.snapshot.providers.iter().find(|row| row.provider == id) else {
            return false;
        };
        if self.settings.off.contains(&id)
            || self.signing_in == Some(id)
            || state.checking
            || (state.paused && request != Request::RefreshOne)
            || (self.settings.manual_only() && request == Request::TrackingEnabled)
        {
            return false;
        }
        // A click can upgrade a queued automatic check to a manual one.
        match self.requested.get(&id) {
            None | Some(Request::TrackingEnabled) => {
                self.requested.insert(id, request);
                true
            }
            _ => false,
        }
    }

    fn manual_request(&self, id: ProviderId) -> bool {
        matches!(self.requested.get(&id), Some(Request::RefreshOne | Request::RefreshAll))
    }

    /// None parks a watcher until a settings change or an explicit request.
    /// Recalculate from the last check on each wake, so editing the interval
    /// doesn't restart the clock or trigger four simultaneous reads.
    fn delay(
        &self,
        id: ProviderId,
        elapsed: Option<Duration>,
        now: DateTime<Utc>,
    ) -> Option<Duration> {
        let state = self.snapshot.providers.iter().find(|p| p.provider == id)?;
        if self.signing_in == Some(id)
            || self.settings.off.contains(&id)
            || ((state.paused || self.settings.manual_only()) && !self.manual_request(id))
        {
            return None;
        }
        let Some(elapsed) = elapsed else { return Some(Duration::ZERO) };
        let spacing = MANUAL_SPACING.saturating_sub(elapsed);
        if self.requested.contains_key(&id) {
            return Some(spacing);
        }
        let interval = Duration::from_secs(self.settings.interval_secs);
        if let Some(failure) = &state.failure {
            let retry = match failure.kind {
                FailureKind::CliMissing => MISSING_INTERVAL.max(interval),
                FailureKind::SignedOut => interval,
                _ => match self.failures_in_a_row.get(&id) {
                    Some(1) => interval.min(Duration::from_secs(60)),
                    Some(2) => interval.min(Duration::from_secs(120)),
                    _ => interval,
                },
            };
            return Some(retry.saturating_sub(elapsed));
        }

        let mut wait = interval.saturating_sub(elapsed);
        if let Some(reading) = &state.reading {
            // Check after a quota rolls over or a spare credit expires. Ignore
            // past dates in the report so an old response cannot cause a loop.
            if let Some(reset) = reading
                .windows
                .iter()
                .filter_map(|w| w.resets_at)
                .chain(reading.spare_resets.as_ref().and_then(|s| s.next_expiry()))
                .filter(|at| *at > reading.observed_at)
                .min()
            {
                let until_reset = (reset - now + RESET_GRACE).to_std().unwrap_or_default();
                wait = wait.min(until_reset);
            }
        }
        Some(wait.max(spacing))
    }
}

pub struct Engine {
    inner: Mutex<Inner>,
    wake: watch::Sender<()>,
    account_dir: PathBuf,
    data_dir: PathBuf,
    /// Serializes the snapshot write and its associated history append. The
    /// current view stays available while a background save is in progress.
    history: Mutex<History>,
    http: OnceLock<Option<reqwest::Client>>,
    /// Whether this Grok CLI answers `x.ai/billing`. Found out once, on first use.
    grok_agent: AtomicBool,
}

impl Engine {
    /// Recalculate deadlines after system sleep. Unlike Refresh all, this
    /// never queues requests or bypasses Manual, pauses or retry backoff.
    #[cfg(target_os = "macos")]
    pub fn resumed(&self) {
        self.wake.send_replace(());
    }

    #[cfg(test)]
    pub fn load(data_dir: PathBuf) -> Arc<Self> {
        Self::load_with_accounts(data_dir.clone(), data_dir.join("test-codex"))
    }

    pub fn load_with_accounts(data_dir: PathBuf, account_dir: PathBuf) -> Arc<Self> {
        let _ = std::fs::create_dir_all(data_dir.join("workspace"));
        let path = data_dir.join("settings.json");
        #[cfg(target_os = "macos")]
        let mut settings = {
            // Only a missing field can indicate an upgrade. A malformed or
            // intentionally empty list must never expose unselected devices.
            let saved: Value = read_json(&path).unwrap_or_default();
            let missing = saved.get("device_list").is_none();
            let mut settings: Settings = serde_json::from_value(saved).unwrap_or_default();
            settings.device_list.restore_visibility(missing, settings.devices.as_ref());
            settings
        };
        #[cfg(not(target_os = "macos"))]
        let mut settings: Settings = read_json(&path).unwrap_or_default();
        settings.set_interval(settings.interval_secs);
        settings.accounts.normalise();
        settings.prune_subscriptions();
        let mut snapshot: Snapshot =
            read_json::<Snapshot>(&data_dir.join("state.json")).unwrap_or_default();
        snapshot.normalise_for(&settings.accounts.ids());
        for provider in &mut snapshot.providers {
            provider.checking = false;
        }
        let history = Mutex::new(History::load(&data_dir, &snapshot));
        Arc::new(Self {
            inner: Mutex::new(Inner { snapshot, settings, ..Inner::default() }),
            wake: watch::channel(()).0,
            account_dir,
            data_dir,
            history,
            http: OnceLock::new(),
            grok_agent: AtomicBool::new(true),
        })
    }

    /// What may be shown right now, for the providers that are switched on.
    pub fn view(&self) -> View {
        let (snapshot, accounts) = {
            let inner = self.inner.lock().unwrap();
            let mut snapshot = inner.snapshot.clone();
            snapshot.providers.retain(|p| !inner.settings.off.contains(&p.provider));
            (snapshot, inner.settings.accounts.clone())
        };
        present_named(&snapshot, Utc::now(), *chrono::Local::now().offset(), |id| accounts.name(id))
    }

    pub fn settings(&self) -> Settings {
        self.inner.lock().unwrap().settings.clone()
    }

    pub fn set_display(&self, display: Display) -> Result<(), String> {
        display.validate()?;
        self.change_settings(|settings| settings.display = display)
    }

    pub fn set_devices(&self, link: Option<crate::devices::Link>) -> Result<(), String> {
        self.change_settings(|settings| {
            #[cfg(target_os = "macos")]
            if settings.devices.as_ref().map(|s| &s.id) != link.as_ref().map(|s| &s.id) {
                settings.device_list.show_all = false;
            }
            settings.devices = link;
        })
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub fn edit_device_list(
        &self,
        edit: impl FnOnce(&mut crate::devices::list::DeviceList) -> Result<(), &'static str>,
    ) -> Result<crate::devices::list::DeviceList, String> {
        let mut inner = self.inner.lock().unwrap();
        let mut list = inner.settings.device_list.clone();
        edit(&mut list)?;
        self.change_locked(&mut inner, |settings| settings.device_list = list.clone())?;
        Ok(list)
    }

    pub fn set_devices_auto(&self, enabled: bool) -> Result<(), String> {
        self.change_settings(|settings| settings.devices_auto = enabled)
    }

    pub fn set_widget_position(&self, position: crate::widget::Corner) -> Result<(), String> {
        self.change_settings(|settings| settings.widget_position = Some(position))
    }

    pub fn set_console_balance(&self, balance: Option<Balance>) -> Result<(), String> {
        self.change_settings(|settings| settings.console_balance = balance)
    }

    pub fn set_claude_resets(&self, resets: Option<ResetSnapshot>) -> Result<(), String> {
        self.change_settings(|settings| settings.claude_resets = resets)
    }

    pub fn set_console_auto(&self, enabled: bool, clear: bool) -> Result<(), String> {
        self.change_settings(|settings| {
            settings.console_auto = enabled;
            if clear {
                settings.console_balance = None;
            }
        })
    }

    /// Keeps one line for an app, or forgets it when the line is empty.
    pub fn set_note(&self, provider: ProviderId, text: &str) -> Result<(), String> {
        if !self.settings().accounts.ids().contains(&provider) {
            return Err("Unknown subscription.".into());
        }
        let note = place::clean(text).map(|text| place::Note {
            text,
            saved_at: Utc::now(),
            returned_at: None,
        });
        self.change_settings(|settings| match note {
            Some(note) => drop(settings.notes.insert(provider, note)),
            None => drop(settings.notes.remove(&provider)),
        })
    }

    /// Hands back the notes of apps this view shows usable again. The lock is
    /// held throughout, so two refreshes at the same moment return a note once.
    pub fn settle_notes(&self, view: &View) -> Vec<(ProviderId, String)> {
        let mut inner = self.inner.lock().unwrap();
        let mut settings = inner.settings.clone();
        let returned = place::settle(&mut settings.notes, view);
        if settings.notes == inner.settings.notes {
            return returned;
        }
        // An unsaved hand-back would be announced again after a restart.
        if write_json(&self.data_dir.join("settings.json"), &settings).is_err() {
            return vec![];
        }
        inner.settings = settings;
        inner.snapshot.revision += 1;
        returned
    }

    pub fn set_interval(&self, secs: u64) -> Result<(), String> {
        self.change_settings(|settings| settings.set_interval(secs))?;
        self.wake.send_replace(());
        Ok(())
    }

    pub fn set_tracked(&self, provider: ProviderId, tracked: bool) -> Result<(), String> {
        if !self.settings().accounts.ids().contains(&provider) {
            return Err("Unknown subscription.".into());
        }
        self.change_settings(|settings| {
            settings.off.retain(|p| *p != provider);
            if !tracked {
                settings.off.push(provider);
            }
        })?;
        let mut inner = self.inner.lock().unwrap();
        if !inner.settings.off.contains(&provider) {
            inner.request(provider, Request::TrackingEnabled);
        } else {
            inner.requested.remove(&provider);
        }
        self.wake.send_replace(());
        Ok(())
    }

    fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        // Keep the read-modify-write together so two UI actions can't race to
        // rename the same temporary file or lose one another's changes.
        let mut inner = self.inner.lock().unwrap();
        self.change_locked(&mut inner, change)
    }

    fn change_locked(&self, inner: &mut Inner, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut settings = inner.settings.clone();
        change(&mut settings);
        write_json(&self.data_dir.join("settings.json"), &settings).map_err(|_| {
            "Couldn’t save your preferences. Check that Room Left can write to its app data folder."
                .to_string()
        })?;
        inner.settings = settings;
        inner.snapshot.revision += 1;
        Ok(())
    }

    /// Asks for a check now: of one provider, or of all. Also the way out of a paused state.
    pub fn check_now(&self, provider: Option<ProviderId>) {
        let mut inner = self.inner.lock().unwrap();
        if provider.is_none() && inner.settings.higgsfield.is_some() {
            inner.higgsfield.request(false);
        }
        let request = if provider.is_some() { Request::RefreshOne } else { Request::RefreshAll };
        for id in inner.settings.accounts.ids() {
            if provider.is_none_or(|target| target == id) {
                inner.request(id, request);
            }
        }
        self.wake.send_replace(());
    }

    /// Runs until the app exits. `changed` is called after every change to the snapshot.
    pub async fn run(self: Arc<Self>, changed: impl Fn() + Send + Sync + 'static) {
        let changed = Arc::new(changed);
        tokio::join!(self.watch_higgsfield(changed.as_ref()), self.watch_providers(changed.clone()));
    }

    async fn watch_providers(self: &Arc<Self>, changed: Arc<impl Fn() + Send + Sync + 'static>) {
        let mut workers = tokio::task::JoinSet::new();
        let mut active = HashSet::new();
        let mut events = self.wake.subscribe();
        loop {
            for id in self.settings().accounts.ids() {
                if active.insert(id) {
                    let engine = self.clone();
                    let notify = changed.clone();
                    workers.spawn(async move {
                        engine.watch(id, notify.as_ref()).await;
                        id
                    });
                }
            }
            tokio::select! {
                _ = events.changed() => (),
                Some(result) = workers.join_next() => {
                    if let Ok(id) = result {
                        active.remove(&id);
                    }
                }
            }
        }
    }

    async fn watch(&self, id: ProviderId, changed: &(dyn Fn() + Send + Sync)) {
        let mut last_check: Option<(Instant, DateTime<Utc>)> = None;
        let mut events = self.wake.subscribe();
        loop {
            let (delay, manual) = {
                let mut inner = self.inner.lock().unwrap();
                if !inner.snapshot.providers.iter().any(|row| row.provider == id) {
                    return;
                }
                let now = Utc::now();
                let elapsed = last_check.map(|(at, wall)| check_elapsed(at.elapsed(), now - wall));
                let delay = inner.delay(id, elapsed, now);
                let manual = inner.manual_request(id);
                if delay == Some(Duration::ZERO) {
                    inner.requested.remove(&id);
                    inner.snapshot.provider_mut(id).checking = true;
                    inner.snapshot.revision += 1;
                }
                (delay, manual)
            };
            let wake = events.changed();
            match delay {
                None => { let _ = wake.await; }
                Some(Duration::ZERO) => {
                    changed();
                    // Dropping the read ends the CLI's process tree when
                    // tracking or automatic checks stop.
                    tokio::select! {
                        biased;
                        _ = self.cancelled(id, manual) => {
                            self.update(|inner| inner.snapshot.provider_mut(id).checking = false);
                            last_check = None;
                        }
                        result = self.read(id) => {
                            self.finish(id, result);
                            last_check = Some((Instant::now(), Utc::now()));
                        }
                    }
                    changed();
                }
                Some(wait) => tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = wake => {}
                },
            }
        }
    }

    async fn cancelled(&self, id: ProviderId, manual: bool) {
        let mut events = self.wake.subscribe();
        loop {
            {
                let inner = self.inner.lock().unwrap();
                if inner.settings.off.contains(&id) || (!manual && inner.settings.manual_only()) {
                    return;
                }
            }
            let _ = events.changed().await;
        }
    }

    fn finish(&self, id: ProviderId, result: Result<Reading, Failure>) {
        self.update(|inner| {
            let failed = result.is_err();
            let state = inner.snapshot.provider_mut(id);
            state.checking = false;
            match result {
                Ok(reading) => {
                    state.reading = Some(reading);
                    state.failure = None;
                    state.paused = false;
                }
                Err(failure) => {
                    state.paused = failure.kind == FailureKind::SpentTokens;
                    state.failure = Some(failure);
                }
            }
            let count = inner.failures_in_a_row.entry(id).or_insert(0);
            *count = if failed { *count + 1 } else { 0 };
        });
        self.persist(id);
    }

    async fn read(&self, id: ProviderId) -> Result<Reading, Failure> {
        let fail = |kind, detail: String| Failure { kind, detail, at: Utc::now() };
        let Some(cli) = exec::find_cli(id) else {
            return Err(fail(FailureKind::CliMissing, String::new()));
        };
        // A folder of its own, so no CLI picks up some project's settings.
        let workspace = self.data_dir.join("workspace");
        let from_exec = |e: ExecError| match e {
            ExecError::TimedOut => fail(FailureKind::TimedOut, String::new()),
            ExecError::Spawn(detail) => fail(FailureKind::Failed, detail),
        };
        let from_read = |e: ReadError| match e {
            ReadError::SignedOut => fail(FailureKind::SignedOut, String::new()),
            ReadError::SpentTokens => fail(FailureKind::SpentTokens, String::new()),
            ReadError::Unreadable(detail) => fail(FailureKind::Unreadable, detail),
        };

        let home = self.account_home(id);
        if let Some(home) = home.as_deref() {
            if !self.has_login(id, home) {
                return Err(fail(FailureKind::SignedOut, String::new()));
            }
            if id.provider == Provider::Antigravity {
                exec::check_agy(&cli, &workspace, home).await
                    .map_err(|detail| fail(FailureKind::Failed, detail))?;
            }
        }
        let profile = home.as_deref().map(|dir| (id.provider, dir));
        match id.provider {
            Provider::Claude => {
                let out = exec::run_profile(&cli, &claude::USAGE_ARGS, &workspace, READ_DEADLINE, profile)
                    .await
                    .map_err(from_exec)?;
                let offset = *chrono::Local::now().offset();
                claude::read(&out.stdout, &out.stderr, Utc::now(), offset).map_err(from_read)
            }
            Provider::Antigravity => {
                let out = exec::run_profile(&cli, &antigravity::USAGE_ARGS, &workspace, READ_DEADLINE, profile)
                    .await
                    .map_err(from_exec)?;
                antigravity::read(&out.stdout, &out.stderr, Utc::now()).map_err(from_read)
            }
            Provider::Codex => {
                let answer = ask(&cli, &codex::SERVER_ARGS, &workspace, profile, |mut session| async move {
                    session.send(&codex::initialize(1)).await?;
                    session.answer(1).await?;
                    session.send(&codex::initialized()).await?;
                    session.send(&codex::request(2)).await?;
                    session.answer(2).await
                })
                .await
                .map_err(from_exec)?;
                codex::read(&answer, Utc::now()).map_err(from_read)
            }
            Provider::Grok => {
                if self.grok_agent.load(Ordering::Relaxed) {
                    let answer =
                        ask(&cli, &grok::AGENT_ARGS, &workspace, profile, |mut session| async move {
                            session.send(&grok::initialize(1)).await?;
                            session.answer(1).await?;
                            session.send(&grok::current_request(2)).await?;
                            let reply = session.answer(2).await?;
                            if reply.pointer("/error/code").and_then(Value::as_i64) == Some(grok::METHOD_NOT_FOUND) {
                                session.send(&grok::request(3)).await?;
                                session.answer(3).await
                            } else {
                                Ok(reply)
                            }
                        })
                        .await;
                    match answer {
                        Ok(answer) if answer.get("result").is_some() => {
                            return grok::read(&answer, Utc::now()).map_err(from_read);
                        }
                        Ok(answer) => {
                            let code = answer.pointer("/error/code").and_then(Value::as_i64);
                            if code == Some(grok::METHOD_NOT_FOUND) {
                                self.grok_agent.store(false, Ordering::Relaxed);
                            }
                        }
                        // Fall through: the endpoint may still answer.
                        Err(_) => {}
                    }
                }
                self.read_grok_billing(home.as_deref()).await
            }
        }
    }

    /// The route for Grok CLIs without `x.ai/billing`: the billing endpoint the
    /// CLI itself calls, with the sign-in it saved. One GET, no redirects, and
    /// the token is never written or logged.
    async fn read_grok_billing(&self, profile: Option<&Path>) -> Result<Reading, Failure> {
        let fail =
            |kind, detail: &str| Failure { kind, detail: detail.to_string(), at: Utc::now() };
        // Never read the primary Grok sign-in as a fallback for an extra slot.
        let directory = match profile {
            Some(dir) => Some(dir.to_path_buf()),
            None => std::env::var_os("GROK_HOME").filter(|value| !value.is_empty())
                .map(PathBuf::from).or_else(|| exec::home().map(|h| h.join(".grok"))),
        };
        let auth = directory.and_then(|dir| std::fs::read_to_string(dir.join("auth.json")).ok());
        let Some(credential) = auth.as_deref().and_then(grok::credential) else {
            return Err(fail(FailureKind::SignedOut, ""));
        };
        // Only the fallback path needs an HTTP client. Never fall back to a
        // default redirect policy if the restricted client failed to build.
        let client = self
            .http
            .get_or_init(|| {
                reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(20))
                    .build()
                    .ok()
            })
            .as_ref()
            .ok_or_else(|| fail(FailureKind::Failed, "Couldn’t start the Grok billing client."))?;
        let response = client
            .get(grok::BILLING_URL)
            .bearer_auth(&credential.token)
            .header("X-XAI-Token-Auth", "xai-grok-cli")
            .header("x-userid", &credential.user_id)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    fail(FailureKind::TimedOut, "")
                } else {
                    fail(FailureKind::Failed, "Couldn't reach Grok. Check your connection.")
                }
            })?;
        let status = response.status().as_u16();
        match status {
            200 => {
                let text = response
                    .text()
                    .await
                    .map_err(|_| fail(FailureKind::Unreadable, "Grok's answer was cut short."))?;
                let body: Value = serde_json::from_str(&text).map_err(|_| {
                    fail(FailureKind::Unreadable, "Couldn't read Grok's usage answer.")
                })?;
                grok::read(&body, Utc::now()).map_err(|e| match e {
                    ReadError::SignedOut => fail(FailureKind::SignedOut, ""),
                    ReadError::SpentTokens => fail(FailureKind::SpentTokens, ""),
                    ReadError::Unreadable(detail) => fail(FailureKind::Unreadable, &detail),
                })
            }
            401 | 403 => Err(fail(FailureKind::SignedOut, "")),
            429 => Err(fail(FailureKind::Failed, "Grok is rate limiting checks. Try again later.")),
            other => {
                Err(fail(FailureKind::Failed, &format!("Grok answered with an error ({other}).")))
            }
        }
    }

    fn update(&self, change: impl FnOnce(&mut Inner)) {
        let mut inner = self.inner.lock().unwrap();
        change(&mut inner);
        inner.snapshot.revision += 1;
    }

    fn persist(&self, id: ProviderId) {
        let mut history = self.history.lock().unwrap();
        let snapshot = self.inner.lock().unwrap().snapshot.clone();
        let _ = write_json(&self.data_dir.join("state.json"), &snapshot);
        if let Some(reading) = snapshot
            .providers
            .iter()
            .find(|p| p.provider == id && p.failure.is_none())
            .and_then(|p| p.reading.as_ref())
        {
            history.record(&self.data_dir, id, reading);
        }
    }

    /// Chart requests only touch the active windows held in memory.
    pub fn history(&self, provider: ProviderId) -> Vec<Series> {
        self.history.lock().unwrap().series(provider, Utc::now())
    }
}

/// A read-only capacity query only needs the selected server. Do not start
/// the engine, create provider workspaces or load account and quota history.
pub fn saved_device_server(data_dir: &Path) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Preferences {
        devices: Option<crate::devices::Link>,
    }
    Some(read_json::<Preferences>(&data_dir.join("settings.json"))?.devices?.id)
}

/// The view of the last saved readings, for `--status`. It reads two files and
/// nothing else: no CLI is started and the running app is left alone. Readings
/// that have aged out show as unknown, exactly as they would in the flyout.
pub fn saved_view(
    data_dir: &Path,
    now: DateTime<Utc>,
    offset: chrono::FixedOffset,
) -> Option<View> {
    let mut settings: Settings = read_json(&data_dir.join("settings.json")).unwrap_or_default();
    settings.accounts.normalise();
    let mut snapshot: Snapshot = read_json(&data_dir.join("state.json"))?;
    snapshot.normalise_for(&settings.accounts.ids());
    snapshot.providers.retain(|p| !settings.off.contains(&p.provider));
    for provider in &mut snapshot.providers {
        provider.checking = false;
    }
    Some(present_named(&snapshot, now, offset, |id| settings.accounts.name(id)))
}

/// Starts a CLI, holds a short JSON-RPC conversation with it, and ends it.
async fn ask<F, Fut>(cli: &Path, args: &[&str], cwd: &Path, profile: exec::Profile<'_>, talk: F) -> Result<Value, ExecError>
where
    F: FnOnce(Session) -> Fut,
    Fut: std::future::Future<Output = Result<Value, ExecError>>,
{
    let session = Session::start(cli, args, cwd, profile)?;
    match tokio::time::timeout(Duration::from_secs(30), talk(session)).await {
        Ok(answer) => answer,
        Err(_) => Err(ExecError::TimedOut),
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Writes through a temporary file so a crash mid-write cannot leave half a file.
fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(value)?;
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, json)?;
    std::fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;
    use roomleft_core::{LimitWindow, Scope, WindowKind};
    use std::fs;
    use std::sync::atomic::AtomicUsize;

    const ID: ProviderId = ProviderId::Codex;

    pub(super) fn reading(at: DateTime<Utc>, end: DateTime<Utc>, used: f64) -> Reading {
        Reading::new(
            at,
            vec![LimitWindow {
                id: "weekly".into(),
                kind: WindowKind::Weekly,
                scope: Scope::Account,
                used,
                resets_at: Some(end),
                length_secs: Some(7 * 86_400),
            }],
        )
    }

    /// Use an isolated directory for all I/O. Never touch real app preferences.
    pub(super) struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "roomleft-engine-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            for entry in fs::read_dir(&self.0).unwrap().flatten() {
                let _ = fs::remove_file(entry.path());
            }
            let _ = fs::remove_dir(self.0.join("workspace"));
            let _ = fs::remove_dir_all(self.0.join("test-codex"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn resets_wake_early_but_old_provider_reports_do_not_loop() {
        let mut inner = Inner::default();
        inner.settings.set_interval(300);
        let now = Utc::now();
        let end = now + TimeDelta::seconds(45);
        inner.snapshot.provider_mut(ID).reading = Some(reading(now, end, 100.0));
        assert_eq!(inner.delay(ID, Some(Duration::ZERO), now), Some(Duration::from_secs(50)));
        let later = end + RESET_GRACE;
        let elapsed = Some(Duration::from_secs(50));
        assert_eq!(inner.delay(ID, elapsed, later), Some(Duration::ZERO));
        inner.snapshot.provider_mut(ID).reading = Some(reading(later, end, 100.0));
        assert_eq!(inner.delay(ID, elapsed, later), Some(Duration::from_secs(250)));
    }

    #[test]
    fn credit_expiry_wakes_the_provider_without_bypassing_minimum_spacing() {
        let mut inner = Inner::default();
        inner.settings.set_interval(300);
        let now = Utc::now();
        let mut sample = reading(now, now + TimeDelta::minutes(5), 40.0);
        let expiry = now + TimeDelta::seconds(35);
        sample.spare_resets = Some(roomleft_core::SpareResets { count: 1, expiries: vec![expiry] });
        inner.snapshot.provider_mut(ID).reading = Some(sample);
        assert_eq!(inner.delay(ID, Some(Duration::ZERO), now), Some(Duration::from_secs(40)));
        assert_eq!(inner.delay(ID, Some(Duration::ZERO), expiry), Some(MANUAL_SPACING));
        assert_eq!(
            inner.delay(ID, Some(Duration::from_secs(40)), expiry + RESET_GRACE),
            Some(Duration::ZERO)
        );
        inner.snapshot.provider_mut(ID).reading.as_mut().unwrap().observed_at = expiry;
        assert_eq!(inner.delay(ID, Some(Duration::ZERO), expiry), Some(Duration::from_secs(270)));
    }

    #[test]
    fn rescheduling_uses_elapsed_time_and_backs_off_missing_clis() {
        let mut inner = Inner::default();
        let now = Utc::now();
        let elapsed = Some(Duration::from_secs(130));
        inner.settings.interval_secs = 120;
        assert_eq!(inner.delay(ID, elapsed, now), Some(Duration::ZERO));
        inner.settings.interval_secs = 900;
        assert_eq!(inner.delay(ID, elapsed, now), Some(Duration::from_secs(770)));
        inner.snapshot.provider_mut(ID).failure =
            Some(Failure { at: now, kind: FailureKind::CliMissing, detail: String::new() });
        assert_eq!(inner.delay(ID, Some(Duration::ZERO), now), Some(MISSING_INTERVAL));
        assert!(inner.request(ID, Request::RefreshAll));
        assert_eq!(inner.delay(ID, elapsed, now), Some(Duration::ZERO));
    }

    #[test]
    fn manual_mode_survives_reload_and_only_refresh_actions_schedule_checks() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        assert!(engine.settings().manual_only());
        engine.set_devices_auto(true).unwrap();
        let engine = Engine::load(dir.0.clone());
        assert!(engine.settings().manual_only());
        assert!(engine.settings().devices_auto);
        let now = Utc::now();
        engine.set_tracked(ID, false).unwrap();
        engine.set_tracked(ID, true).unwrap();
        for id in ProviderId::ALL {
            assert_eq!(engine.inner.lock().unwrap().delay(id, None, now), None);
        }
        engine.check_now(Some(ID));
        {
            let mut inner = engine.inner.lock().unwrap();
            assert_eq!(inner.delay(ID, None, now), Some(Duration::ZERO));
            assert_eq!(inner.delay(ProviderId::Claude, None, now), None);
            inner.requested.remove(&ID);
            let elapsed = Some(Duration::from_secs(3600));
            inner.snapshot.provider_mut(ID).reading =
                Some(reading(now - TimeDelta::hours(1), now - RESET_GRACE, 100.0));
            assert_eq!(inner.delay(ID, elapsed, now), None);
            inner.snapshot.provider_mut(ID).failure =
                Some(Failure { at: now, kind: FailureKind::TimedOut, detail: String::new() });
            assert_eq!(inner.delay(ID, elapsed, now), None);
        }
        engine.check_now(None);
        for id in ProviderId::ALL {
            let inner = engine.inner.lock().unwrap();
            assert_eq!(inner.delay(id, None, now), Some(Duration::ZERO));
            assert_eq!(inner.delay(id, Some(Duration::ZERO), now), Some(MANUAL_SPACING));
        }
    }

    #[test]
    fn switching_to_manual_blocks_queued_tracking_checks_but_keeps_clicks() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        engine.set_interval(300).unwrap();
        let now = Utc::now();
        let elapsed = Some(MANUAL_SPACING);
        engine.set_tracked(ID, false).unwrap();
        engine.set_tracked(ID, true).unwrap();
        assert_eq!(engine.inner.lock().unwrap().delay(ID, elapsed, now), Some(Duration::ZERO));
        engine.set_interval(0).unwrap();
        assert_eq!(engine.inner.lock().unwrap().delay(ID, elapsed, now), None);
        engine.check_now(Some(ID));
        assert_eq!(engine.inner.lock().unwrap().delay(ID, elapsed, now), Some(Duration::ZERO));
        engine.set_interval(1).unwrap();
        assert_eq!(engine.settings().interval_secs, MIN_INTERVAL_SECS);
        assert_eq!(
            engine.inner.lock().unwrap().delay(ProviderId::Claude, None, now),
            Some(Duration::ZERO)
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn switching_to_manual_interrupts_only_automatic_reads() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        engine.set_interval(300).unwrap();
        let automatic = engine.cancelled(ID, false);
        tokio::pin!(automatic);
        tokio::select! {
            biased;
            _ = &mut automatic => panic!("Automatic reads should be enabled initially"),
            _ = std::future::ready(()) => {}
        }
        engine.set_interval(0).unwrap();
        tokio::time::timeout(Duration::from_secs(1), automatic).await.unwrap();
        tokio::select! {
            biased;
            _ = engine.cancelled(ID, true) => panic!("Manual reads should remain enabled"),
            _ = std::future::ready(()) => {}
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn sleep_counts_toward_refresh_without_overriding_manual_or_paused_checks() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        engine.set_interval(300).unwrap();
        let mut wake = engine.wake.subscribe();
        let awake = Duration::from_secs(4);
        let slept = Some(check_elapsed(awake, TimeDelta::hours(2)));
        assert_eq!(check_elapsed(awake, TimeDelta::minutes(-1)), awake);
        engine.resumed();
        assert!(wake.has_changed().unwrap());
        wake.borrow_and_update();
        let now = Utc::now();
        {
            let mut inner = engine.inner.lock().unwrap();
            assert!(inner.requested.is_empty());
            assert_eq!(inner.delay(ID, slept, now), Some(Duration::ZERO));
            inner.snapshot.provider_mut(ID).paused = true;
            assert_eq!(inner.delay(ID, slept, now), None);
            inner.snapshot.provider_mut(ID).paused = false;
        }
        engine.set_interval(0).unwrap();
        engine.resumed();
        assert_eq!(engine.inner.lock().unwrap().delay(ID, slept, now), None);
    }

    #[test]
    fn checks_coalesce_and_only_explicit_retries_resume_paused_providers() {
        let now = Utc::now();
        let mut inner = Inner::default();
        inner.settings.off.push(ID);
        assert_eq!(inner.delay(ID, None, now), None);
        assert!(!inner.request(ID, Request::RefreshOne));
        inner.settings.off.clear();
        inner.snapshot.provider_mut(ID).checking = true;
        assert!(!inner.request(ID, Request::RefreshOne));
        inner.snapshot.provider_mut(ID).checking = false;
        inner.snapshot.provider_mut(ID).paused = true;
        assert!(!inner.request(ID, Request::RefreshAll));
        assert_eq!(inner.delay(ID, None, now), None);
        assert!(inner.request(ID, Request::RefreshOne));
        assert!(!inner.request(ID, Request::RefreshOne));
        assert_eq!(inner.delay(ID, Some(Duration::ZERO), now), Some(MANUAL_SPACING));
        assert_eq!(inner.delay(ID, None, now), Some(Duration::ZERO));
    }

    #[test]
    fn settings_keep_disabled_apps_when_display_settings_are_absent_or_unknown() {
        for raw in [
            r#"{"interval_secs":120,"off":["codex"]}"#,
            r#"{"interval_secs":120,"off":["codex"],"display":{"style":"unknown"}}"#,
            r#"{"interval_secs":120,"off":["codex"],"widget_position":{"x":"bad"}}"#,
            r#"{"interval_secs":120,"off":["codex"],"console_balance":{"synced_at":"bad"}}"#,
            r#"{"interval_secs":120,"off":["codex"],"claude_resets":{"count":"bad"}}"#,
            r#"{"interval_secs":120,"off":["codex"],"notes":{"codex":{"text":5}}}"#,
        ] {
            let settings: Settings = serde_json::from_str(raw).unwrap();
            assert_eq!(settings.off, vec![ID]);
            assert_eq!(settings.interval_secs, 120);
            assert_eq!(settings.widget_position, None);
            assert_eq!(settings.console_balance, None);
            assert_eq!(settings.claude_resets, None);
            assert!(!settings.console_auto);
            assert!(settings.notes.is_empty());
            assert!(settings.display.validate().is_ok());
        }
    }

    #[test]
    fn the_saved_view_reads_what_the_app_last_wrote_and_respects_what_is_switched_off() {
        let dir = Scratch::new();
        let now = Utc::now();
        let offset = chrono::FixedOffset::east_opt(0).unwrap();
        assert!(saved_view(&dir.0, now, offset).is_none(), "nothing saved yet");
        let engine = Engine::load(dir.0.clone());
        engine.finish(ID, Ok(reading(now, now + TimeDelta::days(2), 58.0)));
        engine.set_tracked(ProviderId::Grok, false).unwrap();
        let view = saved_view(&dir.0, now, offset).unwrap();
        let line = roomleft_core::view::status_line(&view);
        assert_eq!(line, "Claude ? | Codex 42% | Antigravity ?");
        // Twenty minutes on, with the app not running, the number is no longer vouched for.
        let later = saved_view(&dir.0, now + TimeDelta::minutes(20), offset).unwrap();
        assert_eq!(roomleft_core::view::status_line(&later), "Claude ? | Codex ? | Antigravity ?");
    }

    #[test]
    fn a_held_note_is_one_line_survives_a_restart_and_is_handed_back_once() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        engine.set_note(ID, "  step 3 of\n the migration ").unwrap();
        let saved = Engine::load(dir.0.clone()).settings().notes;
        assert_eq!(saved[&ID].text, "step 3 of the migration");
        assert_eq!(saved[&ID].returned_at, None);
        let stranger = ID.account(std::num::NonZeroU64::new(7).unwrap());
        assert!(engine.set_note(stranger, "not an account").is_err());

        let now = Utc::now();
        let offset = chrono::FixedOffset::east_opt(0).unwrap();
        let mut snapshot = Snapshot::default();
        let mut at = |used| {
            snapshot.provider_mut(ID).reading = Some(reading(now, now + TimeDelta::days(2), used));
            roomleft_core::view::present(&snapshot, now, offset)
        };
        assert!(engine.settle_notes(&at(100.0)).is_empty());
        let back = at(20.0);
        assert_eq!(engine.settle_notes(&back), [(ID, "step 3 of the migration".to_string())]);
        assert!(engine.settle_notes(&back).is_empty());
        assert_eq!(Engine::load(dir.0.clone()).settings().notes[&ID].returned_at, Some(now));
        // An empty line forgets it.
        engine.set_note(ID, " \t ").unwrap();
        assert!(Engine::load(dir.0.clone()).settings().notes.is_empty());
    }

    #[test]
    fn console_snapshots_survive_restarts_and_never_merge_organizations() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        let first = Balance {
            credit_micros: Some(0),
            promotional_micros: Some(12_345_600),
            synced_at: Utc::now(),
        };
        engine.set_console_balance(Some(first.clone())).unwrap();
        let resets: ResetSnapshot = serde_json::from_str(
            r#"{"count":0,"grants":[],"synced_at":"2032-01-01T03:00:00Z"}"#,
        ).unwrap();
        engine.set_claude_resets(Some(resets.clone())).unwrap();
        engine.set_display(Display::default()).unwrap();
        let saved = Engine::load(dir.0.clone());
        assert_eq!(saved.settings().console_balance, Some(first));
        let second = Balance {
            credit_micros: Some(5_000_000),
            promotional_micros: None,
            synced_at: Utc::now(),
        };
        saved.set_console_balance(Some(second.clone())).unwrap();
        assert_eq!(saved.settings().console_balance, Some(second));
        saved.set_console_auto(true, false).unwrap();
        assert!(Engine::load(dir.0.clone()).settings().console_auto);
        saved.set_console_auto(false, false).unwrap();
        assert!(saved.settings().console_balance.is_some());
        saved.set_console_auto(false, true).unwrap();
        assert!(!saved.settings().console_auto);
        assert!(Engine::load(dir.0.clone()).settings().console_balance.is_none());
        assert_eq!(Engine::load(dir.0.clone()).settings().claude_resets, Some(resets));
        saved.set_claude_resets(None).unwrap();
        assert!(Engine::load(dir.0.clone()).settings().claude_resets.is_none());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn disabling_interrupts_a_pending_read_but_editing_the_interval_does_not() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        let disabled = engine.cancelled(ID, false);
        tokio::pin!(disabled);
        engine.set_interval(900).unwrap();
        tokio::select! {
            biased;
            _ = &mut disabled => panic!("Changing the interval should keep the current read"),
            _ = std::future::ready(()) => {}
        }
        engine.set_tracked(ID, false).unwrap();
        tokio::time::timeout(Duration::from_secs(1), disabled).await.unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn linked_mac_upgrade_keeps_visibility_without_saving_a_roster_or_changing_consent() {
        let dir = Scratch::new();
        let path = dir.0.join("settings.json");
        let old = r#"{"devices":{"id":"server1","share":true},"devices_auto":false}"#;
        fs::write(&path, old).unwrap();
        let engine = Engine::load(dir.0.clone());
        let settings = engine.settings();
        assert!(settings.device_list.show_all);
        assert!(settings.devices.unwrap().share);
        assert!(!settings.devices_auto);
        assert_eq!(fs::read_to_string(&path).unwrap(), old);

        let link = |id: &str| Some(crate::devices::Link { id: id.into(), share: false });
        engine.set_devices(link("server1")).unwrap();
        let saved: Value = read_json(&path).unwrap();
        assert_eq!(saved["device_list"], serde_json::json!({
            "showAll": true, "localName": "", "peers": []
        }));
        let reloaded = Engine::load(dir.0.clone());
        assert!(reloaded.settings().device_list.show_all);
        reloaded.set_devices(link("server2")).unwrap();
        assert!(!Engine::load(dir.0.clone()).settings().device_list.show_all);
        fs::write(&path, old).unwrap();
        Engine::load(dir.0.clone()).set_devices(None).unwrap();
        assert!(!Engine::load(dir.0.clone()).settings().device_list.show_all);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn new_unlinked_and_invalid_mac_lists_stay_local() {
        let dir = Scratch::new();
        assert!(!Engine::load(dir.0.clone()).settings().device_list.show_all);
        for saved in [
            r#"{"devices_auto":true}"#,
            r#"{"devices":{"id":"../bad","share":false}}"#,
            r#"{"devices":{"id":"host","share":true},"device_list":null}"#,
            r#"{"devices":{"id":"host","share":true},"device_list":{"localName":"","peers":[]}}"#,
            r#"{"devices":{"id":"host","share":true},"device_list":{"showAll":true,"peers":42}}"#,
            r#"{"device_list":{"localName":"","peers":[],"showAll":true}}"#,
        ] {
            fs::write(dir.0.join("settings.json"), saved).unwrap();
            assert!(!Engine::load(dir.0.clone()).settings().device_list.show_all, "{saved}");
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn local_device_labels_survive_reload_and_failed_saves_leave_the_list_intact() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        let expected: crate::devices::list::DeviceList =
            serde_json::from_str(r#"{"localName":"Desk","peers":[]}"#).unwrap();
        engine.edit_device_list(|list| { *list = expected.clone(); Ok(()) }).unwrap();
        let reloaded = Engine::load(dir.0.clone());
        assert_eq!(reloaded.settings().device_list, expected);
        let block = dir.0.join("settings.tmp");
        fs::create_dir(&block).unwrap();
        assert!(reloaded.edit_device_list(|list| { *list = Default::default(); Ok(()) }).is_err());
        assert_eq!(reloaded.settings().device_list, expected);
        fs::remove_dir(block).unwrap();
    }

    #[test]
    fn concurrent_edits_survive_reload_and_failed_saves_do_not_apply() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        let position = crate::widget::Corner::capture(
            tauri::PhysicalPosition::new(450, 250),
            tauri::PhysicalSize::new(144, 40),
            &tauri::PhysicalRect {
                position: tauri::PhysicalPosition::new(0, 0),
                size: tauri::PhysicalSize::new(1600, 900),
            },
        );
        std::thread::scope(|s| {
            s.spawn(|| engine.set_widget_position(position).unwrap());
            s.spawn(|| engine.set_interval(120).unwrap());
            s.spawn(|| engine.set_tracked(ID, false).unwrap());
            s.spawn(|| {
                engine.set_display(Display { order: vec![ID], ..Display::default() }).unwrap()
            });
        });
        let saved = Engine::load(dir.0.clone()).settings();
        assert_eq!(saved.interval_secs, 120);
        assert_eq!(saved.off, vec![ID]);
        assert_eq!(saved.display.order, vec![ID]);
        assert_eq!(saved.widget_position, Some(position));
        let block = dir.0.join("settings.tmp");
        fs::create_dir(&block).unwrap();
        assert!(engine.set_interval(900).is_err());
        assert_eq!(engine.settings().interval_secs, 120);
        fs::remove_dir(block).unwrap();
    }
}
