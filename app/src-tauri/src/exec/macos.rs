//! Finder and login items have a much shorter PATH than Terminal. Resolve
//! known install locations directly, without evaluating shell startup files.
use std::ffi::{CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use tokio::process::{Child, Command};

fn search_dirs(path: &OsStr, home: Option<&Path>) -> Vec<PathBuf> {
    // A relative entry would resolve against the app's launch directory or
    // the provider's working directory, depending on who looks up the tool.
    let mut dirs: Vec<_> = std::env::split_paths(path)
        .filter(|p| p.is_absolute())
        .collect();
    dirs.extend(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from));
    if let Some(home) = home {
        dirs.extend(
            [".local/bin", ".grok/bin", ".agy/bin", ".antigravity/bin"].map(|p| home.join(p)),
        );
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"].map(PathBuf::from));
    if let Some(home) = home {
        dirs.extend(
            [
                ".npm-global/bin",
                "Library/pnpm",
                ".volta/bin",
                ".bun/bin",
                ".local/share/mise/shims",
                ".asdf/shims",
            ]
            .map(|p| home.join(p)),
        );
        // nvm installs global packages alongside a particular Node version.
        // Prefer the newest version when the user's PATH didn't select one.
        if let Ok(entries) = std::fs::read_dir(home.join(".nvm/versions/node")) {
            let mut versions: Vec<_> = entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name();
                    let mut parts = name.to_str()?.strip_prefix('v')?.split('.');
                    let mut number = || parts.next()?.parse::<u32>().ok();
                    let version = (number()?, number()?, number()?);
                    parts
                        .next()
                        .is_none()
                        .then(|| (version, entry.path().join("bin")))
                })
                .collect();
            versions.sort_unstable_by_key(|(version, _)| std::cmp::Reverse(*version));
            dirs.extend(versions.into_iter().map(|(_, dir)| dir));
        }
    }
    dirs
}

fn executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: name is a live, NUL-terminated filesystem path.
    unsafe { libc::access(name.as_ptr(), libc::X_OK) == 0 }
}

pub(super) fn find_cli(name: &str) -> Option<PathBuf> {
    resolve(
        name,
        &std::env::var_os("PATH").unwrap_or_default(),
        super::home().as_deref(),
    )
}

fn resolve(name: &str, path: &OsStr, home: Option<&Path>) -> Option<PathBuf> {
    let mut dirs = search_dirs(path, home);
    if name == "codex" {
        // Keep app resources out of the general search path.
        if let Some(home) = home {
            dirs.push(home.join("Applications/Codex.app/Contents/Resources"));
        }
        dirs.push("/Applications/Codex.app/Contents/Resources".into());
    }
    dirs.into_iter()
        .map(|dir| dir.join(name))
        .find(|p| executable(p))
}

pub(super) fn prepare(command: &mut Command, program: &Path) {
    // The Tailscale app doubles as its CLI. Without a terminal (Finder or
    // launchd), it can try to open another GUI instead of printing status.
    if matches!(
        program.file_name().and_then(OsStr::to_str),
        Some("Tailscale" | "tailscale")
    ) {
        command.env("TAILSCALE_BE_CLI", "1");
    }
    // Give #!/usr/bin/env launchers the same PATH, with the selected
    // installation's sibling runtime preferred. Only the child is changed.
    let dirs = search_dirs(
        &std::env::var_os("PATH").unwrap_or_default(),
        super::home().as_deref(),
    );
    let dirs = program
        .parent()
        .filter(|dir| dir.is_absolute())
        .into_iter()
        .chain(dirs.iter().map(PathBuf::as_path))
        .filter(|dir| !dir.as_os_str().as_bytes().contains(&b':'));
    if let Ok(path) = std::env::join_paths(dirs) {
        command.env("PATH", path);
    }
    command.process_group(0);
}

pub(super) struct Job(libc::pid_t);

impl Job {
    pub(super) fn containing(child: &Child) -> Option<Self> {
        // process_group(0) makes the child the leader before exec.
        child
            .id()
            .and_then(|id| libc::pid_t::try_from(id).ok())
            .filter(|id| *id > 1)
            .map(Self)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: this positive process group ID belongs to our own child.
        // The group may already have exited, in which case killpg returns ESRCH.
        unsafe { libc::killpg(self.0, libc::SIGKILL) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exec::{run, run_profile, ExecError};
    use roomleft_core::Provider;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    fn fixture(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("Room Left {label} {}", std::process::id()));
        fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn only_tailscale_children_force_cli_mode_without_a_terminal() {
        for (path, expected) in [
            (
                "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
                Some("1"),
            ),
            ("/usr/local/bin/tailscale", Some("1")),
            ("/opt/homebrew/bin/codex", None),
        ] {
            let mut command = Command::new(path);
            prepare(&mut command, Path::new(path));
            let mode = command
                .as_std()
                .get_envs()
                .find(|(key, _)| *key == "TAILSCALE_BE_CLI")
                .and_then(|(_, value)| value);
            assert_eq!(mode, expected.map(OsStr::new), "{path}");
        }
    }

    #[test]
    fn finder_search_preserves_shell_priority_and_skips_relative_paths() {
        let dirs = search_dirs(
            OsStr::new(":/custom/bin:.:../bin:/usr/bin"),
            Some(Path::new("/Users/test")),
        );
        assert_eq!(dirs[0], Path::new("/custom/bin"));
        assert!(dirs.iter().all(|p| p.is_absolute()));
        for dir in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/Users/test/.local/bin",
            "/Users/test/.grok/bin",
        ] {
            assert!(dirs.contains(&PathBuf::from(dir)));
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn npm_shims_find_their_node_runtime_even_with_a_separate_home() {
        let home = fixture("npm");
        let mut versions = Vec::new();
        for version in ["v20.9.1", "v20.10.1"] {
            let bin = home.join(".nvm/versions/node").join(version).join("bin");
            fs::create_dir_all(&bin).unwrap();
            let program = bin.join("roomleft-test-cli");
            fs::write(&program, "#!/usr/bin/env roomleft-test-runtime\n").unwrap();
            fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
            versions.push(program);
        }
        let runtime = versions[1].with_file_name("roomleft-test-runtime");
        fs::write(&runtime, "#!/bin/sh\nprintf '%s' \"$CLAUDE_CONFIG_DIR\"\n").unwrap();
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700)).unwrap();
        let path = OsStr::new("/usr/bin:/bin");
        let selected = || resolve("roomleft-test-cli", path, Some(&home)).unwrap();
        assert_eq!(selected(), versions[1]);
        let profile = home.join("Other Account");
        fs::create_dir(&profile).unwrap();
        let Ok(result) = run_profile(
            &selected(),
            &[],
            &home,
            Duration::from_secs(20),
            Some((Provider::Claude, &profile)),
        )
        .await
        else {
            panic!("Could not run the test CLI");
        };
        assert_eq!(result.stdout, profile.to_string_lossy());
        fs::set_permissions(&versions[1], fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(selected(), versions[0]);
        fs::remove_dir_all(home).unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_timed_out_launcher_leaves_no_running_child() {
        let cwd = fixture("timeout");
        let result = run(
            Path::new("/bin/sh"),
            &["-c", "/bin/sleep 30 & echo $! > pid; wait"],
            &cwd,
            Duration::from_secs(1),
        )
        .await;
        assert!(matches!(result, Err(ExecError::TimedOut)));
        let pid: libc::pid_t = fs::read_to_string(cwd.join("pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        fs::remove_dir_all(cwd).unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            // SAFETY: signal zero only tests for existence.
            while unsafe { libc::kill(pid, 0) } == 0 {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("the launcher's child should have exited");
    }
}
