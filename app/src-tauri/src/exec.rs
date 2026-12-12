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

use roomleft_core::ProviderId;

pub struct Output {
    pub stdout: String,
    pub stderr: String,
}

pub enum ExecError {
    Spawn(String),
    TimedOut,
}

/// A command set up the way every CLI is run here: in its own folder, without a
/// console window, without this session's variables, and killed if dropped.
fn command(program: &Path, args: &[&str], cwd: &Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(program);
    command.args(args).current_dir(cwd).kill_on_drop(true);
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
    command
}

/// Runs a command to completion and returns what it printed.
pub async fn run(
    program: &Path,
    args: &[&str],
    cwd: &Path,
    timeout: Duration,
) -> Result<Output, ExecError> {
    let mut command = command(program, args, cwd);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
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

/// A CLI kept running to answer JSON-RPC requests, one JSON message per line.
/// Dropping the session ends the CLI and everything it started.
pub struct Session {
    stdin: tokio::process::ChildStdin,
    lines: tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>,
    _child: tokio::process::Child,
    #[cfg(windows)]
    _job: Option<job::Job>,
}

impl Session {
    pub fn start(program: &Path, args: &[&str], cwd: &Path) -> Result<Session, ExecError> {
        use tokio::io::AsyncBufReadExt;
        let mut command = command(program, args, cwd);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = command.spawn().map_err(|e| ExecError::Spawn(e.to_string()))?;
        #[cfg(windows)]
        let job = job::Job::containing(&child);
        let closed = || ExecError::Spawn("the CLI's input or output could not be opened".into());
        let stdin = child.stdin.take().ok_or_else(closed)?;
        let stdout = child.stdout.take().ok_or_else(closed)?;
        Ok(Session {
            stdin,
            lines: tokio::io::BufReader::new(stdout).lines(),
            _child: child,
            #[cfg(windows)]
            _job: job,
        })
    }

    pub async fn send(&mut self, message: &serde_json::Value) -> Result<(), ExecError> {
        use tokio::io::AsyncWriteExt;
        let mut line = message.to_string();
        line.push('\n');
        let sent = async {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.flush().await
        };
        sent.await.map_err(|e| ExecError::Spawn(e.to_string()))
    }

    /// Reads until the message that answers request `id`, skipping notifications.
    pub async fn answer(&mut self, id: u64) -> Result<serde_json::Value, ExecError> {
        loop {
            match self.lines.next_line().await {
                Ok(Some(line)) => {
                    let Ok(message) = serde_json::from_str::<serde_json::Value>(&line) else {
                        continue;
                    };
                    if message.get("id").and_then(serde_json::Value::as_u64) == Some(id) {
                        return Ok(message);
                    }
                }
                Ok(None) => return Err(ExecError::Spawn("the CLI closed before answering".into())),
                Err(e) => return Err(ExecError::Spawn(e.to_string())),
            }
        }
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

pub fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

/// Finds a provider's official CLI: on `PATH` first, then where its installers
/// put it. npm installs a `.cmd` shim next to the real binary; for Claude Code
/// the binary is preferred so no `cmd.exe` sits in between.
pub fn find_cli(provider: ProviderId) -> Option<PathBuf> {
    let name = match provider {
        ProviderId::Claude => "claude",
        ProviderId::Codex => "codex",
        ProviderId::Grok => "grok",
        ProviderId::Antigravity => "agy",
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let home = home();
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    if let Some(home) = &home {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".grok").join("bin"));
    }
    if let Some(appdata) = &appdata {
        dirs.push(appdata.join("npm"));
    }
    if let Some(local) = &local {
        dirs.push(local.join("Programs").join("OpenAI").join("Codex").join("bin"));
        dirs.push(local.join("agy").join("bin"));
        dirs.push(local.join("Microsoft").join("WinGet").join("Links"));
    }

    for dir in dirs {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let mut candidates = Vec::new();
        if cfg!(windows) {
            candidates.push(dir.join(format!("{name}.exe")));
            if provider == ProviderId::Claude {
                candidates.push(
                    dir.join("node_modules")
                        .join("@anthropic-ai")
                        .join("claude-code")
                        .join("bin")
                        .join("claude.exe"),
                );
            }
            candidates.push(dir.join(format!("{name}.cmd")));
        } else {
            candidates.push(dir.join(name));
        }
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
