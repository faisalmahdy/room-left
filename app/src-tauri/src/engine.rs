//! Owns the readings. The engine checks usage on a schedule, keeps the last good
//! reading when a check fails, and saves what it knows so a restart starts from
//! the last reading instead of from nothing. It runs whether or not the flyout
//! is open; the window only ever looks at a snapshot.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sisa_core::claude::{self, ReadError};
use sisa_core::view::{present, View};
use sisa_core::{Failure, FailureKind, ProviderId, Reading, Snapshot};
use tokio::sync::Notify;

use crate::exec::{self, ExecError};

pub const MIN_INTERVAL_SECS: u64 = 120;
const DEFAULT_INTERVAL_SECS: u64 = 300;
/// The CLI answers in 5 to 10 seconds. Past this, something is wrong.
const READ_DEADLINE: Duration = Duration::from_secs(45);
/// Two manual checks closer together than this become one.
const MANUAL_SPACING: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub interval_secs: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { interval_secs: DEFAULT_INTERVAL_SECS }
    }
}

struct Inner {
    snapshot: Snapshot,
    settings: Settings,
    failures_in_a_row: u32,
    /// Last figure written to the history log, per limit.
    logged: HashMap<String, (f64, Option<DateTime<Utc>>)>,
}

pub struct Engine {
    inner: Mutex<Inner>,
    wake: Notify,
    data_dir: PathBuf,
}

impl Engine {
    pub fn load(data_dir: PathBuf) -> Arc<Self> {
        let _ = std::fs::create_dir_all(data_dir.join("workspace"));
        let mut snapshot: Snapshot = read_json(&data_dir.join("state.json")).unwrap_or_default();
        if snapshot.providers.is_empty() {
            snapshot = Snapshot::default();
        }
        for provider in &mut snapshot.providers {
            provider.checking = false;
        }
        let mut settings: Settings =
            read_json(&data_dir.join("settings.json")).unwrap_or_default();
        settings.interval_secs = settings.interval_secs.max(MIN_INTERVAL_SECS);
        Arc::new(Self {
            inner: Mutex::new(Inner {
                snapshot,
                settings,
                failures_in_a_row: 0,
                logged: HashMap::new(),
            }),
            wake: Notify::new(),
            data_dir,
        })
    }

    pub fn view(&self) -> View {
        present(&self.inner.lock().unwrap().snapshot, Utc::now())
    }

    pub fn settings(&self) -> Settings {
        self.inner.lock().unwrap().settings.clone()
    }

    pub fn set_interval(&self, secs: u64) {
        let settings = {
            let mut inner = self.inner.lock().unwrap();
            inner.settings.interval_secs = secs.max(MIN_INTERVAL_SECS);
            inner.settings.clone()
        };
        write_json(&self.data_dir.join("settings.json"), &settings);
        self.wake.notify_one();
    }

    /// Asks for a check now. Also the only way out of a paused state.
    pub fn check_now(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            for provider in &mut inner.snapshot.providers {
                provider.paused = false;
            }
        }
        self.wake.notify_one();
    }

    /// Runs until the app exits. `changed` is called after every change to the snapshot.
    pub async fn run(self: Arc<Self>, changed: impl Fn() + Send + Sync + 'static) {
        let mut last_check: Option<Instant> = None;
        loop {
            if !self.paused() {
                if let Some(at) = last_check {
                    let since = at.elapsed();
                    if since < MANUAL_SPACING {
                        tokio::time::sleep(MANUAL_SPACING - since).await;
                    }
                }
                self.check_claude(&changed).await;
                last_check = Some(Instant::now());
            }
            let delay = self.next_delay();
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = self.wake.notified() => {}
            }
        }
    }

    fn paused(&self) -> bool {
        self.inner.lock().unwrap().snapshot.providers.iter().all(|p| p.paused)
    }

    /// The chosen interval, or sooner after a failure: one minute, two, then the interval.
    fn next_delay(&self) -> Duration {
        let inner = self.inner.lock().unwrap();
        let interval = inner.settings.interval_secs;
        let secs = match inner.failures_in_a_row {
            0 => interval,
            1 => interval.min(60),
            2 => interval.min(120),
            _ => interval,
        };
        Duration::from_secs(secs)
    }

    async fn check_claude(&self, changed: &(impl Fn() + Send + Sync)) {
        self.update(|inner| inner.snapshot.providers[0].checking = true);
        changed();

        let result = self.read_claude().await;

        self.update(|inner| {
            let state = &mut inner.snapshot.providers[0];
            state.checking = false;
            match result {
                Ok(reading) => {
                    state.reading = Some(reading);
                    state.failure = None;
                    state.paused = false;
                    inner.failures_in_a_row = 0;
                }
                Err(failure) => {
                    state.paused = failure.kind == FailureKind::SpentTokens;
                    state.failure = Some(failure);
                    inner.failures_in_a_row += 1;
                }
            }
        });
        self.persist();
        changed();
    }

    async fn read_claude(&self) -> Result<Reading, Failure> {
        let fail = |kind, detail: String| Failure { kind, detail, at: Utc::now() };
        let Some(claude) = exec::find_claude() else {
            return Err(fail(FailureKind::CliMissing, String::new()));
        };
        // A folder of its own, so the CLI never picks up some project's settings.
        let workspace = self.data_dir.join("workspace");
        let output = exec::run(&claude, &claude::USAGE_ARGS, &workspace, READ_DEADLINE)
            .await
            .map_err(|e| match e {
                ExecError::TimedOut => fail(FailureKind::TimedOut, String::new()),
                ExecError::Spawn(detail) => fail(FailureKind::Failed, detail),
            })?;
        let offset = *chrono::Local::now().offset();
        claude::read(&output.stdout, &output.stderr, Utc::now(), offset).map_err(|e| match e {
            ReadError::SignedOut => fail(FailureKind::SignedOut, String::new()),
            ReadError::SpentTokens => fail(FailureKind::SpentTokens, String::new()),
            ReadError::Unreadable(detail) => fail(FailureKind::Unreadable, detail),
        })
    }

    fn update(&self, change: impl FnOnce(&mut Inner)) {
        let mut inner = self.inner.lock().unwrap();
        change(&mut inner);
        inner.snapshot.revision += 1;
    }

    /// Saves the snapshot, and appends to the history log every figure that changed.
    /// The log is what a later burn chart or forecast will be drawn from.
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
                    let figure = (window.used, window.resets_at);
                    if inner.logged.get(&key) != Some(&figure) {
                        inner.logged.insert(key, figure);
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
}

#[derive(Serialize)]
struct HistoryLine {
    at: DateTime<Utc>,
    provider: ProviderId,
    limit: String,
    used: f64,
    resets_at: Option<DateTime<Utc>>,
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
