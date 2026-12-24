//! A conversation followed live, as every client follows one: the log read
//! from the end, the messages on their way, the line taken back after a
//! Stop, and where a `/new` sends the conversation. The log is a real file
//! read through a real shell, as on a server without Herdr.

mod temp_dir;

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use muxview_core::*;
use temp_dir::TempDir;

const SESSION: &str = "5d0c9a11-7e2b-4c3d-9f10-a1b2c3d4e5f6";

/// This computer as a server without Herdr: commands run in `sh` with the
/// test's folder as the home.
struct LocalShell {
    home: String,
}

impl AgentHost for LocalShell {
    fn id(&self) -> String {
        self.home.clone()
    }

    fn name(&self) -> String {
        "garden".into()
    }

    fn uses_herdr(&self) -> bool {
        false
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, _timeout_millis: i64) -> Result<Vec<u8>> {
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(command)
            .env("HOME", &self.home)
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

struct Garden {
    dir: TempDir,
    log: std::path::PathBuf,
    conversation: Arc<AgentConversation>,
}

impl Garden {
    fn new(lines: &[&str]) -> Garden {
        let dir = TempDir::new("muxview-conversation");
        let projects = dir.path().join(".claude/projects/-home-sam-garden");
        std::fs::create_dir_all(&projects).expect("projects folder");
        let log = projects.join(format!("{SESSION}.jsonl"));
        std::fs::write(&log, "").expect("log");
        let host = Arc::new(LocalShell {
            home: dir.text().to_string(),
        });
        let remote = AgentRemote::new(host);
        let home = AgentHome {
            kind: AgentKind::Claude,
            path: format!("{}/.claude", dir.text()),
            binary_installed: true,
        };
        let conversation = Arc::new(AgentConversation::new(
            Arc::new(AgentHostMemory::new(remote.clone())),
            remote,
            false,
            home,
            AgentConversationTarget::Session(SESSION.into()),
        ));
        let garden = Garden {
            dir,
            log,
            conversation,
        };
        garden.write(lines);
        garden
    }

    /// The same garden on a server where Herdr keeps sessions running; each
    /// look is given Herdr's answer.
    fn with_herdr(lines: &[&str]) -> Garden {
        let garden = Garden::new(&[]);
        let host = Arc::new(LocalShell {
            home: garden.dir.text().to_string(),
        });
        let remote = AgentRemote::new(host);
        let home = AgentHome {
            kind: AgentKind::Claude,
            path: format!("{}/.claude", garden.dir.text()),
            binary_installed: true,
        };
        let conversation = Arc::new(AgentConversation::new(
            Arc::new(AgentHostMemory::new(remote.clone())),
            remote,
            true,
            home,
            AgentConversationTarget::Session(SESSION.into()),
        ));
        let garden = Garden {
            conversation,
            ..garden
        };
        garden.write(lines);
        garden
    }

    /// A terminal started from a client on a server where Herdr keeps
    /// sessions running, before Herdr names its session.
    fn terminal(pane: &str) -> Garden {
        let garden = Garden::new(&[]);
        let host = Arc::new(LocalShell {
            home: garden.dir.text().to_string(),
        });
        let remote = AgentRemote::new(host);
        let home = AgentHome {
            kind: AgentKind::Claude,
            path: format!("{}/.claude", garden.dir.text()),
            binary_installed: true,
        };
        let conversation = Arc::new(AgentConversation::new(
            Arc::new(AgentHostMemory::new(remote.clone())),
            remote,
            true,
            home,
            AgentConversationTarget::Terminal(pane.into()),
        ));
        Garden {
            conversation,
            ..garden
        }
    }

    /// The garden's session on `host`, where Herdr keeps it running.
    fn on(&self, host: Arc<ScreenShell>) -> AgentConversation {
        let remote = AgentRemote::new(host);
        AgentConversation::new(
            Arc::new(AgentHostMemory::new(remote.clone())),
            remote,
            true,
            AgentHome {
                kind: AgentKind::Claude,
                path: format!("{}/.claude", self.dir.text()),
                binary_installed: true,
            },
            AgentConversationTarget::Session(SESSION.into()),
        )
    }

    fn look_live(&self, agents: Vec<HerdrAgent>) -> AgentConversationLook {
        self.conversation
            .look(Some(move || Ok(AgentLiveState::Running { agents })))
            .expect("a look")
    }

    fn write(&self, lines: &[&str]) {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.log)
            .expect("log");
        for line in lines {
            writeln!(file, "{line}").expect("a line");
        }
    }

    fn look(&self) -> AgentConversationLook {
        self.conversation
            .look(None::<fn() -> Result<AgentLiveState>>)
            .expect("a look")
    }

    fn texts(&self) -> Vec<String> {
        self.conversation
            .shown_entries()
            .into_iter()
            .map(|entry| entry.text)
            .collect()
    }
}

fn user(text: &str) -> String {
    format!(
        r#"{{"type":"user","cwd":"/home/sam/garden","sessionId":"{SESSION}","message":{{"role":"user","content":"{text}"}}}}"#
    )
}

fn assistant(text: &str) -> String {
    format!(
        r#"{{"type":"assistant","cwd":"/home/sam/garden","sessionId":"{SESSION}","message":{{"role":"assistant","content":[{{"type":"text","text":"{text}"}}]}}}}"#
    )
}

#[test]
fn a_look_reads_the_log_and_the_server_without_herdr() {
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted.")]);
    let found = garden.look();
    assert!(found.has_session);
    assert_eq!(Some(AgentConversationLive::Off), found.live);
    assert_eq!(["Plant the beans", "Planted."], garden.texts().as_slice());
    assert!(garden.conversation.has_rows());
    assert_eq!(AgentConversation::SLOW_LOOK, garden.conversation.pause());
    // Nothing new: the rows hold.
    let rows = garden.conversation.rows_revision();
    garden.look();
    assert_eq!(rows, garden.conversation.rows_revision());
}

#[test]
fn a_message_on_its_way_leaves_once_the_log_has_it() {
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted.")]);
    garden.look();
    let (id, revision) = garden.conversation.add("Water them", Some("n1"));
    assert_eq!(revision, garden.conversation.revision());
    assert_eq!(AgentConversation::FAST_LOOK, garden.conversation.pause());
    let shown = garden.conversation.shown();
    assert_eq!(1, shown.outbox.len());
    assert_eq!(AgentOutboxState::Sending, shown.outbox[0].0.state);
    assert_eq!(Some("n1".to_string()), shown.outbox[0].1);
    garden.conversation.sent(id);
    assert_eq!(
        AgentOutboxState::Sent,
        garden.conversation.shown().outbox[0].0.state
    );
    garden.write(&[&user("Water them")]);
    garden.look();
    assert!(garden.conversation.shown().outbox.is_empty());
    assert!(garden.conversation.revision() > revision);
    assert_eq!(
        ["Plant the beans", "Planted.", "Water them"],
        garden.texts().as_slice()
    );
}

#[test]
fn a_message_that_did_not_reach_the_agent_goes_back_to_its_box() {
    let garden = Garden::new(&[&user("Plant the beans")]);
    garden.look();
    let (id, _) = garden.conversation.add("Water them", None);
    garden.conversation.unsent(id);
    assert!(garden.conversation.shown().outbox.is_empty());
    assert!(!garden.conversation.waiting());
}

#[test]
fn the_line_taken_back_after_a_stop_stays_out_until_the_log_moves_on() {
    let garden = Garden::new(&[&user("Plant the beans"), &user("Plant the peas")]);
    garden.look();
    let rows = garden.conversation.rows_revision();
    garden.conversation.took_back("Plant  the\npeas");
    assert!(garden.conversation.rows_revision() > rows);
    assert_eq!(["Plant the beans"], garden.texts().as_slice());
    // Another message comes in: the line shows again, as in the log.
    garden.write(&[&assistant("Planted.")]);
    garden.look();
    assert_eq!(
        ["Plant the beans", "Plant the peas", "Planted."],
        garden.texts().as_slice()
    );
}

#[test]
fn a_new_codex_thread_moves_the_conversation_to_its_terminal() {
    let garden = Garden::new(&[&user("Plant the beans")]);
    garden.look();
    let mut agent = HerdrAgent::new("w1:p2");
    agent.agent = Some("claude".into());
    garden
        .conversation
        .follow_fresh_thread(&agent, time::now_millis());
    assert!(garden.conversation.moving());
    let found = garden.look();
    assert_eq!(
        Some(AgentConversationTarget::Terminal(agent.id())),
        found.moved_to
    );
    // The log isn't read while the conversation moves.
    assert!(!found.has_session);
    assert_eq!(None, found.live);
}

#[test]
fn a_new_conversation_from_a_slash_command_is_looked_for_off_the_callers_thread() {
    let garden = Garden::new(&[&user("Plant the beans")]);
    garden.look();
    let agent = HerdrAgent::new("w1:p3");
    let follow = garden
        .conversation
        .follow_if_new(&agent, "/clear", time::now_millis());
    assert!(follow.is_some());
    assert!(garden.conversation.moving());
    assert!(garden.look().following);
    // Given up without running: looks go on with the conversation it has.
    drop(follow);
    assert!(!garden.conversation.moving());
    assert!(garden.look().has_session);
    // An ordinary message begins nothing.
    assert!(
        garden
            .conversation
            .follow_if_new(&agent, "Water them", time::now_millis())
            .is_none()
    );
}

#[test]
fn earlier_text_asked_for_is_answered_on_the_next_look() {
    let garden = Garden::new(&[&user("Plant the beans")]);
    garden.look();
    garden.conversation.want_earlier(None);
    let found = garden.look();
    // A short log was read whole: nothing comes before it.
    assert_eq!(
        Some(AgentConversationEarlier {
            found: false,
            error: None,
            entries: 0,
        }),
        found.earlier
    );
    assert_eq!(None, garden.look().earlier);
    drop(garden.dir);
}

// Moved from the web server's tests (SessionStreamsTest.kt, ViewsTest.kt).

fn queued(id: i32, text: &str, state: AgentOutboxState) -> AgentOutboxMessage {
    AgentOutboxMessage::new(id, text, state, 0)
}

#[test]
fn the_queue_shows_only_what_was_not_sent_from_a_client() {
    let mut transcript =
        SessionTranscript::new(SessionTranscriptAgent::ClaudeCode, None, Vec::new());
    transcript.queued = vec!["typed  at\nthe desk".into(), "Run the tests".into()];
    let outbox = [queued(1, "Run the   tests", AgentOutboxState::Queued)];
    assert_eq!(
        AgentConversation::desk_queued(Some(&transcript), &outbox),
        ["typed  at\nthe desk"]
    );
    // Claude Code has it in its queue before the client hears that it
    // arrived: it shows once, as sending.
    let sending = [queued(1, "Run the tests", AgentOutboxState::Sending)];
    assert_eq!(
        AgentConversation::desk_queued(Some(&transcript), &sending),
        ["typed  at\nthe desk"]
    );
    // One that has not been sent is not the one in the queue.
    let waiting = [queued(1, "Run the tests", AgentOutboxState::Waiting)];
    assert_eq!(
        AgentConversation::desk_queued(Some(&transcript), &waiting),
        transcript.queued
    );
    // The log keeps the start of a long message, cut with an ellipsis.
    let mut long = transcript.clone();
    long.queued = vec!["Please read the whole design doc and…".into()];
    let typed = [queued(
        2,
        "Please read the whole design doc and tell me what is missing",
        AgentOutboxState::Queued,
    )];
    assert!(AgentConversation::desk_queued(Some(&long), &typed).is_empty());
}

/// Codex's commands show where they were sent, in order, even two in a row.
#[test]
fn command_outputs_go_where_they_were_sent() {
    use SessionTranscriptEntryKind as Kind;
    let log = vec![
        SessionTranscriptEntry::new(Kind::User, "Plant the beans"),
        SessionTranscriptEntry::new(Kind::Assistant, "Planted."),
        SessionTranscriptEntry::new(Kind::User, "Water them"),
    ];
    let output = |after: i32, command: &str, text: &str| AgentCommandOutput {
        after,
        command: command.into(),
        text: text.into(),
    };
    let outputs = [
        output(2, "/status", "Model: lantern-2"),
        output(2, "/ps", "Background terminals"),
        output(9, "/pwd", "~/garden"),
    ];
    let shown = AgentConversation::with_command_outputs(&log, &outputs);
    let texts: Vec<&str> = shown.iter().map(|entry| entry.text.as_str()).collect();
    assert_eq!(
        [
            "Plant the beans",
            "Planted.",
            "/status",
            "Model: lantern-2",
            "/ps",
            "Background terminals",
            "Water them",
            "/pwd",
            "~/garden"
        ],
        texts.as_slice()
    );
    assert_eq!(Kind::User, shown[2].kind);
    assert_eq!(Kind::Note, shown[3].kind);
    assert_eq!(log, AgentConversation::with_command_outputs(&log, &[]));
}

#[test]
fn the_logs_line_is_the_message_typed_but_for_tags_and_spaces() {
    assert!(AgentConversation::same_text(
        "<pasted_content>Plant the\nbeans</pasted_content>",
        "Plant the beans"
    ));
    assert!(!AgentConversation::same_text(
        "Plant the beans",
        "Plant the peas"
    ));
}

/// Claude Code in a pane of its own, running the garden's session.
fn gardener(status: HerdrAgentStatus) -> HerdrAgent {
    HerdrAgent {
        pane_id: "w1:p1".into(),
        name: None,
        agent: Some("claude".into()),
        status,
        cwd: Some("/home/sam/garden".into()),
        title: None,
        session_id: Some(SESSION.into()),
        session_path: None,
        session: None,
        tab_id: None,
        focused: false,
        process_id: None,
    }
}

#[test]
fn one_look_without_the_agent_holds_what_was_shown() {
    let garden = Garden::with_herdr(&[&user("Plant the beans"), &assistant("Planted.")]);
    let found = garden.look_live(vec![gardener(HerdrAgentStatus::Idle)]);
    assert!(
        matches!(found.live, Some(AgentConversationLive::Agent(_))),
        "{:?}",
        found.live
    );
    // Herdr leaves the pane out once: what was shown holds.
    assert_eq!(None, garden.look_live(vec![]).live);
    // Twice: the agent is gone.
    assert_eq!(
        Some(AgentConversationLive::Running { resumes: false }),
        garden.look_live(vec![]).live
    );
}

#[test]
fn a_turn_sent_from_a_client_counts_once_its_answer_is_in() {
    let garden = Garden::with_herdr(&[&user("Plant the beans"), &assistant("Planted.")]);
    assert_eq!(
        0,
        garden
            .look_live(vec![gardener(HerdrAgentStatus::Idle)])
            .turns_finished
    );
    let (id, _) = garden.conversation.add("Water them", None);
    garden.conversation.sent(id);
    garden.write(&[&user("Water them")]);
    assert_eq!(
        0,
        garden
            .look_live(vec![gardener(HerdrAgentStatus::Working)])
            .turns_finished
    );
    garden.write(&[&assistant("Watered.")]);
    assert_eq!(
        1,
        garden
            .look_live(vec![gardener(HerdrAgentStatus::Idle)])
            .turns_finished
    );
    // A turn counts once.
    assert_eq!(
        1,
        garden
            .look_live(vec![gardener(HerdrAgentStatus::Idle)])
            .turns_finished
    );
}

#[test]
fn a_turn_stopped_from_a_client_does_not_count() {
    let garden = Garden::with_herdr(&[&user("Plant the beans"), &assistant("Planted.")]);
    garden.look_live(vec![gardener(HerdrAgentStatus::Idle)]);
    let (id, _) = garden.conversation.add("Water them", None);
    garden.conversation.sent(id);
    garden.conversation.stopped();
    garden.write(&[&user("Water them"), &assistant("Watered.")]);
    assert_eq!(
        0,
        garden
            .look_live(vec![gardener(HerdrAgentStatus::Idle)])
            .turns_finished
    );
}

/// A server whose next log read can be held: the read says it has begun,
/// then waits until the test lets it go.
struct HeldShell {
    shell: LocalShell,
    held: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl AgentHost for HeldShell {
    fn id(&self) -> String {
        self.shell.id()
    }

    fn name(&self) -> String {
        self.shell.name()
    }

    fn uses_herdr(&self) -> bool {
        false
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, timeout_millis: i64) -> Result<Vec<u8>> {
        // Only a read of the log's bytes says `xf-missing`.
        if command.contains("xf-missing") {
            let gate = self.held.lock().expect("the gate").take();
            if let Some((reading, go)) = gate {
                reading.send(()).expect("the test waits");
                // A test that never lets go fails instead of hanging.
                let _ = go.recv_timeout(Duration::from_secs(30));
            }
        }
        self.shell.exec(command, timeout_millis)
    }

    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        self.shell.with_files(block)
    }
}

#[test]
fn a_message_on_its_way_shows_while_a_look_reads_the_log() {
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted.")]);
    let host = Arc::new(HeldShell {
        shell: LocalShell {
            home: garden.dir.text().to_string(),
        },
        held: Mutex::new(None),
    });
    let remote = AgentRemote::new(host.clone());
    let conversation = Arc::new(AgentConversation::new(
        Arc::new(AgentHostMemory::new(remote.clone())),
        remote,
        false,
        AgentHome {
            kind: AgentKind::Claude,
            path: format!("{}/.claude", garden.dir.text()),
            binary_installed: true,
        },
        AgentConversationTarget::Session(SESSION.into()),
    ));
    conversation
        .look(None::<fn() -> Result<AgentLiveState>>)
        .expect("a look");
    garden.write(&[&user("Pick the peas")]);
    let (reading, read_begun) = mpsc::channel();
    let (go, held) = mpsc::channel();
    *host.held.lock().expect("the gate") = Some((reading, held));
    let looking = {
        let conversation = conversation.clone();
        thread::spawn(move || conversation.look(None::<fn() -> Result<AgentLiveState>>))
    };
    read_begun
        .recv_timeout(Duration::from_secs(30))
        .expect("the look reads the log");
    // While the read is held, a message sent shows at once, as on its way.
    let (shown, on_its_way) = mpsc::channel();
    {
        let conversation = conversation.clone();
        thread::spawn(move || {
            conversation.add("Water the tomatoes", None);
            let _ = shown.send(conversation.shown().outbox.len());
        });
    }
    let answered = on_its_way.recv_timeout(Duration::from_secs(30));
    go.send(()).expect("the look waits");
    looking.join().expect("the look's thread").expect("a look");
    assert_eq!(
        Ok(1),
        answered,
        "the message on its way showed only once the log was read"
    );
}

#[test]
fn a_terminal_whose_agent_ended_no_longer_runs_the_conversation() {
    let garden = Garden::terminal("w1:p1");
    let started = HerdrAgent {
        session_id: None,
        ..gardener(HerdrAgentStatus::Idle)
    };
    assert!(matches!(
        garden.look_live(vec![started.clone()]).live,
        Some(AgentConversationLive::Agent(_))
    ));
    // `/exit`: the pane stays in Herdr's list, with no agent in it.
    let ended = HerdrAgent {
        agent: None,
        status: HerdrAgentStatus::Unknown,
        ..started
    };
    // One look without the agent holds what was shown; the next believes it.
    garden.look_live(vec![ended.clone()]);
    assert!(matches!(
        garden.look_live(vec![ended]).live,
        Some(AgentConversationLive::Running { .. })
    ));
}

#[test]
fn a_log_found_before_its_first_message_gets_its_folder_once_it_has_one() {
    let garden = Garden::new(&[]);
    garden.look();
    // Claude Code writes the prompt again after the turn: the title.
    let last =
        format!(r#"{{"type":"last-prompt","lastPrompt":"List the beds","sessionId":"{SESSION}"}}"#);
    garden.write(&[&user("List the beds"), &assistant("Three beds."), &last]);
    garden.look();
    let session = garden.conversation.shown().session.expect("the session");
    assert_eq!(Some("/home/sam/garden".to_string()), session.cwd);
    assert_eq!(Some("List the beds".to_string()), session.display_title());
}

/// This computer as a server whose Herdr shows the screens given here, by
/// pane.
struct ScreenShell {
    shell: LocalShell,
    screens: Mutex<HashMap<String, String>>,
    /// How often a screen was read: each one is a round trip to the server.
    reads: Mutex<i32>,
    /// The session each pane's process says it runs.
    processes: Mutex<HashMap<String, String>>,
    /// What Herdr's list says the garden's agent does.
    listed: Mutex<Option<&'static str>>,
}

impl ScreenShell {
    fn new(home: &str) -> Arc<ScreenShell> {
        Arc::new(ScreenShell {
            shell: LocalShell {
                home: home.to_string(),
            },
            screens: Mutex::new(HashMap::new()),
            reads: Mutex::new(0),
            processes: Mutex::new(HashMap::new()),
            listed: Mutex::new(None),
        })
    }

    fn list(&self, status: &'static str) {
        *self.listed.lock().expect("the list") = Some(status);
    }

    fn reads(&self) -> i32 {
        *self.reads.lock().expect("the reads")
    }

    fn show(&self, pane: &str, screen: &[&str]) {
        self.screens
            .lock()
            .expect("the screens")
            .insert(pane.to_string(), screen.join("\n"));
    }
}

impl AgentHost for ScreenShell {
    fn id(&self) -> String {
        self.shell.id()
    }

    fn name(&self) -> String {
        self.shell.name()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, timeout_millis: i64) -> Result<Vec<u8>> {
        if command.contains("process-info") {
            let processes = self.processes.lock().expect("the processes");
            let records = processes.iter().map(|(pane, session)| {
                format!(r#"xf-rec {pane} {{"pid":1,"sessionId":"{session}","kind":"interactive"}}"#)
                    + "\n"
            });
            return Ok((records.collect::<String>() + "xf-done\n").into_bytes());
        }
        let listed = *self.listed.lock().expect("the list");
        if let Some(status) = listed.filter(|_| command.contains("agent list")) {
            let list = format!(
                r#"{{"id":"cli:agent:list","result":{{"agents":[{{"agent":"claude","agent_session":{{"value":"{SESSION}"}},"agent_status":"{status}","pane_id":"w1:p1"}}]}}}}"#
            );
            return Ok(format!("xf-session default\n{list}\n\nxf-no-hc\nxf-done\n").into_bytes());
        }
        let shown = self
            .screens
            .lock()
            .expect("the screens")
            .iter()
            .find(|(pane, _)| command.contains("read") && command.contains(pane.as_str()))
            .map(|(_, screen)| screen.clone().into_bytes());
        match shown {
            Some(screen) => {
                *self.reads.lock().expect("the reads") += 1;
                Ok(screen)
            }
            None => self.shell.exec(command, timeout_millis),
        }
    }

    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        self.shell.with_files(block)
    }
}

#[test]
fn a_new_terminal_starts_with_nothing_in_the_background() {
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted.")]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let shells = |pane: &str| {
        let mut agent = gardener(HerdrAgentStatus::Idle);
        agent.pane_id = pane.into();
        let look = conversation
            .look(Some(move || {
                Ok(AgentLiveState::Running {
                    agents: vec![agent],
                })
            }))
            .expect("a look");
        match look.live {
            Some(AgentConversationLive::Agent(live)) => match live.background {
                Some(AgentConversationBackground::Claude { shells, .. }) => shells,
                _ => 0,
            },
            other => panic!("no agent: {other:?}"),
        }
    };
    let rule = "─".repeat(40);
    let footer = |words: &str| format!("  ⏵⏵ accept edits on{words}");
    host.show("w1:p1", &[&rule, "❯ ", &rule, &footer(" · 2 shells")]);
    assert_eq!(2, shells("w1:p1"));
    // Continued in another terminal: the commands of the first ended with it,
    // also while a menu hides the new one's box.
    host.show("w1:p2", &["Select a model", "❯ 1. Opus", "  2. Sonnet"]);
    assert_eq!(0, shells("w1:p2"));
    // The menu is gone: the next look reads what the new one runs.
    host.show("w1:p2", &[&rule, "❯ ", &rule, &footer(" · 1 shell")]);
    assert_eq!(1, shells("w1:p2"));
}

/// "Make auto mode your default permission mode?" comes up before the box, and
/// Herdr calls Claude Code idle there. The client's first message waits.
#[test]
fn a_question_before_the_box_shows_as_a_dialog() {
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted.")]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let live = || {
        let look = conversation.look(Some(|| {
            Ok(AgentLiveState::Running {
                agents: vec![gardener(IDLE)],
            })
        }));
        match look.expect("a look").live {
            Some(AgentConversationLive::Agent(live)) => live,
            other => panic!("no agent: {other:?}"),
        }
    };
    let screen = include_str!("fixtures/claude/claude-auto-mode-default.txt");
    let nothing_yet = ["Claude Code v2.1.355"];
    host.show("w1:p1", &nothing_yet);
    assert_eq!(IDLE, live().status);
    host.show("w1:p1", &screen.lines().collect::<Vec<_>>());
    for _ in 0..3 {
        let live = live();
        assert_eq!(HerdrAgentStatus::Blocked, live.status);
        let Some(AgentConversationDialog::Asked { text, keys, .. }) = live.dialog else {
            panic!("no dialog");
        };
        assert!(text.trim_start().starts_with("Make auto mode your default"));
        let keys: Vec<_> = keys.into_iter().map(|(_, key)| key).collect();
        assert_eq!(["up", "down", "esc", "enter"], keys[..]);
    }
    let rule = "─".repeat(40);
    host.show("w1:p1", &[&rule, "❯ ", &rule, "  ⏸ manual mode on"]);
    let answered = live();
    assert_eq!((IDLE, None), (answered.status, answered.dialog));
    // The box is there: a resting screen is not read on every look.
    let reads = host.reads();
    live();
    assert_eq!(reads, host.reads());
}

/// Herdr reads an agent at its question as unknown for 3–4 s now and then. A
/// conversation opened just then shows the question that the list of sessions
/// saw before.
#[test]
fn a_question_herdr_loses_sight_of_shows_in_a_conversation_just_opened() {
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted.")]);
    let host = ScreenShell::new(garden.dir.text());
    let question = ["Do you want to water them?", "❯ 1. Yes", "  2. No"];
    host.show("w1:p1", &question);
    let remote = AgentRemote::new(host.clone());
    host.list("blocked");
    remote.live_state().expect("the list");
    host.list("unknown");
    let look = garden.on(host).look(Some(|| remote.live_state()));
    match look.expect("a look").live {
        Some(AgentConversationLive::Agent(live)) => {
            assert_eq!(HerdrAgentStatus::Blocked, live.status);
            assert!(live.dialog.is_some(), "its question does not show");
        }
        other => panic!("no agent: {other:?}"),
    }
}

/// Claude Code ends a log with its `cost-state` as it leaves the session, and
/// writes to it again only with the next message: a session taken up again in
/// its pane (`/exit`, then `claude --resume`) runs there all the same.
#[test]
fn a_session_taken_up_again_in_its_pane_runs_there() {
    let left = r#"{"type":"cost-state","sessionId":"s","costState":{}}"#;
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER, left]);
    let live = |processes: &[(&str, &str)]| {
        let host = ScreenShell::new(garden.dir.text());
        for (pane, session) in processes {
            let mut running = host.processes.lock().expect("the processes");
            running.insert(pane.to_string(), session.to_string());
        }
        let look = garden.on(host).look(Some(move || {
            Ok(AgentLiveState::Running {
                agents: vec![gardener(IDLE)],
            })
        }));
        look.expect("a look").live
    };
    // The pane's process says nothing: it may run any session.
    assert!(matches!(
        live(&[]),
        Some(AgentConversationLive::Running { .. })
    ));
    assert!(matches!(
        live(&[("w1:p1", SESSION)]),
        Some(AgentConversationLive::Agent(_))
    ));
    // It took up another one.
    assert!(matches!(
        live(&[("w1:p1", "7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01")]),
        Some(AgentConversationLive::Running { .. })
    ));
}

/// What the session runs, by a look that finds its agent in `status`.
fn runs(conversation: &AgentConversation, status: HerdrAgentStatus) -> AgentRuns {
    let agents = vec![gardener(status)];
    let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
    look.expect("a look").runs
}

const IDLE: HerdrAgentStatus = HerdrAgentStatus::Idle;
const WORKING: HerdrAgentStatus = HerdrAgentStatus::Working;
const ANSWER: &str = r#"{"type":"assistant","timestamp":"2026-12-15T10:15:00.000Z","effort":"high","cwd":"/home/sam/garden","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"Planted."}]}}"#;

/// A resting screen is read when something may have changed on it, and not
/// on every look: each read is another round trip to the server.
#[test]
fn a_resting_screen_is_read_for_a_reason() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(40);
    let footer = |mode: &str| host.show("w1:p1", &[&rule, "❯ ", &rule, &format!("  {mode}")]);
    let mode = |status| runs(&conversation, status).mode.unwrap_or_default();

    // As the agent shows up.
    footer("⏵⏵ accept edits on (shift+tab to cycle)");
    assert_eq!("acceptEdits", mode(IDLE));
    assert_eq!(1, host.reads());
    // Shift+Tab at the desk, while it rests.
    footer("⏸ plan mode on (shift+tab to cycle)");
    assert_eq!("acceptEdits", mode(IDLE));
    assert_eq!("acceptEdits", mode(IDLE));
    assert_eq!(1, host.reads());
    // A client opened the menu that shows the mode.
    let read = conversation.read_screen(&gardener(IDLE)).expect("a screen");
    assert_eq!(Some("plan"), read.mode.as_deref());
    assert_eq!("plan", mode(IDLE));
    assert_eq!(2, host.reads());

    // A switch from a client drives the agent's own screen meanwhile.
    conversation.set_switching(true);
    footer("⏸ manual mode on");
    assert_eq!("plan", mode(IDLE));
    assert_eq!(2, host.reads());
    conversation.set_switching(false);
    assert_eq!("default", mode(IDLE));
    assert_eq!(3, host.reads());

    // At work its screen is read for the working line on every look.
    footer("⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt");
    assert_eq!("auto", mode(WORKING));
    // The turn's end, under a menu: read until the box is back.
    host.show("w1:p1", &["  Select model", "  ❯ 1. Opus", "    2. Sonnet"]);
    assert_eq!("auto", mode(IDLE));
    footer("⏸ plan mode on (shift+tab to cycle)");
    assert_eq!("plan", mode(IDLE));
    let reads = host.reads();
    assert_eq!("plan", mode(IDLE));
    assert_eq!(reads, host.reads());
}

#[test]
fn a_model_picked_from_a_client_or_at_the_desk_shows_on_the_next_look() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(40);
    host.show("w1:p1", &[&rule, "❯ ", &rule, "  ⏸ manual mode on"]);
    let line = || {
        let runs = runs(&conversation, IDLE);
        (
            runs.model.unwrap_or_default(),
            runs.alias.unwrap_or_default(),
            runs.effort.unwrap_or_default(),
        )
    };
    let line_is = |model: &str, alias: &str, effort: &str| {
        assert_eq!((model.into(), alias.into(), effort.into()), line());
    };
    let picked = |model: &str, at: &str| {
        garden.write(&[&format!(
            r#"{{"type":"user","timestamp":"2026-12-15T10:{at}:00.000Z","message":{{"role":"user","content":"<local-command-stdout>Set model to `{model}` for this session only</local-command-stdout>"}}}}"#
        )]);
    };
    line_is("Opus 5.5", "opus", "high");
    // It comes back at its last answer's model by itself.
    let options = conversation.bypass_options();
    assert_eq!(Some("bypassPermissions"), options.mode.as_deref());
    assert_eq!(Some("high"), options.effort.as_deref());
    assert_eq!(None, options.model);

    // From a client: the picker said the model runs at medium.
    conversation.set_switching(true);
    picked("Haiku 5.5", "16");
    conversation.picked(Some("medium"));
    conversation.set_switching(false);
    line_is("Haiku 5.5", "haiku", "medium");
    let options = conversation.bypass_options();
    assert_eq!(Some("haiku"), options.model.as_deref());
    assert_eq!(Some("medium"), options.effort.as_deref());

    // At the desk.
    picked("Fable 5.2", "17");
    line_is("Fable 5.2", "fable", "medium");

    // Another terminal: what the one before showed ended with it.
    host.show("w1:p2", &[&rule, "❯ ", &rule, "  ⏸ plan mode on"]);
    let mut agent = gardener(IDLE);
    agent.pane_id = "w1:p2".into();
    let agents = vec![agent];
    let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
    let runs = look.expect("a look").runs;
    assert_eq!(Some("plan"), runs.mode.as_deref());
    assert_eq!(Some("high"), runs.effort.as_deref());
}

/// The Antigravity CLI says what it runs on its screen alone, which is read
/// at rest too, as it shows up.
#[test]
fn an_antigravity_cli_runs_what_its_screen_says() {
    let dir = TempDir::new("muxview-conversation");
    let host = ScreenShell::new(dir.text());
    let rule = "─".repeat(60);
    host.show(
        "w1:p1",
        &[
            &rule,
            "> ",
            &rule,
            "? for shortcuts                    plan · Gemini 4 Neon · high",
        ],
    );
    let remote = AgentRemote::new(host.clone());
    let conversation = AgentConversation::new(
        Arc::new(AgentHostMemory::new(remote.clone())),
        remote,
        true,
        AgentHome {
            kind: AgentKind::Agy,
            path: format!("{}/.gemini/antigravity-cli", dir.text()),
            binary_installed: true,
        },
        AgentConversationTarget::Session(SESSION.into()),
    );
    let mut agent = gardener(IDLE);
    agent.agent = Some("agy".into());
    let agents = vec![agent];
    let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
    let runs = look.expect("a look").runs;
    assert_eq!(Some("plan"), runs.mode.as_deref());
    assert_eq!(Some("Gemini 4 Neon"), runs.model.as_deref());
    assert_eq!(Some("high"), runs.effort.as_deref());
}

/// This computer as a server, keeping every command it was given.
struct RecordingShell {
    shell: LocalShell,
    commands: Mutex<Vec<String>>,
}

impl AgentHost for RecordingShell {
    fn id(&self) -> String {
        self.shell.id()
    }

    fn name(&self) -> String {
        self.shell.name()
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
            .expect("the commands")
            .push(command.to_string());
        self.shell.exec(command, timeout_millis)
    }

    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        self.shell.with_files(block)
    }
}

#[test]
fn a_screen_follows_a_clear_typed_at_the_desk_on_its_first_look() {
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted.")]);
    let host = Arc::new(RecordingShell {
        shell: LocalShell {
            home: garden.dir.text().to_string(),
        },
        commands: Mutex::new(Vec::new()),
    });
    let remote = AgentRemote::new(host.clone());
    let memory = Arc::new(AgentHostMemory::new(remote.clone()));
    let open = || {
        AgentConversation::new(
            memory.clone(),
            remote.clone(),
            true,
            AgentHome {
                kind: AgentKind::Claude,
                path: format!("{}/.claude", garden.dir.text()),
                binary_installed: true,
            },
            AgentConversationTarget::Session(SESSION.into()),
        )
    };
    let look = |conversation: &AgentConversation| {
        conversation
            .look(Some(|| {
                Ok(AgentLiveState::Running {
                    agents: vec![gardener(HerdrAgentStatus::Idle)],
                })
            }))
            .expect("a look");
        // The logs of the desk's panes are read for a /clear typed there.
        let followed = host
            .commands
            .lock()
            .expect("the commands")
            .iter()
            .any(|command| command.contains("xf-sib"));
        host.commands.lock().expect("the commands").clear();
        followed
    };
    // One screen looks; another opens on the session a moment later.
    look(&open());
    let second = open();
    assert!(
        look(&second),
        "the screen's first look did not follow the desk"
    );
    // From then on the server's clock spaces those reads out.
    assert!(!look(&second), "every look read the desk's logs");
}

#[test]
fn a_session_the_client_has_is_read_without_looking_it_up() {
    let last = format!(
        r#"{{"type":"last-prompt","lastPrompt":"Plant the beans","sessionId":"{SESSION}"}}"#
    );
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted."), &last]);
    let host = Arc::new(RecordingShell {
        shell: LocalShell {
            home: garden.dir.text().to_string(),
        },
        commands: Mutex::new(Vec::new()),
    });
    let remote = AgentRemote::new(host.clone());
    let home = AgentHome {
        kind: AgentKind::Claude,
        path: format!("{}/.claude", garden.dir.text()),
        binary_installed: true,
    };
    // The client's list read it.
    let session = remote
        .session(&home, SESSION)
        .expect("a lookup")
        .expect("the session");
    let conversation = AgentConversation::new(
        Arc::new(AgentHostMemory::new(remote.clone())),
        remote,
        false,
        home,
        AgentConversationTarget::Session(SESSION.into()),
    );
    conversation.know(session);
    host.commands.lock().expect("the commands").clear();
    conversation
        .look(None::<fn() -> Result<AgentLiveState>>)
        .expect("a look");
    let commands = host.commands.lock().expect("the commands").clone();
    assert!(
        !commands.iter().any(|command| command.contains("xf-s %Y")),
        "the session was looked up again"
    );
    assert!(
        conversation
            .shown_entries()
            .iter()
            .any(|entry| entry.text == "Planted.")
    );
}

#[test]
fn the_titles_of_running_sessions_are_read_together() {
    let dir = TempDir::new("muxview-titles");
    let host = Arc::new(RecordingShell {
        shell: LocalShell {
            home: dir.text().to_string(),
        },
        commands: Mutex::new(Vec::new()),
    });
    let remote = AgentRemote::new(host.clone());
    let home = |kind: AgentKind, folder: &str| AgentHome {
        kind,
        path: format!("{}/{folder}", dir.text()),
        binary_installed: true,
    };
    let write = |path: &str, text: String| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        std::fs::write(path, text).expect("a file");
    };
    let titles = |home: &AgentHome, ids: &[&str]| {
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        let mut found: Vec<(String, Option<String>)> = remote
            .sessions_of(home, &ids)
            .expect("the sessions")
            .into_iter()
            .map(|session| (session.id.clone(), session.display_title()))
            .collect();
        found.sort();
        let commands = std::mem::take(&mut *host.commands.lock().expect("the commands"));
        (found, commands.len())
    };
    let [beans, roses, none] = [
        "11111111-7e2b-4c3d-9f10-a1b2c3d4e5f6",
        "22222222-7e2b-4c3d-9f10-a1b2c3d4e5f6",
        "33333333-7e2b-4c3d-9f10-a1b2c3d4e5f6",
    ];

    for (id, project, prompt) in [
        (beans, "garden", "Plant the beans"),
        (roses, "yard", "Prune"),
    ] {
        write(
            &format!(".claude/projects/-home-sam-{project}/{id}.jsonl"),
            format!(
                "{{\"type\":\"last-prompt\",\"lastPrompt\":\"{prompt}\",\"sessionId\":\"{id}\"}}\n"
            ),
        );
    }
    let claude = home(AgentKind::Claude, ".claude");
    let (found, commands) = titles(&claude, &[roses, none, beans]);
    assert_eq!(
        found,
        [
            (beans.to_string(), Some("Plant the beans".to_string())),
            (roses.to_string(), Some("Prune".to_string())),
        ],
        "one not written yet is left out"
    );
    assert_eq!(commands, 2, "a round trip for each session");

    for id in [beans, roses] {
        write(
            &format!(".codex/sessions/2026/12/24/rollout-2026-12-24T09-00-00-{id}.jsonl"),
            "{}\n".into(),
        );
    }
    write(
        ".codex/session_index.jsonl",
        [
            (beans, "Old name"),
            (roses, "Prune the roses"),
            (beans, "Plant the beans"),
        ]
        .map(|(id, name)| format!("{{\"id\":\"{id}\",\"thread_name\":\"{name}\"}}\n"))
        .concat(),
    );
    let (found, commands) = titles(&home(AgentKind::Codex, ".codex"), &[beans, roses]);
    assert_eq!(
        found,
        [
            (beans.to_string(), Some("Plant the beans".to_string())),
            (roses.to_string(), Some("Prune the roses".to_string())),
        ],
        "Codex keeps its names apart, the last one counts"
    );
    assert_eq!(commands, 3);

    assert_eq!(titles(&claude, &[]), (Vec::new(), 0));
}

/// A server whose log reads wait until Herdr was asked, or give up.
struct WaitingShell {
    shell: LocalShell,
    asked: Mutex<Option<mpsc::Receiver<()>>>,
    saw: Mutex<Option<bool>>,
}

impl AgentHost for WaitingShell {
    fn id(&self) -> String {
        self.shell.id()
    }

    fn name(&self) -> String {
        self.shell.name()
    }

    fn uses_herdr(&self) -> bool {
        true
    }

    fn uses_rex(&self) -> bool {
        false
    }

    fn exec(&self, command: &str, timeout_millis: i64) -> Result<Vec<u8>> {
        if command.contains("xf-missing")
            && let Some(asked) = self.asked.lock().expect("the gate").take()
        {
            let answered = asked.recv_timeout(Duration::from_secs(10)).is_ok();
            *self.saw.lock().expect("the gate") = Some(answered);
        }
        self.shell.exec(command, timeout_millis)
    }

    fn with_files(&self, block: &mut dyn FnMut(&dyn AgentHostFiles) -> Result<()>) -> Result<()> {
        self.shell.with_files(block)
    }
}

#[test]
fn herdr_is_asked_while_the_log_is_read() {
    let garden = Garden::new(&[&user("Plant the beans"), &assistant("Planted.")]);
    let (asking, asked) = mpsc::channel();
    let host = Arc::new(WaitingShell {
        shell: LocalShell {
            home: garden.dir.text().to_string(),
        },
        asked: Mutex::new(Some(asked)),
        saw: Mutex::new(None),
    });
    let remote = AgentRemote::new(host.clone());
    let conversation = AgentConversation::new(
        Arc::new(AgentHostMemory::new(remote.clone())),
        remote,
        true,
        AgentHome {
            kind: AgentKind::Claude,
            path: format!("{}/.claude", garden.dir.text()),
            binary_installed: true,
        },
        AgentConversationTarget::Session(SESSION.into()),
    );
    conversation
        .look(Some(move || {
            let _ = asking.send(());
            Ok(AgentLiveState::Running { agents: Vec::new() })
        }))
        .expect("a look");
    assert_eq!(
        Some(true),
        *host.saw.lock().expect("the gate"),
        "the log was read before Herdr was asked"
    );
}
