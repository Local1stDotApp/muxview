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
    /// The commands the shell ran.
    commands: Mutex<Vec<String>>,
    /// The session each pane's process says it runs.
    processes: Mutex<HashMap<String, String>>,
    /// What Herdr's list says the garden's agent does.
    listed: Mutex<Option<&'static str>>,
    /// herdr-core's own record of a terminal.
    record: Mutex<String>,
}

impl ScreenShell {
    fn new(home: &str) -> Arc<ScreenShell> {
        Arc::new(ScreenShell {
            shell: LocalShell {
                home: home.to_string(),
            },
            screens: Mutex::new(HashMap::new()),
            reads: Mutex::new(0),
            commands: Mutex::new(Vec::new()),
            processes: Mutex::new(HashMap::new()),
            listed: Mutex::new(None),
            record: Mutex::new(String::new()),
        })
    }

    fn list(&self, status: &'static str) {
        *self.listed.lock().expect("the list") = Some(status);
    }

    fn reads(&self) -> i32 {
        *self.reads.lock().expect("the reads")
    }

    /// How many commands held `words`.
    fn sent(&self, words: &str) -> usize {
        let commands = self.commands.lock().expect("the commands");
        commands.iter().filter(|it| it.contains(words)).count()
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
        let record = self.record.lock().expect("the record").clone();
        if !record.is_empty() && command.contains("--json") {
            return Ok(record.into_bytes());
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
            None => {
                let mut commands = self.commands.lock().expect("the commands");
                commands.push(command.to_string());
                drop(commands);
                self.shell.exec(command, timeout_millis)
            }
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

/// Claude Code is at its prompt once its turn ends, though its terminal's
/// title, and with it Herdr, goes on saying that it works for as long as the
/// agents and workflows it started do.
#[test]
fn a_session_that_waits_for_its_workflow_is_at_its_prompt() {
    let garden = Garden::new(&[&user("Check the notes"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let live = |status| {
        let agents = vec![gardener(status)];
        let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
        match look.expect("a look").live {
            Some(AgentConversationLive::Agent(live)) => live,
            other => panic!("{other:?}"),
        }
    };
    let running = "  ◯ release-notes  ▰▰▰▰▰▱▱▱  3/8 · 19s · ↓ 3.0k tokens";
    let rule = "─".repeat(60);
    let show = |said: &[&str], row: &str| {
        let shown = ["❯ ", &rule, "  ⏵⏵ auto mode on · ↓ to manage", "", row];
        let edge = format!("{} ultracode ─", "─".repeat(48));
        host.show("w1:p1", &[said, &[&edge], &shown].concat());
    };
    let workflows = |live: &AgentConversationAgent| match &live.background {
        Some(AgentConversationBackground::Claude { workflows, .. }) => {
            workflows.iter().map(|it| it.stats.clone()).collect()
        }
        _ => Vec::new(),
    };
    let stats = vec!["3/8 · 19s · ↓ 3.0k tokens".to_string()];
    const WAITS: &str = "✻ Waiting for 1 dynamic workflow to finish";

    show(&["✽ Weeding… (12s)", ""], running);
    let turn = live(WORKING);
    assert_eq!((WORKING, true), (turn.status, turn.working.is_some()));
    assert_eq!(stats, workflows(&turn));
    assert_eq!(AgentConversation::FAST_LOOK, conversation.pause());

    // The turn ends before the workflow does.
    show(&["● On it.", "", WAITS, ""], running);
    let reads = host.reads();
    let waiting = live(WORKING);
    assert_eq!(reads + 1, host.reads(), "one round trip for its screen");
    assert_eq!((IDLE, WORKING), (waiting.status, waiting.agent.status));
    assert_eq!(
        (None, &stats),
        (waiting.working.as_ref(), &workflows(&waiting))
    );
    assert_eq!(AgentConversation::SLOW_LOOK, conversation.pause());
    assert!(conversation.runs().ultracode);

    // A switch from a client: its command and its picker cover those words.
    conversation.set_switching(true);
    show(&["  /effort    Set effort level", ""], running);
    assert_eq!(IDLE, live(WORKING).status);
    conversation.set_switching(false);

    // The workflow reports back, which starts the next turn.
    let done = "● Dynamic workflow \"Check the notes\" completed · 31s";
    show(&[WAITS, "", done, "", "✽ Weeding…", ""], "");
    let next = live(WORKING);
    assert_eq!((WORKING, None), (next.status, next.background));

    // A workflow that ended keeps its row for a moment, and so does the block.
    let ended = "  \u{1B}[38;2;78;186;101m◯ \u{1B}[0mrelease-notes  ▰▰▰▰▰  8/8 · 31s";
    show(&["✻ Brewed for 2s · done 8:10 PM", ""], ended);
    assert_eq!(vec!["8/8 · 31s"], workflows(&live(IDLE)));
    show(&["✻ Brewed for 2s · done 8:10 PM", ""], "");
    live(IDLE);
    assert_eq!(None, live(IDLE).background);
}

/// A session with a name of its own shows that in its box's edge, where
/// `ultracode` would stand, and a long log is read from its end: whether
/// Ultracode is on is then looked for further up, once.
#[test]
fn ultracode_is_found_further_up_a_long_log() {
    let turned = |on: bool| {
        let word = if on { "enter" } else { "exit" };
        format!(
            r#"{{"type":"attachment","timestamp":"2026-12-15T10:14:00.000Z","attachment":{{"type":"ultra_effort_{word}"}}}}"#
        )
    };
    let long = assistant(&"The beans need water. ".repeat(60_000));
    let garden = Garden::new(&[&user("Plant the beans"), &turned(true), &long, ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let rule = "─".repeat(60);
    let named = format!("{} red-kite ─", "─".repeat(49));
    let show = |edge: &str| {
        host.show("w1:p1", &[edge, "❯ ", &rule, "  ⏵⏵ auto mode on"]);
    };
    let ultracode = |of: &AgentConversation| runs(of, IDLE).ultracode;

    show(&named);
    let conversation = garden.on(host.clone());
    let finds = || host.sent("ultra_effort_e");
    assert!(ultracode(&conversation) || ultracode(&conversation));
    assert!(ultracode(&conversation) && ultracode(&conversation));
    assert_eq!(1, finds(), "it was looked for again");
    // The log says so when it goes, as ever.
    garden.write(&[&turned(false), &user("Water them"), ANSWER]);
    assert!(!ultracode(&conversation) && !ultracode(&conversation));
    assert_eq!(1, finds());

    // Read to its end by another client: the log has it, so nobody looks.
    let short = Garden::new(&[&user("Plant the beans"), &turned(true), ANSWER]);
    let near = ScreenShell::new(short.dir.text());
    near.show("w1:p1", &[&named, "❯ ", &rule, "  ⏵⏵ auto mode on"]);
    assert!(ultracode(&short.on(near.clone())));
    assert_eq!(0, near.sent("ultra_effort_e"));
    // The edge without a name says itself that it is off.
    show(&rule);
    let conversation = garden.on(host.clone());
    assert!(!ultracode(&conversation) && !ultracode(&conversation));
}

/// The agent as a look that finds it in `status` shows it.
fn live(conversation: &AgentConversation, agent: HerdrAgent) -> AgentConversationAgent {
    let agents = vec![agent];
    let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
    match look.expect("a look").live {
        Some(AgentConversationLive::Agent(live)) => live,
        other => panic!("no agent: {other:?}"),
    }
}

/// A log whose last turn left a workflow running.
const LAUNCHED: &str = r#"{"type":"user","toolUseResult":{"status":"async_launched","taskId":"wf1","taskType":"local_workflow","summary":"Check the notes"},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"Workflow launched in background. Task ID: wf1"}]}}"#;
const WAITS: &str =
    r#"{"type":"system","subtype":"turn_duration","durationMs":900,"pendingWorkflowCount":1}"#;

/// What the desk does in Claude Code may cover what tells a turn from a rest
/// beside a workflow: then the log tells.
#[test]
fn the_log_tells_what_the_desk_hides() {
    let garden = Garden::new(&[&user("Check the notes"), LAUNCHED, ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(60);
    let footer = "  ⏵⏵ auto mode on (shift+tab to cycle)";
    let row = "  ◯ check-notes  ▰▰▰▰▰▱▱▱  3/8 · 19s · ↓ 3.0k tokens";
    let agent = "  ● seed-check  Check the seeds  12s · ↑ 1.0k tokens";
    let line = "✽ Weeding… (12s)";
    let shows = |over: &str, typed: &str, rows: &[&str]| {
        let typed = format!("❯ {typed}");
        let shown = ["● On it.", "", over, "", &rule, &typed, &rule, footer, ""];
        host.show("w1:p1", &[&shown, rows].concat());
        let live = live(&conversation, gardener(WORKING));
        (live.status, live.working.is_some())
    };
    let scrolled = format!("{:>58}", "Jump to bottom (ctrl+end) ↓");
    let command = "  ❯ /effort   Set the effort level";
    let hidden = [
        (command, "/eff", vec![row]),
        ("", "Look at @no", vec![row]),
        (scrolled.as_str(), "", vec![row]),
        // The agent's own working line, not the session's.
        (line, "Message @seed-check…", vec!["  ◯ main", agent, row]),
        (line, "Message @seed-check…", vec![]),
    ];
    for (over, typed, rows) in &hidden {
        assert_eq!((WORKING, false), shows(over, typed, rows), "{typed}");
    }
    garden.write(&[WAITS]);
    for (over, typed, rows) in &hidden {
        assert_eq!((IDLE, false), shows(over, typed, rows), "{typed}");
    }
    // A turn whose signs do show, whatever is typed meanwhile.
    garden.write(&[&user("Water them")]);
    assert_eq!((WORKING, true), shows(line, "Look at @no", &[row]));
}

/// Over the detailed transcript (Ctrl+O) Herdr keeps to its last word, and
/// herdr-core and Rex call a dialog one that its footer only names.
#[test]
fn the_detailed_transcript_shows_the_session_under_it() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(60);
    let open = |says: &str, status| {
        let footer = format!("  {says}Showing detailed transcript · ctrl+o to toggle");
        let shown = ["● On it.", "", "  1. Dig", "  2. Water", "", &rule, &footer];
        host.show("w1:p1", &shown);
        live(&conversation, gardener(status))
    };
    const BLOCKED: HerdrAgentStatus = HerdrAgentStatus::Blocked;
    for said in [WORKING, BLOCKED] {
        for (says, status) in [("", IDLE), ("working · ", WORKING)] {
            let shown = open(says, said);
            assert_eq!(
                (status, None),
                (shown.status, shown.dialog),
                "{says}{said:?}"
            );
        }
        let asks = open("dialog waiting · ", said);
        assert_eq!((BLOCKED, None), (asks.status, asks.working));
        let Some(AgentConversationDialog::Asked { text, keys, layout }) = asks.dialog else {
            panic!("no way to the dialog");
        };
        assert!(
            text.trim().starts_with("dialog waiting · Showing detailed"),
            "{text}"
        );
        assert_eq!((vec![("esc".into(), "esc".into())], None), (keys, layout));
    }
    // On a narrow terminal Herdr does not see it, and calls the agent done.
    let cut = [
        "● On it.",
        "",
        &rule,
        "  dialog waiting · Showing detailed transcr…",
    ];
    host.show("w1:p1", &cut);
    let asks = live(&conversation, gardener(HerdrAgentStatus::Done));
    assert_eq!(BLOCKED, asks.status);
    assert!(asks.dialog.is_some());
}

/// A permission that comes while a panel is open waits behind it until the desk
/// closes that; herdr-core and Rex know of it.
#[test]
fn a_permission_behind_a_panel_is_asked_for() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let edge = "▔".repeat(60);
    let panel = [
        "● On it.",
        &edge,
        "  Dynamic workflows",
        "",
        "  esc to close",
    ];
    host.show("t1", &panel);
    let agent = HerdrAgent {
        pane_id: "t1".into(),
        session: Some(HerdrCore::SESSION.into()),
        ..gardener(HerdrAgentStatus::Blocked)
    };
    let record = |status: &str| {
        let terminal = format!(
            r#"{{"address":"t1","state":"live","status":{{"app":"claude-code",{status}}}}}"#
        );
        *host.record.lock().expect("the record") = terminal;
        let live = live(&conversation, agent.clone());
        (live.status, live.dialog)
    };
    let (status, dialog) = record(r#""state":"blocked","msg":"dialog open""#);
    assert_eq!((IDLE, None), (status, dialog));
    let asked = r#""state":"blocked","kind":"permission","msg":"approve Bash: rm -rf build""#;
    let (status, dialog) = record(asked);
    assert_eq!(HerdrAgentStatus::Blocked, status);
    match dialog {
        // Its Esc closes the panel, and the permission shows.
        Some(AgentConversationDialog::Asked { text, keys, .. }) => {
            assert!(text.contains("Dynamic workflows"), "{text}");
            assert!(keys.iter().any(|(_, key)| key == "esc"));
        }
        other => panic!("nothing asks: {other:?}"),
    }
}

/// While something stands over Claude Code's box its screen doesn't tell what
/// runs in the background; the log does once that has ended.
#[test]
fn work_that_ends_behind_a_panel_leaves_the_block() {
    let garden = Garden::new(&[&user("Check the notes"), LAUNCHED, ANSWER, WAITS]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(60);
    let row = "  ◯ check-notes  ▰▰▰▰▰▱▱▱  3/8 · 19s · ↓ 3.0k tokens";
    let footer = "  ⏵⏵ auto mode on · 2 background tasks";
    let shown = [&rule, "❯ ", &rule, footer, "", row];
    host.show("w1:p1", &shown);
    let runs = |status| match live(&conversation, gardener(status)).background {
        Some(AgentConversationBackground::Claude {
            workflows, shells, ..
        }) => (workflows.len(), shells),
        other => panic!("{other:?}"),
    };
    assert_eq!((1, 1), runs(WORKING));
    let keys = "  Showing detailed transcript · ctrl+o to toggle";
    host.show("w1:p1", &["● On it.", "", &rule, keys]);
    assert_eq!((1, 1), runs(WORKING));
    garden.write(&[
        r#"{"type":"user","origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>wf1</task-id>\n<status>completed</status>\n<summary>Dynamic workflow \"Check the notes\" completed</summary>\n</task-notification>"}}"#,
        ANSWER,
    ]);
    // The screen of an agent at rest is read on every other look. A command
    // counts on: the log may not know of each.
    runs(IDLE);
    assert_eq!((0, 1), runs(IDLE));
    assert_eq!((0, 1), runs(IDLE));
}

/// A question Herdr reads as idle is on the screen until it is answered,
/// however often a client looks.
#[test]
fn a_question_at_rest_shows_until_it_is_answered() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(60);
    let at_rest = [&rule, "❯ ", &rule, "  ⏵⏵ auto mode on"];
    let asks = || live(&conversation, gardener(IDLE)).dialog.is_some();
    host.show("w1:p1", &at_rest);
    while asks() || host.reads() == 0 {}
    let panel = "▔".repeat(60);
    let question = [
        &panel,
        "  Switch model?",
        "",
        "  ❯ 1. Yes, switch to Sonnet 5.6",
        "    2. No, go back",
        "",
        "  enter to confirm · esc to cancel",
    ];
    host.show("w1:p1", &question);
    let (id, _) = conversation.add("Water them", None);
    conversation.hold(id);
    for look in 0..4 {
        assert!(asks(), "look {look}");
    }
    host.show("w1:p1", &at_rest);
    assert!(!asks());
}

/// Another Claude Code on the same session in the same pane: what the one
/// before it ran, and ran at, ended with it.
#[test]
fn a_new_process_in_the_same_pane_starts_with_nothing() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(40);
    let shown = [&rule, "❯ ", &rule, "  ⏵⏵ accept edits on · 2 shells"];
    host.show("w1:p1", &shown);
    let before = live(&conversation, gardener(IDLE));
    assert!(before.background.is_some());
    assert_eq!(Some("acceptEdits"), conversation.runs().mode.as_deref());
    // It ended: Herdr no longer lists it.
    for _ in 0..2 {
        let nobody = || Ok(AgentLiveState::Running { agents: vec![] });
        conversation.look(Some(nobody)).expect("a look");
    }
    host.show("w1:p1", &["Claude Code v2.1.358"]);
    let next = live(&conversation, gardener(IDLE));
    assert_eq!(None, next.background);
    assert_eq!(None, conversation.runs().mode);
}

/// The footer counts commands, agents and workflows together. A workflow marked
/// as failed may still run, and is counted, or have ended, and isn't: the log
/// knows the commands.
#[test]
fn commands_are_counted_right_beside_a_stopped_workflow() {
    let call = |id: &str| {
        format!(
            r#"{{"type":"assistant","message":{{"role":"assistant","model":"claude-opus-5-6","content":[{{"type":"tool_use","id":"{id}","name":"Bash","input":{{"command":"sleep 70","description":"Wait for {id}","run_in_background":true}}}}]}}}}"#
        )
    };
    let started = |id: &str| {
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{id}","content":"Command running in background"}}]}},"toolUseResult":{{"backgroundTaskId":"task-{id}"}}}}"#
        )
    };
    let garden = Garden::new(&[
        &user("Check the notes"),
        &call("rain"),
        &started("rain"),
        &call("sun"),
        &started("sun"),
        ANSWER,
    ]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let shells = |tasks: i32, mark: &str| {
        let rule = "─".repeat(60);
        let footer = format!("  ⏵⏵ auto mode on · {tasks} background tasks · ↓ to manage");
        let stopped = match mark {
            "" => "  ◯ never-mind  ██████  6/6 · 23s".to_string(),
            mark => format!("  {mark}◯ \u{1B}[0mnever-mind  ▰▰▰▱▱▱  3/6 · 23s"),
        };
        let runs = "  \u{1B}[90m◯ \u{1B}[0mrelease-notes  ▰▰▱▱▱▱  3/8 · 27s";
        let box_ = [&rule, "❯ ", &rule, &footer, "", &stopped, runs];
        host.show("w1:p1", &box_);
        let agents = vec![gardener(WORKING)];
        let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
        match look.expect("a look").live {
            Some(AgentConversationLive::Agent(live)) => match live.background {
                Some(AgentConversationBackground::Claude { shells, titles, .. }) => {
                    assert_eq!(vec!["Wait for rain", "Wait for sun"], titles);
                    shells
                }
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    };
    let red = "\u{1B}[38;2;255;107;128m";
    assert_eq!(2, shells(4, "\u{1B}[90m"), "both run");
    assert_eq!(2, shells(3, red), "it was stopped");
    assert_eq!(2, shells(4, red), "an agent of it failed, and it goes on");
    // herdr-core keeps no colours.
    assert_eq!(2, shells(3, ""), "it is through");
    assert_eq!(
        1,
        shells(2, red),
        "a command that ended is not in the log yet"
    );
}

/// The footer counts agents and workflows with the commands, also those that a
/// low window has no rows for. The log knows of them.
#[test]
fn work_out_of_sight_is_not_taken_for_commands() {
    let started = |id: &str, result: &str| {
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{id}","content":"Launched"}}]}},"toolUseResult":{result}}}"#
        )
    };
    let call = |id: &str, name: &str| {
        format!(
            r#"{{"type":"assistant","message":{{"role":"assistant","model":"claude-opus-5-6","content":[{{"type":"tool_use","id":"{id}","name":"{name}","input":{{"description":"Look at {id}","run_in_background":true}}}}]}}}}"#
        )
    };
    let garden = Garden::new(&[
        &user("Check the notes"),
        &call("rain", "Bash"),
        &started("rain", r#"{"backgroundTaskId":"b1"}"#),
        &call("beds", "Agent"),
        &started(
            "beds",
            r#"{"isAsync":true,"status":"async_launched","agentId":"a1"}"#,
        ),
        &call("bugs", "Agent"),
        &started(
            "bugs",
            r#"{"isAsync":true,"status":"async_launched","agentId":"a2"}"#,
        ),
        ANSWER,
    ]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(60);
    let footer = "  ⏵⏵ auto mode on · 3 background tasks · ↓ to manage";
    let seen = |rows: &[&str]| {
        let shown = [&[rule.as_str(), "❯ ", &rule, footer], rows].concat();
        host.show("w1:p1", &shown);
        match live(&conversation, gardener(WORKING)).background {
            Some(AgentConversationBackground::Claude {
                agents,
                more_agents,
                shells,
                ..
            }) => (agents.len(), more_agents, shells),
            other => panic!("{other:?}"),
        }
    };
    let row = "  ◯ general-purpose  Look at beds  9s · ↑ 1.0k tokens";
    assert_eq!((0, 2, 1), seen(&[]));
    assert_eq!((1, 1, 1), seen(&["", "  ● main", row]));
    assert_eq!((2, 0, 1), seen(&["", "  ● main", row, row]));
}

/// A low window has no room for the work's rows, and Claude Code says only
/// once that it waits: there the log tells that the turn is over.
#[test]
fn in_a_low_window_the_log_tells_that_it_waits() {
    let waits =
        r#"{"type":"system","subtype":"turn_duration","durationMs":900,"pendingWorkflowCount":1}"#;
    let garden = Garden::new(&[&user("Check the notes"), ANSWER, waits]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let status = || {
        let agents = vec![gardener(WORKING)];
        let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
        match look.expect("a look").live {
            Some(AgentConversationLive::Agent(live)) => live.status,
            other => panic!("{other:?}"),
        }
    };
    let rule = "─".repeat(60);
    let show = |said: &[&str]| {
        let shown = [&rule, "❯ ", &rule, "  ⏵⏵ auto mode on"];
        host.show("w1:p1", &[said, &shown].concat());
    };
    // A command in the background ended, and the same workflow goes on.
    garden.write(&[
        r#"{"type":"user","origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<status>completed</status>\n<summary>Background command \"Wait\" completed (exit code 0)</summary>\n</task-notification>"}}"#,
    ]);
    show(&["✽ Weeding… (1s)", ""]);
    assert_eq!(WORKING, status());
    garden.write(&[&assistant("Noted.")]);
    show(&["● Noted.", ""]);
    assert_eq!(WORKING, status(), "the turn's end is not in the log yet");
    garden.write(&[waits]);
    assert_eq!(IDLE, status());
    // Its own commands start no turn, nor does what Claude Code notes.
    garden.write(&[
        r#"{"type":"user","message":{"role":"user","content":"<command-name>/effort</command-name>"}}"#,
        r#"{"type":"user","message":{"role":"user","content":"<local-command-stdout>Kept effort level as high</local-command-stdout>"}}"#,
        r#"{"type":"system","subtype":"away_summary","content":"The notes are nearly checked."}"#,
    ]);
    assert_eq!(IDLE, status());
    // A message does.
    garden.write(&[&user("Plant the beans")]);
    assert_eq!(WORKING, status());
}

/// What Claude Code asks before a switch made during a turn, over its box where
/// it draws without the terminal's alternate screen. Herdr goes on saying that
/// it works, and the keys a client pressed are the question's.
#[test]
fn a_question_asked_during_a_turn_shows_while_it_goes_on() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let live = |status| {
        let agents = vec![gardener(status)];
        let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
        match look.expect("a look").live {
            Some(AgentConversationLive::Agent(live)) => live,
            other => panic!("{other:?}"),
        }
    };
    let rule = "─".repeat(60);
    let turn = ["✽ Weeding… (12s)", ""];
    let asked = [
        "  Switch model?",
        "  Your next response will be slower and use more tokens",
        "",
        "  ❯ 1. Yes, switch to Sonnet 5.6",
        "    2. No, go back",
        "",
        "  enter to confirm · esc to cancel",
        "",
    ];
    let box_ = [&rule, "❯ ", &rule, "  ⏵⏵ auto mode on · esc to interrupt"];
    let panel = "▔".repeat(60);

    host.show("w1:p1", &[&turn[..], &box_].concat());
    let works = live(WORKING);
    assert_eq!((WORKING, None), (works.status, works.dialog));
    assert!(works.working.is_some());
    for screen in [
        [&turn[..], &[&panel], &asked].concat(),
        [&turn[..], &[&rule], &asked, &box_].concat(),
    ] {
        // While a client switches, the question is its own to show.
        host.show("w1:p1", &screen);
        conversation.set_switching(true);
        assert_eq!(None, live(WORKING).dialog);
        let blocked = live(HerdrAgentStatus::Blocked);
        assert_eq!((WORKING, None), (blocked.status, blocked.dialog));
        conversation.set_switching(false);

        let asks = live(WORKING);
        assert_eq!(HerdrAgentStatus::Blocked, asks.status);
        assert_eq!(None, asks.working);
        match asks.dialog {
            Some(AgentConversationDialog::Asked { text, keys, layout }) => {
                assert!(text.contains("Switch model?"), "{text}");
                assert!(!text.contains("auto mode"), "{text}");
                let keys: Vec<&str> = keys.iter().map(|(key, _)| key.as_str()).collect();
                assert_eq!(vec!["1", "2"], keys[..2]);
                assert!(layout.is_some(), "no native card for it");
            }
            other => panic!("its question does not show: {other:?}"),
        }
        host.show("w1:p1", &[&turn[..], &box_].concat());
        let answered = live(WORKING);
        assert_eq!((WORKING, None), (answered.status, answered.dialog));
    }
}

/// herdr-core and Rex may call a session with a panel left open blocked. That
/// asks nothing, and a message closes it, so the session shows as at rest.
#[test]
fn a_panel_left_open_is_no_question() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let live = || {
        let agents = vec![gardener(HerdrAgentStatus::Blocked)];
        let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
        match look.expect("a look").live {
            Some(AgentConversationLive::Agent(live)) => (live.status, live.dialog.is_some()),
            other => panic!("{other:?}"),
        }
    };
    let edge = "▔".repeat(60);
    let workflows = [
        "✻ Waiting for 1 dynamic workflow to finish",
        "",
        "Background update waiting while this panel is open",
        &edge,
        "  Dynamic workflows",
        "  ❯ ✔ release-notes   9s · 2 agents · 2k tokens",
        "",
        "  ↑/↓ to navigate · s to save · enter to view · esc to close",
    ];
    host.show("w1:p1", &workflows);
    assert_eq!((IDLE, false), live());
    let rule = "─".repeat(60);
    let permission = [
        &rule,
        " Bash command",
        "   rm -rf build",
        "",
        " Do you want to proceed?",
        " ❯ 1. Yes",
        "   2. No",
        "",
        " Esc to cancel · Tab to amend",
    ];
    host.show("w1:p1", &permission);
    assert_eq!((HerdrAgentStatus::Blocked, true), live());
}

/// A resting agent's screen is read again after a message that did not get to
/// it: it may be at a question that Herdr doesn't see.
#[test]
fn a_message_turned_away_has_the_next_look_read_the_screen() {
    let garden = Garden::new(&[&user("Plant the beans"), ANSWER]);
    let host = ScreenShell::new(garden.dir.text());
    let conversation = garden.on(host.clone());
    let rule = "─".repeat(40);
    let at_rest = [&rule, "❯ ", &rule, "  ⏵⏵ auto mode on"];
    let blocked = || {
        let agents = vec![gardener(IDLE)];
        let look = conversation.look(Some(move || Ok(AgentLiveState::Running { agents })));
        match look.expect("a look").live {
            Some(AgentConversationLive::Agent(live)) => {
                assert_eq!(
                    live.dialog.is_some(),
                    live.status == HerdrAgentStatus::Blocked
                );
                live.dialog.is_some()
            }
            other => panic!("{other:?}"),
        }
    };
    let panel = "▔".repeat(40);
    let asks = [
        &panel,
        "  Switch model?",
        "",
        "  ❯ 1. Yes, switch to Sonnet 5.6",
        "    2. No, go back",
        "",
        "  enter to confirm · esc to cancel",
    ];
    for turned_away in [AgentConversation::hold, AgentConversation::unsent] {
        host.show("w1:p1", &at_rest);
        while blocked() {}
        assert!(!blocked());
        host.show("w1:p1", &asks);
        let reads = host.reads();
        assert!(!blocked());
        assert_eq!(reads, host.reads(), "nothing says to read it");
        let (id, _) = conversation.add("Water them", None);
        turned_away(&conversation, id);
        assert!(blocked(), "its question does not show");
    }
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
    // So did the model picked in it.
    assert_eq!(Some("Opus 5.5"), runs.model.as_deref());
    assert_eq!(None, conversation.bypass_options().model);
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
