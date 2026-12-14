//! The login shell's environment, read once (`LoginEnv`, `LoginEnvHost`): no
//! Kotlin original. A scripted host answers most tests; the last ones run
//! the commands in this computer's `/bin/sh`, with a stand-in login shell.

mod temp_dir;

use muxview_core::prelude::*;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use temp_dir::TempDir;

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

fn text(output: Result<Vec<u8>>) -> String {
    String::from_utf8(output.unwrap()).unwrap()
}

/// What the login shell prints for the read on a host whose profile greets.
const ENV: &[u8] =
    b"Welcome back\n\nxf-login-env\nPATH=/usr/bin:/bin\0HOME=/home/sam\0xf-login-env-end\n";

/// What a script runs behind with `ENV`.
const RUNNER: &str = "exec env -i 'PATH=/usr/bin:/bin' 'HOME=/home/sam' /bin/sh -c ";

#[test]
fn the_environment_is_what_follows_the_marker() {
    let output = b"Welcome back\n\nxf-login-env\nPATH=/a:/b\0SHLVL=2\0EMPTY=\0X=a=b\nc\0_=/usr/bin/env\0PWD=/\0OLDPWD=/tmp\0xf-login-env-end\nSee you\n";
    assert_eq!(
        LoginEnv::parse(output),
        Some(pairs(&[("PATH", "/a:/b"), ("EMPTY", ""), ("X", "a=b\nc")]))
    );
    // Without the marker or PATH there is no environment to use.
    assert_eq!(LoginEnv::parse(b"PATH=/a\0xf-login-env-end\n"), None);
    assert_eq!(
        LoginEnv::parse(b"\nxf-login-env\nHOME=/h\0xf-login-env-end\n"),
        None
    );
    // Nor in a read cut short, by a timeout say.
    assert_eq!(LoginEnv::parse(b"\nxf-login-env\nPATH=/a\0HOME=/h"), None);
    // `env: illegal option -- 0` went to stderr, and nothing followed.
    assert_eq!(LoginEnv::parse(b"\nxf-login-env\n"), None);
    // An `env` that printed lines rather than NULs.
    assert_eq!(
        LoginEnv::parse(b"\nxf-login-env\nPATH=/a\nHOME=/h\nxf-login-env-end\n"),
        None
    );
}

#[test]
fn names_a_shell_cannot_take_are_left_out() {
    let output = [
        &b"\nxf-login-env\n"[..],
        // An exported bash function.
        b"BASH_FUNC_greet%%=() {  echo hi\n}\0",
        b"9LIVES=x\0A-B=x\0=x\0NO_EQUALS\0\xc3\xa9t\xc3\xa9=x\0",
        b"NOT_TEXT=\xff\xfe\0",
        b"_ok=1\0Path2=x\0PATH=/bin\0",
        b"xf-login-env-end\n",
    ]
    .concat();
    assert_eq!(
        LoginEnv::parse(&output),
        Some(pairs(&[("_ok", "1"), ("Path2", "x"), ("PATH", "/bin")]))
    );
}

#[test]
fn each_variable_is_one_quoted_word() {
    let vars = pairs(&[
        ("PATH", "/usr/bin:/bin"),
        ("NOTE", "it's \"two\"  words\nand a line"),
    ]);
    assert_eq!(
        LoginEnv::runner(&vars),
        "exec env -i 'PATH=/usr/bin:/bin' 'NOTE=it'\\''s \"two\"  words\nand a line' /bin/sh -c "
    );
    assert_eq!(
        LoginEnv::parse(ENV)
            .map(|vars| LoginEnv::runner(&vars))
            .as_deref(),
        Some(RUNNER)
    );
}

#[test]
fn values_reach_the_script_as_they_were() {
    let tricky = "it's \"quoted\"  two  spaces\n\tnext line \\ back $HOME `tick` $(no) ' end";
    let vars = pairs(&[
        ("PATH", "/usr/bin:/bin"),
        ("XF_TRICKY", tricky),
        ("XF_EMPTY", ""),
        ("XF_EQUALS", "a=b=c"),
    ]);
    let script = r#"printf '%s\0' "$XF_TRICKY" "$XF_EMPTY" "$XF_EQUALS" "${HOME-unset}""#;
    let command = format!("{}{}", LoginEnv::runner(&vars), AgentShell::quote(script));
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg(&command)
        .output()
        .expect("a shell");
    // Only the variables given: HOME was not among them.
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{tricky}\0\0a=b=c\0unset\0")
    );
}

/// A host that prints `env` for the read and `ran <command>` for any other
/// command, noting each with its time.
struct Scripted {
    env: Mutex<Result<Vec<u8>>>,
    commands: Mutex<Vec<(String, i64)>>,
}

impl Scripted {
    fn new(env: Result<Vec<u8>>) -> Arc<Scripted> {
        Arc::new(Scripted {
            env: Mutex::new(env),
            commands: Mutex::new(Vec::new()),
        })
    }

    fn print(&self, env: Result<Vec<u8>>) {
        *self.env.lock().unwrap() = env;
    }

    fn commands(&self) -> Vec<(String, i64)> {
        self.commands.lock().unwrap().clone()
    }

    fn reads(&self) -> usize {
        let read = LoginEnv::command();
        self.commands()
            .iter()
            .filter(|(command, _)| *command == read)
            .count()
    }

    /// The commands other than the read.
    fn ran(&self) -> Vec<(String, i64)> {
        let read = LoginEnv::command();
        self.commands()
            .into_iter()
            .filter(|(command, _)| *command != read)
            .collect()
    }
}

struct HomeOnly;

impl AgentHostFiles for HomeOnly {
    fn exists(&self, _path: &str) -> Result<bool> {
        Ok(false)
    }

    fn home_directory(&self) -> Result<String> {
        Ok("/home/sam".to_string())
    }

    fn create_new(&self, _path: &str, _bytes: &[u8], _mode: u32) -> Result<()> {
        Err(AgentError::io("read-only"))
    }

    fn remove(&self, _path: &str) -> Result<()> {
        Err(AgentError::io("read-only"))
    }
}

impl AgentHost for Scripted {
    fn id(&self) -> String {
        "scripted".to_string()
    }

    fn name(&self) -> String {
        "Workbench".to_string()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, timeout_millis: i64) -> Result<Vec<u8>> {
        self.commands
            .lock()
            .unwrap()
            .push((command.to_string(), timeout_millis));
        if command == LoginEnv::command() {
            return self.env.lock().unwrap().clone();
        }
        Ok(format!("ran {command}").into_bytes())
    }

    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        block(&HomeOnly)
    }
}

/// `script` behind `RUNNER`, as the host is given it.
fn behind_runner(command: &str) -> String {
    format!(
        "{RUNNER}{}",
        AgentShell::quote(&AgentShell::login_script(command).unwrap())
    )
}

#[test]
fn login_commands_run_in_sh_with_the_environment_read_once() {
    let host = Scripted::new(Ok(ENV.to_vec()));
    let wrapped = LoginEnvHost::new(host.clone());
    // Commands that aren't for the login shell run as they are, and read nothing.
    let posix = AgentShell::posix(&["ls"]);
    assert_eq!(text(wrapped.exec(&posix, 5_000)), format!("ran {posix}"));
    assert_eq!(text(wrapped.exec("echo hi", 5_000)), "ran echo hi");
    assert_eq!(host.reads(), 0);

    let list = HerdrCLI::new(HerdrCLI::HERDR_DEFAULT_SESSION).agent_list();
    for _ in 0..3 {
        assert_eq!(
            text(wrapped.exec(&list, 12_000)),
            format!("ran {}", behind_runner(&list))
        );
    }
    assert_eq!(host.reads(), 1);
    // A clone uses what was read.
    let message = "don't '\\'' stop\nnow";
    let prompt = HerdrCLI::new("flow").prompt("xf-a", message);
    assert_eq!(
        text(wrapped.clone().exec(&prompt, 20_000)),
        format!("ran {}", behind_runner(&prompt))
    );
    assert_eq!(host.reads(), 1);
}

#[test]
fn the_environment_is_read_again_in_time() {
    let host = Scripted::new(Ok(ENV.to_vec()));
    let wrapped = LoginEnvHost::reading_every(host.clone(), Duration::ZERO);
    let command = AgentShell::login(&["echo hi"]);
    wrapped.exec(&command, 5_000).unwrap();
    host.print(Ok(
        b"\nxf-login-env\nPATH=/opt/new/bin:/usr/bin\0xf-login-env-end\n".to_vec(),
    ));
    wrapped.exec(&command, 5_000).unwrap();
    assert_eq!(host.reads(), 2);
    let script = AgentShell::quote(&AgentShell::login_script(&command).unwrap());
    assert_eq!(
        host.ran(),
        [
            (format!("{RUNNER}{script}"), 5_000),
            (
                format!("exec env -i 'PATH=/opt/new/bin:/usr/bin' /bin/sh -c {script}"),
                5_000
            ),
        ]
    );
}

#[test]
fn without_the_environment_commands_go_to_the_login_shell() {
    let failed_reads = [
        Err(AgentError::io("Workbench took longer than 10 s to answer")),
        // No PATH.
        Ok(b"\nxf-login-env\nHOME=/home/sam\0xf-login-env-end\n".to_vec()),
        // `env -0` refused.
        Ok(b"Welcome back\n\nxf-login-env\n".to_vec()),
        // Cut short.
        Ok(b"\nxf-login-env\nPATH=/usr/bin\0HO".to_vec()),
    ];
    for env in failed_reads {
        let host = Scripted::new(env.clone());
        let wrapped = LoginEnvHost::new(host.clone());
        let command = AgentShell::login(&["echo hi"]);
        assert_eq!(
            text(wrapped.exec(&command, 5_000)),
            format!("ran {command}")
        );
        assert_eq!(
            text(wrapped.exec(&command, 5_000)),
            format!("ran {command}")
        );
        assert_eq!(
            host.ran(),
            [(command.clone(), 5_000), (command.clone(), 5_000)],
            "{env:?}"
        );
        // The read is not tried again for every command.
        assert_eq!(host.reads(), 1, "{env:?}");
    }
}

#[test]
fn a_read_that_fails_once_the_time_is_up_leaves_the_command_to_the_login_shell() {
    let host = Scripted::new(Ok(ENV.to_vec()));
    let wrapped = LoginEnvHost::reading_every(host.clone(), Duration::ZERO);
    let command = AgentShell::login(&["echo hi"]);
    assert_eq!(
        text(wrapped.exec(&command, 5_000)),
        format!("ran {}", behind_runner(&command))
    );
    host.print(Err(AgentError::io(
        "Workbench took longer than 10 s to answer",
    )));
    assert_eq!(
        text(wrapped.exec(&command, 5_000)),
        format!("ran {command}")
    );
}

#[test]
fn the_read_has_a_time_of_its_own() {
    let host = Scripted::new(Ok(ENV.to_vec()));
    let wrapped = LoginEnvHost::reading_every(host.clone(), Duration::ZERO);
    let command = AgentShell::login(&["echo hi"]);
    wrapped.exec(&command, 1_000).unwrap();
    wrapped.exec(&command, 60_000).unwrap();
    let times: Vec<i64> = host.commands().iter().map(|(_, time)| *time).collect();
    assert_eq!(
        times,
        [LoginEnv::READ_MILLIS, 1_000, LoginEnv::READ_MILLIS, 60_000]
    );
    assert_eq!(LoginEnv::READ_MILLIS, 10_000);
}

#[test]
fn the_host_answers_for_itself() {
    let host = Scripted::new(Ok(ENV.to_vec()));
    let wrapped = LoginEnvHost::new(host.clone());
    assert_eq!(wrapped.id(), "scripted");
    assert_eq!(wrapped.name(), "Workbench");
    assert!(wrapped.uses_herdr());
    // Not the trait's default.
    assert!(!wrapped.uses_rex());
    assert_eq!(
        with_files(&wrapped, |files| files.home_directory()).unwrap(),
        "/home/sam"
    );
    assert_eq!(wrapped.host().id(), "scripted");
    assert!(host.commands().is_empty());
}

#[test]
fn a_read_that_panics_counts_as_failed() {
    struct Panics;
    impl AgentHost for Panics {
        fn id(&self) -> String {
            "panics".to_string()
        }
        fn name(&self) -> String {
            "Panics".to_string()
        }
        fn uses_herdr(&self) -> bool {
            true
        }
        fn exec(&self, command: &str, _timeout_millis: i64) -> Result<Vec<u8>> {
            assert_ne!(command, LoginEnv::command(), "a host that breaks");
            Ok(b"ok".to_vec())
        }
        fn with_files(
            &self,
            _block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>,
        ) -> Result<()> {
            Ok(())
        }
    }
    let wrapped = LoginEnvHost::new(Arc::new(Panics));
    let command = AgentShell::login(&["echo hi"]);
    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wrapped.exec(&command, 5_000)
    }));
    assert!(first.is_err());
    // No command waits for it; they go to the login shell until the next read.
    assert_eq!(text(wrapped.exec(&command, 5_000)), "ok");
}

/// `Scripted`, whose read, once `armed`, says it began and waits for `go`.
struct Gated {
    host: Arc<Scripted>,
    armed: AtomicBool,
    began: mpsc::SyncSender<()>,
    go: Mutex<mpsc::Receiver<()>>,
}

impl Gated {
    fn new(host: &Arc<Scripted>) -> (Arc<Gated>, mpsc::Receiver<()>, mpsc::SyncSender<()>) {
        let (began, began_seen) = mpsc::sync_channel(8);
        let (go, gone) = mpsc::sync_channel(8);
        let gated = Arc::new(Gated {
            host: host.clone(),
            armed: AtomicBool::new(true),
            began,
            go: Mutex::new(gone),
        });
        (gated, began_seen, go)
    }
}

impl AgentHost for Gated {
    fn id(&self) -> String {
        self.host.id()
    }

    fn name(&self) -> String {
        self.host.name()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn exec(&self, command: &str, timeout_millis: i64) -> Result<Vec<u8>> {
        if command == LoginEnv::command() && self.armed.load(Ordering::SeqCst) {
            self.began.send(()).unwrap();
            let go = self.go.lock().unwrap();
            go.recv_timeout(Duration::from_secs(30))
                .expect("the test lets the read go");
        }
        self.host.exec(command, timeout_millis)
    }

    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        self.host.with_files(block)
    }
}

#[test]
fn commands_wait_for_a_first_read() {
    let host = Scripted::new(Ok(ENV.to_vec()));
    let (gated, began, go) = Gated::new(&host);
    let wrapped = LoginEnvHost::new(gated);
    let command = AgentShell::login(&["echo hi"]);
    std::thread::scope(|scope| {
        let first = scope.spawn(|| wrapped.exec(&command, 5_000));
        began.recv().unwrap();
        let second = scope.spawn(|| wrapped.exec(&command, 5_000));
        // Time for the second to reach the read; it must not go round it.
        std::thread::sleep(Duration::from_millis(200));
        assert!(host.ran().is_empty(), "{:?}", host.ran());
        go.send(()).unwrap();
        for command_thread in [first, second] {
            let output = text(command_thread.join().unwrap());
            assert_eq!(output, format!("ran {}", behind_runner(&command)));
        }
    });
    assert_eq!(host.reads(), 1);
}

#[test]
fn a_read_again_holds_no_command_up() {
    let host = Scripted::new(Ok(ENV.to_vec()));
    let (gated, began, go) = Gated::new(&host);
    gated.armed.store(false, Ordering::SeqCst);
    let wrapped = LoginEnvHost::reading_every(gated.clone(), Duration::ZERO);
    let command = AgentShell::login(&["echo hi"]);
    wrapped.exec(&command, 5_000).unwrap();
    gated.armed.store(true, Ordering::SeqCst);
    host.print(Ok(
        b"\nxf-login-env\nPATH=/opt/new/bin:/usr/bin\0xf-login-env-end\n".to_vec(),
    ));
    let script = AgentShell::quote(&AgentShell::login_script(&command).unwrap());
    let (done, answered) = mpsc::channel();
    std::thread::scope(|scope| {
        let reader = scope.spawn(|| wrapped.exec(&command, 5_000));
        began.recv().unwrap();
        // While the read is under way, a command runs with the read before.
        scope.spawn(|| {
            let _ = done.send(wrapped.exec(&command, 5_000));
        });
        let answer = answered.recv_timeout(Duration::from_secs(10));
        go.send(()).unwrap();
        assert_eq!(
            text(answer.expect("no wait")),
            format!("ran {RUNNER}{script}")
        );
        assert_eq!(
            text(reader.join().unwrap()),
            format!("ran exec env -i 'PATH=/opt/new/bin:/usr/bin' /bin/sh -c {script}")
        );
    });
    assert_eq!(host.reads(), 2);
}

/// This computer's `/bin/sh` with `shell` as the login shell (`$SHELL`) and
/// a plain PATH, as an SSH login gets them.
struct Local {
    home: String,
    shell: String,
}

impl Local {
    /// A home with a stand-in login shell that notes each start in
    /// `starts`, greets, and sets what a profile might: its own PATH, a
    /// value a shell must quote, and an exported bash function. Without
    /// `env_0`, the profile's PATH finds an `env` that has no `-0`.
    fn with_stand_in(home: &TempDir, env_0: bool) -> Local {
        use std::os::unix::fs::PermissionsExt;
        let tools = home.path().join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        let executable = |path: &std::path::Path, text: &str| {
            std::fs::write(path, text).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        if !env_0 {
            executable(
                &tools.join("env"),
                "#!/bin/sh\n[ \"$1\" = -0 ] && { echo 'env: illegal option -- 0' >&2; exit 1; }\nexec /usr/bin/env \"$@\"\n",
            );
        }
        let shell = home.path().join("login-sh");
        executable(
            &shell,
            &format!(
                "#!/bin/sh\necho >> \"$HOME/starts\"\n[ \"$1\" = -lc ] || exit 2\n\
                 export XF_PROFILE=read PATH=\"$HOME/tools:$PATH\" XF_TRICKY={}\n\
                 echo 'Welcome back'\n\
                 exec env 'BASH_FUNC_greet%%=() {{  echo hi\n}}' /bin/sh -c \"$2\"\n",
                AgentShell::quote(TRICKY)
            ),
        );
        Local {
            home: home.text().to_string(),
            shell: shell.to_str().unwrap().to_string(),
        }
    }

    fn starts(&self) -> usize {
        std::fs::read_to_string(format!("{}/starts", self.home))
            .unwrap_or_default()
            .lines()
            .count()
    }
}

const TRICKY: &str = "it's \"quoted\"  two  spaces\nnext line \\ back $HOME";

impl AgentHost for Local {
    fn id(&self) -> String {
        "local".to_string()
    }

    fn name(&self) -> String {
        "this computer".to_string()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn exec(&self, command: &str, _timeout_millis: i64) -> Result<Vec<u8>> {
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(command)
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("SHELL", &self.shell)
            .current_dir(&self.home)
            .output()
            .map_err(|error| AgentError::io(error.to_string()))?;
        Ok(output.stdout)
    }

    fn with_files(&self, _block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        Err(AgentError::other("no files here"))
    }
}

#[test]
fn a_login_shell_that_greets_first_still_gives_its_environment() {
    let home = TempDir::new("xf-login-env");
    let local = Arc::new(Local::with_stand_in(&home, true));
    let wrapped = LoginEnvHost::new(local.clone());
    let shows = AgentShell::login(&[
        r#"printf '%s|%s|%s|' "$XF_PROFILE" "$XF_TRICKY" "$0"; env | grep -c BASH_FUNC"#,
    ]);
    for _ in 0..3 {
        assert_eq!(
            text(wrapped.exec(&shows, 5_000)),
            format!("read|{TRICKY}|/bin/sh|0\n")
        );
    }
    assert_eq!(local.starts(), 1);
    // The PATH the login shell gives the same script, the core's own folders
    // around the profile's.
    let path = AgentShell::login(&[r#"printf '%s' "$PATH""#]);
    let read = text(wrapped.exec(&path, 5_000));
    assert!(
        read.contains(&format!(
            "/usr/local/bin:{}/tools:/usr/bin:/bin:",
            home.text()
        )),
        "{read}"
    );
    assert!(read.ends_with(":/snap/bin"), "{read}");
    assert_eq!(
        text(local.exec(&path, 5_000)),
        format!("Welcome back\n{read}")
    );
    assert_eq!(local.starts(), 2);
}

#[test]
fn without_env_0_commands_go_to_the_login_shell() {
    let home = TempDir::new("xf-login-env");
    let local = Arc::new(Local::with_stand_in(&home, false));
    let wrapped = LoginEnvHost::new(local.clone());
    let command = AgentShell::login(&[r#"printf '%s\n' "$XF_PROFILE""#]);
    assert_eq!(text(wrapped.exec(&command, 5_000)), "Welcome back\nread\n");
    assert_eq!(text(wrapped.exec(&command, 5_000)), "Welcome back\nread\n");
    // The read, then a login shell for each command; no read again.
    assert_eq!(local.starts(), 3);
}
