//! `/resume` from a client: what counts as one, the folder's sessions it
//! offers, and going back to one in the agent's own terminal. The logs are
//! real files read through a real shell; Herdr and the agent are played here.

mod temp_dir;

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use muxview_core::*;
use temp_dir::TempDir;

const BEANS: &str = "5d0c9a11-7e2b-4c3d-9f10-a1b2c3d4e5f6";
const PEAS: &str = "6e1d0b22-8f3c-4d4e-8a21-b2c3d4e5f607";
const TULIPS: &str = "7f2e1c33-904d-4e5f-9b32-c3d4e5f60718";
const KITCHEN: &str = "803f2d44-a15e-4f60-8c43-d4e5f6071829";

#[test]
fn what_goes_back_to_a_session() {
    let asked = |text: &str, kind| AgentResume::asked(text, kind);
    let words = |words: &str| {
        Some(AgentResumeAsked {
            session: None,
            words: words.into(),
        })
    };
    for kind in AgentKind::ALL {
        assert_eq!(words(""), asked(" /resume ", kind));
        assert_eq!(words("the beans"), asked("/resume  the beans", kind));
        let whole = asked(&format!("/resume {}", BEANS.to_uppercase()), kind);
        assert_eq!(Some(BEANS.to_string()), whole.and_then(|it| it.session));
        for text in ["resume", "/resumed", "/new", "Try /resume", "/resume\nnow"] {
            assert_eq!(None, asked(text, kind), "{text}");
        }
    }
    assert_eq!(words(""), asked("/continue", AgentKind::Claude));
    assert_eq!(None, asked("/continue", AgentKind::Codex));
}

#[test]
fn a_process_that_names_the_session_it_was_taken_from_is_passed_over() {
    let clock = ProcessSessionClock::new();
    let agent = agent();
    let passed = |said: &str| clock.passed("garden", &agent.id(), said);
    clock.pass("garden", &agent, Some(BEANS), TULIPS);
    assert_eq!(Some(TULIPS.to_string()), passed(BEANS));
    assert_eq!(None, clock.passed("yard", &agent.id(), BEANS));
    // Herdr leaves a pane out of a list now and then.
    assert_eq!(vec![agent.clone()], clock.forget("garden", &[]));
    assert!(
        clock
            .forget("garden", std::slice::from_ref(&agent))
            .is_empty()
    );
    assert_eq!(1, clock.forget("garden", &[]).len());
    assert_eq!(Some(TULIPS.to_string()), passed(BEANS));
    assert!(clock.forget("garden", &[]).is_empty());
    assert_eq!(None, passed(BEANS));
    // Its own /new after that is followed, and its word holds from then on.
    clock.pass("garden", &agent, Some(BEANS), TULIPS);
    assert_eq!(None, passed(PEAS));
    assert_eq!(None, passed(BEANS));
}

/// The question whether a process holds a session open, asked by the shells
/// people sign in with: zsh reads `$i[…]` as a subscript.
#[test]
fn a_child_of_the_named_process_holds_the_session_open() {
    let home = TempDir::new("muxview-holds");
    let locks = home.path().join("thread-writer-locks");
    std::fs::create_dir_all(&locks).expect("a folder");
    let lock = locks.join(format!("{PEAS}.lock"));
    std::fs::write(&lock, "").expect("a lock");
    // The launcher npm installs runs the agent as its child.
    let mut launcher = Command::new("/bin/sh")
        .args([
            "-c",
            "sleep 30 3<\"$1\" & echo up; read -r _; kill $!",
            "sh",
        ])
        .arg(&lock)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("a process");
    let mut up = [0; 3];
    let out = launcher.stdout.as_mut().expect("its words");
    out.read_exact(&mut up).expect("its word");
    let mut agent = HerdrAgent::new("t1").in_session(HerdrCore::SESSION);
    agent.agent = Some("codex".into());
    agent.process_id = i32::try_from(launcher.id()).ok();
    let shells: Vec<&str> = ["/bin/sh", "/bin/bash", "/bin/zsh"]
        .into_iter()
        .filter(|shell| std::path::Path::new(shell).exists())
        .collect();
    let said = |shell: &str, id: &str| {
        let command = AgentProcessSession::has_command(&agent, id).expect("a command");
        let output = Command::new("/bin/sh")
            .args(["-c", &command])
            .env("SHELL", shell)
            .output();
        let output = String::from_utf8_lossy(&output.expect("a shell").stdout).into_owned();
        assert!(
            output.contains(AgentProcessSession::DONE_MARKER),
            "{shell}: {output}"
        );
        output.contains(AgentProcessSession::HAS_MARKER)
    };
    let found: Vec<bool> = shells.iter().map(|shell| said(shell, PEAS)).collect();
    let other: Vec<bool> = shells.iter().map(|shell| said(shell, BEANS)).collect();
    drop(launcher.stdin.take());
    let _ = launcher.wait();
    assert!(found.iter().all(|found| *found), "{shells:?} {found:?}");
    assert!(other.iter().all(|other| !other), "{shells:?} {other:?}");
}

/// Herdr on this computer, with an agent in each of two terminals.
struct Desk {
    kind: AgentKind,
    home: TempDir,
    /// Terminal, the session it runs, and what Herdr says it does.
    agents: Mutex<Vec<(&'static str, String, &'static str)>>,
    typed: Mutex<Vec<String>>,
}

impl AgentHost for Desk {
    fn id(&self) -> String {
        self.home.text().into()
    }

    fn name(&self) -> String {
        "garden".into()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, _timeout_millis: i64) -> Result<Vec<u8>> {
        let mut agents = self.agents.lock().expect("the agents");
        if command.contains("process-info") && self.kind == AgentKind::Codex {
            let has = agents
                .iter()
                .any(|(_, session, _)| command.contains(session.as_str()));
            return Ok(if has {
                b"xf-has\nxf-done\n".to_vec()
            } else {
                b"xf-done\n".to_vec()
            });
        }
        if command.contains("process-info") {
            let records = agents.iter().map(|(pane, session, _)| {
                format!(
                    r#"xf-rec default/{pane} {{"pid":1,"sessionId":"{session}","kind":"interactive"}}"#
                ) + "\n"
            });
            return Ok((records.collect::<String>() + "xf-done\n").into_bytes());
        }
        if command.contains("/resume ") {
            self.typed.lock().expect("the keys").push(command.into());
            for id in [PEAS, TULIPS] {
                if command.contains(id) {
                    agents[0].1 = id.into();
                }
            }
            return Ok(br#"{"id":"cli:agent:prompt","result":{"type":"ok"}}"#.to_vec());
        }
        if command.contains("agent list") {
            let rows = agents.iter().map(|(pane, session, status)| {
                format!(
                    r#"{{"agent":"{}","agent_session":{{"value":"{session}"}},"agent_status":"{status}","pane_id":"{pane}","cwd":"/home/sam/garden"}}"#,
                    self.kind.raw_value()
                )
            });
            let rows = rows.collect::<Vec<_>>().join(",");
            return Ok(format!(
                "xf-session default\n{{\"id\":\"cli:agent:list\",\"result\":{{\"agents\":[{rows}]}}}}\n\nxf-no-hc\nxf-done\n"
            )
            .into_bytes());
        }
        if command.contains("--source") {
            let rule = "─".repeat(40);
            if self.kind == AgentKind::Codex {
                let hint = "\u{1B}[2mAsk Codex to do anything\u{1B}[0m";
                return Ok(
                    format!("{rule}\n› {hint}\n{rule}\n  GPT-6-Luna high · ~ · Beans").into_bytes(),
                );
            }
            return Ok(format!("{rule}\n❯ \n{rule}\n  ⏸ manual mode on").into_bytes());
        }
        if command.contains("herdr") {
            return Ok(br#"{"id":"cli","result":{"type":"ok"}}"#.to_vec());
        }
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(command)
            .env("HOME", self.home.text())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|error| AgentError::io(error.to_string()))?;
        Ok(output.stdout)
    }

    fn with_files(&self, _block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        Err(AgentError::other("no files here"))
    }
}

/// The garden's beans, peas and tulips, and a session of another folder; the
/// beans run in `w1:p1`, which does `status`, and `second` in `w1:p2`.
fn garden(status: &'static str, second: &str) -> (Arc<Desk>, AgentConversation) {
    let home = TempDir::new("muxview-resume");
    for (folder, id, text, age) in [
        ("garden", BEANS, "Plant the beans", 10),
        ("garden", PEAS, "Sow the peas", 20),
        ("garden", TULIPS, "How deep do tulip bulbs go?", 30),
        ("kitchen", KITCHEN, "Scrub the pans", 5),
    ] {
        let logs = home
            .path()
            .join(format!(".claude/projects/-home-sam-{folder}"));
        std::fs::create_dir_all(&logs).expect("the logs' folder");
        let log = logs.join(format!("{id}.jsonl"));
        let line = format!(
            r#"{{"type":"user","cwd":"/home/sam/{folder}","sessionId":"{id}","message":{{"role":"user","content":"{text}"}}}}"#
        );
        let last = format!(r#"{{"type":"last-prompt","lastPrompt":"{text}","sessionId":"{id}"}}"#);
        std::fs::write(&log, format!("{line}\n{last}\n")).expect("a log");
        aged(&log, age);
    }
    let path = format!("{}/.claude", home.text());
    let desk = Arc::new(Desk {
        kind: AgentKind::Claude,
        home,
        agents: Mutex::new(vec![
            ("w1:p1", BEANS.into(), status),
            ("w1:p2", second.into(), "idle"),
        ]),
        typed: Mutex::new(Vec::new()),
    });
    let remote = AgentRemote::new(desk.clone());
    let conversation = AgentConversation::new(
        Arc::new(AgentHostMemory::new(remote.clone())),
        remote,
        true,
        AgentHome {
            kind: AgentKind::Claude,
            path,
            binary_installed: true,
        },
        AgentConversationTarget::Session(BEANS.into()),
    );
    look(&conversation);
    (desk, conversation)
}

fn look(conversation: &AgentConversation) -> AgentConversationLook {
    conversation
        .look(None::<fn() -> Result<AgentLiveState>>)
        .expect("a look")
}

fn agent() -> HerdrAgent {
    let mut agent = HerdrAgent::new("w1:p1").in_session("default");
    agent.agent = Some("claude".into());
    agent
}

fn ids(found: &AgentResumable) -> Vec<&str> {
    found.sessions.iter().map(|it| it.id.as_str()).collect()
}

#[test]
fn the_folders_other_sessions_are_offered_newest_first() {
    let (_desk, conversation) = garden("idle", TULIPS);
    let all = conversation.resumable("", 50).expect("the sessions");
    assert_eq!([PEAS, TULIPS], ids(&all)[..]);
    assert!(!all.more);
    // One of them runs in the other terminal.
    let running: Vec<_> = all.running.keys().map(String::as_str).collect();
    assert_eq!([TULIPS], running[..]);
    let first = conversation.resumable("", 1).expect("the sessions");
    assert_eq!(([PEAS].as_slice(), true), (&ids(&first)[..], first.more));
    let found = conversation.resumable("TULIP", 50).expect("the sessions");
    assert_eq!([TULIPS], ids(&found)[..]);
    let none = conversation.resumable("pans", 50).expect("the sessions");
    assert!(none.sessions.is_empty());
}

/// Asked for as the first message, before the first look and its first log.
#[test]
fn a_session_just_started_offers_its_folders_sessions() {
    const NEW: &str = "914a3e55-b26f-4071-9d54-e5f60718293a";
    let (desk, _) = garden("idle", KITCHEN);
    desk.agents.lock().expect("the agents")[0].1 = NEW.into();
    let remote = AgentRemote::new(desk.clone());
    let conversation = AgentConversation::new(
        Arc::new(AgentHostMemory::new(remote.clone())),
        remote,
        true,
        AgentHome {
            kind: AgentKind::Claude,
            path: format!("{}/.claude", desk.home.text()),
            binary_installed: true,
        },
        AgentConversationTarget::Session(NEW.into()),
    );
    let all = conversation.resumable("", 50).expect("the sessions");
    assert_eq!([BEANS, PEAS, TULIPS], ids(&all)[..]);
}

#[test]
fn a_resting_agent_goes_back_in_its_own_terminal() {
    let (desk, conversation) = garden("idle", KITCHEN);
    let went = conversation.resume(Some(&agent()), &PEAS.to_uppercase());
    assert_eq!(Ok(AgentResumed::Here), went);
    let typed = desk.typed.lock().expect("the keys").clone();
    assert_eq!(1, typed.len());
    assert!(typed[0].contains(&format!("/resume {PEAS}")));
    assert_eq!(
        Some(AgentConversationTarget::Session(PEAS.into())),
        look(&conversation).moved_to
    );
}

#[test]
fn nothing_is_typed_where_the_session_opens_by_itself() {
    for (status, second, picked, runs) in [
        // At work: its turn goes on.
        ("working", KITCHEN, PEAS, false),
        ("blocked", KITCHEN, PEAS, false),
        // In the other terminal already.
        ("idle", PEAS, PEAS, true),
        // Of another folder.
        ("idle", TULIPS, KITCHEN, false),
    ] {
        let (desk, conversation) = garden(status, second);
        let went = conversation.resume(Some(&agent()), picked).expect("a way");
        let AgentResumed::Apart { agent } = went else {
            panic!("{status}: taken off its session");
        };
        let pane = agent.map(|agent| agent.pane_id);
        assert_eq!(runs.then(|| "w1:p2".to_string()), pane, "{status}");
        assert!(desk.typed.lock().expect("the keys").is_empty(), "{status}");
        assert!(!conversation.moving());
    }
}

#[test]
fn a_session_nobody_has_is_refused() {
    let (desk, conversation) = garden("idle", KITCHEN);
    let gone = "00000000-1111-4222-8333-444444444444";
    let error = conversation.resume(Some(&agent()), gone).expect_err("none");
    assert_eq!(Some(HerdrError::NO_SESSION), error.herdr_code());
    assert!(desk.typed.lock().expect("the keys").is_empty());
}

/// Agents Claude Code left running end with the session that began them.
#[test]
fn an_agent_that_waits_for_its_own_agents_is_left_alone() {
    let (desk, conversation) = garden("idle", KITCHEN);
    append(
        &desk,
        BEANS,
        r#"{"type":"system","subtype":"turn_duration","durationMs":900,"pendingWorkflowCount":1}"#,
    );
    look(&conversation);
    let went = conversation.resume(Some(&agent()), PEAS);
    assert_eq!(Ok(AgentResumed::Apart { agent: None }), went);
    assert!(desk.typed.lock().expect("the keys").is_empty());
}

/// The beans were cleared into the peas, and then taken up again: the peas'
/// log is the newer one and names the beans as where it came from, until the
/// next message. A client that did not see it still shows the beans running.
#[test]
fn the_session_before_a_clear_still_runs_once_taken_up_again() {
    let (desk, conversation) = garden("idle", KITCHEN);
    let peas = desk.log(PEAS);
    let text = std::fs::read_to_string(&peas).expect("the log");
    let from =
        format!(r#"{{"type":"derived-from","sessionId":"{PEAS}","id":"{BEANS}","via":"clear"}}"#);
    let clear = r#"{"type":"user","cwd":"/home/sam/garden","message":{"role":"user","content":"<command-name>/clear</command-name>"}}"#;
    let left = format!(r#"{{"type":"cost-state","sessionId":"{PEAS}","costState":{{}}}}"#);
    std::fs::write(&peas, format!("{from}\n{clear}\n{text}{left}\n")).expect("the log");
    let AgentLiveState::Running { agents } = conversation_state(&desk) else {
        panic!("nothing runs");
    };
    let memory = AgentHostMemory::new(AgentRemote::new(desk.clone()));
    let home = AgentHome {
        kind: AgentKind::Claude,
        path: format!("{}/.claude", desk.home.text()),
        binary_installed: true,
    };
    let running = memory.by_session(AgentKind::Claude, &agents, Some(&home), true);
    let pane = running.get(BEANS).map(|agent| agent.pane_id.as_str());
    assert_eq!(Some("w1:p1"), pane, "{running:?}");
    drop(conversation);
}

fn conversation_state(desk: &Arc<Desk>) -> AgentLiveState {
    AgentRemote::new(desk.clone())
        .live_state()
        .expect("the agents")
}

/// Makes `log` one last written `minutes` ago.
fn aged(log: &std::path::Path, minutes: u64) {
    let time = std::time::SystemTime::now() - std::time::Duration::from_secs(minutes * 60);
    let file = std::fs::File::options().append(true).open(log);
    file.and_then(|file| file.set_modified(time))
        .expect("its time");
}

fn append(desk: &Desk, id: &str, line: &str) {
    let file = std::fs::File::options().append(true).open(desk.log(id));
    writeln!(file.expect("a log"), "{line}").expect("a line");
}

impl Desk {
    fn log(&self, id: &str) -> std::path::PathBuf {
        let logs = self.home.path().join(".claude/projects/-home-sam-garden");
        logs.join(format!("{id}.jsonl"))
    }
}

/// Codex writes no log for the session its `/new` began until the first
/// message, and Herdr goes on naming the one before: `/resume` takes that one
/// up again in the same terminal.
#[test]
fn codex_goes_back_to_the_session_its_new_left() {
    let home = TempDir::new("muxview-resume");
    let logs = home.path().join(".codex/sessions/2026/12/03");
    std::fs::create_dir_all(&logs).expect("the logs' folder");
    for (id, text) in [(BEANS, "Plant the beans"), (PEAS, "Sow the peas")] {
        let meta = format!(
            r#"{{"timestamp":"2026-12-03T10:00:00.000Z","type":"session_meta","payload":{{"id":"{id}","cwd":"/home/sam/garden"}}}}"#
        );
        let typed = format!(
            r#"{{"timestamp":"2026-12-03T10:00:01.000Z","type":"event_msg","payload":{{"type":"user_message","message":"{text}"}}}}"#
        );
        let log = logs.join(format!("rollout-2026-12-03T10-00-00-{id}.jsonl"));
        std::fs::write(&log, format!("{meta}\n{typed}\n")).expect("a log");
        aged(&log, 10);
    }
    let path = format!("{}/.codex", home.text());
    let desk = Arc::new(Desk {
        kind: AgentKind::Codex,
        home,
        agents: Mutex::new(vec![("w1:p1", BEANS.into(), "idle")]),
        typed: Mutex::new(Vec::new()),
    });
    let mut own = agent();
    own.agent = Some("codex".into());
    let remote = AgentRemote::new(desk.clone());
    let memory = Arc::new(AgentHostMemory::new(remote.clone()));
    memory.await_new(&own.id(), Some(BEANS), time::now_millis());
    let conversation = AgentConversation::new(
        memory.clone(),
        remote,
        true,
        AgentHome {
            kind: AgentKind::Codex,
            path,
            binary_installed: true,
        },
        AgentConversationTarget::Terminal(own.id()),
    );
    look(&conversation);
    let all = conversation.resumable("", 50).expect("the sessions");
    assert!(ids(&all).contains(&BEANS), "{all:?}");
    assert!(all.running.is_empty(), "{:?}", all.running);
    assert_eq!(
        Ok(AgentResumed::Here),
        conversation.resume(Some(&own), BEANS)
    );
    assert_eq!(1, desk.typed.lock().expect("the keys").len());
    // What its /new left is known to run there again.
    assert_eq!(None, memory.awaiting(&own.id()));
}
