//! This computer as the core's `AgentHost`: the bridge runs where its
//! agents run. A command runs in `/bin/sh -c`, the files are the local
//! file system. Every call blocks, as the trait says; the bridge makes them
//! off its async threads (`herdr::run`).

use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use muxview_core::{AgentError, AgentHost, AgentHostFiles};

#[derive(Debug, Clone, Copy, Default)]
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
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg(command)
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

    fn with_files(
        &self,
        block: &mut dyn FnMut(&dyn AgentHostFiles) -> muxview_core::Result<()>,
    ) -> muxview_core::Result<()> {
        block(&LocalFiles)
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
