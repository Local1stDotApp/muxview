//! This computer as the core's `AgentHost`: the bridge runs where its
//! agents run. A command runs in `/bin/sh -c`, the files are the local
//! file system. Every call blocks, as the trait says; the bridge makes them
//! off its async threads (`herdr::run`).
//!
//! The core hands Herdr's commands to the person's login shell, so they
//! find `herdr` and the agents' panes get the PATH and settings the person
//! has at the desk. The bridge looks every 2 seconds, and a login shell
//! reads the person's profile each time; so the login shell's environment
//! is read once (again after `LOGIN_ENV_FOR`), and those commands run in
//! `/bin/sh` with it. Should that read fail, they go to the login shell as
//! they are.

use std::ffi::OsString;
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use muxview_core::{AgentError, AgentHost, AgentHostFiles, AgentShell};
use tracing::warn;

/// How long a read of the login shell's environment is used, so a change
/// to the person's profile reaches the bridge without a restart.
const LOGIN_ENV_FOR: Duration = Duration::from_secs(10 * 60);

/// How long the login shell may take to start and print its environment.
const LOGIN_ENV_MS: i64 = 10_000;

/// The line the login shell prints before its environment: a profile may
/// print text of its own first.
const LOGIN_ENV_MARKER: &str = "xf-login-env";

/// Variables the shell that printed them set for itself.
const SHELL_OWN: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_"];

#[derive(Debug, Clone)]
pub struct LocalHost {
    /// The login shell's environment, shared by every clone.
    login: Arc<Mutex<Option<LoginEnv>>>,
    /// The command that prints it.
    login_command: String,
    login_for: Duration,
}

#[derive(Debug)]
struct LoginEnv {
    read_at: Instant,
    /// `None` when the read failed.
    vars: Option<Arc<Vec<(OsString, OsString)>>>,
}

impl Default for LocalHost {
    fn default() -> Self {
        LocalHost::with_login_shell("${SHELL:-/bin/sh}", LOGIN_ENV_FOR)
    }
}

impl LocalHost {
    /// `shell`, as `sh` reads it, stands for the person's login shell.
    fn with_login_shell(shell: &str, login_for: Duration) -> Self {
        let script = format!(r"printf '\n%s\n' {LOGIN_ENV_MARKER}; exec env -0");
        LocalHost {
            login: Arc::default(),
            login_command: format!("exec {shell} -lc {}", AgentShell::quote(&script)),
            login_for,
        }
    }

    /// The login shell's environment, read again once `login_for` has
    /// passed; `None` when it couldn't be read.
    fn login_env(&self) -> Option<Arc<Vec<(OsString, OsString)>>> {
        let mut login = self.login.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(env) = login
            .as_ref()
            .filter(|env| env.read_at.elapsed() < self.login_for)
        {
            return env.vars.clone();
        }
        let vars = match run(sh(&self.login_command), LOGIN_ENV_MS)
            .map_err(|error| error.to_string())
            .and_then(|output| login_vars(&output).ok_or_else(|| "no environment".into()))
        {
            Ok(vars) => Some(Arc::new(vars)),
            Err(error) => {
                warn!(
                    "couldn't read the login shell's environment, using the login shell: {error}"
                );
                None
            }
        };
        *login = Some(LoginEnv {
            read_at: Instant::now(),
            vars: vars.clone(),
        });
        vars
    }
}

/// The variables `env -0` printed after the marker.
fn login_vars(output: &[u8]) -> Option<Vec<(OsString, OsString)>> {
    let marker = format!("\n{LOGIN_ENV_MARKER}\n");
    let marker = marker.as_bytes();
    let start = output
        .windows(marker.len())
        .position(|window| window == marker)?
        + marker.len();
    let vars: Vec<(OsString, OsString)> = output[start..]
        .split(|&byte| byte == 0)
        .filter_map(|pair| {
            let equals = pair.iter().position(|&byte| byte == b'=')?;
            let name = &pair[..equals];
            (!name.is_empty() && !SHELL_OWN.iter().any(|own| own.as_bytes() == name)).then(|| {
                (
                    OsString::from_vec(name.to_vec()),
                    OsString::from_vec(pair[equals + 1..].to_vec()),
                )
            })
        })
        .collect();
    vars.iter().any(|(name, _)| name == "PATH").then_some(vars)
}

/// `script` in `/bin/sh -c`.
fn sh(script: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg(script);
    command
}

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
        if let Some(script) = AgentShell::login_script(command)
            && let Some(vars) = self.login_env()
        {
            let mut process = sh(&script);
            process.env_clear().envs(vars.iter().cloned());
            return run(process, timeout_millis);
        }
        run(sh(command), timeout_millis)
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

    #[test]
    fn a_command_runs_in_sh_and_gives_its_stdout() {
        let output = LocalHost::default()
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
        let error = LocalHost::default()
            .exec("sleep 5 & sleep 5; wait", 200)
            .unwrap_err();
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

    /// A stand-in login shell in `dir` that notes each start in
    /// `dir/starts`, and sets and prints what a profile might; with `fails`,
    /// it stops before running anything.
    fn login_shell(dir: &std::path::Path, fails: bool) -> String {
        use std::os::unix::fs::PermissionsExt;
        let shell = dir.join("login-sh");
        let starts = dir.join("starts");
        let stop = if fails { "exit 1\n" } else { "" };
        std::fs::write(
            &shell,
            format!(
                "#!/bin/sh\necho >> '{}'\n[ \"$1\" = -lc ] || exit 2\n{stop}\
                 export XF_PROFILE=read PATH=/profile/bin:$PATH\necho 'Welcome back'\n\
                 exec /bin/sh -c \"$2\"\n",
                starts.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        AgentShell::quote(&shell.to_string_lossy())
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
        let host = LocalHost::with_login_shell(&login_shell(&dir, false), LOGIN_ENV_FOR);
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
        let host = LocalHost::with_login_shell(&login_shell(&dir, false), Duration::ZERO);
        let command = AgentShell::login(&["echo hi"]);
        assert_eq!(text(host.exec(&command, 5_000)), "hi\n");
        assert_eq!(text(host.exec(&command, 5_000)), "hi\n");
        assert_eq!(starts(&dir), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn without_the_profile_commands_go_to_the_login_shell() {
        let dir = folder("login-fails");
        let host = LocalHost::with_login_shell(&login_shell(&dir, true), LOGIN_ENV_FOR);
        let command = AgentShell::login(&["echo hi"]);
        // The person's own login shell runs it, as before.
        assert!(text(host.exec(&command, 20_000)).ends_with("hi\n"));
        assert!(text(host.exec(&command, 20_000)).ends_with("hi\n"));
        // The failed read is not tried again for every command.
        assert_eq!(starts(&dir), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_environment_is_what_follows_the_marker() {
        let output = b"Welcome\nxf-login-env\nPATH=/a:/b\0SHLVL=2\0EMPTY=\0X=a=b\nc\0_=/usr/bin/env\0PWD=/\0";
        let vars = login_vars(output).unwrap();
        let vars: Vec<(&str, &str)> = vars
            .iter()
            .map(|(name, value)| (name.to_str().unwrap(), value.to_str().unwrap()))
            .collect();
        assert_eq!(vars, [("PATH", "/a:/b"), ("EMPTY", ""), ("X", "a=b\nc")]);
        assert!(login_vars(b"PATH=/a\0").is_none());
        assert!(login_vars(b"\nxf-login-env\nHOME=/h\0").is_none());
    }

    #[test]
    fn files_are_the_local_ones() {
        let dir = std::env::temp_dir().join(format!("feishu-bridge-host-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt").to_string_lossy().into_owned();
        muxview_core::with_files(&LocalHost::default(), |files| {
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
