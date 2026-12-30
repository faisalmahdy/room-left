//! Local macOS samples only. libproc supplies executable paths and counters
//! without requesting process arguments, environments or task ports.
use super::{
    summary::{clean_label, summarize, Process},
    Activity,
};
use std::ffi::CStr;
use std::sync::OnceLock;
use std::time::Duration;

const SAMPLE_ERROR: &str = "Couldn’t check apps on this Mac.";
const PROC_UID_ONLY: u32 = 4; // sys/proc_info.h, not exposed by libc
type HostTicks = [u32; libc::CPU_STATE_MAX as usize];

fn mach_time() -> u64 {
    // SAFETY: this clock has no inputs. Use the same units as proc_pid_rusage.
    #[allow(deprecated)]
    unsafe {
        libc::mach_absolute_time()
    }
}

fn host_ticks() -> Option<HostTicks> {
    static HOST: OnceLock<libc::host_t> = OnceLock::new();
    // SAFETY: keep one send right for the lifetime of the process.
    #[allow(deprecated)]
    let host = *HOST.get_or_init(|| unsafe { libc::mach_host_self() });
    let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
    let mut info = libc::host_cpu_load_info { cpu_ticks: [0; 4] };
    // SAFETY: the output holds exactly HOST_CPU_LOAD_INFO_COUNT integers.
    let result = unsafe {
        libc::host_statistics(
            host,
            libc::HOST_CPU_LOAD_INFO,
            (&raw mut info).cast(),
            &mut count,
        )
    };
    (result == 0 && count == libc::HOST_CPU_LOAD_INFO_COUNT).then_some(info.cpu_ticks)
}

/// macOS answers only a few of these calls a second, counted across every
/// app, and repeats its last answer after that. Wait out a repeat.
fn next_ticks(before: HostTicks) -> Option<HostTicks> {
    let mut now = host_ticks()?;
    for _ in 0..6 {
        if now != before {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
        now = host_ticks()?;
    }
    Some(now)
}

/// `(all, idle)`. The counters are 32-bit and wrap. The reading that spans a
/// wrap goes backwards, and the meter skips it.
pub(super) fn system_times() -> Option<(u64, u64)> {
    let ticks = host_ticks()?;
    Some((ticks.iter().map(|&t| u64::from(t)).sum(), u64::from(ticks[libc::CPU_STATE_IDLE as usize])))
}

fn elapsed_ticks(before: HostTicks, after: HostTicks) -> (u64, u64) {
    // Each unsigned counter can wrap independently on a long-running Mac.
    let delta = |i: usize| u64::from(after[i].wrapping_sub(before[i]));
    (
        (0..before.len()).map(delta).sum(),
        delta(libc::CPU_STATE_IDLE as usize),
    )
}

fn user_pids() -> Result<Vec<libc::pid_t>, String> {
    // SAFETY: the first call with a null buffer asks for a size in bytes.
    let uid = unsafe { libc::geteuid() };
    let size = unsafe { libc::proc_listpids(PROC_UID_ONLY, uid, std::ptr::null_mut(), 0) };
    if size <= 0 {
        return Err(SAMPLE_ERROR.into());
    }
    // Allow for processes appearing between the two calls.
    let mut pids = vec![0; size as usize / size_of::<libc::pid_t>() + 64];
    let bytes = i32::try_from(size_of_val(pids.as_slice())).map_err(|_| SAMPLE_ERROR)?;
    // SAFETY: the vector is writable for the entire requested length.
    let used = unsafe { libc::proc_listpids(PROC_UID_ONLY, uid, pids.as_mut_ptr().cast(), bytes) };
    if used <= 0 || used > bytes {
        return Err(SAMPLE_ERROR.into());
    }
    pids.truncate(used as usize / size_of::<libc::pid_t>());
    pids.retain(|&pid| pid > 0);
    Ok(pids)
}

fn app_name(path: &str) -> Option<String> {
    // Helpers, renderers and extensions nested inside a bundle belong to the
    // outer app. For a non-bundled process expose only the executable name.
    let base = path
        .split_once(".app/Contents/")
        .map_or(path, |(bundle, _)| bundle);
    let name = base.rsplit('/').next()?;
    clean_label(match name {
        "roomleft" => "Room Left",
        "node" => "Node.js",
        "com.apple.WebKit.WebContent" => "WebKit Web Content",
        "com.apple.WebKit.Networking" => "WebKit Networking",
        "com.apple.WebKit.GPU" => "WebKit GPU",
        other => other,
    })
}

fn process_name(pid: libc::pid_t) -> Option<String> {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: libproc writes at most the given byte count. Bound the search
    // for the NUL to that buffer and discard the path after naming the app.
    let size = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    if size <= 0 {
        return None;
    }
    app_name(CStr::from_bytes_until_nul(&path).ok()?.to_str().ok()?)
}

struct Counters {
    start: u64,
    executable: [u8; 16],
    cpu: u64,
    footprint: u64,
}

fn counters(pid: libc::pid_t) -> Option<Counters> {
    // SAFETY: RUSAGE_INFO_V0 selects this exact buffer layout. Inaccessible
    // and exiting processes are skipped without any attempt to gain access.
    let mut info: libc::rusage_info_v0 = unsafe { std::mem::zeroed() };
    let result =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V0, (&raw mut info).cast()) };
    if result != 0 || info.ri_proc_exit_abstime != 0 || info.ri_proc_start_abstime == 0 {
        return None;
    }
    Some(Counters {
        start: info.ri_proc_start_abstime,
        executable: info.ri_uuid,
        cpu: info.ri_user_time.checked_add(info.ri_system_time)?,
        footprint: info.ri_phys_footprint,
    })
}

fn process(name: String, before: Counters, after: Counters) -> Option<Process> {
    // A PID may be reused, or the process may have executed a new binary.
    if before.start != after.start || before.executable != after.executable {
        return None;
    }
    Some(Process {
        name,
        // The kernel's physical footprint includes charged compressed memory.
        // It is distinct from a Windows private working set.
        memory_bytes: after.footprint,
        private: None,
        ticks: after.cpu.checked_sub(before.cpu),
    })
}

struct Initial {
    time: u64,
    host: Option<HostTicks>,
    apps: Vec<(libc::pid_t, Counters, String)>,
}

fn begin() -> Result<Initial, String> {
    let pids = user_pids()?;
    let host = host_ticks();
    let time = mach_time();
    // Keep path lookups outside the two fast passes over the CPU counters.
    let readings: Vec<_> = pids
        .into_iter()
        .filter_map(|pid| Some((pid, counters(pid)?)))
        .collect();
    let apps = readings
        .into_iter()
        .filter_map(|(pid, reading)| Some((pid, reading, process_name(pid)?)))
        .collect();
    Ok(Initial { time, host, apps })
}

fn finish(before: Initial) -> Activity {
    let system = before
        .host
        .and_then(|a| Some(elapsed_ticks(a, next_ticks(a)?)));
    // ri_user_time and ri_system_time are in Mach absolute time units on
    // both architectures. Scale by all logical CPUs, so a full core on a
    // ten-core Mac is 10% of the machine. No nanosecond conversion is needed.
    let now = mach_time();
    let rows = before
        .apps
        .into_iter()
        .filter_map(|(pid, first, name)| process(name, first, counters(pid)?))
        .collect();
    let cores = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
    let total = now
        .checked_sub(before.time)
        .and_then(|t| t.checked_mul(cores.try_into().ok()?));
    summarize(rows, system, total)
}

pub(super) async fn capture() -> Result<Activity, String> {
    let before = tokio::task::spawn_blocking(begin)
        .await
        .map_err(|_| SAMPLE_ERROR)??;
    tokio::time::sleep(Duration::from_millis(400)).await;
    tokio::task::spawn_blocking(move || finish(before))
        .await
        .map_err(|_| SAMPLE_ERROR.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_helpers_share_an_app_name_and_paths_are_discarded() {
        for path in [
            "/Applications/Studio.app/Contents/MacOS/Studio",
            "/Users/example/Studio.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper",
        ] {
            assert_eq!(app_name(path).as_deref(), Some("Studio"));
        }
        assert_eq!(app_name("/usr/local/bin/node").as_deref(), Some("Node.js"));
        assert_eq!(app_name("/tmp/agent\u{202e}\\x").as_deref(), Some("agentx"));
        assert!(app_name("/tmp/").is_none());
    }

    fn reading(cpu: u64, footprint: u64) -> Counters {
        Counters {
            start: 10,
            executable: [1; 16],
            cpu,
            footprint,
        }
    }

    #[test]
    fn recycled_pids_and_replaced_executables_are_skipped() {
        let before = || reading(100, 10);
        let mut next = reading(125, 20);
        next.start += 1;
        assert!(process("Studio".into(), before(), next).is_none());
        let mut next = reading(125, 20);
        next.executable = [2; 16];
        assert!(process("Studio".into(), before(), next).is_none());
        let reset = process("Studio".into(), before(), reading(50, 20)).unwrap();
        assert!(reset.ticks.is_none());
    }

    #[test]
    fn wrapping_host_ticks_and_app_time_use_separate_scales() {
        let system = elapsed_ticks([u32::MAX - 4, 0, 50, 0], [5, 20, 110, 10]);
        assert_eq!(system, (100, 60));
        let row = process("Studio".into(), reading(20, 42), reading(420, 100)).unwrap();
        let activity = summarize(vec![row], Some(system), Some(4_000));
        assert_eq!(activity.cpu_percent, Some(40.0));
        assert_eq!(activity.apps[0].cpu_percent, Some(10.0));
        assert_eq!(activity.apps[0].memory_bytes, 100);
        assert!(!activity.private_memory);
    }

    #[test]
    fn a_reading_survives_the_shared_limit_on_counter_requests() {
        // Use up this second's allowance, so the kernel starts repeating.
        for _ in 0..40 {
            host_ticks();
        }
        let before = host_ticks().unwrap();
        assert!(elapsed_ticks(before, next_ticks(before).unwrap()).0 > 0);
        assert!(super::super::sampled().is_some_and(|p| (0.0..=100.0).contains(&p)));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn native_sample_is_bounded_and_exposes_only_app_summaries() {
        // Never print or persist the sample, even on assertion failure.
        let activity = capture().await.unwrap();
        let valid = |p: f64| (0.0..=100.0).contains(&p);
        assert!(activity.cpu_percent.is_some_and(valid));
        assert!((1..=64).contains(&activity.apps.len()));
        assert!(activity
            .apps
            .iter()
            .any(|a| a.memory_bytes > 0 && a.cpu_percent.is_some()));
        assert!(activity.apps.iter().all(|a| {
            !a.name.contains(['/', '\\']) && a.cpu_percent.is_none_or(valid) && a.processes > 0
        }));
    }
}
