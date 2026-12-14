//! This computer as the core's `AgentHost`: the bridge runs where its
//! agents run. A command runs in `/bin/sh -c`, the files are the local
//! file system. Every call blocks, as the trait says; the bridge makes them
//! off its async threads (`herdr::run`).
//!
//! The core hands Herdr's commands to the person's login shell, so they
//! find `herdr` and the agents' panes get the PATH and settings the person
//! has at the desk. The bridge looks every 2 seconds, so it wraps this host
//! in the core's `LoginEnvHost`: the login shell's environment is read once
//! (again every 10 minutes), and those commands run in `/bin/sh` with it.

use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use muxview_core::{AgentError, AgentHost, AgentHostFiles};

#[derive(Debug, Clone, Copy)]
pub struct LocalHost;

impl AgentHost for LocalHost {
    fn id(&self) -> String {
        "local".into()
    }

    fn name(&self) -> String {
        "this computer".into()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    /// The bridge reaches its agents through Herdr only.
    fn uses_rex(&self) -> bool {
        false
    }

    /// What the command printed on stdout once it ends. Past the timeout its
    /// process group is killed and the call fails.
    fn exec(&self, command: &str, timeout_millis: i64) -> muxview_core::Result<Vec<u8>> {
        let mut process = Command::new("/bin/sh");
        process.arg("-c").arg(command);
        run(process, timeout_millis)
    }

    fn with_files(
        &self,
        block: &mut dyn FnMut(&dyn AgentHostFiles) -> muxview_core::Result<()>,
    ) -> muxview_core::Result<()> {
        block(&LocalFiles)
    }
}

/// What `command` printed on stdout once it ends; past the timeout its
/// process group is killed and the call fails.
fn run(mut command: Command, timeout_millis: i64) -> muxview_core::Result<Vec<u8>> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // Its own group, so a timeout takes what it started with it.
        .process_group(0)
        .spawn()
        .map_err(|error| AgentError::io(format!("Couldn't run /bin/sh: {error}")))?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut output = Vec::new();
        let read = stdout.read_to_end(&mut output).map(|_| output);
        let _ = send.send(read);
    });
    let limit = Duration::from_millis(u64::try_from(timeout_millis).unwrap_or(0).max(1));
    match receive.recv_timeout(limit) {
        Ok(Ok(output)) => {
            let _ = child.wait();
            Ok(output)
        }
        Ok(Err(error)) => {
            kill(&mut child);
            Err(AgentError::io(format!(
                "Couldn't read the command's output: {error}"
            )))
        }
        Err(_) => {
            kill(&mut child);
            Err(AgentError::io(format!(
                "The command took longer than {} s",
                limit.as_secs_f64()
            )))
        }
    }
}

/// Kills the command's process group, then reaps the command.
fn kill(child: &mut Child) {
    let group = format!("-{}", child.id());
    let killed = Command::new("kill")
        .args(["-KILL", "--", &group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if killed.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
}

struct LocalFiles;

impl AgentHostFiles for LocalFiles {
    fn exists(&self, path: &str) -> muxview_core::Result<bool> {
        Ok(std::fs::symlink_metadata(path).is_ok())
    }

    fn home_directory(&self) -> muxview_core::Result<String> {
        Ok(std::env::var("HOME")
            .ok()
            .filter(|home| !home.is_empty())
            .unwrap_or_else(|| "/".into()))
    }

    fn create_new(&self, path: &str, bytes: &[u8], mode: u32) -> muxview_core::Result<()> {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(path)?;
        file.write_all(bytes)?;
        Ok(())
    }

    fn remove(&self, path: &str) -> muxview_core::Result<()> {
        Ok(std::fs::remove_file(path)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muxview_core::{AgentShell, LoginEnvHost};
    use std::sync::Arc;

    #[test]
    fn a_command_runs_in_sh_and_gives_its_stdout() {
        let output = LocalHost
            .exec(
                "printf 'a b'; echo ' c' >&2; printf '\\n%s' \"$((1 + 2))\"",
                5_000,
            )
            .unwrap();
        assert_eq!(String::from_utf8(output).unwrap(), "a b\n3");
    }

    #[test]
    fn a_command_past_its_timeout_is_stopped() {
        let started = std::time::Instant::now();
        let error = LocalHost.exec("sleep 5 & sleep 5; wait", 200).unwrap_err();
        assert!(error.is_io(), "{error:?}");
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    /// A folder of its own for one test.
    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("feishu-bridge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// This computer with a stand-in login shell in `dir` for `$SHELL`: it
    /// notes each start in `dir/starts`, and sets and prints what a profile
    /// might; with `no_env`, it stops before printing its environment, as
    /// where `env` has no `-0`.
    struct StandIn(String);

    impl StandIn {
        fn new(dir: &std::path::Path, no_env: bool) -> Arc<StandIn> {
            use std::os::unix::fs::PermissionsExt;
            let shell = dir.join("login-sh");
            let starts = dir.join("starts");
            let refuse = if no_env {
                "case \"$2\" in *'env -0'*) exit 1 ;; esac\n"
            } else {
                ""
            };
            std::fs::write(
                &shell,
                format!(
                    "#!/bin/sh\necho >> '{}'\n[ \"$1\" = -lc ] || exit 2\n{refuse}\
                     export XF_PROFILE=read PATH=/profile/bin:$PATH\necho 'Welcome back'\n\
                     exec /bin/sh -c \"$2\"\n",
                    starts.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
            Arc::new(StandIn(AgentShell::quote(&shell.to_string_lossy())))
        }
    }

    impl AgentHost for StandIn {
        fn id(&self) -> String {
            LocalHost.id()
        }

        fn name(&self) -> String {
            LocalHost.name()
        }

        fn uses_herdr(&self) -> bool {
            true
        }

        fn exec(&self, command: &str, timeout_millis: i64) -> muxview_core::Result<Vec<u8>> {
            let command = format!("SHELL={}; export SHELL; {command}", self.0);
            LocalHost.exec(&command, timeout_millis)
        }

        fn with_files(
            &self,
            block: &mut dyn FnMut(&dyn AgentHostFiles) -> muxview_core::Result<()>,
        ) -> muxview_core::Result<()> {
            LocalHost.with_files(block)
        }
    }

    fn starts(dir: &std::path::Path) -> usize {
        std::fs::read_to_string(dir.join("starts"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn text(output: muxview_core::Result<Vec<u8>>) -> String {
        String::from_utf8(output.unwrap()).unwrap()
    }

    #[test]
    fn login_commands_run_with_the_profile_read_once() {
        let dir = folder("login-once");
        let host = LoginEnvHost::new(StandIn::new(&dir, false));
        let shows = AgentShell::login(&[r#"printf '%s %s' "$XF_PROFILE" "$PATH""#]);
        for _ in 0..3 {
            let output = text(host.clone().exec(&shows, 5_000));
            let (profile, path) = output.split_once(' ').unwrap();
            assert_eq!(profile, "read");
            // The profile's PATH, with the core's own folders around it.
            assert!(path.contains("/usr/local/bin:/profile/bin:"), "{path}");
            assert!(path.ends_with(":/snap/bin"), "{path}");
        }
        assert_eq!(starts(&dir), 1);
        // A command that isn't for the login shell runs as it is.
        assert_eq!(text(host.exec(r#"printf '%s' "$XF_PROFILE""#, 5_000)), "");
        assert_eq!(starts(&dir), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_profile_is_read_again_in_time() {
        let dir = folder("login-again");
        let host = LoginEnvHost::reading_every(StandIn::new(&dir, false), Duration::ZERO);
        let command = AgentShell::login(&["echo hi"]);
        assert_eq!(text(host.exec(&command, 5_000)), "hi\n");
        assert_eq!(text(host.exec(&command, 5_000)), "hi\n");
        assert_eq!(starts(&dir), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn without_the_profile_commands_go_to_the_login_shell() {
        let dir = folder("login-fails");
        let host = LoginEnvHost::new(StandIn::new(&dir, true));
        let command = AgentShell::login(&["echo hi"]);
        // The login shell runs it, as before.
        assert_eq!(text(host.exec(&command, 5_000)), "Welcome back\nhi\n");
        assert_eq!(text(host.exec(&command, 5_000)), "Welcome back\nhi\n");
        // The read, then the login shell for each command: the failed read
        // is not tried again for every command.
        assert_eq!(starts(&dir), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn files_are_the_local_ones() {
        let dir = std::env::temp_dir().join(format!("feishu-bridge-host-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt").to_string_lossy().into_owned();
        muxview_core::with_files(&LocalHost, |files| {
            assert!(!files.exists(&path)?);
            files.create_new(&path, b"hi", 0o600)?;
            assert!(files.create_new(&path, b"again", 0o600).is_err());
            assert!(files.exists(&path)?);
            files.remove(&path)
        })
        .unwrap();
        assert!(!std::path::Path::new(&path).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
