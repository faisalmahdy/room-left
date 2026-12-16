//! Automatic checks share a dedicated Comet profile with interactive Billing
//! and Usage windows. Never start a background check while a window owns it.
mod usage_window;

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use roomleft_core::ProviderId;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use super::{amounts, Balance, ConsolePage};
use crate::{
    engine::{Engine, Settings},
    exec,
};

const PERIOD: Duration = Duration::from_secs(15 * 60);
const WORKER: &str = concat!(include_str!("billing.cjs"), "\nmain();");
const MISSING: &str = "Comet and Node.js are required for automatic sync.";
const RETRY: &str = "Couldn’t refresh Billing. Try syncing again later.";
const SIGN_IN: &str = "Sign in again in the Room Left Comet window, then close it.";

struct Installation {
    comet: PathBuf,
    node: PathBuf,
    profile: PathBuf,
}

impl Installation {
    fn find(app: &AppHandle) -> Option<Self> {
        let roots = ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"];
        let locate = |relative: &str| {
            roots
                .iter()
                .filter_map(std::env::var_os)
                .map(|root| PathBuf::from(root).join(relative))
                .find(|path| path.is_file())
        };
        Some(Self {
            comet: locate("Perplexity/Comet/Application/comet.exe")?,
            node: locate("nodejs/node.exe")?,
            profile: app.path().app_local_data_dir().ok()?.join("ClaudeComet"),
        })
    }

    fn open(&self, page: ConsolePage) -> Result<tokio::process::Child, String> {
        std::fs::create_dir_all(&self.profile)
            .map_err(|_| "Couldn’t create the Room Left Comet profile.")?;
        // A normal browser window with a visible address bar, with no
        // automation enabled. Only Comet handles the sign-in.
        tokio::process::Command::new(&self.comet)
            .arg(format!("--user-data-dir={}", self.profile.display()))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-mode",
                "--disable-sync",
                "--new-window",
                page.url(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Couldn’t open the Room Left Comet window.".into())
    }

    async fn read(&self) -> Result<Balance, String> {
        if !self.profile.is_dir() {
            return Err(SIGN_IN.into());
        }
        // The helper and its headless browser share a kill-on-close job.
        // Only fixed code and the browser path are arguments, never page data.
        let output = exec::run(
            &self.node,
            &["-e", WORKER, self.comet.to_str().ok_or(MISSING)?],
            &self.profile,
            Duration::from_secs(35),
        )
        .await
        .map_err(|_| RETRY)?;
        parse_reply(&output.stdout)
    }
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
enum Reply {
    Ok { rows: Vec<String> },
    Signin,
    Unreadable,
}

fn parse_reply(reply: &str) -> Result<Balance, String> {
    match serde_json::from_str::<Reply>(reply) {
        Ok(Reply::Ok { rows }) => amounts::parse(&rows).map_err(|e| e.to_string()),
        Ok(Reply::Signin) => Err(SIGN_IN.into()),
        Ok(Reply::Unreadable) => {
            Err("No credit totals found. Reconnect to check your organization.".into())
        }
        Err(_) => Err(RETRY.into()),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    #[default]
    Off,
    Setup,
    Syncing,
    Ready,
    Error,
    Signin,
    Paused,
}

#[derive(Clone, Copy)]
enum ProfileWindow {
    Billing,
    Usage(u32),
}

#[derive(Default)]
struct Runtime {
    phase: Phase,
    message: Option<String>,
    generation: u64,
    next: Option<Instant>,
    window: Option<ProfileWindow>,
    checking: bool,
}

fn automatic_billing(settings: &Settings) -> bool {
    settings.console_auto && !settings.manual_only() && !settings.off.contains(&ProviderId::Claude)
}

impl Runtime {
    fn reset(&mut self, phase: Phase) {
        self.generation += 1;
        self.next = None;
        self.message = None;
        self.phase = phase;
    }

    // Keep the Comet connection available for Sync even when all timers are off.
    fn scheduled(&self, settings: &Settings) -> Option<Duration> {
        if !automatic_billing(settings) {
            return None;
        }
        self.due()
    }

    fn due(&self) -> Option<Duration> {
        if self.checking
            || self.window.is_some()
            || !matches!(self.phase, Phase::Ready | Phase::Error)
        {
            return None;
        }
        Some(
            self.next.map_or(Duration::ZERO, |next| next.saturating_duration_since(Instant::now())),
        )
    }

    fn usage_pid(&self, connected: bool) -> Result<Option<u32>, String> {
        match self.window {
            Some(ProfileWindow::Usage(pid)) => Ok(Some(pid)),
            Some(ProfileWindow::Billing) => Err("Close the Billing setup window first.".into()),
            None if connected => {
                Err("Open Usage in Room Left’s separate Comet window first.".into())
            }
            None => Ok(None),
        }
    }

    fn begin_check(&mut self) -> u64 {
        self.reset(Phase::Syncing);
        self.checking = true;
        self.generation
    }

    fn finish_check(&mut self, generation: u64) -> bool {
        self.checking = false;
        self.generation == generation
    }
}

struct Comet {
    installation: Option<Installation>,
    engine: Arc<Engine>,
    runtime: Mutex<Runtime>,
    wake: Notify,
}

#[derive(Clone, Serialize)]
pub struct SyncStatus {
    available: bool,
    enabled: bool,
    phase: Phase,
    message: Option<String>,
    usage_open: bool,
}

#[derive(Clone, Serialize)]
pub struct Update {
    sync: SyncStatus,
    balance: Option<Balance>,
}

impl Comet {
    fn snapshot(&self, state: &Runtime) -> Update {
        let settings = self.engine.settings();
        Update {
            sync: SyncStatus {
                available: self.installation.is_some(),
                enabled: settings.console_auto,
                phase: state.phase,
                message: state.message.clone(),
                usage_open: matches!(state.window, Some(ProfileWindow::Usage(_))),
            },
            balance: settings.console_balance,
        }
    }

    fn publish(&self, app: &AppHandle, state: &Runtime) -> Update {
        let update = self.snapshot(state);
        let _ = app.emit("roomleft://console", &update);
        self.wake.notify_one();
        update
    }

    fn stop(&self, app: &AppHandle, clear: bool) -> Result<Update, String> {
        let mut state = self.runtime.lock().unwrap();
        self.engine.set_console_auto(false, clear)?;
        state.reset(Phase::Off);
        Ok(self.publish(app, &state))
    }

    fn open_window(&self, app: &AppHandle, page: ConsolePage) -> Result<Update, String> {
        let mut state = self.runtime.lock().unwrap();
        if state.window.is_some() || state.checking {
            return Err("Finish the current Comet check or close its setup window first.".into());
        }
        if self.engine.settings().off.contains(&ProviderId::Claude) {
            return Err("Enable Claude in Settings before connecting Comet.".into());
        }
        let usage = matches!(page, ConsolePage::PlanUsage);
        let installation = self.installation.as_ref().ok_or(MISSING)?;
        let mut child = installation.open(page)?;
        state.window = Some(if usage {
            let pid = child.id().ok_or("Couldn’t identify the Room Left Comet window.")?;
            usage_window::remember(&installation.profile, &installation.comet, pid);
            ProfileWindow::Usage(pid)
        } else {
            self.engine.set_console_auto(true, false)?;
            ProfileWindow::Billing
        });
        state.reset(Phase::Setup);
        Self::watch_window(app, async move {
            let _ = child.wait().await;
        });
        Ok(self.publish(app, &state))
    }

    fn watch_window(app: &AppHandle, wait: impl std::future::Future<Output = ()> + Send + 'static) {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            wait.await;
            // Let Comet finish releasing its profile before starting a check.
            tokio::time::sleep(Duration::from_secs(1)).await;
            let service = handle.state::<Comet>();
            let mut state = service.runtime.lock().unwrap();
            if let Some(installation) = &service.installation {
                usage_window::forget(&installation.profile);
            }
            state.window = None;
            if state.phase == Phase::Setup {
                state.reset(Phase::Ready);
            }
            service.publish(&handle, &state);
        });
    }

    async fn wait_for_pause(&self) {
        while automatic_billing(&self.engine.settings()) {
            self.wake.notified().await;
        }
    }

    async fn check(&self, app: &AppHandle, manual: bool) -> Result<Balance, String> {
        let (generation, auto) = {
            let mut state = self.runtime.lock().unwrap();
            let settings = self.engine.settings();
            if settings.off.contains(&ProviderId::Claude)
                || state.checking
                || state.window.is_some()
                || (!manual && state.scheduled(&settings) != Some(Duration::ZERO))
            {
                return Err("A Claude sync is already running or paused.".into());
            }
            let generation = state.begin_check();
            self.publish(app, &state);
            (generation, settings.console_auto)
        };
        let result = if auto {
            match &self.installation {
                Some(installation) if manual => installation.read().await,
                Some(installation) => tokio::select! {
                    biased;
                    _ = self.wait_for_pause() => {
                        let mut state = self.runtime.lock().unwrap();
                        if state.finish_check(generation) {
                            state.reset(Phase::Ready);
                        }
                        self.publish(app, &state);
                        return Err("Automatic sync paused.".into());
                    }
                    result = installation.read() => result,
                },
                None => Err(MISSING.into()),
            }
        } else {
            super::read_visible().await
        };
        let mut state = self.runtime.lock().unwrap();
        // Stop, Clear and turning off Claude invalidate work already in flight.
        if !state.finish_check(generation) {
            self.wake.notify_one();
            return Err("Claude sync was stopped.".into());
        }
        let result = result.and_then(|balance| {
            self.engine.set_console_balance(Some(balance.clone()))?;
            Ok(balance)
        });
        if auto {
            state.next = Some(Instant::now() + PERIOD);
            state.phase = match &result {
                Ok(_) => Phase::Ready,
                Err(e) if e == SIGN_IN || e == MISSING => Phase::Signin,
                Err(_) => Phase::Error,
            };
            state.message = result.as_ref().err().cloned();
        } else {
            state.phase = Phase::Off;
        }
        self.publish(app, &state);
        result
    }
}

pub fn status(app: &AppHandle) -> SyncStatus {
    let service = app.state::<Comet>();
    let state = service.runtime.lock().unwrap();
    service.snapshot(&state).sync
}

pub(super) fn open_usage_if_connected(app: &AppHandle) -> Result<bool, String> {
    let service = app.state::<Comet>();
    let window = service.runtime.lock().unwrap().window;
    if let Some(ProfileWindow::Usage(pid)) = window {
        usage_window::show(pid)?;
        return Ok(true);
    }
    if !service.engine.settings().console_auto {
        return Ok(false);
    }
    service.open_window(app, ConsolePage::PlanUsage)?;
    Ok(true)
}

pub(super) fn usage_pid(app: &AppHandle) -> Result<Option<u32>, String> {
    let service = app.state::<Comet>();
    let state = service.runtime.lock().unwrap();
    state.usage_pid(service.engine.settings().console_auto)
}

#[tauri::command]
pub async fn set_console_auto(app: AppHandle, enabled: bool) -> Result<Update, String> {
    let service = app.state::<Comet>();
    if enabled {
        service.open_window(&app, ConsolePage::Billing)
    } else {
        service.stop(&app, false)
    }
}

#[tauri::command]
pub fn clear_claude_credits(app: AppHandle) -> Result<(), String> {
    app.state::<Comet>().stop(&app, true).map(|_| ())
}

#[tauri::command]
pub async fn sync_claude_credits(app: AppHandle) -> Result<Balance, String> {
    app.state::<Comet>().check(&app, true).await
}

pub fn interval_changed(app: &AppHandle) {
    app.state::<Comet>().wake.notify_one();
}

pub fn tracking_changed(app: &AppHandle) {
    let service = app.state::<Comet>();
    let mut state = service.runtime.lock().unwrap();
    let settings = service.engine.settings();
    let phase = if !settings.console_auto {
        Phase::Off
    } else if settings.off.contains(&ProviderId::Claude) {
        Phase::Paused
    } else if state.window.is_some() {
        Phase::Setup
    } else {
        Phase::Ready
    };
    state.reset(phase);
    service.publish(app, &state);
}

pub fn start(app: &AppHandle) {
    let installation = Installation::find(app);
    // A Windows update can restart the widget while the user is signing in.
    // Keep the same visible window and wait before resuming background Billing.
    let existing = installation.as_ref().and_then(|i| usage_window::resume(&i.profile, &i.comet));
    let window = existing.as_ref().map(|w| ProfileWindow::Usage(w.pid()));
    app.manage(Comet {
        installation,
        engine: app.state::<Arc<Engine>>().inner().clone(),
        runtime: Mutex::new(Runtime { window, ..Runtime::default() }),
        wake: Notify::new(),
    });
    tracking_changed(app);
    if let Some(existing) = existing {
        Comet::watch_window(app, existing.wait());
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let service = app.state::<Comet>();
        if std::env::args().any(|arg| arg == "--connect-comet") {
            let _ = service.open_window(&app, ConsolePage::Billing);
        }
        loop {
            let delay = service.runtime.lock().unwrap().scheduled(&service.engine.settings());
            match delay {
                None => service.wake.notified().await,
                Some(Duration::ZERO) => {
                    let _ = service.check(&app, false).await;
                }
                Some(time) => tokio::select! {
                    _ = tokio::time::sleep(time) => (),
                    _ = service.wake.notified() => (),
                },
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_mode_keeps_comet_connected_without_startup_checks_or_retries() {
        let mut settings = Settings { console_auto: true, ..Settings::default() };
        let mut state = Runtime::default();
        for phase in [Phase::Ready, Phase::Error] {
            state.reset(phase);
            settings.interval_secs = 0;
            assert_eq!(state.scheduled(&settings), None);
            settings.interval_secs = 300;
            assert_eq!(state.scheduled(&settings), Some(Duration::ZERO));
        }
    }

    #[test]
    fn only_ready_or_transient_errors_retry_automatically() {
        let mut state = Runtime::default();
        for phase in [Phase::Off, Phase::Setup, Phase::Syncing, Phase::Signin, Phase::Paused] {
            state.reset(phase);
            assert_eq!(state.due(), None);
        }
        for phase in [Phase::Ready, Phase::Error] {
            state.reset(phase);
            assert_eq!(state.due(), Some(Duration::ZERO));
            state.next = Some(Instant::now() + PERIOD);
            assert!(state.due().unwrap().as_secs() >= 899);
            state.window = Some(ProfileWindow::Billing);
            assert_eq!(state.due(), None);
            state.window = None;
        }
    }

    #[test]
    fn connected_usage_never_falls_back_to_a_personal_browser() {
        let mut state = Runtime::default();
        assert_eq!(state.usage_pid(false), Ok(None));
        assert!(state.usage_pid(true).is_err());
        state.window = Some(ProfileWindow::Billing);
        assert!(state.usage_pid(true).is_err());
        state.phase = Phase::Ready;
        state.window = Some(ProfileWindow::Usage(42));
        assert_eq!(state.usage_pid(true), Ok(Some(42)));
        assert_eq!(state.usage_pid(false), Ok(Some(42)));
        assert_eq!(state.due(), None);
        state.window = None;
        assert!(state.usage_pid(true).is_err());
        assert_eq!(state.due(), Some(Duration::ZERO));
    }

    #[test]
    fn stopped_or_paused_sync_cannot_commit_a_late_balance() {
        let mut state = Runtime::default();
        for phase in [Phase::Off, Phase::Paused] {
            let generation = state.begin_check();
            state.reset(phase);
            assert!(!state.finish_check(generation));
            assert_eq!(state.phase, phase);
            assert_eq!(state.due(), None);
        }
        let fresh = state.begin_check();
        assert!(state.finish_check(fresh));
    }

    #[test]
    fn worker_and_visible_reader_share_the_balance_rules() {
        let balance = parse_reply(r#"{"status":"ok","rows":["credit balance","us$0.00","","us$17.81 promotional credit available"]}"#).unwrap();
        assert_eq!(balance.promotional_micros, Some(17_810_000));
        assert_eq!(balance.credit_micros, Some(0));
        assert_eq!(parse_reply(r#"{"status":"signin"}"#).unwrap_err(), SIGN_IN);
        assert_eq!(parse_reply("not json").unwrap_err(), RETRY);
        for reply in [
            r#"{"status":"ok","rows":["us$60.50"]}"#,
            r#"{"status":"unreadable"}"#,
            r#"{"status":"ok","rows":["credit balance","$20","spent"]}"#,
        ] {
            assert!(parse_reply(reply).is_err());
        }
    }
}
