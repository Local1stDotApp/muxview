//! A conversation followed live, as the apps' session screens follow one:
//! the log read from the end as the agent writes it, what Herdr shows of the
//! agent, and the messages typed in the app that the log does not show yet.
//! A screen looks every `pause_ms` and draws what the look found; it holds
//! its own loop, so a screen out of sight stops looking and a closed one
//! leaves nothing behind. What the core remembers about a server is shared
//! by every conversation on it through one `FfiAgentHostMemory`.

use std::sync::{Arc, Mutex, MutexGuard};

use muxview_core::{
    AgentCommandOutput, AgentConversation, AgentConversationBackground, AgentConversationDialog,
    AgentConversationLive, AgentConversationTarget, AgentDialogLayout, AgentHostMemory,
    AgentLiveLook, AgentLiveState, AgentOutboxMessage, AgentOutboxState, AgentRemote,
    ClaudeScreensActivity, ClaudeScreensBackgroundAgent, ClaudeScreensSideQuestion,
    CodexScreensFooter, HerdrAgent, HerdrAgentStatus,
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
/// screens: the sessions opened from the app, the agents it started, the
/// tabs it closed for sitting idle. One per server, kept by the app.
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

    pub fn forget_opened(&self, kind: FfiAgentKind, session_id: String) {
        self.memory.forget_opened(kind.into(), &session_id);
    }

    /// The tabs of these sessions closed after sitting idle past the
    /// prompt cache: a message resumes each in a new tab.
    pub fn note_closed_idle(&self, kind: FfiAgentKind, sessions: Vec<String>) {
        self.memory.note_closed_idle(kind.into(), &sessions);
    }

    pub fn forget_closed_idle(&self, kind: FfiAgentKind, session: String) {
        self.memory.forget_closed_idle(kind.into(), &session);
    }

    pub fn closed_idle(&self, kind: FfiAgentKind, session: String) -> bool {
        self.memory.closed_idle(kind.into(), &session)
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
    Unreachable {
        reason: String,
    },
    NotInstalled,
    /// `resumes`: a message resumes the session in a new tab.
    NotRunning {
        resumes: bool,
    },
    /// Herdr runs, but no agent there runs this conversation.
    Running {
        resumes: bool,
    },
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
    pub working: Option<FfiConversationWorking>,
    pub background: Option<FfiConversationBackground>,
    pub codex_footer: Option<CodexScreensFooter>,
    pub live_look: Option<AgentLiveLook>,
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

/// The line over the box while the agent works; `ends_in_call`: the log ends
/// in a call still running.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiConversationWorking {
    pub activity: ClaudeScreensActivity,
    pub ends_in_call: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum FfiConversationBackground {
    Claude {
        agents: Vec<ClaudeScreensBackgroundAgent>,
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
pub struct AgentOutboxMessage {
    pub id: i32,
    pub text: String,
    pub state: AgentOutboxState,
    pub after: i32,
    pub taken_back: i32,
    pub misses: i32,
}

#[uniffi::remote(Record)]
pub struct AgentCommandOutput {
    pub after: i32,
    pub command: String,
    pub text: String,
}

/// A message on its way, with its name in the app.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiOutboxMessage {
    pub message: AgentOutboxMessage,
    pub tag: Option<String>,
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
    pub revision: i32,
    pub taken_back: Option<FfiTakenBack>,
    pub command_outputs: Vec<AgentCommandOutput>,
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
    /// Earlier text came in: the rows before the ones shown changed too.
    pub from_start: bool,
    /// What Herdr shows of the agent; null while it holds as last given.
    pub live: Option<FfiConversationLive>,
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
    /// Counts the changes to the messages on their way.
    pub outbox_revision: i32,
    /// Messages queued at the desk, without those sent from the app.
    pub queued: Vec<String>,
    /// The log goes back further than what was read.
    pub has_earlier: bool,
    pub command_outputs: Vec<AgentCommandOutput>,
    pub taken_back: Option<FfiTakenBack>,
    /// How long to wait before the next look.
    pub pause_ms: i64,
}

fn live(live: AgentConversationLive) -> FfiConversationLive {
    match live {
        AgentConversationLive::Off => FfiConversationLive::Off,
        AgentConversationLive::Unreachable(reason) => FfiConversationLive::Unreachable { reason },
        AgentConversationLive::NotInstalled => FfiConversationLive::NotInstalled,
        AgentConversationLive::NotRunning { resumes } => {
            FfiConversationLive::NotRunning { resumes }
        }
        AgentConversationLive::Running { resumes } => FfiConversationLive::Running { resumes },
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
                working: agent.working.map(|working| FfiConversationWorking {
                    activity: working.activity,
                    ends_in_call: working.ends_in_call,
                }),
                background: agent.background.map(|background| match background {
                    AgentConversationBackground::Claude {
                        agents,
                        shells,
                        titles,
                    } => FfiConversationBackground::Claude {
                        agents,
                        shells,
                        titles,
                    },
                    AgentConversationBackground::Codex { shells, commands } => {
                        FfiConversationBackground::Codex { shells, commands }
                    }
                }),
                codex_footer: agent.codex_footer,
                live_look: agent.live_look,
            },
        },
    }
}

// endregion

// region The conversation

/// Whether the log the app holds is still the one sent: the conversation's
/// row count at the last look.
#[derive(Default)]
struct Shown {
    rows: Option<u64>,
}

#[derive(uniffi::Object)]
pub struct FfiAgentConversation {
    conversation: Arc<AgentConversation>,
    remote: AgentRemote,
    uses_herdr: bool,
    sender: TranscriptSender,
    shown: Mutex<Shown>,
}

/// A message the app added: its id, and the outbox's revision with it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAdded {
    pub id: i32,
    pub revision: i32,
}

impl FfiAgentConversation {
    fn shown(&self) -> MutexGuard<'_, Shown> {
        self.shown
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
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
        // The log goes over only when it changed since what the app holds.
        let (log_changed, change) = {
            let mut sent = self.shown();
            let same = have.is_some()
                && have == sent.rows.map(|rows| rows as i64)
                && sent.rows == Some(rows);
            sent.rows = Some(rows);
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
            from_start: found.from_start,
            live: found.live.map(live),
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
            outbox: shown
                .outbox
                .into_iter()
                .map(|(message, tag)| FfiOutboxMessage { message, tag })
                .collect(),
            outbox_revision: shown.revision,
            queued: shown.queued,
            has_earlier: shown.has_earlier,
            command_outputs: self.conversation.command_outputs(),
            taken_back: self
                .conversation
                .taken_back()
                .map(|(index, text)| FfiTakenBack { index, text }),
            pause_ms: self.conversation.pause().as_millis() as i64,
        })
    }

    /// How long to wait before the next look.
    pub fn pause_ms(&self) -> i64 {
        self.conversation.pause().as_millis() as i64
    }

    /// The session shown, or null while a terminal's log is looked for.
    pub fn session_id(&self) -> Option<String> {
        self.conversation.session_id()
    }

    /// The conversation's session as the app has it already (from its
    /// list): the first look reads its log at once, without looking it up.
    pub fn know(&self, session: FfiAgentSession) {
        self.conversation.know(session.into());
    }

    /// A message typed in the app, on its way; `tag` names it in the app.
    pub fn add(&self, text: String, tag: Option<String>) -> FfiAdded {
        let (id, revision) = self.conversation.add(&text, tag.as_deref());
        FfiAdded { id, revision }
    }

    /// A message that waits for the agent to reach its prompt (a session's
    /// first message, or one that resumes a session whose tab was closed).
    pub fn add_waiting(&self, text: String, tag: Option<String>) -> FfiAdded {
        let (id, revision) = self.conversation.add_waiting(&text, tag.as_deref());
        FfiAdded { id, revision }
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
    /// send shows at once.
    pub fn outbox(&self) -> FfiOutboxNow {
        let shown = self.conversation.shown();
        FfiOutboxNow {
            messages: shown
                .outbox
                .into_iter()
                .map(|(message, tag)| FfiOutboxMessage { message, tag })
                .collect(),
            revision: shown.revision,
            taken_back: self
                .conversation
                .taken_back()
                .map(|(index, text)| FfiTakenBack { index, text }),
            command_outputs: self.conversation.command_outputs(),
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
