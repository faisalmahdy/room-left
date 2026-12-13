//! A visible Usage window can outlive Room Left during an upgrade. Keep only
//! the PID and creation FILETIME of the child launched for this profile.
use std::{fs, path::Path};

#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, OwnedHandle};

const MARKER: &str = "roomleft-usage-window.txt";

/// Return to the exact Comet instance we started. Never open a second
/// session or look at the user's other browser windows.
pub(super) fn show(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
            ShowWindow, SW_RESTORE,
        };
        unsafe extern "system" fn find(hwnd: HWND, param: LPARAM) -> BOOL {
            // SAFETY: EnumWindows calls this synchronously with the tuple below.
            let (expected, found) = unsafe { &mut *(param as *mut (u32, HWND)) };
            let mut owner = 0;
            unsafe {
                GetWindowThreadProcessId(hwnd, &mut owner);
                if owner == *expected && IsWindowVisible(hwnd) != 0 {
                    *found = hwnd;
                    return 0;
                }
            }
            1
        }
        let mut target = (pid, std::ptr::null_mut() as HWND);
        // SAFETY: target lives through enumeration. Recheck ownership before
        // focusing, as the window can disappear between calls.
        unsafe {
            EnumWindows(Some(find), (&mut target as *mut (u32, HWND)) as LPARAM);
            let mut owner = 0;
            if !target.1.is_null()
                && GetWindowThreadProcessId(target.1, &mut owner) != 0
                && owner == pid
            {
                if IsIconic(target.1) != 0 {
                    ShowWindow(target.1, SW_RESTORE);
                }
                if SetForegroundWindow(target.1) != 0 {
                    return Ok(());
                }
            }
        }
    }
    Err("Switch to Room Left’s separate Comet window from the taskbar.".into())
}

pub(super) struct Window {
    pid: u32,
    #[cfg(windows)]
    process: OwnedHandle,
}

impl Window {
    pub(super) fn pid(&self) -> u32 {
        self.pid
    }

    pub(super) async fn wait(self) {
        #[cfg(windows)]
        while self.running() {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }

    #[cfg(windows)]
    fn running(&self) -> bool {
        use windows_sys::Win32::{Foundation::WAIT_TIMEOUT, System::Threading::WaitForSingleObject};
        // SAFETY: the owned process handle stays open throughout this zero-time wait.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }
}

#[cfg(windows)]
fn identify(pid: u32, executable: &Path) -> Option<(Window, u64)> {
    use std::ffi::OsString;
    use std::os::windows::{ffi::OsStringExt, io::FromRawHandle};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };

    // SAFETY: only request identity and wait access. OwnedHandle closes the
    // non-null handle on every return path. All out buffers live through the calls.
    unsafe {
        let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid);
        if raw.is_null() {
            return None;
        }
        let window = Window { pid, process: OwnedHandle::from_raw_handle(raw) };
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        let mut times = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
        let [start, end, kernel, user] = &mut times;
        if QueryFullProcessImageNameW(raw, 0, name.as_mut_ptr(), &mut len) == 0
            || Path::new(&OsString::from_wide(&name[..len as usize])) != executable
            || GetProcessTimes(raw, start, end, kernel, user) == 0
            || !window.running()
        {
            return None;
        }
        let created = (u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime);
        Some((window, created))
    }
}

#[cfg(not(windows))]
fn identify(_: u32, _: &Path) -> Option<(Window, u64)> {
    None
}

pub(super) fn remember(profile: &Path, executable: &Path, pid: u32) {
    forget(profile);
    if let Some((_, created)) = identify(pid, executable) {
        let _ = fs::write(profile.join(MARKER), format!("{pid} {created}"));
    }
}

pub(super) fn forget(profile: &Path) {
    let _ = fs::remove_file(profile.join(MARKER));
}

pub(super) fn resume(profile: &Path, executable: &Path) -> Option<Window> {
    let marker = fs::read_to_string(profile.join(MARKER)).ok()?;
    let (pid, created) = marker.trim().split_once(' ')?;
    let expected = created.parse::<u64>().ok()?;
    let (window, actual) = identify(pid.parse().ok()?, executable)?;
    (actual == expected).then_some(window)
}

#[cfg(all(windows, test))]
mod tests {
    use super::*;

    #[test]
    fn reused_pid_or_different_executable_cannot_claim_a_window() {
        let pid = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let dir = std::env::temp_dir().join(format!("roomleft-usage-{pid}"));
        fs::create_dir(&dir).unwrap();
        assert!(resume(&dir, &exe).is_none());
        remember(&dir, &exe, pid);
        assert_eq!(resume(&dir, &exe).unwrap().pid(), pid);
        assert!(resume(&dir, &dir.join("other.exe")).is_none());
        fs::write(dir.join(MARKER), format!("{pid} 1")).unwrap();
        assert!(resume(&dir, &exe).is_none());
        fs::write(dir.join(MARKER), "incomplete").unwrap();
        assert!(resume(&dir, &exe).is_none());
        forget(&dir);
        fs::remove_dir(dir).unwrap();
    }
}
