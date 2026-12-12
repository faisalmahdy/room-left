//! Runs an official CLI as a child process with a hard deadline.
//!
//! A hung CLI must never stall the app or linger after it. On Windows the child
//! goes into a job object that kills every process in it when the job closes, so
//! the deadline takes down the whole tree (npm shims start node, which starts the
//! real binary), not only the process we spawned.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

pub struct Output {
    pub stdout: String,
    pub stderr: String,
}

pub enum ExecError {
    Spawn(String),
    TimedOut,
}

pub async fn run(
    program: &Path,
    args: &[&str],
    cwd: &Path,
    timeout: Duration,
) -> Result<Output, ExecError> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (key, _) in std::env::vars_os() {
        if is_session_variable(&key) {
            command.env_remove(&key);
        }
    }
    #[cfg(windows)]
    {
        // No console window flashing up on every check.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let child = command.spawn().map_err(|e| ExecError::Spawn(e.to_string()))?;
    #[cfg(windows)]
    let _job = job::Job::containing(&child);

    // On the deadline the future is dropped: `kill_on_drop` ends the child and
    // closing the job ends everything it started.
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => Ok(Output {
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }),
        Ok(Err(e)) => Err(ExecError::Spawn(e.to_string())),
        Err(_) => Err(ExecError::TimedOut),
    }
}

/// Variables a running Claude Code session hands to its children. Started from
/// such a session, the usage read must still describe this PC's own sign-in, and
/// an API key in the environment would switch the CLI off the subscription.
fn is_session_variable(key: &OsStr) -> bool {
    let key = key.to_string_lossy().to_ascii_uppercase();
    key == "CLAUDECODE"
        || key.starts_with("CLAUDE_CODE_")
        || key == "ANTHROPIC_API_KEY"
        || key == "ANTHROPIC_AUTH_TOKEN"
}

/// Finds the Claude Code executable: on `PATH` first, then where its installers
/// put it. npm installs a `.cmd` shim next to the real binary; the binary is
/// preferred so no `cmd.exe` sits in between.
pub fn find_claude() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        dirs.push(Path::new(&home).join(".local").join("bin"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(Path::new(&appdata).join("npm"));
    }

    for dir in dirs {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidates = if cfg!(windows) {
            vec![
                dir.join("claude.exe"),
                dir.join("node_modules")
                    .join("@anthropic-ai")
                    .join("claude-code")
                    .join("bin")
                    .join("claude.exe"),
                dir.join("claude.cmd"),
            ]
        } else {
            vec![dir.join("claude")]
        };
        if let Some(found) = candidates.into_iter().find(|c| c.is_file()) {
            return Some(found);
        }
    }
    None
}

#[cfg(windows)]
mod job {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct Job(HANDLE);

    // A job handle is a kernel object reference; it may move between threads.
    unsafe impl Send for Job {}

    impl Job {
        /// Puts the child in a new kill-on-close job. `None` if Windows refuses,
        /// in which case the deadline still kills the direct child.
        pub fn containing(child: &tokio::process::Child) -> Option<Job> {
            let process = child.raw_handle()? as HANDLE;
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let job = Job(handle);
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let configured = SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if configured == 0 || AssignProcessToJobObject(job.0, process) == 0 {
                    return None;
                }
                Some(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
