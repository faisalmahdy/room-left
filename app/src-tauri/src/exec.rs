//! Runs an official CLI as a child process with a hard deadline.
//!
//! A hung CLI must never stall the app or linger after it. Use a Windows job
//! object or a macOS process group to stop the whole tree on timeout, including
//! the real binary started by an npm launcher.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use roomleft_core::{Provider, ProviderId};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as job;

pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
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
    #[cfg(target_os = "macos")]
    macos::prepare(&mut command, program);
    command
}

/// Login and quota checks use exactly the same child-only environment.
pub type Profile<'a> = Option<(Provider, &'a Path)>;

fn profile_command(
    program: &Path, args: &[&str], cwd: &Path, profile: Profile<'_>,
) -> tokio::process::Command {
    let Some((provider, home)) = profile else { return command(program, args, cwd) };
    let mut child = command(program, &[], cwd);
    for key in std::env::vars_os().map(|(k, _)| k) {
        let upper = key.to_string_lossy().to_ascii_uppercase();
        if ["CLAUDE_", "ANTHROPIC_", "CODEX_", "OPENAI_", "CHATGPT_", "GROK_", "XAI_",
            "AGY_", "ANTIGRAVITY_", "GEMINI_", "GOOGLE_", "CLOUDSDK_"]
            .iter().any(|prefix| upper.starts_with(prefix))
        {
            child.env_remove(key);
        }
    }
    // Also redirect home-directory fallback on older CLI builds.
    child.env("HOME", home).env("USERPROFILE", home);
    #[cfg(target_os = "macos")]
    child.env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"));
    match provider {
        Provider::Codex => {
            child.env("CODEX_HOME", home).args(["-c", "cli_auth_credentials_store=\"file\""]);
        }
        Provider::Claude => {
            child.env("CLAUDE_CONFIG_DIR", home);
        }
        Provider::Grok => {
            child.env("GROK_HOME", home);
        }
        Provider::Antigravity => {
            // Isolate the Google CLI's files AND opt out of the shared OS keyring.
            child.env("XDG_CONFIG_HOME", home.join("config"))
                .env("XDG_CACHE_HOME", home.join("cache"))
                .env("XDG_DATA_HOME", home.join("data"))
                .env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")
                .env("AGY_ACP_FORCE_FILE_STORAGE", "1");
        }
    }
    child.args(args);
    child
}

const LOGIN_MARKER: &str = ".roomleft-signed-in";

pub fn has_login(provider: Provider, home: &Path) -> bool {
    let filename = match provider {
        Provider::Codex | Provider::Grok => "auth.json",
        Provider::Claude | Provider::Antigravity => LOGIN_MARKER,
    };
    std::fs::symlink_metadata(home.join(filename)).is_ok_and(|file| file.is_file())
}

fn supports_agy_profiles(text: &str) -> bool {
    let mut parts = text.trim().trim_start_matches('v').split('.');
    let mut number = || parts.next().and_then(|n| n.parse::<u32>().ok());
    matches!((number(), number(), number()), (Some(a), Some(b), Some(c)) if (a,b,c) >= (1,5,16))
}

pub async fn check_agy(cli: &Path, cwd: &Path, home: &Path) -> Result<(), String> {
    let profile = Some((Provider::Antigravity, home));
    let version = run_profile(cli, &["--version"], cwd, Duration::from_secs(8), profile).await;
    if version.is_ok_and(|out| supports_agy_profiles(&out.stdout)) {
        Ok(())
    } else {
        Err("Update Antigravity CLI to 1.5.16 or later to use a separate account.".into())
    }
}

// Keep CLI login URLs, account details and status output out of Room Left.
async fn exit_code(mut cmd: tokio::process::Command, seconds: u64) -> Result<i32, String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|_| "Couldn’t start the sign-in tool.")?;
    #[cfg(target_os = "macos")]
    let _job = job::Job::containing(&child);
    let status = tokio::time::timeout(Duration::from_secs(seconds), child.wait()).await
        .map_err(|_| "Sign-in timed out. Select Sign in to try again.")?
        .map_err(|_| "Couldn’t finish sign-in.")?;
    status.code().ok_or_else(|| "Sign-in was interrupted.".into())
}

pub async fn login(id: ProviderId, home: &Path, cwd: &Path) -> Result<(), String> {
    let cli = find_cli(id).ok_or_else(|| format!("Install {} before signing in.", id.cli()))?;
    let isolated = |args: &[&str]| profile_command(&cli, args, cwd, Some((id.provider, home)));
    let (login, status): (&[&str], &[&str]) = match id.provider {
        Provider::Codex => (&["login"], &[]),
        Provider::Grok => (&["login", "--oauth"], &[]),
        Provider::Claude => (&["auth", "login", "--claudeai"], &["auth", "status"]),
        Provider::Antigravity => {
            check_agy(&cli, cwd, home).await?;
            (&["login"], &["login", "--status"])
        }
    };
    let known = has_login(id.provider, home);
    if !known && !status.is_empty() && exit_code(isolated(status), 15).await? != 1 {
        return Err(format!("Couldn’t verify a separate {} profile. No sign-in started.", id.name()));
    }
    // The official browser flow starts only from an explicit user action.
    if exit_code(isolated(login), 180).await? != 0
        || (!status.is_empty() && exit_code(isolated(status), 15).await? != 0)
    {
        return Err(format!("{} didn’t finish signing in. Choose your other account and try again.", id.cli()));
    }
    if !status.is_empty() && !known {
        // A zero-byte flag keeps rendering Settings independent of CLI calls.
        std::fs::File::create_new(home.join(LOGIN_MARKER))
            .map_err(|_| "Couldn’t save sign-in status.")?;
    }
    if !has_login(id.provider, home) {
        return Err(format!("{} didn’t save a separate sign-in.", id.cli()));
    }
    Ok(())
}

/// Runs a command to completion and returns what it printed.
pub async fn run(
    program: &Path,
    args: &[&str],
    cwd: &Path,
    timeout: Duration,
) -> Result<Output, ExecError> {
    run_profile(program, args, cwd, timeout, None).await
}

pub async fn run_profile(
    program: &Path, args: &[&str], cwd: &Path, timeout: Duration, profile: Profile<'_>,
) -> Result<Output, ExecError> {
    capture(profile_command(program, args, cwd, profile), timeout).await
}

async fn capture(mut command: tokio::process::Command, timeout: Duration) -> Result<Output, ExecError> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = command.spawn().map_err(|e| ExecError::Spawn(e.to_string()))?;
    #[cfg(any(windows, target_os = "macos"))]
    let _job = job::Job::containing(&child);

    // On the deadline the future is dropped: `kill_on_drop` ends the child and
    // closing the job ends everything it started.
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => Ok(Output {
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }),
        Ok(Err(e)) => Err(ExecError::Spawn(e.to_string())),
        Err(_) => Err(ExecError::TimedOut),
    }
}

// The bare "hf" command is also used by Hugging Face. Only look for
// Higgsfield's own executable or the native binary inside its npm package.
pub fn find_higgsfield() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    return macos::find_cli("higgsfield");
    #[cfg(not(target_os = "macos"))]
    {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let local = home().map(|dir| dir.join(".local").join("bin"));
        let npm = std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("npm"));
        let dirs = std::env::split_paths(&path).chain(local).chain(npm);
        let suffix = std::env::consts::EXE_SUFFIX;
        dirs.filter(|dir| dir.is_absolute()).find_map(|dir| {
            [dir.join(format!("higgsfield{suffix}")),
             dir.join(format!("node_modules/@higgsfield/cli/vendor/hf{suffix}"))]
                .into_iter().find(|file| file.is_file())
        })
    }
}

fn higgsfield_command(cli: &Path, args: &[&str], cwd: &Path) -> tokio::process::Command {
    let mut child = command(cli, args, cwd);
    // Use the official CLI's saved browser login and default service endpoints.
    for key in std::env::vars_os().map(|(key, _)| key) {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("HIGGSFIELD_") {
            child.env_remove(key);
        }
    }
    child.env("HIGGSFIELD_DISABLE_TELEMETRY", "1");
    child
}

pub async fn higgsfield_login(cli: &Path, cwd: &Path) -> bool {
    // Browser authorization happens only on a Sign in click. Discard all output.
    let child = higgsfield_command(cli, &["auth", "login", "--no-color"], cwd);
    matches!(exit_code(child, 300).await, Ok(0))
}

pub async fn higgsfield_status(cli: &Path, cwd: &Path) -> Result<Output, ExecError> {
    // "account status" can report no selection even with one personal plan.
    // Listing is read-only and doesn't alter the CLI's active workspace.
    let args = &["workspace", "list", "--json", "--no-color"];
    capture(higgsfield_command(cli, args, cwd), Duration::from_secs(25)).await
}

/// A CLI kept running to answer JSON-RPC requests, one JSON message per line.
/// Dropping the session ends the CLI and everything it started.
pub struct Session {
    stdin: tokio::process::ChildStdin,
    lines: tokio::io::Lines<tokio::io::BufReader<tokio::process::ChildStdout>>,
    _child: tokio::process::Child,
    #[cfg(any(windows, target_os = "macos"))]
    _job: Option<job::Job>,
}

impl Session {
    pub fn start(program: &Path, args: &[&str], cwd: &Path, profile: Profile<'_>) -> Result<Session, ExecError> {
        use tokio::io::AsyncBufReadExt;
        let mut command = profile_command(program, args, cwd, profile);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = command.spawn().map_err(|e| ExecError::Spawn(e.to_string()))?;
        #[cfg(any(windows, target_os = "macos"))]
        let job = job::Job::containing(&child);
        let closed = || ExecError::Spawn("the CLI's input or output could not be opened".into());
        let stdin = child.stdin.take().ok_or_else(closed)?;
        let stdout = child.stdout.take().ok_or_else(closed)?;
        Ok(Session {
            stdin,
            lines: tokio::io::BufReader::new(stdout).lines(),
            _child: child,
            #[cfg(any(windows, target_os = "macos"))]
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

/// Prints one line for whoever started the process. In a release build Room
/// Left is a windowed program with no console of its own: output that a prompt
/// or status bar captures arrives through its pipe, and a line typed into a
/// terminal is written to that terminal.
pub fn say(line: &str) {
    use std::io::Write;
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_UNKNOWN};
        use windows_sys::Win32::System::Console::{
            AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
        };
        // SAFETY: these calls take no pointers and only query or attach handles.
        let captured = unsafe {
            let handle = GetStdHandle(STD_OUTPUT_HANDLE);
            !handle.is_null() && handle != INVALID_HANDLE_VALUE && GetFileType(handle) != FILE_TYPE_UNKNOWN
        };
        if !captured {
            if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 {
                if let Ok(mut console) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
                    let _ = writeln!(console, "{line}");
                }
            }
            return;
        }
    }
    let _ = writeln!(std::io::stdout(), "{line}");
}

pub fn home() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    return std::env::home_dir().filter(|p| p.is_absolute());
    #[cfg(not(target_os = "macos"))]
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

/// Finds a provider's official CLI: on `PATH` first, then where its installers
/// put it. For Claude Code and Codex prefer the binary behind the npm shim
/// so no `cmd.exe` sits in between.
pub fn find_cli(provider: ProviderId) -> Option<PathBuf> {
    let name = match provider.provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
        Provider::Grok => "grok",
        Provider::Antigravity => "agy",
    };
    #[cfg(target_os = "macos")]
    return macos::find_cli(name);
    #[cfg(not(target_os = "macos"))]
    find_desktop_cli(provider, name)
}

#[cfg(not(target_os = "macos"))]
fn find_desktop_cli(provider: ProviderId, name: &str) -> Option<PathBuf> {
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
            if provider.provider == Provider::Claude {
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
            #[cfg(windows)]
            if provider.provider == Provider::Codex
                && found.extension() == Some(OsStr::new("cmd")) {
                return Some(codex_from_shim(&found, std::env::consts::ARCH).unwrap_or(found));
            }
            return Some(found);
        }
    }
    None
}

// The npm launcher spawns another console process from Node, which can flash
// even when the original cmd.exe has CREATE_NO_WINDOW. Only follow a recognized
// npm shim in the directory that already won PATH resolution.
#[cfg(windows)]
fn codex_from_shim(shim: &Path, arch: &str) -> Option<PathBuf> {
    let platform = match arch {
        "x86_64" => "codex-win32-x64",
        "aarch64" => "codex-win32-arm64",
        _ => return None,
    };
    if shim.metadata().ok()?.len() > 8192 {
        return None;
    }
    let script = std::fs::read_to_string(shim).ok()?;
    if !script.contains(r"%dp0%\node_modules\@openai\codex\bin\codex.js") {
        return None;
    }
    let package = shim.parent()?.join(r"node_modules\@openai\codex");
    let vendor = format!(r"vendor\{arch}-pc-windows-msvc");
    let native = package.join(r"node_modules\@openai").join(platform);
    for root in [native, package] {
        // Earlier packages put the executable under codex/ instead of bin/.
        for location in [r"bin\codex.exe", r"codex\codex.exe"] {
            let path = root.join(&vendor).join(location);
            if path.is_file() {
                return Some(path);
            }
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

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::fs;

    #[test]
    fn each_login_and_check_uses_its_own_profile() {
        #[cfg(windows)]
        let dir = Path::new(r"C:\test data\Room Left\profile");
        #[cfg(target_os = "macos")]
        let dir = Path::new("/Users/test/Library/Application Support/Room Left/profile");
        for (brand, setting) in [
            (Provider::Codex, "CODEX_HOME"),
            (Provider::Claude, "CLAUDE_CONFIG_DIR"),
            (Provider::Grok, "GROK_HOME"),
            (Provider::Antigravity, "USERPROFILE"),
        ] {
            for action in ["login", "usage"] {
                let command = profile_command(Path::new("fixture.exe"), &[action], dir, Some((brand, dir)));
                let env = command.as_std().get_envs().collect::<std::collections::HashMap<_, _>>();
                assert_eq!(env.get(OsStr::new(setting)), Some(&Some(dir.as_os_str())));
                assert_eq!(env.get(OsStr::new("HOME")), Some(&Some(dir.as_os_str())));
                #[cfg(target_os = "macos")]
                for key in ["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"] {
                    assert!(Path::new(env[OsStr::new(key)].unwrap()).starts_with(dir));
                }
                if brand == Provider::Codex {
                    let args: Vec<_> = command.as_std().get_args().collect();
                    assert_eq!(args, ["-c", "cli_auth_credentials_store=\"file\"", action]);
                }
                if brand == Provider::Antigravity {
                    assert_eq!(env.get(OsStr::new("AGY_CLI_FORCE_FILE_TOKEN_STORAGE")), Some(&Some(OsStr::new("1"))));
                }
            }
        }
        assert!(!supports_agy_profiles("1.5.15"));
        assert!(!supports_agy_profiles("unknown"));
        assert!(supports_agy_profiles("1.5.16\n"));
        assert!(supports_agy_profiles("1.5.30"));
    }

    #[test]
    #[cfg(windows)]
    fn npm_codex_uses_the_matching_native_package_or_falls_back_to_the_shim() {
        let dir = std::env::temp_dir().join(format!("roomleft npm {}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let shim = dir.join("codex.cmd");
        let package = dir.join(r"node_modules\@openai\codex");
        let x64 = package
            .join(r"node_modules\@openai\codex-win32-x64")
            .join(r"vendor\x86_64-pc-windows-msvc\bin\codex.exe");
        let arm = package.join(r"vendor\aarch64-pc-windows-msvc\codex\codex.exe");
        fs::create_dir_all(x64.parent().unwrap()).unwrap();
        fs::write(&x64, []).unwrap();
        fs::write(&shim, "custom launcher").unwrap();
        assert_eq!(codex_from_shim(&shim, "x86_64"), None);
        let script = r#"node "%dp0%\node_modules\@openai\codex\bin\codex.js" %*"#;
        fs::write(&shim, script).unwrap();
        assert_eq!(codex_from_shim(&shim, "x86_64"), Some(x64));
        assert_eq!(codex_from_shim(&shim, "aarch64"), None);
        assert_eq!(codex_from_shim(&shim, "x86"), None);
        fs::create_dir_all(arm.parent().unwrap()).unwrap();
        fs::write(&arm, []).unwrap();
        assert_eq!(codex_from_shim(&shim, "aarch64"), Some(arm));
        fs::remove_dir_all(dir).unwrap();
    }
}
