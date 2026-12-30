//! On-demand, local activity. These rows never enter Capacity, the network
//! protocol, quota history or saved settings.
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    checked_at: i64,
    cpu_percent: Option<f64>,
    private_memory: bool,
    apps: Vec<App>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct App {
    name: String,
    memory_bytes: u64,
    cpu_percent: Option<f64>,
    processes: u32,
}

#[tauri::command]
pub async fn get_activity() -> Result<Activity, String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        use tokio::sync::Semaphore;
        // Don't queue additional samples if a second window asks mid-refresh.
        static WORKER: Semaphore = Semaphore::const_new(1);
        let permit = WORKER.try_acquire().map_err(|_| "Already checking apps.")?;
        #[cfg(target_os = "macos")]
        {
            let _permit = permit;
            local::capture().await
        }
        #[cfg(windows)]
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            local::capture()
        })
        .await
        .map_err(|_| "Couldn’t check apps on this PC.")?
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    Err("App activity is available on Windows and macOS.".into())
}

/// CPU use across all cores since the previous call. It lists no apps and
/// never waits, so a widget that stays open can ask every few seconds.
#[tauri::command]
pub fn get_load() -> Option<f64> {
    static METER: Meter = Meter::new();
    // An average since the widget was last open says nothing about now.
    METER.read(15)
}

/// The figure sent with a shared reading. Uploads are 15 seconds apart, so
/// each one covers the time since the last. A first or late one takes a
/// quarter of a second, or up to 1.5 seconds on a Mac, which can repeat the
/// same counters for a second. Call it from a blocking thread.
pub(super) fn sampled() -> Option<f64> {
    static METER: Meter = Meter::new();
    let percent = METER.read(90).or_else(|| {
        (0..6).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(250));
            METER.read(90)
        })
    })?;
    Some((percent * 10.0).round() / 10.0)
}

/// Remembers the last counters. Two uses must not share one, or each would
/// cut the other's interval short.
struct Meter(std::sync::Mutex<Option<(std::time::Instant, (u64, u64))>>);

impl Meter {
    const fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }

    fn read(&self, max_age: u64) -> Option<f64> {
        let now = system_times()?;
        let last = self.0.lock().ok()?.replace((std::time::Instant::now(), now));
        let (_, before) = last.filter(|(at, _)| at.elapsed().as_secs() < max_age)?;
        summary::busy(before, now)
    }
}

#[cfg(any(windows, target_os = "macos"))]
use local::system_times;

/// `(all, idle)` from the first line of /proc/stat. Guest time is already
/// part of user time, and waiting on a disk leaves the core free.
#[cfg(any(target_os = "linux", test))]
fn proc_stat(text: &str) -> Option<(u64, u64)> {
    let fields: Vec<u64> = text
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .take(8)
        .map_while(|v| v.parse().ok())
        .collect();
    (fields.len() >= 5).then(|| (fields.iter().sum(), fields[3] + fields[4]))
}

#[cfg(target_os = "linux")]
fn system_times() -> Option<(u64, u64)> {
    proc_stat(&std::fs::read_to_string("/proc/stat").ok()?)
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn system_times() -> Option<(u64, u64)> {
    None
}

#[cfg(target_os = "macos")]
#[path = "activity/macos.rs"]
mod local;

mod summary {
    #[cfg(any(windows, target_os = "macos", test))]
    use super::{Activity, App};
    #[cfg(any(windows, target_os = "macos", test))]
    use std::collections::BTreeMap;

    #[cfg(any(windows, target_os = "macos", test))]
    pub(super) struct Process {
        pub name: String,
        pub memory_bytes: u64,
        pub private: Option<u64>,
        pub ticks: Option<u64>,
    }

    /// `(all, idle)` ticks at two moments. "All" already includes idle time.
    pub(super) fn busy(before: (u64, u64), after: (u64, u64)) -> Option<f64> {
        let all = after.0.checked_sub(before.0).filter(|&all| all > 0)?;
        let idle = after.1.checked_sub(before.1)?.min(all);
        Some((all - idle) as f64 / all as f64 * 100.0)
    }

    #[cfg(any(windows, test))]
    pub(super) fn app_name(filename: &str) -> Option<String> {
        let file = filename.rsplit(['\\', '/']).next()?;
        let stem = file.get(..file.len().checked_sub(4)?)?;
        if !file[stem.len()..].eq_ignore_ascii_case(".exe") || stem.is_empty() {
            return None;
        }
        let name = match stem.to_ascii_lowercase().as_str() {
            "svchost" | "csrss" | "winlogon" | "fontdrvhost" | "conhost" | "sihost"
            | "runtimebroker" | "taskhostw" | "dllhost" | "ctfmon" | "crashpad_handler"
            | "backgroundtaskhost" => return None,
            "chrome" => "Google Chrome",
            "comet" => "Comet",
            "firefox" => "Firefox",
            "brave" => "Brave",
            "msedge" => "Microsoft Edge",
            "msedgewebview2" => "Edge WebView2",
            "explorer" => "Windows Explorer",
            "dwm" => "Desktop Window Manager",
            "code" => "Visual Studio Code",
            "devenv" => "Visual Studio",
            "node" => "Node.js",
            "roomleft" => "Room Left",
            "codex" => "Codex",
            "claude" => "Claude",
            "ms-teams" => "Microsoft Teams",
            "winword" => "Word",
            "excel" => "Excel",
            "powerpnt" => "PowerPoint",
            "windowsterminal" => "Windows Terminal",
            _ => stem,
        };
        clean_label(name)
    }

    pub(super) fn clean_label(name: &str) -> Option<String> {
        let label: String = name
            .chars()
            .filter(|c| {
                !c.is_control()
                    && !matches!(c, '/' | '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
            .take(64)
            .collect();
        let label = label.trim();
        (!label.is_empty()).then(|| label.to_owned())
    }

    // The host and process counters use different time units on macOS.
    pub(super) fn summarize(
        rows: Vec<Process>,
        system: Option<(u64, u64)>,
        app_total: Option<u64>,
    ) -> Activity {
        let percent =
            |ticks: u64, all: u64| (all > 0).then(|| ticks.min(all) as f64 * 100.0 / all as f64);
        let cpu_percent = system.and_then(|(all, idle)| percent(all.checked_sub(idle)?, all));
        // Never mix private and shared-inclusive working sets in the same list.
        let private_memory = !rows.is_empty() && rows.iter().all(|r| r.private.is_some());
        let mut groups = BTreeMap::new();
        for row in rows {
            let app = groups
                .entry(row.name.to_lowercase())
                .or_insert_with(|| App {
                    name: row.name,
                    memory_bytes: 0,
                    cpu_percent: None,
                    processes: 0,
                });
            let bytes = if private_memory {
                row.private.unwrap_or_default()
            } else {
                row.memory_bytes
            };
            app.memory_bytes = app.memory_bytes.saturating_add(bytes);
            app.processes += 1;
            if let Some(cpu) = row.ticks.and_then(|t| percent(t, app_total?)) {
                app.cpu_percent = Some((app.cpu_percent.unwrap_or(0.0) + cpu).min(100.0));
            }
        }
        let mut apps: Vec<_> = groups.into_values().collect();
        // Reserve space for CPU-heavy apps even if they use very little RAM.
        const LIMIT: usize = 64;
        if apps.len() > LIMIT {
            apps.sort_by(|a, b| {
                b.cpu_percent
                    .unwrap_or(0.0)
                    .total_cmp(&a.cpu_percent.unwrap_or(0.0))
            });
            let busy = apps
                .iter()
                .take(16)
                .take_while(|a| a.cpu_percent > Some(0.0))
                .count();
            apps[busy..].sort_by_key(|a| std::cmp::Reverse(a.memory_bytes));
            apps.truncate(LIMIT);
        }
        apps.sort_by_key(|a| std::cmp::Reverse(a.memory_bytes));
        Activity {
            checked_at: chrono::Utc::now().timestamp_millis(),
            cpu_percent,
            private_memory,
            apps,
        }
    }
}

#[cfg(windows)]
mod local {
    use super::{
        summary::{app_name, summarize, Process},
        Activity,
    };
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::time::Duration;
    use windows_sys::Win32::{
        Foundation::{FILETIME, INVALID_HANDLE_VALUE, STILL_ACTIVE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            ProcessStatus::{
                K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
            },
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{
                GetCurrentProcessId, GetExitCodeProcess, GetProcessTimes, GetSystemTimes,
                OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
    };

    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }

    pub(super) fn system_times() -> Option<(u64, u64)> {
        let mut times: [FILETIME; 3] = unsafe { std::mem::zeroed() };
        let [idle, kernel, user] = &mut times;
        // SAFETY: each output points to its own writable FILETIME.
        (unsafe { GetSystemTimes(idle, kernel, user) } != 0)
            .then(|| (ticks(*kernel) + ticks(*user), ticks(*idle)))
    }

    fn process_ticks(process: &OwnedHandle) -> Option<u64> {
        let mut times: [FILETIME; 4] = unsafe { std::mem::zeroed() };
        let [start, exit, kernel, user] = &mut times;
        // SAFETY: handle is live and all buffers are sized, disjoint outputs.
        (unsafe { GetProcessTimes(process.as_raw_handle(), start, exit, kernel, user) } != 0)
            .then(|| ticks(*kernel) + ticks(*user))
    }

    fn read(process: &OwnedHandle, name: String, before: Option<u64>) -> Option<Process> {
        let handle = process.as_raw_handle();
        let mut status = 0;
        let mut mem: PROCESS_MEMORY_COUNTERS_EX2 = unsafe { std::mem::zeroed() };
        mem.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        mem.PrivateWorkingSetSize = usize::MAX;
        // SAFETY: EX2 starts with the base counters and has space for both
        // extensions. Older Windows may only support the base structure.
        unsafe {
            if GetExitCodeProcess(handle, &mut status) == 0 || status != STILL_ACTIVE as u32 {
                return None;
            }
            let ptr = std::ptr::addr_of_mut!(mem).cast();
            if K32GetProcessMemoryInfo(handle, ptr, mem.cb) == 0 {
                mem.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                if K32GetProcessMemoryInfo(handle, ptr, mem.cb) == 0 {
                    return None;
                }
            }
        }
        let private = (mem.cb as usize == size_of::<PROCESS_MEMORY_COUNTERS_EX2>()
            && mem.PrivateWorkingSetSize <= mem.WorkingSetSize)
            .then_some(mem.PrivateWorkingSetSize as u64);
        Some(Process {
            name,
            private,
            memory_bytes: mem.WorkingSetSize as u64,
            ticks: before.and_then(|t| process_ticks(process)?.checked_sub(t)),
        })
    }

    fn session(pid: u32) -> Option<u32> {
        let mut id = 0;
        (unsafe { ProcessIdToSessionId(pid, &mut id) } != 0).then_some(id)
    }

    fn running() -> Result<Vec<(String, OwnedHandle)>, String> {
        const ERROR: &str = "Couldn’t list apps in this Windows session.";
        let current = session(unsafe { GetCurrentProcessId() }).ok_or(ERROR)?;
        let mut entries = Vec::new();
        // SAFETY: process enumeration uses the initialized size and a fixed
        // filename buffer. Each successful handle is owned and closed via RAII.
        unsafe {
            let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if raw == INVALID_HANDLE_VALUE {
                return Err(ERROR.into());
            }
            let snapshot = OwnedHandle::from_raw_handle(raw);
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
            while ok != 0 {
                let pid = entry.th32ProcessID;
                if pid != 0 && session(pid) == Some(current) {
                    let file = &entry.szExeFile;
                    let end = file.iter().position(|&u| u == 0).unwrap_or(file.len());
                    if let Some(name) = app_name(&String::from_utf16_lossy(&file[..end])) {
                        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                        if !process.is_null() {
                            entries.push((name, OwnedHandle::from_raw_handle(process)));
                        }
                    }
                }
                ok = Process32NextW(snapshot.as_raw_handle(), &mut entry);
            }
        }
        if entries.is_empty() {
            Err(ERROR.into())
        } else {
            Ok(entries)
        }
    }

    pub(super) fn capture() -> Result<Activity, String> {
        // Keep only limited query handles during the sample so a recycled PID
        // cannot transfer a previous app's CPU time to a different app.
        let processes = running()?;
        let start = system_times();
        let initial: Vec<_> = processes
            .iter()
            .map(|(_, handle)| process_ticks(handle))
            .collect();
        std::thread::sleep(Duration::from_millis(400));
        let end = system_times();
        let rows = processes
            .into_iter()
            .zip(initial)
            .filter_map(|((name, handle), ticks)| read(&handle, name, ticks))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return Err("Couldn’t read memory for running apps.".into());
        }
        let total = start.zip(end).and_then(|(a, b)| b.0.checked_sub(a.0));
        let idle = start.zip(end).and_then(|(a, b)| b.1.checked_sub(a.1));
        // GetSystemTimes' kernel + user includes idle time on all logical CPUs.
        Ok(summarize(rows, total.zip(idle), total))
    }
}

#[cfg(test)]
mod tests {
    use super::summary::{app_name, busy, summarize, Process};

    fn row(name: &str, bytes: u64, ticks: u64) -> Process {
        Process {
            name: name.into(),
            memory_bytes: bytes + 10,
            private: Some(bytes),
            ticks: Some(ticks),
        }
    }

    #[test]
    fn app_labels_are_friendly_and_exclude_directories_and_controls() {
        assert_eq!(
            app_name(r"C:\private\CODE.EXE").as_deref(),
            Some("Visual Studio Code")
        );
        assert_eq!(app_name("exa\u{202e}mple.exe").as_deref(), Some("example"));
        assert!(app_name("svchost.exe").is_none());
        assert!(app_name("invalid").is_none());
    }

    #[test]
    fn groups_processes_and_normalizes_to_system_ticks() {
        let activity = summarize(
            vec![
                row("Studio", 20, 20),
                row("studio", 30, 80),
                row("Other", 40, 0),
            ],
            Some((400, 240)),
            Some(400),
        );
        assert_eq!(activity.cpu_percent, Some(40.0));
        assert!(activity.private_memory);
        assert_eq!(activity.apps.len(), 2);
        let app = &activity.apps[0];
        assert_eq!(
            (app.processes, app.memory_bytes, app.cpu_percent),
            (2, 50, Some(25.0))
        );
        let json = serde_json::to_value(activity).unwrap();
        assert_eq!(json["apps"][0]["memoryBytes"], 50);
        assert_eq!(json["apps"][0]["cpuPercent"], 25.0);
        assert!(json["checkedAt"].as_i64().unwrap() > 0);
        assert_eq!(json["privateMemory"], true);
    }

    #[test]
    fn load_is_the_busy_share_between_two_readings() {
        assert_eq!(busy((1000, 600), (1400, 900)), Some(25.0));
        assert_eq!(busy((1000, 600), (1400, 1000)), Some(0.0));
        assert_eq!(busy((1000, 600), (1000, 600)), None, "no time has passed");
        assert_eq!(busy((1000, 600), (900, 500)), None, "counters went back");
    }

    #[test]
    fn proc_stat_counts_waiting_as_idle_and_guests_once() {
        let line = "cpu  100 0 50 800 40 0 10 0 25 0\ncpu0 1 1 1 1";
        assert_eq!(super::proc_stat(line), Some((1000, 840)));
        assert_eq!(super::proc_stat("cpu 1 2"), None);
        assert_eq!(super::proc_stat("intr 5"), None);
    }

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_shared_reading_always_has_a_load() {
        assert!(super::sampled().is_some_and(|p| (0.0..=100.0).contains(&p)));
    }

    #[cfg(windows)]
    #[test]
    fn windows_load_needs_two_readings() {
        super::get_load();
        std::thread::sleep(std::time::Duration::from_millis(120));
        assert!(super::get_load().is_some_and(|p| (0.0..=100.0).contains(&p)));
    }

    #[test]
    fn older_counters_use_consistent_working_sets_and_unknown_cpu() {
        let mut older = row("Old", 18, 8);
        older.private = None;
        let activity = summarize(vec![row("New", 20, 1), older], Some((0, 0)), Some(0));
        assert!(!activity.private_memory);
        assert_eq!(activity.apps[0].memory_bytes, 30);
        assert_eq!(activity.apps[1].memory_bytes, 28);
        assert!(activity.apps[0].cpu_percent.is_none());
        assert!(activity.cpu_percent.is_none());
    }

    #[test]
    fn small_busy_apps_stay_in_a_bounded_result() {
        let rows = (1..100)
            .map(|n| row(&n.to_string(), n, if n == 1 { 20 } else { 0 }))
            .collect();
        let apps = summarize(rows, Some((100, 60)), Some(100)).apps;
        assert_eq!(apps.len(), 64);
        assert_eq!(apps.first().unwrap().name, "99");
        assert_eq!(apps.last().unwrap().name, "1");
    }

    #[cfg(windows)]
    #[test]
    fn windows_activity_snapshot_has_only_summary_fields() {
        let activity = super::local::capture().unwrap();
        assert!(activity.apps.iter().any(|a| a.memory_bytes > 0));
        for app in activity.apps {
            assert!(app.cpu_percent.is_none_or(|p| (0.0..=100.0).contains(&p)));
            assert!(app.processes > 0);
            assert!(!app.name.contains(['/', '\\']));
        }
    }
}
