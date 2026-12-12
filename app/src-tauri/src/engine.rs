//! Owns the readings. The engine checks each provider on a schedule, keeps the
//! last good reading when a check fails, and saves what it knows so a restart
//! starts from the last reading instead of from nothing. Providers are checked
//! independently: a slow or broken one never delays the others. All of it runs
//! whether or not the flyout is open; the window only ever looks at a snapshot.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sisa_core::view::{present, View};
use sisa_core::{
    antigravity, claude, codex, grok, Failure, FailureKind, ProviderId, ReadError, Reading,
    Snapshot,
};
use tokio::sync::Notify;

use crate::exec::{self, ExecError, Session};

pub const MIN_INTERVAL_SECS: u64 = 120;
const DEFAULT_INTERVAL_SECS: u64 = 300;
/// The slowest CLI answers in about ten seconds. Past this, something is wrong.
const READ_DEADLINE: Duration = Duration::from_secs(60);
/// Two manual checks closer together than this become one.
const MANUAL_SPACING: Duration = Duration::from_secs(10);
/// An unchanged figure is still logged this often, so the history shows the
/// app was watching and the line between two points can be trusted.
const HEARTBEAT_SECS: i64 = 30 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub interval_secs: u64,
    /// Providers the person has turned off.
    #[serde(default)]
    pub off: Vec<ProviderId>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { interval_secs: DEFAULT_INTERVAL_SECS, off: vec![] }
    }
}

struct Inner {
    snapshot: Snapshot,
    settings: Settings,
    failures_in_a_row: HashMap<ProviderId, u32>,
    /// Last figure written to the history log, per limit, and when.
    logged: HashMap<String, (f64, Option<DateTime<Utc>>, DateTime<Utc>)>,
}

pub struct Engine {
    inner: Mutex<Inner>,
    wakes: HashMap<ProviderId, Notify>,
    data_dir: PathBuf,
    http: reqwest::Client,
    /// Whether this Grok CLI answers `x.ai/billing`. Found out once, on first use.
    grok_agent: AtomicBool,
}

/// One limit's recorded readings within its current window.
#[derive(Serialize)]
pub struct Series {
    pub limit: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub points: Vec<Point>,
}

#[derive(Serialize)]
pub struct Point {
    pub at: DateTime<Utc>,
    pub left: f64,
}

#[derive(Serialize, Deserialize)]
struct HistoryLine {
    at: DateTime<Utc>,
    provider: ProviderId,
    limit: String,
    used: f64,
    resets_at: Option<DateTime<Utc>>,
}

impl Engine {
    pub fn load(data_dir: PathBuf) -> Arc<Self> {
        let _ = std::fs::create_dir_all(data_dir.join("workspace"));
        let mut snapshot: Snapshot =
            read_json::<Snapshot>(&data_dir.join("state.json")).unwrap_or_default().normalised();
        for provider in &mut snapshot.providers {
            provider.checking = false;
        }
        let mut settings: Settings =
            read_json(&data_dir.join("settings.json")).unwrap_or_default();
        settings.interval_secs = settings.interval_secs.max(MIN_INTERVAL_SECS);
        let http = reqwest::Client::builder()
            // The sign-in goes to the billing endpoint and nowhere a redirect points.
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_default();
        Arc::new(Self {
            inner: Mutex::new(Inner {
                snapshot,
                settings,
                failures_in_a_row: HashMap::new(),
                logged: HashMap::new(),
            }),
            wakes: ProviderId::ALL.iter().map(|id| (*id, Notify::new())).collect(),
            data_dir,
            http,
            grok_agent: AtomicBool::new(true),
        })
    }

    /// What may be shown right now, for the providers that are switched on.
    pub fn view(&self) -> View {
        let snapshot = {
            let inner = self.inner.lock().unwrap();
            let mut snapshot = inner.snapshot.clone();
            snapshot.providers.retain(|p| !inner.settings.off.contains(&p.provider));
            snapshot
        };
        present(&snapshot, Utc::now(), *chrono::Local::now().offset())
    }

    pub fn settings(&self) -> Settings {
        self.inner.lock().unwrap().settings.clone()
    }

    pub fn set_interval(&self, secs: u64) {
        self.change_settings(|settings| settings.interval_secs = secs.max(MIN_INTERVAL_SECS));
    }

    pub fn set_tracked(&self, provider: ProviderId, tracked: bool) {
        self.change_settings(|settings| {
            settings.off.retain(|p| *p != provider);
            if !tracked {
                settings.off.push(provider);
            }
        });
        if tracked {
            self.check_now(Some(provider));
        }
    }

    fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let settings = {
            let mut inner = self.inner.lock().unwrap();
            change(&mut inner.settings);
            inner.settings.clone()
        };
        write_json(&self.data_dir.join("settings.json"), &settings);
    }

    /// Asks for a check now: of one provider, or of all. Also the way out of a paused state.
    pub fn check_now(&self, provider: Option<ProviderId>) {
        let targets: Vec<ProviderId> = match provider {
            Some(id) => vec![id],
            None => ProviderId::ALL.to_vec(),
        };
        {
            let mut inner = self.inner.lock().unwrap();
            for id in &targets {
                inner.snapshot.provider_mut(*id).paused = false;
            }
        }
        for id in targets {
            self.wakes[&id].notify_one();
        }
    }

    /// Runs until the app exits. `changed` is called after every change to the snapshot.
    pub async fn run(self: Arc<Self>, changed: impl Fn() + Send + Sync + 'static) {
        let changed: &(dyn Fn() + Send + Sync) = &changed;
        tokio::join!(
            self.watch(ProviderId::Claude, changed),
            self.watch(ProviderId::Codex, changed),
            self.watch(ProviderId::Grok, changed),
            self.watch(ProviderId::Antigravity, changed),
        );
    }

    async fn watch(&self, id: ProviderId, changed: &(dyn Fn() + Send + Sync)) {
        let mut last_check: Option<Instant> = None;
        loop {
            if self.wanted(id) {
                if let Some(at) = last_check {
                    let since = at.elapsed();
                    if since < MANUAL_SPACING {
                        tokio::time::sleep(MANUAL_SPACING - since).await;
                    }
                }
                self.check(id, changed).await;
                last_check = Some(Instant::now());
            }
            let delay = self.next_delay(id);
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = self.wakes[&id].notified() => {}
            }
        }
    }

    /// Switched on, and not paused.
    fn wanted(&self, id: ProviderId) -> bool {
        let mut inner = self.inner.lock().unwrap();
        !inner.settings.off.contains(&id) && !inner.snapshot.provider_mut(id).paused
    }

    /// The chosen interval, or sooner after a failure: one minute, two, then the interval.
    fn next_delay(&self, id: ProviderId) -> Duration {
        let inner = self.inner.lock().unwrap();
        let interval = inner.settings.interval_secs;
        let secs = match inner.failures_in_a_row.get(&id).copied().unwrap_or(0) {
            0 => interval,
            1 => interval.min(60),
            2 => interval.min(120),
            _ => interval,
        };
        Duration::from_secs(secs)
    }

    async fn check(&self, id: ProviderId, changed: &(dyn Fn() + Send + Sync)) {
        self.update(|inner| inner.snapshot.provider_mut(id).checking = true);
        changed();

        let result = self.read(id).await;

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
        self.persist();
        changed();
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

        match id {
            ProviderId::Claude => {
                let out = exec::run(&cli, &claude::USAGE_ARGS, &workspace, READ_DEADLINE)
                    .await
                    .map_err(from_exec)?;
                let offset = *chrono::Local::now().offset();
                claude::read(&out.stdout, &out.stderr, Utc::now(), offset).map_err(from_read)
            }
            ProviderId::Antigravity => {
                let out = exec::run(&cli, &antigravity::USAGE_ARGS, &workspace, READ_DEADLINE)
                    .await
                    .map_err(from_exec)?;
                antigravity::read(&out.stdout, &out.stderr, Utc::now()).map_err(from_read)
            }
            ProviderId::Codex => {
                let answer = ask(&cli, &codex::SERVER_ARGS, &workspace, |mut session| async move {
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
            ProviderId::Grok => {
                if self.grok_agent.load(Ordering::Relaxed) {
                    let answer =
                        ask(&cli, &grok::AGENT_ARGS, &workspace, |mut session| async move {
                            session.send(&grok::initialize(1)).await?;
                            session.answer(1).await?;
                            session.send(&grok::request(2)).await?;
                            session.answer(2).await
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
                self.read_grok_billing().await
            }
        }
    }

    /// The route for Grok CLIs without `x.ai/billing`: the billing endpoint the
    /// CLI itself calls, with the sign-in it saved. One GET, no redirects, and
    /// the token is never written or logged.
    async fn read_grok_billing(&self) -> Result<Reading, Failure> {
        let fail = |kind, detail: &str| Failure { kind, detail: detail.to_string(), at: Utc::now() };
        let auth = exec::home()
            .map(|home| home.join(".grok").join("auth.json"))
            .and_then(|path| std::fs::read_to_string(path).ok());
        let Some(credential) = auth.as_deref().and_then(grok::credential) else {
            return Err(fail(FailureKind::SignedOut, ""));
        };
        let response = self
            .http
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
                let body: Value = serde_json::from_str(&text)
                    .map_err(|_| fail(FailureKind::Unreadable, "Couldn't read Grok's usage answer."))?;
                grok::read(&body, Utc::now()).map_err(|e| match e {
                    ReadError::SignedOut => fail(FailureKind::SignedOut, ""),
                    ReadError::SpentTokens => fail(FailureKind::SpentTokens, ""),
                    ReadError::Unreadable(detail) => fail(FailureKind::Unreadable, &detail),
                })
            }
            401 | 403 => Err(fail(FailureKind::SignedOut, "")),
            429 => Err(fail(FailureKind::Failed, "Grok is rate limiting checks. Sisa will try again automatically.")),
            other => Err(fail(FailureKind::Failed, &format!("Grok answered with an error ({other})."))),
        }
    }

    fn update(&self, change: impl FnOnce(&mut Inner)) {
        let mut inner = self.inner.lock().unwrap();
        change(&mut inner);
        inner.snapshot.revision += 1;
    }

    /// Saves the snapshot, and appends to the history log: every changed figure,
    /// and unchanged ones on a heartbeat.
    fn persist(&self) {
        let (snapshot, lines) = {
            let mut inner = self.inner.lock().unwrap();
            let snapshot = inner.snapshot.clone();
            let mut lines = Vec::new();
            for provider in &snapshot.providers {
                let Some(reading) = provider.reading.as_ref().filter(|_| provider.failure.is_none())
                else {
                    continue;
                };
                for window in &reading.windows {
                    let key = format!("{:?}/{}", provider.provider, window.id);
                    let due = match inner.logged.get(&key) {
                        Some((used, resets_at, at)) => {
                            *used != window.used
                                || *resets_at != window.resets_at
                                || (reading.observed_at - *at).num_seconds() >= HEARTBEAT_SECS
                        }
                        None => true,
                    };
                    if due {
                        inner
                            .logged
                            .insert(key, (window.used, window.resets_at, reading.observed_at));
                        lines.push(HistoryLine {
                            at: reading.observed_at,
                            provider: provider.provider,
                            limit: window.id.clone(),
                            used: window.used,
                            resets_at: window.resets_at,
                        });
                    }
                }
            }
            (snapshot, lines)
        };
        write_json(&self.data_dir.join("state.json"), &snapshot);
        if lines.is_empty() {
            return;
        }
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.data_dir.join("history.jsonl"));
        if let Ok(mut log) = log {
            for line in lines {
                if let Ok(json) = serde_json::to_string(&line) {
                    let _ = writeln!(log, "{json}");
                }
            }
        }
    }

    /// The recorded readings of each of a provider's limits, within its current window.
    pub fn history(&self, provider: ProviderId) -> Vec<Series> {
        let windows = {
            let inner = self.inner.lock().unwrap();
            inner
                .snapshot
                .providers
                .iter()
                .find(|p| p.provider == provider)
                .and_then(|p| p.reading.as_ref())
                .map(|r| r.windows.clone())
                .unwrap_or_default()
        };
        let log = std::fs::read_to_string(self.data_dir.join("history.jsonl")).unwrap_or_default();
        let lines: Vec<HistoryLine> = log
            .lines()
            .filter_map(|line| serde_json::from_str::<HistoryLine>(line).ok())
            .filter(|line| line.provider == provider)
            .collect();
        windows
            .iter()
            .filter_map(|window| {
                let end = window.resets_at?;
                let start = end - chrono::Duration::seconds(window.length_secs?);
                let points = lines
                    .iter()
                    // Readings from an earlier window belong to an allowance that is gone.
                    .filter(|line| line.limit == window.id && line.resets_at == Some(end))
                    .filter(|line| line.at >= start && line.at <= end)
                    .map(|line| Point { at: line.at, left: (100.0 - line.used).clamp(0.0, 100.0) })
                    .collect();
                Some(Series { limit: window.id.clone(), start, end, points })
            })
            .collect()
    }
}

/// Starts a CLI, holds a short JSON-RPC conversation with it, and ends it.
async fn ask<F, Fut>(cli: &Path, args: &[&str], cwd: &Path, talk: F) -> Result<Value, ExecError>
where
    F: FnOnce(Session) -> Fut,
    Fut: std::future::Future<Output = Result<Value, ExecError>>,
{
    let session = Session::start(cli, args, cwd)?;
    match tokio::time::timeout(Duration::from_secs(30), talk(session)).await {
        Ok(answer) => answer,
        Err(_) => Err(ExecError::TimedOut),
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Writes through a temporary file so a crash mid-write cannot leave half a file.
fn write_json<T: Serialize>(path: &Path, value: &T) {
    let Ok(json) = serde_json::to_string_pretty(value) else { return };
    let temp = path.with_extension("tmp");
    if std::fs::write(&temp, json).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}
