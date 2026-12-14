//! The SSH host against a real server: the agent fixture
//! (`fixtures/agent-host/start.sh`), named by `MUXVIEW_TEST_SSH=ADDRESS:PORT`
//! and signed in to as `xfiles` / `xfiles`. Skipped when it isn't set. The
//! failures are worded as the Kotlin server words them against the same
//! fixture; keys are made for the run and never kept.

mod common;

use common::temp_dir;
use muxview_core::{AgentHost, AgentProbe, AgentShell, HerdrCLI, LoginEnvHost, with_files};
use muxview_web::host_keys::{HostKeys, UnknownHostKey, md5_fingerprint, sha256_fingerprint};
use muxview_web::known_hosts::KnownHostsFile;
use muxview_web::ssh::{ConnectError, SshHost, SshLogin};
use russh::keys::PublicKey;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

fn fixture() -> Option<(String, i32)> {
    let value = std::env::var("MUXVIEW_TEST_SSH").ok()?;
    let (address, port) = value.rsplit_once(':')?;
    Some((address.to_string(), port.parse().ok()?))
}

macro_rules! fixture_or_skip {
    () => {
        match fixture() {
            Some(found) => found,
            None => {
                eprintln!("MUXVIEW_TEST_SSH is not set; skipped");
                return;
            }
        }
    };
}

fn password() -> SshLogin {
    SshLogin::Password {
        user: "xfiles".to_string(),
        password: "xfiles".to_string(),
    }
}

fn known(dir: &Path) -> HostKeys {
    HostKeys::Known(Arc::new(KnownHostsFile::new(dir.join("known_hosts"))))
}

fn host(address: &str, port: i32, login: SshLogin, keys: HostKeys) -> SshHost {
    SshHost::new("t", "Test box", address, port, login, keys, true)
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

fn failure(host: &SshHost) -> String {
    match host.connect() {
        Err(ConnectError::Failed(message)) => message,
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// The key the fixture shows, read through a first connection.
fn server_key(address: &str, port: i32) -> PublicKey {
    let dir = temp_dir("ssh-key");
    host(address, port, password(), known(&dir))
        .connect()
        .unwrap();
    let line = std::fs::read_to_string(dir.join("known_hosts")).unwrap();
    let mut parts = line.split_whitespace();
    let (_, kind, blob) = (parts.next(), parts.next().unwrap(), parts.next().unwrap());
    PublicKey::from_openssh(&format!("{kind} {blob}")).unwrap()
}

#[test]
fn a_command_answers_its_stdout_without_stderr_or_exit_status() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    let ssh = host(&address, port, password(), known(&dir));
    assert_eq!(
        text(ssh.exec("echo out; echo err >&2; exit 3", 5_000).unwrap()),
        "out\n"
    );
    let big = ssh
        .exec("head -c 300000 /dev/zero | tr '\\0' a", 15_000)
        .unwrap();
    assert_eq!(big.len(), 300_000);
    assert!(big.iter().all(|byte| *byte == b'a'));
}

/// As with sshj: when the time is up the channel is closed, and what the
/// command printed before then is its answer once the host closes it too,
/// which the host does when the command ends.
#[test]
fn a_command_past_its_time_answers_what_it_printed_before() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    let ssh = host(&address, port, password(), known(&dir));
    let started = Instant::now();
    assert_eq!(
        text(ssh.exec("echo part; sleep 3; echo late", 1_000).unwrap()),
        "part\n"
    );
    assert!(started.elapsed().as_millis() >= 2_500);
    assert_eq!(text(ssh.exec("sleep 2", 900).unwrap()), "");
    assert_eq!(text(ssh.exec("echo still", 5_000).unwrap()), "still\n");
}

#[test]
fn a_dead_connection_is_replaced() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    let ssh = host(&address, port, password(), known(&dir));
    assert_eq!(text(ssh.exec("echo first", 5_000).unwrap()), "first\n");
    // Ends this connection's sshd process, as a server restart would.
    let _ = ssh.exec("kill -9 $PPID", 5_000);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(text(ssh.exec("echo back", 5_000).unwrap()), "back\n");
}

#[test]
fn a_host_seen_first_is_written_down_and_trusted_later() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    host(&address, port, password(), known(&dir))
        .connect()
        .unwrap();
    let line = std::fs::read_to_string(dir.join("known_hosts")).unwrap();
    let adjusted = if port == 22 {
        address.clone()
    } else {
        format!("[{address}]:{port}")
    };
    assert!(line.starts_with(&format!("{adjusted} ")), "{line}");
    assert_eq!(line.lines().count(), 1);
    host(&address, port, password(), known(&dir))
        .connect()
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("known_hosts")).unwrap(),
        line
    );
}

#[test]
fn a_changed_key_is_refused_in_sshj_words() {
    let (address, port) = fixture_or_skip!();
    let key = server_key(&address, port);
    let dir = temp_dir("ssh");
    let other = std::fs::read_to_string(common::fixture_path("keys/other.pub")).unwrap();
    let blob = other.split_whitespace().nth(1).unwrap();
    std::fs::write(
        dir.join("known_hosts"),
        format!("[{address}]:{port} {} {blob}\n", key.algorithm().as_str()),
    )
    .unwrap();
    let ssh = host(&address, port, password(), known(&dir));
    assert_eq!(
        failure(&ssh),
        format!(
            "Couldn't sign in to Test box ({address}:{port}): Could not verify `{}` host key with fingerprint `{}` for `{address}` on port {port}",
            key.algorithm().as_str(),
            md5_fingerprint(&key)
        )
    );
}

#[test]
fn a_pinned_key_lets_only_that_key_in() {
    let (address, port) = fixture_or_skip!();
    let key = server_key(&address, port);
    let right = host(
        &address,
        port,
        password(),
        HostKeys::pinned(&sha256_fingerprint(&key)),
    );
    assert_eq!(text(right.exec("echo pinned", 5_000).unwrap()), "pinned\n");
    let wrong = host(
        &address,
        port,
        password(),
        HostKeys::pinned("SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
    );
    assert_eq!(
        failure(&wrong),
        format!(
            "Couldn't sign in to Test box ({address}:{port}): Could not verify `{}` host key with fingerprint `{}` for `{address}` on port {port}",
            key.algorithm().as_str(),
            md5_fingerprint(&key)
        )
    );
    // A fingerprint that doesn't parse fails with the JVM's words alone.
    let unreadable = host(
        &address,
        port,
        password(),
        HostKeys::pinned("SHA256:replace-with-the-fingerprint-ssh-keygen-lf-prints"),
    );
    assert_eq!(failure(&unreadable), "Illegal base64 character 2d");
    let not_md5 = host(&address, port, password(), HostKeys::pinned("nonsense"));
    assert_eq!(failure(&not_md5), "Invalid MD5 fingerprint: nonsense");
}

#[test]
fn asking_reports_the_key_the_host_showed() {
    let (address, port) = fixture_or_skip!();
    let key = server_key(&address, port);
    let fingerprint = sha256_fingerprint(&key);
    let unknown = host(&address, port, password(), HostKeys::asking(None));
    assert_eq!(
        unknown.connect(),
        Err(ConnectError::UnknownHostKey(UnknownHostKey {
            host: "Test box".to_string(),
            fingerprint: fingerprint.clone(),
            changed: false,
        }))
    );
    let changed = host(
        &address,
        port,
        password(),
        HostKeys::asking(Some("SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")),
    );
    let Err(ConnectError::UnknownHostKey(seen)) = changed.connect() else {
        panic!("expected an unknown key");
    };
    assert!(seen.changed);
    assert_eq!(
        seen.to_string(),
        format!("Test box shows another host key: {fingerprint}")
    );
    let trusted = host(
        &address,
        port,
        password(),
        HostKeys::asking(Some(&fingerprint)),
    );
    trusted.connect().unwrap();
}

#[test]
fn failures_to_sign_in_read_as_the_kotlin_server_words_them() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    let wrong = SshLogin::Password {
        user: "xfiles".to_string(),
        password: "not-the-password".to_string(),
    };
    assert_eq!(
        failure(&host(&address, port, wrong, known(&dir))),
        format!(
            "Couldn't sign in to Test box ({address}:{port}): Exhausted available authentication methods"
        )
    );
    assert_eq!(
        failure(&host("127.0.0.1", 1, password(), known(&dir))),
        "Couldn't sign in to Test box (127.0.0.1:1): Connection refused (connect failed)"
    );
    assert_eq!(
        failure(&host("nosuch.invalid", 22, password(), known(&dir))),
        "Couldn't sign in to Test box (nosuch.invalid:22): nosuch.invalid"
    );
    let missing = dir.join("missing_key").to_string_lossy().into_owned();
    let login = SshLogin::KeyFile {
        user: "xfiles".to_string(),
        path: missing.clone(),
        passphrase: None,
    };
    assert_eq!(
        failure(&host(&address, port, login, known(&dir))),
        format!(
            "Couldn't sign in to Test box ({address}:{port}): {missing} (No such file or directory)"
        )
    );
    let garbage = dir.join("garbage_key");
    std::fs::write(&garbage, "this is not a key\n").unwrap();
    let login = SshLogin::KeyFile {
        user: "xfiles".to_string(),
        path: garbage.to_string_lossy().into_owned(),
        passphrase: None,
    };
    assert_eq!(
        failure(&host(&address, port, login, known(&dir))),
        format!(
            "Couldn't sign in to Test box ({address}:{port}): No provider available for Unknown key file"
        )
    );
}

/// Makes a key pair with ssh-keygen and lets it sign in to the fixture.
fn authorized_key(ssh: &SshHost, dir: &Path, kind: &str, passphrase: &str) -> String {
    let path = dir.join(format!("id_{kind}"));
    let status = Command::new("ssh-keygen")
        .args([
            "-q",
            "-t",
            kind,
            "-N",
            passphrase,
            "-C",
            "made-up-test-key",
            "-f",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    let public = std::fs::read_to_string(path.with_extension("pub")).unwrap();
    let command = format!(
        "mkdir -p ~/.ssh && chmod 700 ~/.ssh && printf '%s\\n' '{}' >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys",
        public.trim()
    );
    ssh.exec(&command, 10_000).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn key_files_sign_in_with_and_without_a_passphrase() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh-keys");
    let admin = host(&address, port, password(), known(&dir));
    let plain = authorized_key(&admin, &dir, "ed25519", "");
    let rsa = authorized_key(&admin, &dir, "rsa", "");
    let locked = authorized_key(&admin, &dir, "ecdsa", "made-up-passphrase");
    let login = |path: &str, passphrase: Option<&str>| SshLogin::KeyFile {
        user: "xfiles".to_string(),
        path: path.to_string(),
        passphrase: passphrase.map(str::to_string),
    };
    for (path, passphrase) in [
        (&plain, None),
        (&rsa, None),
        (&locked, Some("made-up-passphrase")),
    ] {
        let ssh = host(&address, port, login(path, passphrase), known(&dir));
        assert_eq!(
            text(ssh.exec("echo key", 5_000).unwrap()),
            "key\n",
            "{path}"
        );
    }
    let exhausted = format!(
        "Couldn't sign in to Test box ({address}:{port}): Exhausted available authentication methods"
    );
    for passphrase in [None, Some("not-the-passphrase")] {
        let ssh = host(&address, port, login(&locked, passphrase), known(&dir));
        assert_eq!(failure(&ssh), exhausted);
    }
}

#[test]
fn files_go_over_sftp() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    let ssh = host(&address, port, password(), known(&dir));
    let home = text(ssh.exec("printf %s \"$HOME\"", 5_000).unwrap());
    let base = format!("/tmp/muxview-web-test-{}", std::process::id());
    let path = format!("{base}-upload");
    let made = with_files(&ssh, |files| {
        assert_eq!(files.home_directory()?, home);
        assert!(!files.exists(&path)?);
        files.create_new(&path, b"made-up bytes", 0o600)?;
        let again = files.create_new(&path, b"again", 0o600);
        assert!(again.is_err());
        assert!(files.exists(&path)?);
        Ok(again.unwrap_err().to_string())
    })
    .unwrap();
    assert_eq!(made, "Failure");
    assert_eq!(
        text(
            ssh.exec(&format!("stat -c %a {path}; cat {path}"), 5_000)
                .unwrap()
        ),
        "600\nmade-up bytes"
    );
    with_files(&ssh, |files| files.remove(&path)).unwrap();
    assert!(!with_files(&ssh, |files| files.exists(&path)).unwrap());

    let nested = format!("{base}-tree/a/b");
    ssh.with_sftp(|sftp| {
        sftp.mkdirs(&nested)?;
        sftp.write(&format!("{nested}/note.md"), b"first")?;
        sftp.write(&format!("{nested}/note.md"), b"2nd")?;
        assert_eq!(
            sftp.read_capped(&format!("{nested}/note.md"), 1024)?,
            Some(b"2nd".to_vec())
        );
        assert_eq!(sftp.read_capped(&format!("{nested}/note.md"), 2)?, None);
        sftp.rename(&format!("{nested}/note.md"), &format!("{nested}/moved.md"))?;
        let mut names = sftp.ls(&nested)?;
        names.sort();
        assert!(names.contains(&"moved.md".to_string()), "{names:?}");
        let attributes = sftp.stat_existence(&format!("{nested}/moved.md"))?.unwrap();
        assert_eq!(attributes.size, 3);
        assert!(!attributes.is_dir);
        assert!(attributes.mtime > 0);
        assert!(sftp.lstat(&nested)?.is_dir);
        let missing = sftp.lstat(&format!("{nested}/nothing")).unwrap_err();
        assert_eq!(missing.to_string(), "No such file");
        let not_folder = sftp
            .mkdirs(&format!("{nested}/moved.md/deeper"))
            .unwrap_err();
        assert_eq!(
            not_folder.to_string(),
            format!("{nested}/moved.md exists but is not a directory")
        );
        sftp.rm(&format!("{nested}/moved.md"))?;
        sftp.rmdir(&nested)?;
        sftp.rmdir(&format!("{base}-tree/a"))?;
        sftp.rmdir(&format!("{base}-tree"))?;
        Ok::<(), muxview_core::AgentError>(())
    })
    .unwrap();
}

/// Runs `command` on its own thread, as the server's requests do.
fn running(
    ssh: &Arc<SshHost>,
    command: &'static str,
    timeout_millis: i64,
) -> std::thread::JoinHandle<muxview_core::Result<Vec<u8>>> {
    let ssh = ssh.clone();
    std::thread::spawn(move || ssh.exec(command, timeout_millis))
}

#[test]
fn a_command_past_its_time_gives_its_turn_to_the_next() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    let ssh = Arc::new(host(&address, port, password(), known(&dir)));
    ssh.exec("true", 5_000).unwrap();
    // As many commands as the connection runs at once, each past its time
    // after a second and ended by the host five seconds later.
    let slow: Vec<_> = (0..8).map(|_| running(&ssh, "sleep 6", 1_000)).collect();
    std::thread::sleep(std::time::Duration::from_millis(1_600));
    assert_eq!(text(ssh.exec("echo next", 5_000).unwrap()), "next\n");
    // Its turn came from a command past its time, not from one the host had
    // ended: none of them has answered yet.
    assert!(
        slow.iter().all(|command| !command.is_finished()),
        "the next command waited for the host to end one"
    );
    for command in slow {
        assert_eq!(text(command.join().unwrap().unwrap()), "");
    }
}

#[test]
fn a_command_waits_for_its_turn_no_longer_than_it_may_run() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    let ssh = Arc::new(host(&address, port, password(), known(&dir)));
    ssh.exec("true", 5_000).unwrap();
    // Every turn is taken for four seconds, by commands with time to spare.
    let busy: Vec<_> = (0..8)
        .map(|_| running(&ssh, "sleep 4; echo done", 10_000))
        .collect();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let started = Instant::now();
    let failure = ssh.exec("echo late", 1_000).unwrap_err();
    let waited = started.elapsed().as_millis();
    assert_eq!(
        "Test box took longer than 1 s to answer",
        failure.to_string()
    );
    // It gave up at its own time, with every turn still taken.
    assert!(waited >= 900, "it waited {waited} ms");
    assert!(
        busy.iter().all(|command| !command.is_finished()),
        "it waited {waited} ms, until a turn came free"
    );
    // One with the time to wait gets its turn when the first ends.
    assert_eq!(text(ssh.exec("echo patient", 10_000).unwrap()), "patient\n");
    for command in busy {
        assert_eq!(text(command.join().unwrap().unwrap()), "done\n");
    }
}

/// Commands for the login shell run in `/bin/sh` with the login shell's
/// environment, read over the same connection, and answer as the login shell
/// answers them: the same HOME and PATH, the same agents and Herdr.
#[test]
fn login_commands_answer_as_the_login_shell_does() {
    let (address, port) = fixture_or_skip!();
    let dir = temp_dir("ssh");
    let ssh = Arc::new(host(&address, port, password(), known(&dir)));
    let wrapped = LoginEnvHost::new(ssh.clone());
    let shows = AgentShell::login(&[r#"printf '%s|%s|%s' "$0" "$HOME" "$PATH""#]);
    let login = text(ssh.exec(&shows, 10_000).unwrap());
    let read = text(wrapped.exec(&shows, 10_000).unwrap());
    let (login_shell, login_env) = login.split_once('|').unwrap();
    let (shell, env) = read.split_once('|').unwrap();
    assert_ne!(login_shell, "/bin/sh", "{login}");
    assert_eq!(shell, "/bin/sh");
    assert_eq!(env, login_env);
    for (command, timeout) in [
        (AgentProbe::command(), 25_000),
        (HerdrCLI::live_across_sessions(true, true), 15_000),
    ] {
        assert_eq!(
            text(wrapped.exec(&command, timeout).unwrap()),
            text(ssh.exec(&command, timeout).unwrap())
        );
    }
}
