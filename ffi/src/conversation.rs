//! A conversation followed live, as the apps' session screens follow one:
//! the log read from the end as the agent writes it, what Herdr shows of the
//! agent, and the messages typed in the app that the log does not show yet.
//! A screen looks every `pause_ms` and draws what the look found; it holds
//! its own loop, so a screen out of sight stops looking and a closed one
//! leaves nothing behind. What the core remembers about a server is shared
//! by every conversation on it through one `FfiAgentHostMemory`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use muxview_core::{
    AgentCommandOutput, AgentConversation, AgentConversationBackground, AgentConversationDialog,
    AgentConversationLive, AgentConversationTarget, AgentDialogLayout, AgentHostMemory,
    AgentLiveState, AgentOutboxMessage, AgentOutboxState, AgentRemote, AgentResumed, AgentRuns,
    AgentStartOptions, ClaudeScreensActivity, ClaudeScreensBackgroundAgent,
    ClaudeScreensBackgroundWorkflow, ClaudeScreensSideQuestion, HerdrAgent, HerdrAgentStatus,
    SessionTranscript,
};

use crate::FfiAgentKind;
use crate::error::FfiError;
use crate::log_reader::{FfiTranscriptChange, TranscriptSender};
use crate::remote::{FfiAgentHost, FfiAgentSession, Host};
use crate::screens::FfiDialogKey;
use crate::settings::FfiAgentHome;

type FfiResult<T> = std::result::Result<T, FfiError>;

// region What a server remembers

/// What the core remembers about one server between conversations and
/// screens: the sessions opened from the app, the agents it started, and
/// Herdr's word on its hook. One per server, kept by the app.
#[derive(uniffi::Object)]
pub struct FfiAgentHostMemory {
    memory: Arc<AgentHostMemory>,
}

#[uniffi::export]
impl FfiAgentHostMemory {
    #[uniffi::constructor]
    pub fn new(host: Arc<dyn FfiAgentHost>) -> Arc<Self> {
        Arc::new(FfiAgentHostMemory {
            memory: Arc::new(AgentHostMemory::new(AgentRemote::new(Arc::new(Host(host))))),
        })
    }

    /// An agent the app started a moment ago (its first minute counts).
    pub fn note_started(&self, agent_id: String) {
        self.memory.note_started(&agent_id);
    }

    /// The app opened `session_id` in `agent`'s pane: until Herdr names
    /// that session there, the pane is it.
    pub fn opened(&self, kind: FfiAgentKind, session_id: String, agent: HerdrAgent) {
        self.memory.opened(kind.into(), &session_id, &agent);
    }

    /// Runs `herdr integration install` for `kind`: only once the person has
    /// read what it changes and said yes. Blocking.
    pub fn install_integration(&self, kind: FfiAgentKind) -> FfiResult<()> {
        Ok(self.memory.install_integration(kind.into())?)
    }
}

// endregion

// region What a look finds

/// What a conversation follows: a session, or a terminal started from the
/// app whose session is not known yet.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiConversationTarget {
    Session { id: String },
    Terminal { agent_id: String },
}

impl From<FfiConversationTarget> for AgentConversationTarget {
    fn from(target: FfiConversationTarget) -> Self {
        match target {
            FfiConversationTarget::Session { id } => AgentConversationTarget::Session(id),
            FfiConversationTarget::Terminal { agent_id } => {
                AgentConversationTarget::Terminal(agent_id)
            }
        }
    }
}

impl From<AgentConversationTarget> for FfiConversationTarget {
    fn from(target: AgentConversationTarget) -> Self {
        match target {
            AgentConversationTarget::Session(id) => FfiConversationTarget::Session { id },
            AgentConversationTarget::Terminal(agent_id) => {
                FfiConversationTarget::Terminal { agent_id }
            }
        }
    }
}

/// What Herdr shows of the conversation's agent.
#[allow(
    clippy::large_enum_variant,
    reason = "UniFFI hands it to the app by value once a look; a box would only add an allocation"
)]
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FfiConversationLive {
    /// Herdr keeps no sessions running on this server.
    Off,
    /// Herdr couldn't be asked.
    Unreachable,
    NotInstalled,
    NotRunning,
    /// Herdr runs, but no agent there runs this conversation.
    Running,
    Agent {
        agent: FfiConversationAgent,
    },
}

/// The agent as its terminal shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiConversationAgent {
    pub agent: HerdrAgent,
    pub status: HerdrAgentStatus,
    /// The screen of a terminal with no log, nor a session to look for.
    pub screen: Option<String>,
    /// Whether Herdr's hook would tie this terminal to its log.
    pub offer_hook: bool,
    pub dialog: Option<FfiConversationDialog>,
    pub working: Option<ClaudeScreensActivity>,
    pub background: Option<FfiConversationBackground>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FfiConversationDialog {
    /// Claude Code's side-question panel, in its box's place.
    Side { panel: ClaudeScreensSideQuestion },
    /// A dialog with the keys that answer it, and Claude Code's sorted for a
    /// native card when it sorts cleanly.
    Asked {
        text: String,
        keys: Vec<FfiDialogKey>,
        layout: Option<AgentDialogLayout>,
    },
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FfiConversationBackground {
    Claude {
        agents: Vec<ClaudeScreensBackgroundAgent>,
        more_agents: i32,
        workflows: Vec<ClaudeScreensBackgroundWorkflow>,
        shells: i32,
        titles: Vec<String>,
    },
    Codex {
        shells: i32,
        commands: Option<Vec<String>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiConversationEarlier {
    pub found: bool,
    pub error: Option<String>,
    /// How many entries it put in front of those read before.
    pub entries: i32,
}

#[uniffi::remote(Enum)]
pub enum AgentOutboxState {
    Waiting,
    Sending,
    Sent,
    Queued,
}

#[uniffi::remote(Record)]
pub struct AgentCommandOutput {
    pub after: i32,
    pub command: String,
    pub text: String,
}

/// A message on its way.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiOutboxMessage {
    pub id: i32,
    pub text: String,
    pub state: AgentOutboxState,
}

fn outbox(shown: Vec<(AgentOutboxMessage, Option<String>)>) -> Vec<FfiOutboxMessage> {
    shown
        .into_iter()
        .map(|(message, _)| FfiOutboxMessage {
            id: message.id,
            text: message.text,
            state: message.state,
        })
        .collect()
}

/// The line the agent took back after a Stop: where it sits in the log.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTakenBack {
    pub index: i32,
    pub text: String,
}

/// The messages on their way now, the line taken back and what commands
/// printed: what changes when the app sends, between looks.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiOutboxNow {
    pub messages: Vec<FfiOutboxMessage>,
    pub taken_back: Option<FfiTakenBack>,
    pub command_outputs: Vec<AgentCommandOutput>,
}

/// What the session runs, as the app shows it.
#[uniffi::remote(Record)]
pub struct AgentRuns {
    pub mode: Option<String>,
    pub model: Option<String>,
    pub alias: Option<String>,
    pub effort: Option<String>,
    pub plan: bool,
    pub ultracode: bool,
}

/// What `/resume` offers in a conversation.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiResumable {
    /// Newest first.
    pub sessions: Vec<FfiAgentSession>,
    /// The agents that run some of them, by session id in lowercase.
    pub running: HashMap<String, HerdrAgent>,
    /// The folder holds more that match.
    pub more: bool,
}

/// Where the session picked from `/resume` was taken up.
#[allow(
    clippy::large_enum_variant,
    reason = "UniFFI hands it to the app by value once a pick; a box would only add an allocation"
)]
#[derive(Debug, Clone, uniffi::Enum)]
pub enum FfiResumed {
    /// In the conversation's own terminal: the next look moves there.
    Here,
    /// Not there: the app opens that session's own page. `agent` runs it in
    /// another terminal; null when none does.
    Apart { agent: Option<HerdrAgent> },
}

/// One look, and the conversation as it stands after it.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiConversationLook {
    /// The session of a terminal started from the app, found on this look.
    pub found: Option<String>,
    /// Where the conversation went: the screen moves there.
    pub moved_to: Option<FfiConversationTarget>,
    /// A `/new` is being followed; nothing else was looked at.
    pub following: bool,
    pub has_session: bool,
    /// What Herdr shows of the agent; null while it holds as last given.
    pub live: Option<FfiConversationLive>,
    pub runs: AgentRuns,
    /// What the agent put back in its own box after a Stop from the app.
    pub take_back: Option<String>,
    pub earlier: Option<FfiConversationEarlier>,
    /// How many turns sent from the app have ended with an answer.
    pub turns_finished: i32,
    /// The log changed from what the app holds at `have`: `change` gives it
    /// as a change to that, null when no log was read. Unchanged, the app
    /// keeps what it holds.
    pub log_changed: bool,
    pub change: Option<FfiTranscriptChange>,
    /// What the app holds after this look: its next `have`.
    pub version: i64,
    pub session: Option<FfiAgentSession>,
    pub outbox: Vec<FfiOutboxMessage>,
    /// Messages queued at the desk, without those sent from the app.
    pub queued: Vec<String>,
    /// The log goes back further than what was read.
    pub has_earlier: bool,
    pub command_outputs: Vec<AgentCommandOutput>,
    pub taken_back: Option<FfiTakenBack>,
}

fn live(live: AgentConversationLive) -> FfiConversationLive {
    match live {
        AgentConversationLive::Off => FfiConversationLive::Off,
        AgentConversationLive::Unreachable(_) => FfiConversationLive::Unreachable,
        AgentConversationLive::NotInstalled => FfiConversationLive::NotInstalled,
        AgentConversationLive::NotRunning { .. } => FfiConversationLive::NotRunning,
        AgentConversationLive::Running { .. } => FfiConversationLive::Running,
        AgentConversationLive::Agent(agent) => FfiConversationLive::Agent {
            agent: FfiConversationAgent {
                agent: agent.agent,
                status: agent.status,
                screen: agent.screen,
                offer_hook: agent.offer_hook,
                dialog: agent.dialog.map(|dialog| match dialog {
                    AgentConversationDialog::Side(panel) => FfiConversationDialog::Side { panel },
                    AgentConversationDialog::Asked { text, keys, layout } => {
                        FfiConversationDialog::Asked {
                            text,
                            keys: keys
                                .into_iter()
                                .map(|(label, key)| FfiDialogKey { label, key })
                                .collect(),
                            layout,
                        }
                    }
                }),
                working: agent.working,
                background: agent.background.map(|background| match background {
                    AgentConversationBackground::Claude {
                        agents,
                        more_agents,
                        workflows,
                        shells,
                        titles,
                    } => FfiConversationBackground::Claude {
                        agents,
                        more_agents,
                        workflows,
                        shells,
                        titles,
                    },
                    AgentConversationBackground::Codex { shells, commands } => {
                        FfiConversationBackground::Codex { shells, commands }
                    }
                }),
            },
        },
    }
}

// endregion

// region The conversation

/// What the app holds: the log as the last look gave it, and what shows next
/// to it.
#[derive(Default)]
struct Shown {
    /// The conversation's row count at that look.
    rows: Option<u64>,
    log: Option<Arc<SessionTranscript>>,
    messages: Vec<FfiOutboxMessage>,
    taken_back: Option<FfiTakenBack>,
    command_outputs: Vec<AgentCommandOutput>,
}

impl Shown {
    /// A look under way has read more of the log than the app holds.
    fn is_behind(&self, log: Option<&Arc<SessionTranscript>>) -> bool {
        match (&self.log, log) {
            (Some(held), Some(log)) => !Arc::ptr_eq(held, log),
            (held, log) => held.is_some() != log.is_some(),
        }
    }
}

#[derive(uniffi::Object)]
pub struct FfiAgentConversation {
    conversation: Arc<AgentConversation>,
    remote: AgentRemote,
    uses_herdr: bool,
    sender: TranscriptSender,
    shown: Mutex<Shown>,
}

impl FfiAgentConversation {
    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.shown
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn taken_back(&self) -> Option<FfiTakenBack> {
        self.conversation
            .taken_back()
            .map(|(index, text)| FfiTakenBack { index, text })
    }
}

#[uniffi::export]
impl FfiAgentConversation {
    #[uniffi::constructor]
    pub fn new(
        memory: Arc<FfiAgentHostMemory>,
        host: Arc<dyn FfiAgentHost>,
        home: FfiAgentHome,
        target: FfiConversationTarget,
    ) -> Arc<Self> {
        let remote = AgentRemote::new(Arc::new(Host(host)));
        let uses_herdr = remote.live_allowed();
        let conversation = Arc::new(AgentConversation::new(
            memory.memory.clone(),
            remote.clone(),
            uses_herdr,
            home.into(),
            target.into(),
        ));
        Arc::new(FfiAgentConversation {
            conversation,
            remote,
            uses_herdr,
            sender: TranscriptSender::default(),
            shown: Mutex::new(Shown::default()),
        })
    }

    /// One look. Herdr is asked while the log is read; `have` is the version
    /// of the log the app holds (null: none).
    pub fn look(&self, have: Option<i64>) -> FfiResult<FfiConversationLook> {
        // The core asks Herdr on a thread of its own while it reads the log.
        let found = if self.uses_herdr {
            self.conversation.look(Some(|| self.remote.live_state()))?
        } else {
            self.conversation
                .look(None::<fn() -> muxview_core::Result<AgentLiveState>>)?
        };
        let rows = self.conversation.rows_revision();
        let shown = self.conversation.shown();
        let version = rows as i64;
        let messages = outbox(shown.outbox);
        let taken_back = self.taken_back();
        let command_outputs = self.conversation.command_outputs();
        // The log goes over only when it changed since what the app holds.
        let (log_changed, change) = {
            let mut held = self.shown();
            let same = have.is_some()
                && have == held.rows.map(|rows| rows as i64)
                && held.rows == Some(rows);
            *held = Shown {
                rows: Some(rows),
                log: shown.transcript.clone(),
                messages: messages.clone(),
                taken_back: taken_back.clone(),
                command_outputs: command_outputs.clone(),
            };
            if same {
                (false, None)
            } else {
                let transcript = shown.transcript.as_deref().cloned();
                (true, self.sender.change(transcript, have, version))
            }
        };
        Ok(FfiConversationLook {
            found: found.found,
            moved_to: found.moved_to.map(Into::into),
            following: found.following,
            has_session: found.has_session,
            live: found.live.map(live),
            runs: found.runs,
            take_back: found.take_back,
            earlier: found.earlier.map(|earlier| FfiConversationEarlier {
                found: earlier.found,
                error: earlier.error,
                entries: earlier.entries,
            }),
            turns_finished: found.turns_finished,
            log_changed,
            change,
            version,
            session: shown.session.map(Into::into),
            outbox: messages,
            queued: shown.queued,
            has_earlier: shown.has_earlier,
            command_outputs,
            taken_back,
        })
    }

    /// The conversation's session as the app has it already (from its
    /// list): the first look reads its log at once, without looking it up.
    pub fn know(&self, session: FfiAgentSession) {
        self.conversation.know(session.into());
    }

    /// A message typed in the app, on its way; gives its id.
    pub fn add(&self, text: String) -> i32 {
        self.conversation.add(&text, None).0
    }

    /// A message that waits for the agent to reach its prompt (a session's
    /// first message, or one that resumes a session whose tab was closed).
    pub fn add_waiting(&self, text: String) -> i32 {
        self.conversation.add_waiting(&text, None).0
    }

    /// Message `id`, which waited, goes to the agent now.
    pub fn sending(&self, id: i32) {
        self.conversation.sending(id);
    }

    /// Message `id` waits again: the agent asked something first.
    pub fn hold(&self, id: i32) {
        self.conversation.hold(id);
    }

    /// The messages on their way as they stand now, without a look: what a
    /// send shows at once, next to the log the app holds. A look under way
    /// may have read further: a message it found there stays here until that
    /// look hands the log over, or on a slow link it would show nowhere
    /// meanwhile. What points into the log waits the same way.
    pub fn outbox(&self) -> FfiOutboxNow {
        let shown = self.conversation.shown();
        let mut now = outbox(shown.outbox);
        let mut held = self.shown();
        if held.is_behind(shown.transcript.as_ref()) {
            let before = std::mem::take(&mut held.messages);
            let mut messages = Vec::with_capacity(before.len() + now.len());
            for message in before {
                match now.iter().position(|it| it.id == message.id) {
                    Some(index) => messages.push(now.remove(index)),
                    None => messages.push(FfiOutboxMessage {
                        state: AgentOutboxState::Sent,
                        ..message
                    }),
                }
            }
            messages.append(&mut now);
            now = messages;
        } else {
            held.taken_back = self.taken_back();
            held.command_outputs = self.conversation.command_outputs();
        }
        held.messages = now.clone();
        FfiOutboxNow {
            messages: now,
            taken_back: held.taken_back.clone(),
            command_outputs: held.command_outputs.clone(),
        }
    }

    /// A message from the app reached the agent.
    pub fn note_sent(&self, text: String) {
        self.conversation.note_sent(&text);
    }

    /// Message `id` reached the agent.
    pub fn sent(&self, id: i32) {
        self.conversation.sent(id);
    }

    /// Message `id` did not reach the agent; the app puts it back in its box.
    pub fn unsent(&self, id: i32) {
        self.conversation.unsent(id);
        self.shown().messages.retain(|message| message.id != id);
    }

    /// Stop went from the app, its box empty.
    pub fn stopped(&self) {
        self.conversation.stopped();
    }

    /// The app put what the agent took back after a Stop in its box.
    pub fn took_back(&self, text: String) {
        self.conversation.took_back(&text);
    }

    /// A side question (`/btw`) went from the app.
    pub fn side_asked(&self) {
        self.conversation.side_asked();
    }

    /// The app drives the agent's own pickers, or no longer.
    pub fn set_switching(&self, on: bool) {
        self.conversation.set_switching(on);
    }

    /// The app picked a model in Claude Code's `/model`: the effort its
    /// picker said that model runs at.
    pub fn picked(&self, effort: Option<String>) {
        self.conversation.picked(effort.as_deref());
    }

    /// The app turned Claude Code's Ultracode on or off.
    pub fn picked_ultracode(&self, on: bool) {
        self.conversation.picked_ultracode(on);
    }

    /// Reads what the session runs off the agent's screen, where the desk may
    /// have switched it since the last look: for a menu that shows it.
    pub fn read_screen(&self, agent: HerdrAgent) -> FfiResult<AgentRuns> {
        Ok(self.conversation.read_screen(&agent)?)
    }

    /// What a Claude Code that has to start again for Bypass permissions
    /// starts with on this conversation.
    pub fn bypass_options(&self) -> AgentStartOptions {
        self.conversation.bypass_options()
    }

    /// The next look reads the stretch before what was read, or (with
    /// `matching`) back to the stretch that holds those words.
    pub fn want_earlier(&self, matching: Option<String>) {
        self.conversation.want_earlier(matching);
    }

    /// A message that begins a new conversation in the same process: blocks
    /// while the new one is looked for, and gives it once found (looks show
    /// it then); null when none was, or none is to be followed.
    pub fn follow_if_new(
        &self,
        agent: HerdrAgent,
        text: String,
        sent_at_ms: i64,
    ) -> Option<String> {
        self.conversation
            .follow_if_new(&agent, &text, sent_at_ms)
            .and_then(|follow| follow.run())
    }

    /// The sessions `/resume` offers here: the folder's others, newest first,
    /// those that hold `words`, at most `limit`.
    pub fn resumable(&self, words: String, limit: i32) -> FfiResult<FfiResumable> {
        let found = self
            .conversation
            .resumable(&words, usize::try_from(limit).unwrap_or_default())?;
        Ok(FfiResumable {
            sessions: found.sessions.into_iter().map(Into::into).collect(),
            running: found.running,
            more: found.more,
        })
    }

    /// Goes back to session `id`: in `agent`'s own terminal where it can
    /// (looks show it then), else the app opens that session by itself.
    pub fn resume(&self, agent: Option<HerdrAgent>, id: String) -> FfiResult<FfiResumed> {
        Ok(match self.conversation.resume(agent.as_ref(), &id)? {
            AgentResumed::Here => FfiResumed::Here,
            AgentResumed::Apart { agent } => FfiResumed::Apart { agent },
        })
    }

    /// Codex began a new thread in the same process: looks follow the
    /// terminal until its log is written.
    pub fn follow_fresh_thread(&self, agent: HerdrAgent, sent_at_ms: i64) {
        self.conversation.follow_fresh_thread(&agent, sent_at_ms);
    }

    /// Reads what one of Codex's own slash commands printed, off its screen,
    /// once it settles; blocks while it does. False when nothing came.
    pub fn read_command_output(
        &self,
        agent: HerdrAgent,
        command: String,
        before: Option<Vec<String>>,
        outbox_id: Option<i32>,
        at: i32,
    ) -> bool {
        self.conversation
            .read_command_output(agent, command, before, outbox_id, at)
            .run()
    }
}

// endregion

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::FfiAgentKind;

    const SESSION: &str = "5d0c9a11-7e2b-4c3d-9f10-a1b2c3d4e5f6";

    /// This computer as a server whose Herdr answers only when let.
    struct SlowHerdr {
        home: PathBuf,
        answers: Mutex<bool>,
        changed: Condvar,
    }

    impl SlowHerdr {
        fn let_answer(&self, yes: bool) {
            *self.answers.lock().expect("the gate") = yes;
            self.changed.notify_all();
        }
    }

    impl FfiAgentHost for SlowHerdr {
        fn id(&self) -> String {
            self.home.display().to_string()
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

        fn exec(&self, command: String, _timeout_millis: i64) -> FfiResult<Vec<u8>> {
            if command.contains("herdr ") {
                let answers = self.answers.lock().expect("the gate");
                drop(
                    self.changed
                        .wait_while(answers, |answers| !*answers)
                        .expect("the gate"),
                );
                return Err(FfiError::Io {
                    reason: "no Herdr here".into(),
                });
            }
            let output = Command::new("/bin/sh")
                .arg("-c")
                .arg(command)
                .env("HOME", &self.home)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .expect("a shell");
            Ok(output.stdout)
        }
    }

    struct Garden {
        host: Arc<SlowHerdr>,
        log: PathBuf,
        conversation: Arc<FfiAgentConversation>,
    }

    impl Garden {
        fn new(name: &str) -> Garden {
            let home =
                std::env::temp_dir().join(format!("muxview-ffi-{name}-{}", std::process::id()));
            let folder = home.join(".claude/projects/-home-sam-garden");
            std::fs::create_dir_all(&folder).expect("the log's folder");
            let log = folder.join(format!("{SESSION}.jsonl"));
            std::fs::write(&log, "").expect("the log");
            let host = Arc::new(SlowHerdr {
                home: home.clone(),
                answers: Mutex::new(true),
                changed: Condvar::new(),
            });
            let conversation = FfiAgentConversation::new(
                FfiAgentHostMemory::new(host.clone()),
                host.clone(),
                FfiAgentHome {
                    kind: FfiAgentKind::Claude,
                    path: home.join(".claude").display().to_string(),
                    binary_installed: true,
                },
                FfiConversationTarget::Session { id: SESSION.into() },
            );
            let garden = Garden {
                host,
                log,
                conversation,
            };
            garden.say("Plant the beans");
            garden
        }

        /// The person's message reaches the agent's log.
        fn say(&self, text: &str) {
            let mut log = std::fs::OpenOptions::new()
                .append(true)
                .open(&self.log)
                .expect("the log");
            writeln!(
                log,
                r#"{{"type":"user","message":{{"role":"user","content":"{text}"}},"cwd":"/home/sam/garden"}}"#
            )
            .expect("a line");
        }

        fn on_their_way(&self) -> Vec<(String, AgentOutboxState)> {
            let now = self.conversation.outbox();
            now.messages
                .into_iter()
                .map(|message| (message.text, message.state))
                .collect()
        }

        /// The look under way has read the log up to `text`.
        fn wait_for_the_log(&self, text: &str) {
            let end = Instant::now() + Duration::from_secs(20);
            loop {
                let read = self.conversation.conversation.shown().transcript;
                if read.is_some_and(|log| log.entries.iter().any(|entry| entry.text == text)) {
                    return;
                }
                assert!(Instant::now() < end, "the log was never read");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    impl Drop for Garden {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.host.home);
        }
    }

    #[test]
    fn a_message_found_in_the_log_shows_until_the_app_has_that_log() {
        let garden = Garden::new("landed");
        let first = garden.conversation.look(None).expect("a look");
        let id = garden.conversation.add("Water the beds".into());
        assert_eq!(
            garden.on_their_way(),
            [("Water the beds".to_string(), AgentOutboxState::Sending)]
        );
        // The agent has it, and the next look finds it in the log, but that
        // look still waits for Herdr when the send comes back.
        garden.say("Water the beds");
        garden.host.let_answer(false);
        std::thread::scope(|scope| {
            let look = scope.spawn(|| garden.conversation.look(Some(first.version)));
            garden.wait_for_the_log("Water the beds");
            garden.conversation.sent(id);
            let shown = garden.on_their_way();
            // Another one sent meanwhile comes after it.
            garden.conversation.add("Close the shed".into());
            let both = garden.on_their_way();
            garden.host.let_answer(true);
            let look = look.join().expect("the look").expect("a look");
            assert_eq!(
                shown,
                [("Water the beds".to_string(), AgentOutboxState::Sent)]
            );
            assert_eq!(
                both,
                [
                    ("Water the beds".to_string(), AgentOutboxState::Sent),
                    ("Close the shed".to_string(), AgentOutboxState::Sending)
                ]
            );
            // The log comes with the look, and the message leaves with it.
            let change = look.change.expect("the log");
            assert!(
                change
                    .transcript
                    .entries
                    .iter()
                    .any(|entry| entry.text == "Water the beds")
            );
            assert_eq!(1, look.outbox.len());
        });
        assert_eq!(
            garden.on_their_way(),
            [("Close the shed".to_string(), AgentOutboxState::Sending)]
        );
    }

    #[test]
    fn a_message_that_did_not_arrive_leaves_at_once() {
        let garden = Garden::new("unsent");
        let first = garden.conversation.look(None).expect("a look");
        let id = garden.conversation.add("Water the beds".into());
        assert_eq!(1, garden.on_their_way().len());
        // Something else lands in the log while a look is under way.
        garden.say("Sweep the path");
        garden.host.let_answer(false);
        std::thread::scope(|scope| {
            let look = scope.spawn(|| garden.conversation.look(Some(first.version)));
            garden.wait_for_the_log("Sweep the path");
            garden.conversation.unsent(id);
            let shown = garden.on_their_way();
            garden.host.let_answer(true);
            look.join().expect("the look").expect("a look");
            assert!(shown.is_empty(), "{shown:?}");
        });
    }
}
