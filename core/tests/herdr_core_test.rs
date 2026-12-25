//! herdr-core (`hc` 0.1.23) as XFiles reads it,
//! from what it printed on the agent fixture
//! (`XFILES_AGENT_FIXTURE_MUX=core`).

mod temp_dir;

use muxview_core::prelude::*;
use std::process::Command;
use temp_dir::TempDir;

/// `hc ls --json`: a summary only.
const LIST: &str = r#"{"hidden_finished":0,"terminals":[{"address":"t1","agent":"claude-code","cwd":"/home/xfiles/code","name":"desk-93c993b8","state":"live","status":"idle","turn":0},{"address":"t5","agent":"bash","cwd":"/home/xfiles/code","name":"shonly","state":"live","turn":0}]}"#;

/// `hc get --json t1`: Claude Code started at the desk with `hc run`.
const DESK: &str = r#"{"address":"t1","argv":["claude","--session-id","93c993b8-e00f-49b6-bb8f-1bafe54c10c3"],"cols":200,"created_ms":1796227877835,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":null,"finished_ms":null,"foreground":{"argv":["/bin/bash","/usr/local/bin/claude","--session-id","93c993b8-e00f-49b6-bb8f-1bafe54c10c3"],"cwd":"/home/xfiles/code","name":"claude","pid":457},"identity":"ghostty 1.3.2-dev","keep":false,"labels":{},"name":"desk-93c993b8","notify":true,"parent":null,"pid":457,"reason":null,"reported":true,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"live","status":{"app":"claude-code","state":"idle"},"status_ms":1796227877850,"template":null,"title":"","turn":0}"#;

/// A shell XFiles opened, the agent not (or no longer) in it.
const SHELL: &str = r#"{"address":"t5","argv":["/bin/bash"],"cols":200,"created_ms":1796228073778,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":null,"finished_ms":null,"foreground":{"argv":["/bin/bash"],"cwd":"/home/xfiles/code","name":"bash","pid":1037},"identity":"ghostty 1.3.2-dev","keep":false,"labels":{"herdr.space":"xfiles","herdr.tab":"shonly"},"name":"shonly","notify":true,"parent":null,"pid":1037,"reason":null,"reported":false,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"live","status":null,"status_ms":null,"template":null,"title":"","turn":0}"#;

const FINISHED: &str = r#"{"address":"t6","argv":["true"],"cols":200,"created_ms":1796228074793,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":0,"finished_ms":1796228074795,"identity":"ghostty 1.3.2-dev","keep":false,"labels":{},"name":"gone","notify":true,"parent":null,"pid":1044,"reason":"exited","reported":false,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"finished","status":null,"status_ms":null,"template":null,"title":"","turn":0}"#;

/// The `HerdrError` a call failed with.
fn herdr_error<T: std::fmt::Debug>(result: Result<T>) -> HerdrError {
    match result {
        Err(AgentError::Herdr(error)) => error,
        other => panic!("expected a HerdrError, got {other:?}"),
    }
}

/// The ids of the agents a live look found; fails unless it found some.
fn running_ids(output: &str) -> Vec<String> {
    match HerdrReply::live_across_sessions(output) {
        Ok(AgentLiveState::Running { agents }) => agents.iter().map(HerdrAgent::id).collect(),
        other => panic!("expected running agents, got {other:?}"),
    }
}

fn agent(pane_id: &str, session: &str) -> HerdrAgent {
    HerdrAgent {
        agent: Some("claude".to_string()),
        session: Some(session.to_string()),
        ..HerdrAgent::new(pane_id)
    }
}

/// Where `HerdrCore::SOCKET` finds the socket, as a POSIX shell runs it with
/// nothing in its environment but `home`, a plain PATH and `env`.
fn socket(home: &TempDir, env: &[(&str, &str)]) -> String {
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("{}; printf '%s' \"$hs\"", HerdrCore::SOCKET))
        .env_clear()
        .env("HOME", home.text())
        .env("PATH", "/usr/bin:/bin")
        .envs(env.iter().copied())
        .output()
        .expect("a shell");
    String::from_utf8(output.stdout).expect("UTF-8")
}

#[test]
fn the_socket_is_where_hc_looks() {
    // HC_SOCKET, else `socket` at the top of config.toml, else the runtime
    // folder (herdr-core's paths.rs), as a POSIX shell finds it.
    let home = TempDir::new("xf-hc");
    let config = home.path().join(".config/herdr-core/config.toml");
    std::fs::create_dir_all(config.parent().expect("a folder")).unwrap();
    // With nothing set, the runtime folder is /run/user/<uid> where the host
    // has one (most Linux machines), else the state folder (macOS,
    // containers).
    let uid = Command::new("id").arg("-u").output().expect("id").stdout;
    let uid = String::from_utf8_lossy(&uid).trim().to_string();
    let fallback = if std::path::Path::new(&format!("/run/user/{uid}")).is_dir() {
        format!("/run/user/{uid}/herdr-core/default.sock")
    } else {
        format!(
            "{}/.local/state/herdr-core/default/default.sock",
            home.text()
        )
    };
    assert_eq!(fallback, socket(&home, &[]));
    std::fs::write(
        &config,
        "notes = false\n  socket = '/tmp/my core.sock'   # mine\n",
    )
    .unwrap();
    assert_eq!("/tmp/my core.sock", socket(&home, &[]));
    std::fs::write(&config, "socket = \"/tmp/a.sock\"\n").unwrap();
    assert_eq!("/tmp/a.sock", socket(&home, &[]));
    assert_eq!(
        "/tmp/env.sock",
        socket(&home, &[("HC_SOCKET", "/tmp/env.sock")]),
        "HC_SOCKET wins"
    );
    let elsewhere = format!("{}/elsewhere", home.text());
    assert_eq!(
        "/run/user/1000/herdr-core/work.sock",
        socket(
            &home,
            &[
                ("XDG_CONFIG_HOME", &elsewhere),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
                ("HC_SESSION", "work"),
            ]
        )
    );
    std::fs::write(&config, "[machines]\nsocket = \"/tmp/table.sock\"\n").unwrap();
    assert_eq!(
        fallback,
        socket(&home, &[]),
        "only a top-level socket counts"
    );
    std::fs::write(&config, "sockets = \"/tmp/other.sock\"\nsocket = \"\"\n").unwrap();
    assert_eq!(fallback, socket(&home, &[]));
}

#[test]
fn agents_from_the_list_and_each_record() {
    let agents = HerdrCore::agents(&[LIST, DESK, SHELL, ""].join("\n")).unwrap();
    assert_eq!(1, agents.len(), "a bare shell runs no agent");
    let desk = &agents[0];
    assert_eq!("t1", desk.pane_id);
    assert_eq!("@hc/t1", desk.id());
    assert!(desk.is_core());
    assert_eq!(Some(AgentKind::Claude), desk.kind());
    assert_eq!(HerdrAgentStatus::Idle, desk.status);
    assert_eq!(Some(457), desk.process_id);
    assert_eq!(Some("/home/xfiles/code"), desk.cwd.as_deref());
    assert_eq!(Some("desk-93c993b8"), desk.name.as_deref());
    assert_eq!(
        None, desk.session_id,
        "core keeps no sessions; the process says (AgentProcessSession)"
    );

    // Another `hc` is not core.
    herdr_error(HerdrCore::agents("hc: command not found"));
    herdr_error(HerdrCore::agents(
        r#"{"error":{"kind":"unavailable","message":"cannot start core"}}"#,
    ));
}

/// The part of reading agents from the list and each record that needs
/// `AgentIdleTabs`.
#[test]
fn agents_from_the_list_are_no_tabs_of_ours() {
    let agents = HerdrCore::agents(&[LIST, DESK, SHELL, ""].join("\n")).unwrap();
    assert!(!AgentIdleTabs::is_own(&agents[0]));
}

#[test]
fn which_agent_a_terminal_runs() {
    fn foreground(name: &str, argv: &[&str]) -> JsonObject {
        IndexMap::from([
            ("name".to_string(), Json::String(name.to_string())),
            (
                "argv".to_string(),
                Json::Array(
                    argv.iter()
                        .map(|word| Json::String(word.to_string()))
                        .collect(),
                ),
            ),
        ])
    }
    assert_eq!(Some(AgentKind::Codex), HerdrCore::kind(Some("codex"), None));
    assert_eq!(
        Some(AgentKind::Grok),
        HerdrCore::kind(Some("Grok Build"), None)
    );
    assert_eq!(
        Some(AgentKind::Agy),
        HerdrCore::kind(Some("antigravity-cli"), None)
    );
    // Before it reports: by the program in front, a Node launcher too.
    assert_eq!(
        Some(AgentKind::Claude),
        HerdrCore::kind(
            None,
            Some(&foreground(
                "node",
                &["node", "/usr/lib/node_modules/.bin/claude"]
            ))
        )
    );
    assert_eq!(
        Some(AgentKind::Agy),
        HerdrCore::kind(None, Some(&foreground("agy", &["agy"])))
    );
    assert_eq!(
        None,
        HerdrCore::kind(None, Some(&foreground("bash", &["/bin/bash"])))
    );
    assert_eq!(HerdrAgentStatus::Idle, HerdrCore::status(Some("error")));
    assert_eq!(
        HerdrAgentStatus::Blocked,
        HerdrCore::status(Some("blocked"))
    );
    assert_eq!(HerdrAgentStatus::Unknown, HerdrCore::status(None));
}

#[test]
fn terminal_states() {
    let shell = HerdrCore::terminal_state(SHELL).unwrap();
    assert!(shell.shell_only);
    assert!(!shell.finished);
    let gone = HerdrCore::terminal_state(FINISHED).unwrap();
    assert!(gone.finished);
    assert!(!gone.shell_only);
    assert_eq!(None, HerdrCore::agent(FINISHED).unwrap());
    assert!(!HerdrCore::terminal_state(DESK).unwrap().shell_only);
    let error = herdr_error(HerdrCore::check(
        r#"{"error":{"kind":"blocked","message":"t1 is blocked (permission)"}}"#,
    ));
    assert_eq!(HerdrError::AGENT_BLOCKED, error.code);
}

/// Claude Code names a permission or a question it waits at, also one behind a
/// panel, and of the panel itself says only that a dialog is open.
#[test]
fn a_blocked_agent_may_name_its_question() {
    let names = |status: &str| {
        let reply = format!(
            r#"{{"address":"t1","state":"live","status":{{"app":"claude-code",{status}}}}}"#
        );
        TerminalRuntime::Core.names_question(&reply)
    };
    let asked = r#""kind":"permission","msg":"approve Bash: rm -rf build""#;
    assert!(names(&format!(r#""state":"blocked",{asked}"#)));
    assert!(names(
        r#""state":"blocked","kind":"question","msg":"answer: Which?""#
    ));
    assert!(!names(r#""state":"blocked","msg":"dialog open""#));
    assert!(!names(&format!(r#""state":"working",{asked}"#)));
    assert!(!TerminalRuntime::Core.names_question(FINISHED));
    assert!(!TerminalRuntime::Core.names_question("garbage"));
}

/// One look at the server: Herdr's sessions and core's terminals together;
/// not installed only where neither is.
#[test]
fn live_state_across_herdr_and_core() {
    let tui = r#"{"id":"cli:agent:list","result":{"agents":[{"pane_id":"w1:p1","agent":"codex","agent_status":"working","cwd":"/home/xfiles/code"}]}}"#;
    let both = [
        "xf-session default",
        tui,
        "",
        "xf-core",
        LIST,
        DESK,
        SHELL,
        "",
        "xf-done",
    ]
    .join("\n");
    assert_eq!(vec!["default/w1:p1", "@hc/t1"], running_ids(&both));

    let core_only = ["xf-no-herdr", "xf-core", LIST, DESK, "", "xf-done"].join("\n");
    assert_eq!(vec!["@hc/t1"], running_ids(&core_only));

    assert_eq!(
        AgentLiveState::NotInstalled,
        HerdrReply::live_across_sessions("xf-no-herdr\nxf-no-hc\nxf-done").unwrap()
    );
    assert_eq!(
        AgentLiveState::NotRunning,
        HerdrReply::live_across_sessions("xf-no-herdr\nxf-core-stopped\nxf-done").unwrap()
    );
    // An older script stopped at a missing Herdr.
    assert_eq!(
        AgentLiveState::NotInstalled,
        HerdrReply::live_across_sessions("xf-no-herdr").unwrap()
    );
    // A reply that is not herdr-core's counts as no core.
    assert_eq!(
        AgentLiveState::NotInstalled,
        HerdrReply::live_across_sessions("xf-no-herdr\nxf-core\nusage: hc [-x]\n\nxf-done")
            .unwrap()
    );
}

#[test]
fn scripts_reach_core_terminals() {
    let core = agent("t1", HerdrCore::SESSION);
    let pane = agent("w1:p1", "default");
    let bottoms = HerdrCLI::screen_bottoms(&[core.clone(), pane], 24, true);
    assert!(
        bottoms.contains(r#""$hc" read '\''t1'\'' </dev/null 2>&1 | tail -n 24"#),
        "{bottoms}"
    );
    assert!(
        bottoms.contains("w1:p1") && bottoms.contains("ansi"),
        "a TUI pane as before: {bottoms}"
    );
    assert!(HerdrReply::screen_bottoms("xf-screen @hc/t1\n❯ \nxf-done").contains_key("@hc/t1"));

    let closing = HerdrCLI::close_panes(std::slice::from_ref(&core));
    assert!(closing.contains("kill --json"), "{closing}");
    assert!(closing.contains("rm --json"), "{closing}");
    assert!(
        !closing.contains("command -v herdr >"),
        "no Herdr needed: {closing}"
    );
    assert!(
        closing.contains("command -v herdr-core"),
        "by core's full name: {closing}"
    );

    let live = HerdrCLI::live_across_sessions(true, true);
    assert!(live.contains("get --json"), "{live}");
    assert!(
        live.contains("herdr-core/$hn.sock"),
        "core is asked only where it runs: {live}"
    );

    let open = HerdrCore::open_shell("xf-abc", "/home/xfiles/code");
    for word in [
        "--bg",
        "--keep",
        "--no-parent",
        "--no-notify",
        "herdr.space=xfiles",
        "herdr.tab=xf-abc",
    ] {
        assert!(open.contains(word), "{word}");
    }
    // The command bare, as Herdr types it into a pane.
    assert_eq!(
        r#"claude '--resume' 'abc' 'it'\''s done'"#,
        HerdrCore::command_line(
            AgentKind::Claude,
            &[
                "--resume".to_string(),
                "abc".to_string(),
                "it's done".to_string()
            ]
        )
    );
    for kind in AgentKind::ALL {
        assert!(
            kind.binary_name()
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-'),
            "{}",
            kind.binary_name()
        );
    }
}

/// Core reads its screens without colours: an empty box's hint is known by
/// its words.
#[test]
fn plain_screens_know_each_agents_hint() {
    let rule = "─".repeat(72);
    let claude = format!("{rule}\n❯ Try \"how does <filepath> work?\"\n{rule}\n  ? for shortcuts");
    assert_eq!(
        Some(true),
        AgentScreens::input_box(AgentKind::Claude, &claude, true).map(|input| input.is_empty())
    );
    assert_eq!(
        Some(false),
        AgentScreens::input_box(AgentKind::Claude, &claude, false).map(|input| input.is_empty()),
        "with colours, only dim text is a hint"
    );
    assert!(AgentScreens::is_hint(
        AgentKind::Codex,
        "Ask Codex to do anything"
    ));
    assert!(AgentScreens::is_hint(
        AgentKind::Agy,
        "Auto mode: edits & safe commands auto-approved (shift+tab to cycle)"
    ));
    assert!(!AgentScreens::is_hint(AgentKind::Claude, "fix the build"));
    assert!(!AgentScreens::is_hint(AgentKind::Grok, "anything"));
}

#[test]
fn core_sessions_are_remembered_for_their_process() {
    let memory = CoreSessionMemory::new();
    let started = agent("t3", HerdrCore::SESSION);
    memory.remember("loc", &started, "s1");
    let running = HerdrAgent {
        process_id: Some(41),
        ..started.clone()
    };
    assert_eq!(
        Some("s1".to_string()),
        memory.session("loc", &running),
        "found before core named the process"
    );
    let again = HerdrAgent {
        process_id: Some(77),
        ..started.clone()
    };
    assert_eq!(
        None,
        memory.session("loc", &again),
        "a new process in the terminal starts over"
    );
    memory.forget("loc", &[]);
    assert_eq!(None, memory.session("loc", &running));
}
