//! Device capacity is independent of quota polling. The local machine works
//! offline. Only an explicitly selected, same-owner Room Left server is used.
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::State;
use tokio::sync::watch;

use crate::engine::{Engine, Settings};

pub(crate) mod activity;
#[cfg(any(windows, target_os = "macos"))]
pub(crate) mod list;

#[cfg(target_os = "linux")]
#[path = "devices/linux.rs"]
mod local;
#[cfg(target_os = "macos")]
#[path = "devices/macos.rs"]
mod local;
#[cfg(windows)]
#[path = "devices/windows.rs"]
mod local;
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod local {
    pub fn capture() -> super::Capacity {
        super::Capacity {
            memory: None,
            swap: None,
            cpu: None,
            disks: Vec::new(),
        }
    }
}
mod tailnet;
use tailnet::{Network, NetworkError};

const MAX_BYTES: u64 = (1 << 53) - 1;
const LOCAL_TIMEOUT: Duration = Duration::from_secs(4);
const LIVE_MS: i64 = 45_000;
const READ_ERROR: &str = "Couldn't read this computer's memory or disks.";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Link {
    pub id: String,
    pub share: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Space {
    total: u64,
    available: u64,
}

impl Space {
    fn valid(&self) -> bool {
        (1..=MAX_BYTES).contains(&self.total) && self.available <= self.total
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Disk {
    name: String,
    format: String,
    removable: bool,
    #[serde(flatten)]
    space: Space,
    #[serde(skip_serializing_if = "Option::is_none")]
    free: Option<u64>,
}

fn valid_format(s: &str) -> bool {
    (1..=16).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capacity {
    memory: Option<Space>,
    disks: Vec<Disk>,
    #[serde(skip_serializing_if = "Option::is_none")]
    swap: Option<Space>,
    /// Percent busy across all cores. Older reporters don't send it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cpu: Option<f64>,
}

impl Capacity {
    fn valid(&self) -> bool {
        let mut seen = HashSet::new();
        (self.memory.is_some() || !self.disks.is_empty())
            && self.memory.as_ref().is_none_or(Space::valid)
            && self.swap.as_ref().is_none_or(Space::valid)
            && self.cpu.is_none_or(|p| (0.0..=100.0).contains(&p))
            && self.disks.len() <= 32
            && self.disks.iter().all(|d| {
                d.space.valid()
                    && valid_format(&d.format)
                    && d.free
                        .is_none_or(|n| (d.space.available..=d.space.total).contains(&n))
                    && (1..=24).contains(&d.name.len())
                    && d.name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/: ".contains(&b))
                    && seen.insert(&d.name)
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    at: i64,
    // Keep the original timestamp for graph deduplication. `at` is adjusted
    // for clock skew and can differ slightly on each fetch of one reading.
    #[serde(
        rename = "serverAt",
        skip_deserializing,
        skip_serializing_if = "Option::is_none"
    )]
    server_at: Option<i64>,
    #[serde(flatten)]
    capacity: Capacity,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Device {
    id: String,
    name: String,
    os: String,
    online: bool,
    last_seen: Option<i64>,
    can_host: bool,
    sample: Option<Sample>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    name: Option<String>,
    peers: Vec<Device>,
    link: Option<Link>,
    server_address: Option<String>,
    error: Option<&'static str>,
    sent_at: Option<i64>,
    share_error: Option<&'static str>,
}

pub fn local_reading() -> Result<Sample, &'static str> {
    let mut capacity = local::capture();
    if !capacity.valid() {
        return Err(READ_ERROR);
    }
    capacity.cpu = activity::sampled();
    Ok(Sample {
        at: chrono::Utc::now().timestamp_millis(),
        server_at: None,
        capacity,
    })
}

#[tauri::command]
pub async fn get_capacity() -> Result<Sample, &'static str> {
    // The local card and an optional one-shot upload can request the same
    // reading concurrently. Reuse it for that burst only. Keep the lock in
    // the blocking task so a sleeping drive can't spawn unbounded workers.
    static WORKER: tokio::sync::Mutex<Option<Sample>> = tokio::sync::Mutex::const_new(None);
    tokio::time::timeout(LOCAL_TIMEOUT, async {
        let mut cache = WORKER.lock().await;
        if let Some(sample) = cache.as_ref() {
            if (0..250).contains(&(chrono::Utc::now().timestamp_millis() - sample.at)) {
                return Ok(sample.clone());
            }
        }
        tokio::task::spawn_blocking(move || {
            let sample = local_reading()?;
            *cache = Some(sample.clone());
            Ok(sample)
        })
        .await
        .map_err(|_| READ_ERROR)?
    })
    .await
    .map_err(|_| "A drive took too long to respond.")?
}

type Sent = Option<Result<i64, &'static str>>;

/// Print usable data even if one drive is asleep or the server is offline.
/// Shell output excludes addresses, account names, Tailscale IDs and consent.
pub async fn capacity_json(all: bool, server: Option<String>) -> serde_json::Value {
    use serde_json::json;
    if !all {
        return match get_capacity().await {
            Ok(reading) => json!(reading),
            Err(message) => json!({"error": message}),
        };
    }
    let remote = async {
        let mut net = Network::discover().await.map_err(NetworkError::message)?;
        let error = match server.as_deref() {
            Some(id) => net.fetch(id).await.err(),
            None => Some("Connect a Room Left server in Devices to see remote readings."),
        };
        Ok::<_, &'static str>((net, error))
    };
    let (local, remote) = tokio::join!(get_capacity(), remote);
    let now = chrono::Utc::now().timestamp_millis();
    let (network, error) = match remote {
        Ok((net, error)) => (Some(net), error),
        Err(error) => (None, Some(error)),
    };
    let mut rows = vec![json!({
        "name": network.as_ref().map(|net| net.name.as_str()).unwrap_or("local"),
        "os": if cfg!(target_os = "macos") { "macOS" } else { std::env::consts::OS },
        "local": true, "server": false, "online": true, "live": local.is_ok(),
        "sample": local.as_ref().ok(), "error": local.err(),
    })];
    if let Some(net) = network {
        for peer in net.peers {
            let live = peer.online
                && peer
                    .sample
                    .as_ref()
                    .is_some_and(|s| (0..=LIVE_MS).contains(&(now - s.at)));
            rows.push(json!({
                "name": peer.name, "os": peer.os, "local": false, "online": peer.online,
                "server": server.as_ref() == Some(&peer.id), "live": live,
                "lastSeen": peer.last_seen, "sample": peer.sample,
            }));
        }
    }
    json!({"version": 1, "generatedAt": now, "error": error, "devices": rows})
}

// A 30-second wait after one timeout would expire a 15-second-old sample.
// Allow two quick retries, then keep the usual outage cadence.
#[derive(Default)]
struct UploadSchedule {
    failures: u8,
}

impl UploadSchedule {
    fn delay(&mut self, result: &Result<i64, NetworkError>) -> Duration {
        let seconds = match result {
            Ok(_) => {
                self.failures = 0;
                15
            }
            Err(NetworkError::Transport | NetworkError::DiscoveryTimeout) => {
                self.failures = self.failures.saturating_add(1);
                match self.failures {
                    1 => 2,
                    2 => 5,
                    _ => 30,
                }
            }
            Err(NetworkError::Other(_)) => {
                self.failures = 0;
                30
            }
        };
        Duration::from_secs(seconds)
    }
}

#[derive(Default)]
pub struct Monitor {
    discovery: tokio::sync::Mutex<Option<(Instant, Network)>>,
    wake: watch::Sender<()>,
    sent: Mutex<Sent>,
}

enum Upload {
    Scheduled,
    Dashboard { refresh: bool },
}

#[derive(Debug, PartialEq)]
enum DashboardRequest {
    LocalOnly,
    Read,
    ReadAndShare,
}

fn dashboard_request(settings: &Settings, refresh: bool, setup: bool) -> DashboardRequest {
    // Setup can verify the server even when its card isn't displayed. It
    // must never send counters, including on an explicit setup refresh.
    if cfg!(any(windows, target_os = "macos")) && setup {
        return DashboardRequest::Read;
    }
    if share_target(settings, Upload::Dashboard { refresh }).is_some() {
        return DashboardRequest::ReadAndShare;
    }
    // A local-only widget should not start Tailscale or fetch the feed
    // just because a server was configured.
    #[cfg(any(windows, target_os = "macos"))]
    if settings.device_list.is_empty() {
        return DashboardRequest::LocalOnly;
    }
    DashboardRequest::Read
}

fn share_target(settings: &Settings, trigger: Upload) -> Option<&Link> {
    let allowed = match trigger {
        Upload::Scheduled => settings.devices_auto,
        Upload::Dashboard { refresh } => refresh && !settings.devices_auto,
    };
    settings
        .devices
        .as_ref()
        .filter(|link| link.share && allowed)
}

impl Monitor {
    #[cfg(target_os = "macos")]
    pub fn resumed(&self) {
        // Resume the reporter immediately. The loop rechecks sharing consent
        // before doing any work, even when the Mac wakes without a network.
        self.wake.send_replace(());
    }

    async fn network(&self, refresh: bool) -> Result<Network, NetworkError> {
        let mut cache = self.discovery.lock().await;
        if let Some((at, network)) = &*cache {
            if !refresh && at.elapsed() < Duration::from_secs(8) {
                return Ok(network.clone());
            }
        }
        *cache = None;
        let network = Network::discover().await?;
        *cache = Some((Instant::now(), network.clone()));
        Ok(network)
    }

    async fn upload(network: &Network, id: &str, sample: Sample) -> Result<i64, NetworkError> {
        network.publish(id, sample.capacity).await?;
        Ok(sample.at)
    }

    async fn scheduled(&self, id: &str, refresh: bool) -> Result<i64, NetworkError> {
        let network = self.network(refresh).await?;
        Self::upload(&network, id, get_capacity().await?).await
    }

    // An old request can't restore an upload badge after disconnect or relink.
    fn record(&self, changes: &watch::Receiver<()>, sent: Sent) {
        let mut last = self.sent.lock().unwrap();
        if !changes.has_changed().unwrap_or(true) {
            *last = sent;
        }
    }

    pub async fn run(self: Arc<Self>, engine: Arc<Engine>) {
        let mut changes = self.wake.subscribe();
        'settings: loop {
            let Some(link) = share_target(&engine.settings(), Upload::Scheduled).cloned() else {
                let _ = changes.changed().await;
                continue;
            };
            let mut schedule = UploadSchedule::default();
            // The Mac may have changed networks while asleep. Recheck the
            // selected node on wake, after relinking and on each retry.
            let mut refresh = true;
            loop {
                // Changing servers or disabling sharing cancels the upload
                // and any pending retry, including its failure count.
                let result = tokio::select! {
                    biased;
                    _ = changes.changed() => continue 'settings,
                    result = self.scheduled(&link.id, refresh) => result,
                };
                refresh = result.is_err();
                let delay = schedule.delay(&result);
                self.record(&changes, Some(result.map_err(NetworkError::message)));
                tokio::select! {
                    biased;
                    _ = changes.changed() => continue 'settings,
                    _ = tokio::time::sleep(delay) => (),
                }
            }
        }
    }
}

#[tauri::command]
pub async fn get_devices(
    engine: State<'_, Arc<Engine>>,
    monitor: State<'_, Arc<Monitor>>,
    refresh: bool,
    setup: Option<bool>,
) -> Result<Dashboard, &'static str> {
    let mut changes = monitor.wake.subscribe();
    let settings = engine.settings();
    let request = dashboard_request(&settings, refresh, setup.unwrap_or(false));
    let send_once = request == DashboardRequest::ReadAndShare;
    let mut page = Dashboard {
        name: None,
        peers: vec![],
        server_address: None,
        error: None,
        link: settings.devices,
        sent_at: None,
        share_error: None,
    };
    if request == DashboardRequest::LocalOnly {
        return Ok(page);
    }
    let (network, sample) = tokio::join!(monitor.network(refresh), async {
        if send_once {
            Some(get_capacity().await)
        } else {
            None
        }
    });
    match network {
        Ok(mut network) => {
            // Filter the per-request copy before merging counters. Server
            // routing and ownership verification are independent of this list.
            #[cfg(any(windows, target_os = "macos"))]
            settings.device_list.retain_selected(&mut network.peers);
            if let Some(server) = &page.link {
                page.error = network.fetch(&server.id).await.err();
                if page.error.is_none() {
                    page.server_address = network.address(&server.id);
                    if let Some(sample) = sample {
                        // No timer or retries. A settings change cancels this
                        // upload even if it arrived during discovery or fetch.
                        let sent = tokio::select! {
                            biased;
                            _ = changes.changed() => return Err("Device settings changed."),
                            result = async {
                                Monitor::upload(&network, &server.id, sample?).await
                            } => result,
                        };
                        monitor.record(&changes, Some(sent.map_err(NetworkError::message)));
                    }
                }
            }
            page.name = Some(network.name);
            // An edit may have removed a device during a slow network read.
            #[cfg(any(windows, target_os = "macos"))]
            engine
                .settings()
                .device_list
                .retain_selected(&mut network.peers);
            page.peers = network.peers;
        }
        Err(error) => page.error = Some(error.message()),
    }
    if send_once && page.error.is_some() {
        monitor.record(&changes, page.error.map(Err));
    }
    let sent = *monitor.sent.lock().unwrap();
    page.sent_at = sent.and_then(Result::ok);
    page.share_error = sent.and_then(Result::err);
    Ok(page)
}

#[tauri::command]
pub fn set_devices_auto(
    engine: State<'_, Arc<Engine>>,
    monitor: State<'_, Arc<Monitor>>,
    enabled: bool,
) -> Result<(), String> {
    engine.set_devices_auto(enabled)?;
    monitor.wake.send_replace(());
    Ok(())
}

#[tauri::command]
pub async fn connect_devices(
    engine: State<'_, Arc<Engine>>,
    monitor: State<'_, Arc<Monitor>>,
    link: Option<Link>,
) -> Result<(), String> {
    let old = engine.settings().devices;
    if let Some(next) = &link {
        // Disconnect and turn-off work even if the host is gone. On connect
        // verify both identities over HTTPS before saving or sending counters.
        if next.share || old.as_ref().map(|s| &s.id) != Some(&next.id) {
            monitor
                .network(true)
                .await
                .map_err(NetworkError::message)?
                .fetch(&next.id)
                .await?;
        }
    }
    engine.set_devices(link)?;
    let mut last = monitor.sent.lock().unwrap();
    *last = None;
    monitor.wake.send_replace(());
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Storage,
    Memory,
}

/// Open the OS's own tools. No paths, commands or remote actions from the UI.
#[tauri::command]
pub async fn manage_capacity(tool: Tool) -> Result<(), &'static str> {
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = tool;
    #[cfg(windows)]
    {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let program = match tool {
            Tool::Storage => "ms-settings:storagesense".to_owned(),
            Tool::Memory => {
                let root = std::env::var_os("SystemRoot").ok_or("Couldn't find Windows.")?;
                std::path::PathBuf::from(root)
                    .join(r"System32\Taskmgr.exe")
                    .to_string_lossy()
                    .into_owned()
            }
        };
        let wide: Vec<u16> = program.encode_utf16().chain([0]).collect();
        // SAFETY: the only two choices are fixed above, with no arguments.
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                null(),
                wide.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize > 32 {
            return Ok(());
        }
    }
    #[cfg(target_os = "macos")]
    {
        let arg = match tool {
            Tool::Storage => "x-apple.systempreferences:com.apple.settings.Storage",
            Tool::Memory => "/System/Applications/Utilities/Activity Monitor.app",
        };
        if tokio::process::Command::new("/usr/bin/open")
            .arg(arg)
            .status()
            .await
            .is_ok_and(|s| s.success())
        {
            return Ok(());
        }
    }
    Err("Couldn't open the system tool.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_retries_are_bounded_and_reset_after_recovery() {
        let mut schedule = UploadSchedule::default();
        let timeout = Err(NetworkError::Transport);
        assert_eq!(schedule.delay(&Ok(1)).as_secs(), 15);
        assert_eq!(schedule.delay(&timeout).as_secs(), 2);
        assert_eq!(schedule.delay(&timeout).as_secs(), 5);
        for _ in 0..300 {
            assert_eq!(schedule.delay(&timeout).as_secs(), 30);
        }
        assert_eq!(schedule.delay(&Ok(2)).as_secs(), 15);
        assert_eq!(schedule.failures, 0);
        assert_eq!(schedule.delay(&timeout).as_secs(), 2);
    }

    #[test]
    fn slow_tailscale_retries_within_the_live_window_without_claiming_sign_out() {
        let mut schedule = UploadSchedule::default();
        let timeout = Err(NetworkError::from(crate::exec::ExecError::TimedOut));
        let elapsed =
            schedule.delay(&Ok(0)) + tailnet::DISCOVERY_TIMEOUT + schedule.delay(&timeout);
        let next_attempt = tailnet::DISCOVERY_TIMEOUT + LOCAL_TIMEOUT + tailnet::REQUEST_TIMEOUT;
        assert!((elapsed + next_attempt).as_millis() < LIVE_MS as u128);
        assert!(matches!(timeout, Err(NetworkError::DiscoveryTimeout)));
        let missing = Err(NetworkError::from(crate::exec::ExecError::Spawn(
            "lost".into(),
        )));
        assert_eq!(schedule.delay(&missing).as_secs(), 30);
        assert_eq!(schedule.failures, 0);
    }

    #[test]
    fn server_rejections_and_local_errors_do_not_trigger_fast_retries() {
        let mut schedule = UploadSchedule::default();
        for message in [
            "Access denied",
            READ_ERROR,
            NetworkError::Transport.message(),
        ] {
            let error = Err(NetworkError::from(message));
            assert_eq!(schedule.delay(&error).as_secs(), 30);
            assert_eq!(schedule.failures, 0);
            assert_eq!(error.map_err(NetworkError::message), Err(message));
        }
    }

    #[test]
    fn manual_and_scheduled_sharing_require_separate_consent() {
        // Before devices_auto existed, even a shared device uploaded on a timer.
        // Keep the link but wait for Refresh until the user chooses a schedule.
        let mut settings: Settings = serde_json::from_str(
            r#"{"interval_secs":300,"devices":{"id":"server1","share":true}}"#,
        )
        .unwrap();
        assert!(!settings.devices_auto);
        assert_eq!(settings.interval_secs, 300);
        for auto in [false, true] {
            settings.devices_auto = auto;
            for share in [false, true] {
                settings.devices.as_mut().unwrap().share = share;
                assert_eq!(
                    share_target(&settings, Upload::Scheduled).is_some(),
                    share && auto
                );
                assert_eq!(
                    share_target(&settings, Upload::Dashboard { refresh: true }).is_some(),
                    share && !auto
                );
                assert!(share_target(&settings, Upload::Dashboard { refresh: false }).is_none());
            }
        }
        settings.devices = None;
        assert!(share_target(&settings, Upload::Scheduled).is_none());
        let invalid: Settings = serde_json::from_str(r#"{"devices_auto":"true"}"#).unwrap();
        assert!(invalid.manual_only());
        assert!(!invalid.devices_auto);
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn local_only_and_setup_reads_never_trigger_manual_sharing() {
        use DashboardRequest::*;
        let mut settings = Settings {
            devices: Some(Link {
                id: "server1".into(),
                share: true,
            }),
            ..Settings::default()
        };
        assert_eq!(dashboard_request(&settings, false, false), LocalOnly);
        assert_eq!(dashboard_request(&settings, true, false), ReadAndShare);
        for refresh in [true, false] {
            assert_eq!(dashboard_request(&settings, refresh, true), Read);
        }
        settings.devices_auto = true;
        assert_eq!(dashboard_request(&settings, true, false), LocalOnly);
        settings.devices_auto = false;
        settings.devices.as_mut().unwrap().share = false;
        assert_eq!(dashboard_request(&settings, true, false), LocalOnly);
        #[cfg(target_os = "macos")]
        {
            settings
                .device_list
                .restore_visibility(true, settings.devices.as_ref());
            assert_eq!(dashboard_request(&settings, true, false), Read);
            settings.devices.as_mut().unwrap().share = true;
            assert_eq!(dashboard_request(&settings, false, false), Read);
            assert_eq!(dashboard_request(&settings, true, true), Read);
        }
    }

    #[test]
    fn switching_servers_rejects_results_from_an_earlier_upload() {
        let monitor = Monitor::default();
        let old = monitor.wake.subscribe();
        monitor.wake.send_replace(());
        let current = monitor.wake.subscribe();
        monitor.record(&current, Some(Ok(42)));
        monitor.record(&old, Some(Err(READ_ERROR)));
        assert_eq!(*monitor.sent.lock().unwrap(), Some(Ok(42)));
    }

    #[test]
    fn disabled_by_default_and_survives_a_settings_round_trip() {
        let old = r#"{"interval_secs":0}"#;
        let mut settings: crate::engine::Settings = serde_json::from_str(old).unwrap();
        assert_eq!(settings.devices, None);
        assert!(!settings.devices_auto);
        settings.devices = Some(Link {
            id: "server1".into(),
            share: true,
        });
        let saved = serde_json::to_string(&settings).unwrap();
        let loaded: crate::engine::Settings = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.devices, settings.devices);
        assert!(!loaded.devices_auto);
        assert!(loaded.manual_only());
        let invalid: crate::engine::Settings =
            serde_json::from_str(r#"{"interval_secs":0,"devices":{"share":true}}"#).unwrap();
        assert!(invalid.devices.is_none());
        assert!(invalid.manual_only());
    }

    #[test]
    fn local_counters_are_valid_and_contain_no_file_paths() {
        let sample = local_reading().unwrap();
        assert!(sample.capacity.memory.is_some());
        assert!(sample.capacity.valid());
        assert!(sample
            .capacity
            .disks
            .iter()
            .all(|d| !d.name.contains('\\') && !d.name.contains("/Users")));
        let body = serde_json::to_value(&sample.capacity).unwrap();
        assert!(body.get("at").is_none() && body.get("id").is_none());
        #[cfg(windows)]
        assert!(sample.capacity.disks.iter().all(|d| d.free.is_none()));
    }

    #[test]
    fn native_tools_are_an_allowlist() {
        for name in ["storage", "memory"] {
            assert!(serde_json::from_value::<Tool>(name.into()).is_ok());
        }
        for name in ["delete", "url", "file://example", "memory --arg"] {
            assert!(serde_json::from_value::<Tool>(name.into()).is_err());
        }
    }

    #[tokio::test]
    async fn local_command_excludes_identity_and_connection_details() {
        let output = capacity_json(false, Some("ignored".into())).await;
        assert!(output["memory"]["total"].as_u64().is_some_and(|v| v > 0));
        for key in [
            "serverAt",
            "name",
            "id",
            "link",
            "share",
            "serverAddress",
            "devices",
        ] {
            assert!(output.get(key).is_none());
        }
    }
}
