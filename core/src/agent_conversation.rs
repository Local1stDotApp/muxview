// How a client follows a conversation, so every client follows it the same
// way: the web server uses it directly and the apps through the ffi crate.

use crate::prelude::*;
use std::sync::MutexGuard;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A terminal whose agent began a new conversation from a client: Codex
/// writes its log with the first message, so until then the client follows
/// the terminal. Its log is not the conversation `cleared`, which Herdr may
/// go on naming, and was begun since `since_ms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentAwaiting {
    pub cleared: Option<String>,
    pub since_ms: i64,
}

/// What the clients of one server remember between looks, shared by every
/// conversation open there: the terminals opened for sessions, the
/// terminals that began a new conversation and wait for its log, when a
/// terminal was started, Herdr's word on its hook, and the sessions whose
/// idle tabs were closed. Blocking where it reads the server.
pub struct AgentHostMemory {
    remote: AgentRemote,
    /// `kind|session` → the terminal opened for it.
    opened: Mutex<IndexMap<String, String>>,
    /// When a client started each terminal, by agent id.
    started: Mutex<HashMap<String, i64>>,
    /// Herdr's word on its hook, by agent, and when it was read.
    integrations: Mutex<HashMap<AgentKind, (i64, Option<HerdrIntegrationState>)>>,
    /// `kind/session` of the sessions whose idle tabs were closed.
    closed_idle: Mutex<HashSet<String>>,
    awaiting: Mutex<HashMap<String, AgentAwaiting>>,
}

impl AgentHostMemory {
    /// How long Herdr's word on its hook holds.
    pub const INTEGRATION_LOOK_MS: i64 = 60_000;
    /// How long a terminal waits for the log of the conversation a client
    /// began in it.
    pub const AWAITING_MS: i64 = 12 * 60 * 60 * 1000;

    pub fn new(remote: AgentRemote) -> AgentHostMemory {
        AgentHostMemory {
            remote,
            opened: Mutex::new(IndexMap::new()),
            started: Mutex::new(HashMap::new()),
            integrations: Mutex::new(HashMap::new()),
            closed_idle: Mutex::new(HashSet::new()),
            awaiting: Mutex::new(HashMap::new()),
        }
    }

    pub fn note_started(&self, agent_id: &str) {
        lock(&self.started).insert(agent_id.to_string(), time::now_millis());
    }

    /// A client started `agent_id` within the last minute.
    pub fn started_recently(&self, agent_id: &str) -> bool {
        lock(&self.started)
            .get(agent_id)
            .is_some_and(|at| time::now_millis() - at < 60_000)
    }

    /// Whether Herdr's hook for `kind` is installed and current, asked again
    /// after a while; None if Herdr didn't say. Blocking.
    pub fn integration(&self, kind: AgentKind) -> Option<HerdrIntegrationState> {
        let now = time::now_millis();
        if let Some((at, state)) = lock(&self.integrations).get(&kind)
            && now - at < Self::INTEGRATION_LOOK_MS
        {
            return *state;
        }
        let state = self.remote.integration_state(kind).ok().flatten();
        lock(&self.integrations).insert(kind, (now, state));
        state
    }

    /// Runs `herdr integration install` for `kind`: only once the person has
    /// read what it changes and said yes. Blocking.
    pub fn install_integration(&self, kind: AgentKind) -> Result<()> {
        self.remote.install_integration(kind)?;
        lock(&self.integrations).insert(
            kind,
            (time::now_millis(), Some(HerdrIntegrationState::Current)),
        );
        Ok(())
    }

    /// Notes the sessions whose idle tabs were just closed.
    pub fn note_closed_idle(&self, kind: AgentKind, sessions: &[String]) {
        let mut noted = lock(&self.closed_idle);
        for session in sessions {
            noted.insert(Self::closed_key(kind, session));
        }
    }

    pub fn closed_idle(&self, kind: AgentKind, session: &str) -> bool {
        lock(&self.closed_idle).contains(&Self::closed_key(kind, session))
    }

    pub fn forget_closed_idle(&self, kind: AgentKind, session: &str) {
        lock(&self.closed_idle).remove(&Self::closed_key(kind, session));
    }

    fn closed_key(kind: AgentKind, session: &str) -> String {
        format!("{}/{}", kind.raw_value(), session.to_lowercase())
    }

    /// `agents` of `kind` by the session each one runs: the one Herdr names,
    /// or, for a terminal a client opened that Herdr names no session for,
    /// the session it was opened on. herdr-core hears no session id from
    /// Codex, so the terminal is the session's identity, as in XFiles'
    /// apps. A Claude Code pane that a `/new` or `/clear` typed at the desk
    /// moved on counts for the session it runs now, as in the apps:
    /// otherwise the one before would look as if it still ran there. That
    /// takes Claude Code's `home`; without it (a host whose homes can't be
    /// read), Herdr's word stands. The logs that tell are read at most every
    /// few seconds for a server, unless `follow_now` (a screen's first look,
    /// which shows the session as it runs now at once). Blocking.
    pub fn by_session(
        &self,
        kind: AgentKind,
        agents: &[HerdrAgent],
        home: Option<&AgentHome>,
        follow_now: bool,
    ) -> IndexMap<String, HerdrAgent> {
        let listed: HashSet<String> = agents.iter().map(HerdrAgent::id).collect();
        let opened: Vec<(String, String)> = {
            let mut opened = lock(&self.opened);
            opened.retain(|_, agent| listed.contains(agent));
            opened
                .iter()
                .map(|(key, agent)| (key.clone(), agent.clone()))
                .collect()
        };
        let followed = match home {
            Some(home) if kind == AgentKind::Claude && home.kind == kind => self
                .remote
                .follow_clears(home, agents, follow_now, time::now_millis()),
            _ => agents.to_vec(),
        };
        let mine: Vec<&HerdrAgent> = followed
            .iter()
            .filter(|agent| agent.kind() == Some(kind))
            .collect();
        let mut found: IndexMap<String, HerdrAgent> = IndexMap::new();
        for agent in &mine {
            if let Some(session) = &agent.session_id {
                found
                    .entry(session.to_lowercase())
                    .or_insert_with(|| (*agent).clone());
            }
        }
        let prefix = format!("{}|", kind.raw_value());
        for (key, agent_id) in opened {
            let Some(session) = key.strip_prefix(&prefix) else {
                continue;
            };
            if found.contains_key(session) {
                continue;
            }
            if let Some(agent) = mine
                .iter()
                .find(|agent| agent.id() == agent_id && agent.session_id.is_none())
            {
                found.insert(session.to_string(), (*agent).clone());
            }
        }
        found
    }

    /// Remembers that `agent` was opened to run `session_id`.
    pub fn opened(&self, kind: AgentKind, session_id: &str, agent: &HerdrAgent) {
        lock(&self.opened).insert(
            format!("{}|{}", kind.raw_value(), session_id.to_lowercase()),
            agent.id(),
        );
    }

    /// The terminal opened for `session_id` runs another conversation now.
    pub fn forget_opened(&self, kind: AgentKind, session_id: &str) {
        lock(&self.opened).shift_remove(&format!(
            "{}|{}",
            kind.raw_value(),
            session_id.to_lowercase()
        ));
    }

    pub fn await_new(&self, agent_id: &str, cleared: Option<&str>, since_ms: i64) {
        lock(&self.awaiting).insert(
            agent_id.to_string(),
            AgentAwaiting {
                cleared: cleared.map(str::to_lowercase),
                since_ms,
            },
        );
    }

    pub fn awaiting(&self, agent_id: &str) -> Option<AgentAwaiting> {
        lock(&self.awaiting)
            .get(agent_id)
            .filter(|awaiting| time::now_millis() - awaiting.since_ms < Self::AWAITING_MS)
            .cloned()
    }

    pub fn awaited(&self, agent_id: &str) {
        lock(&self.awaiting).remove(agent_id);
    }
}

/// What a conversation shows: a session's log, or a terminal started from a
/// client whose session is not known yet.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentConversationTarget {
    Session(String),
    /// The terminal's agent id.
    Terminal(String),
}

/// The rows a client shows, as [`AgentConversation::rows`] gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentConversationRows {
    pub entries: Vec<SessionTranscriptEntry>,
    /// Whose words sum up a run of tool calls (`TranscriptFold::summary`).
    pub agent: SessionTranscriptAgent,
    /// Where the run the agent is still in starts
    /// (`TranscriptFold::run_under_way`): it reads as running.
    pub under_way: Option<i32>,
}

/// What Codex's own slash commands sent from a client printed, and where
/// each went: after the conversation's first `after` entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCommandOutput {
    pub after: i32,
    pub command: String,
    pub text: String,
}

/// A message the agent took back after a Stop: its log line, where it sits,
/// and the message sent in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TakenBack {
    index: i32,
    text: String,
    replaced_by: Option<i32>,
}

/// The conversation's agent as a look found it.
struct ShownAgent {
    agent: HerdrAgent,
    /// Herdr's word, or what Claude Code's screen tells where Herdr can't (see
    /// `AgentConversation::shown_agent`).
    status: HerdrAgentStatus,
    /// Its screen with colours, where it was read to tell.
    screen: Option<String>,
}

/// What looks keep between them; one look at a time.
#[derive(Default)]
struct LookState {
    looks: i32,
    /// The terminal the last look read.
    pane: Option<String>,
    /// The last look found the conversation's agent; one look without it
    /// holds what was shown, as Herdr leaves a pane out of a list now and
    /// then.
    had_agent: bool,
    missed: bool,
    /// Claude Code's box has shown in that terminal: it asks nothing more
    /// that Herdr reads as idle (`ClaudeScreens::start_question`).
    box_seen: bool,
}

/// What a message sent from a client needs, held only briefly so a send
/// never waits for a look's reads: the conversation as last read, the
/// messages on their way, and a revision that counts their changes.
#[derive(Default)]
struct Outgoing {
    transcript: Option<Arc<SessionTranscript>>,
    outbox: AgentOutbox,
    /// Each message's name in its client, by outbox id.
    tags: HashMap<i32, String>,
    revision: i32,
    /// Counts the changes to the rows shown: the log, the outputs of
    /// commands, the line taken back.
    rows: u64,
    /// What Codex's own slash commands sent from a client printed, where
    /// each went.
    command_outputs: Vec<AgentCommandOutput>,
    /// Stops the screen read for the last command's output, while it runs.
    command_read: Option<Arc<AtomicBool>>,
    /// The message the agent took back after a Stop, as its log line reads,
    /// and where the line sits. The log keeps it until the next message
    /// replaces it; it is left out meanwhile, as the agent's own screen
    /// leaves it out.
    taken_back: Option<TakenBack>,
    /// The turn a message from a client started, followed to its end.
    turns: AgentTurnWatch,
    /// What each message on its way said, until it reached the agent.
    texts: HashMap<i32, String>,
}

impl Outgoing {
    fn remove(&mut self, id: i32) {
        self.outbox = self.outbox.removing(id);
        self.tags.remove(&id);
    }
}

/// What sends and looks read without waiting for each other. The lock is
/// only ever held for a moment, and nothing else is locked while it is.
#[derive(Default)]
struct Flags {
    /// The session shown; for a terminal started from a client, None until
    /// its log is found.
    session_id: Option<String>,
    /// The log goes back further than what was read, as of the last read:
    /// the reader is busy while a look reads, and a send asks meanwhile.
    has_earlier: bool,
    session: Option<AgentSession>,
    /// Where the conversation goes next: the one a `/new` (or the like)
    /// sent from a client began, or its terminal while that one has no log
    /// yet.
    moved_to: Option<AgentConversationTarget>,
    /// A `/new` sent from a client is being followed; the conversation
    /// before it is not looked at meanwhile.
    following: bool,
    /// Whether the agent sat at its prompt (or was gone) on the last look.
    agent_idle: bool,
    agent_working: bool,
    /// Herdr's word on the agent at the last look.
    last_status: Option<HerdrAgentStatus>,
    /// Stop went from a client: once the agent is back at its prompt, what
    /// it put back in its own box goes to the client's.
    take_back_after_stop: bool,
    /// The last message sent from a client, exactly as typed, and when.
    last_sent: Option<String>,
    last_sent_at: Option<i64>,
    /// When the threads were last searched for the last message (Codex).
    holder_searched_at: i64,
    /// A client is switching the agent's mode, model or effort through its
    /// own pickers: the screen at rest is left to it.
    switching: bool,
    /// What the agent put back in its box after a Stop, for the client's
    /// box; given once.
    take_back_text: Option<String>,
    /// The resting agent's screen is to be read for what it runs, and what
    /// it left running: as it shows up, when a turn ends, after a switch
    /// from a client. Due until a read finds its box.
    screen_due: bool,
    /// What its screen said it runs, where its log doesn't.
    screen_runs: AgentScreenRuns,
    /// The log was searched for its last word on Ultracode before what was
    /// read of it, and what it said.
    ultracode_sought: bool,
    ultracode_before: Option<bool>,
    /// The terminal the agent was last seen in.
    pane: Option<String>,
    /// When the model was last set by hand in the process before this one: a
    /// continued session is back at the model of its last answer.
    model_let_go: Option<SessionTranscriptSaid>,
    /// What Claude Code's screen last showed running in the background,
    /// under its footer; None until a read found its box.
    claude_background: Option<ClaudeScreensBackground>,
    /// Codex's count of background terminals over its box, as last read at
    /// rest.
    codex_background: i32,
    /// What a `/ps` sent from a client named; it holds while Codex's count
    /// stays the same.
    codex_background_commands: Vec<String>,
    /// When a side question (`/btw`) went from a client: Claude Code's
    /// panel for it is looked for even while Herdr calls the agent idle.
    side_asked_at: Option<i64>,
    /// Claude Code's side-question panel showed on the last read of its
    /// screen.
    side_shown: bool,
    /// Earlier text a client asked for: `Some(words)` for the stretch that
    /// holds them (Find), `Some(None)` for the stretch before.
    earlier: Option<Option<String>>,
}

/// One conversation followed live: its log read from the end as the agent
/// writes it, what Herdr shows of the agent running it, and the messages
/// typed in a client that the log does not show yet. A client looks every
/// [`AgentConversation::pause`] and draws what the look found; sends,
/// Stops and the like go through it so the next look knows of them.
///
/// It starts no threads: [`look`](Self::look) takes Herdr's answer from
/// the caller, who may read it while the log is read, and the slow work a
/// send starts comes back as a job for the caller to run off its thread.
///
/// Locks are taken in one order: the look's, then the outgoing messages',
/// then the flags'.
pub struct AgentConversation {
    memory: Arc<AgentHostMemory>,
    remote: AgentRemote,
    /// Whether Herdr keeps sessions running on this server.
    uses_herdr: bool,
    home: AgentHome,
    opened: AgentConversationTarget,
    kind: AgentKind,
    opened_at: i64,
    /// Made at the first look that reads the log: opening and closing a
    /// conversation need none.
    reader: OnceLock<AgentLogReader>,
    look: Mutex<LookState>,
    outgoing: Mutex<Outgoing>,
    flags: Mutex<Flags>,
    /// The sessions `resumable` read, by log path: a list asked for again
    /// reads only what changed. Locked only for a moment, with nothing else.
    resumable: Mutex<IndexMap<String, AgentSession>>,
}

/// What `/resume` offers in a conversation (`AgentConversation::resumable`).
#[derive(Debug, Clone, Default)]
pub struct AgentResumable {
    /// Newest first.
    pub sessions: Vec<AgentSession>,
    /// The agents that run some of them, by session id in lowercase.
    pub running: HashMap<String, HerdrAgent>,
    /// The folder holds more that match.
    pub more: bool,
}

/// Where `AgentConversation::resume` found the session.
#[allow(
    clippy::large_enum_variant,
    reason = "made once a pick and moved straight out; a box would only add an allocation"
)]
#[derive(Debug, Clone, PartialEq)]
pub enum AgentResumed {
    /// In the conversation's own terminal: looks give it as `moved_to`.
    Here,
    /// Not there; the client opens the session's own page. `agent` runs it
    /// in another terminal; without one, the page offers to continue it.
    Apart { agent: Option<HerdrAgent> },
}

/// What one look found that a client draws. The conversation itself (the
/// rows, the messages on their way) is read with
/// [`AgentConversation::shown`] once [`AgentConversation::rows_revision`]
/// or [`AgentConversation::revision`] moves.
#[derive(Debug, Clone, Default)]
pub struct AgentConversationLook {
    /// The session of a terminal started from a client, found on this look.
    pub found: Option<String>,
    /// Where the conversation went: the client moves there.
    pub moved_to: Option<AgentConversationTarget>,
    /// A `/new` is being followed; nothing else was looked at.
    pub following: bool,
    /// Whether a session is known (none: its log is missing, or a terminal
    /// still has none).
    pub has_session: bool,
    /// Earlier text came in: the rows before the ones shown changed too.
    pub from_start: bool,
    /// What Herdr shows of the agent; None while it holds as last given (its
    /// pane left out of Herdr's list once).
    pub live: Option<AgentConversationLive>,
    /// What the session runs, by its log and its screen.
    pub runs: AgentRuns,
    /// What the agent put back in its own box after a Stop from a client.
    pub take_back: Option<String>,
    /// The answer to earlier text asked for.
    pub earlier: Option<AgentConversationEarlier>,
    /// How many turns started from a client have ended so far.
    pub turns_finished: i32,
}

/// Whether earlier text asked for was found, or why it couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentConversationEarlier {
    pub found: bool,
    pub error: Option<String>,
    /// How many entries it put in front of those read before.
    pub entries: i32,
}

/// What Herdr shows of a conversation's agent.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "made once a look and moved straight out; a box would only add an allocation"
)]
pub enum AgentConversationLive {
    /// Herdr keeps no sessions running on this server.
    Off,
    /// Herdr couldn't be asked.
    Unreachable(String),
    /// Herdr isn't installed.
    NotInstalled,
    /// Herdr isn't running; `resumes`: a message resumes the session in a
    /// new tab (its idle tab was closed).
    NotRunning {
        resumes: bool,
    },
    /// Herdr runs, but no agent there runs this conversation.
    Running {
        resumes: bool,
    },
    Agent(AgentConversationAgent),
}

/// The agent as its terminal shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentConversationAgent {
    pub agent: HerdrAgent,
    /// Herdr's word, or blocked where the screen shows a question Herdr
    /// reads as idle, or idle where only a panel of Claude Code's is up, or
    /// where it only waits for its work in the background. The detailed
    /// transcript says itself what goes on under it.
    pub status: HerdrAgentStatus,
    /// The screen of a terminal with no log, nor a session to look for.
    pub screen: Option<String>,
    /// Whether Herdr's hook would tie this terminal to its log.
    pub offer_hook: bool,
    pub dialog: Option<AgentConversationDialog>,
    /// The working line its log never holds. What the terminal draws under
    /// a call (its progress) is there only while the log ends in that call.
    pub working: Option<ClaudeScreensActivity>,
    pub background: Option<AgentConversationBackground>,
}

/// What the agent waits at.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentConversationDialog {
    /// Claude Code's side-question panel, which takes its box's place.
    Side(ClaudeScreensSideQuestion),
    /// A dialog, with the keys that answer it, and Claude Code's sorted for
    /// a native card when it sorts cleanly.
    Asked {
        text: String,
        keys: Vec<(String, String)>,
        layout: Option<AgentDialogLayout>,
    },
}

/// What the agent still runs in the background.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentConversationBackground {
    /// Claude Code's screen counts the shell commands and lists the agents
    /// and the workflows; the log gives the commands' words.
    Claude {
        agents: Vec<ClaudeScreensBackgroundAgent>,
        /// Agents Claude Code's list keeps out of sight ("↓ 7 more").
        more_agents: i32,
        workflows: Vec<ClaudeScreensBackgroundWorkflow>,
        shells: i32,
        titles: Vec<String>,
    },
    /// Codex's screen counts its background terminals; a `/ps` sent from a
    /// client names them while the count holds.
    Codex {
        shells: i32,
        commands: Option<Vec<String>>,
    },
}

/// The conversation as a client shows it, read in one piece.
#[derive(Debug, Clone, Default)]
pub struct AgentConversationShown {
    /// The log as last read.
    pub transcript: Option<Arc<SessionTranscript>>,
    pub session: Option<AgentSession>,
    /// The messages on their way, each with its name in its client.
    pub outbox: Vec<(AgentOutboxMessage, Option<String>)>,
    /// Counts the changes to the messages on their way.
    pub revision: i32,
    /// Messages queued at the desk, without those sent from a client.
    pub queued: Vec<String>,
    /// The log goes back further than what was read.
    pub has_earlier: bool,
}

impl AgentConversation {
    /// Between looks while the agent works or a message is on its way, and
    /// otherwise.
    pub const FAST_LOOK: Duration = Duration::from_millis(700);
    pub const SLOW_LOOK: Duration = Duration::from_millis(2_000);

    /// How long after a side question went from a client its panel is
    /// looked for while Claude Code rests.
    pub const SIDE_WAIT_MS: i64 = 30_000;
    /// A message the log still lacks this long after it went is looked for
    /// in Codex's newer threads, for up to [`Self::HOLDER_UNTIL_MS`], at
    /// most every [`Self::HOLDER_SEARCH_MS`].
    pub const HOLDER_AFTER_MS: i64 = 6_000;
    pub const HOLDER_UNTIL_MS: i64 = 120_000;
    pub const HOLDER_SEARCH_MS: i64 = 5_000;

    pub fn new(
        memory: Arc<AgentHostMemory>,
        remote: AgentRemote,
        uses_herdr: bool,
        home: AgentHome,
        opened: AgentConversationTarget,
    ) -> AgentConversation {
        let flags = Flags {
            session_id: match &opened {
                AgentConversationTarget::Session(id) => Some(id.clone()),
                AgentConversationTarget::Terminal(_) => None,
            },
            ..Flags::default()
        };
        AgentConversation {
            memory,
            remote,
            uses_herdr,
            kind: home.kind,
            home,
            opened,
            opened_at: time::now_millis(),
            reader: OnceLock::new(),
            look: Mutex::new(LookState::default()),
            outgoing: Mutex::new(Outgoing::default()),
            flags: Mutex::new(flags),
            resumable: Mutex::new(IndexMap::new()),
        }
    }

    fn flags(&self) -> MutexGuard<'_, Flags> {
        lock(&self.flags)
    }

    fn reader(&self) -> &AgentLogReader {
        self.reader.get_or_init(|| {
            AgentLogReader::new(AgentLogReader::FIRST_BYTES, AgentLogReader::PAGE_BYTES)
        })
    }

    pub fn kind(&self) -> AgentKind {
        self.kind
    }

    pub fn home(&self) -> &AgentHome {
        &self.home
    }

    /// What the conversation was opened on.
    pub fn opened(&self) -> &AgentConversationTarget {
        &self.opened
    }

    /// The terminal followed until its session is known.
    fn terminal(&self) -> Option<&str> {
        match &self.opened {
            AgentConversationTarget::Terminal(id) => Some(id),
            AgentConversationTarget::Session(_) => None,
        }
    }

    /// The session shown; for a terminal started from a client, None until
    /// its log is found.
    pub fn session_id(&self) -> Option<String> {
        self.flags().session_id.clone()
    }

    /// The conversation's session as the client has it already (its list
    /// read it): the first look reads its log at once, without looking it
    /// up first. Another session, or one after a look found it, is left.
    pub fn know(&self, session: AgentSession) {
        let mut flags = self.flags();
        if flags.session.is_none()
            && flags
                .session_id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(&session.id))
        {
            flags.session = Some(session);
        }
    }

    /// Whether looks follow where the conversation went (a `/new`), and
    /// leave it alone meanwhile: they read neither the log nor Herdr.
    pub fn moving(&self) -> bool {
        let flags = self.flags();
        flags.moved_to.is_some() || flags.following
    }

    /// How long until the next look: sooner while the agent works or a
    /// message is on its way.
    pub fn pause(&self) -> Duration {
        let working = self.flags().agent_working;
        if working || !lock(&self.outgoing).outbox.is_empty() {
            Self::FAST_LOOK
        } else {
            Self::SLOW_LOOK
        }
    }

    /// A message typed in a client, shown at once as on its way until the
    /// log has it. `tag` is the client's own name for it. Gives its id in
    /// the outbox and the first revision that holds it.
    pub fn add(&self, text: &str, tag: Option<&str>) -> (i32, i32) {
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        // Sent since a command's output was asked for: the screen may show
        // either.
        if let Some(read) = out.command_read.take() {
            read.store(true, Ordering::SeqCst);
        }
        let (next, id) = out
            .outbox
            .add(text, AgentOutboxState::Sending, out.transcript.as_deref());
        out.outbox = next;
        if let Some(tag) = tag {
            out.tags.insert(id, tag.to_string());
        }
        out.texts.insert(id, text.to_string());
        // It replaces a message the agent took back: that one stays out
        // until this one is in the log.
        if let Some(back) = &mut out.taken_back {
            back.replaced_by = Some(id);
        }
        out.revision += 1;
        (id, out.revision)
    }

    /// A message that waits for the agent to reach its prompt: the first
    /// message of a session started from a client, or one that resumes a
    /// session whose tab was closed. It shows as waiting until it goes
    /// ([`Self::sending`]).
    pub fn add_waiting(&self, text: &str, tag: Option<&str>) -> (i32, i32) {
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        let (next, id) = out
            .outbox
            .add(text, AgentOutboxState::Waiting, out.transcript.as_deref());
        out.outbox = next;
        if let Some(tag) = tag {
            out.tags.insert(id, tag.to_string());
        }
        out.texts.insert(id, text.to_string());
        out.revision += 1;
        (id, out.revision)
    }

    /// Message `id`, which waited, goes to the agent now.
    pub fn sending(&self, id: i32) {
        self.set_state(id, AgentOutboxState::Waiting, AgentOutboxState::Sending);
    }

    /// Message `id` waits again: the agent asked something before it went.
    pub fn hold(&self, id: i32) {
        self.set_state(id, AgentOutboxState::Sending, AgentOutboxState::Waiting);
        self.flags().screen_due = true;
    }

    fn set_state(&self, id: i32, from: AgentOutboxState, to: AgentOutboxState) {
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        if out.outbox.state(id) == Some(from) {
            out.outbox = out.outbox.with_state(to, id);
            out.revision += 1;
        }
    }

    /// A message from a client reached the agent.
    pub fn note_sent(&self, text: &str) {
        {
            let mut flags = self.flags();
            flags.last_sent = Some(text.to_string());
            flags.last_sent_at = Some(time::now_millis());
        }
        // Its turn is followed to its end; a side question (`/btw`) is
        // answered in Claude Code's panel, beside any turn under way.
        if !ClaudeScreens::is_side_question(text) {
            let mut out = lock(&self.outgoing);
            out.turns = out.turns.sent(text, None, false);
        }
    }

    /// Stop went from a client, its box empty.
    pub fn stopped(&self) {
        self.flags().take_back_after_stop = true;
        let mut out = lock(&self.outgoing);
        out.turns = out.turns.cancelled();
    }

    /// A client is switching the agent's mode, model or effort through the
    /// agent's own pickers, or no longer: while it does, the screen at rest
    /// is not read, nor its pickers taken for a dialog. The next look after
    /// it reads what the session runs now.
    pub fn set_switching(&self, on: bool) {
        let mut flags = self.flags();
        flags.switching = on;
        flags.screen_due |= !on;
    }

    /// A client picked a model in Claude Code's `/model`: the effort the
    /// picker said it runs at, which Claude Code logs only with its next
    /// answer.
    pub fn picked(&self, effort: Option<&str>) {
        let run = self.run();
        if let Some(effort) = effort {
            self.flags().screen_runs.picked(effort, &run);
        }
    }

    /// A client turned Claude Code's Ultracode on or off.
    pub fn picked_ultracode(&self, on: bool) {
        let run = self.run();
        self.flags().screen_runs.picked_ultracode(on, &run);
    }

    /// Reads what the session runs off the agent's screen, where the desk may
    /// have switched it since the last look: for a client's menu that shows
    /// it. Codex's log says it already. Blocking.
    pub fn read_screen(&self, agent: &HerdrAgent) -> Result<AgentRuns> {
        if self.kind != AgentKind::Codex {
            let shown = self.remote.ansi_screen(agent)?;
            let (switching, working) = {
                let flags = self.flags();
                (flags.switching, flags.agent_working)
            };
            if !switching {
                self.read_runs(&shown, working);
            }
        }
        Ok(self.runs())
    }

    /// What the session runs, as of the last look.
    pub fn runs(&self) -> AgentRuns {
        let run = self.run();
        self.flags().screen_runs.shown(self.kind, &run)
    }

    /// What a Claude Code that has to start again for Bypass permissions
    /// starts with on this conversation. It comes back at the model of its
    /// last answer by itself, so only one picked since is named, but neither
    /// at its effort nor with its Ultracode.
    pub fn bypass_options(&self) -> AgentStartOptions {
        let run = self.run();
        let picked = self.flags().screen_runs.picked_model(&run).is_some();
        let runs = self.runs();
        let known = |effort: &String| AgentStartOptions::EFFORTS.contains(&effort.as_str());
        AgentStartOptions {
            mode: Some(AgentStartOptions::BYPASS_MODE.to_string()),
            effort: runs.effort.filter(known),
            model: runs.alias.filter(|_| picked),
            ultracode: runs.ultracode,
        }
    }

    /// The log's word on what the session runs, as last read, and as
    /// `seek_ultracode` found.
    fn run(&self) -> SessionTranscriptRun {
        let log = lock(&self.outgoing).transcript.clone();
        let mut run = log.map_or_else(SessionTranscriptRun::default, |log| log.run.clone());
        let flags = self.flags();
        if run.ultracode.is_none() {
            run.ultracode = flags.ultracode_before;
        }
        if flags.model_let_go == Some(run.model_said) {
            run.picked_model = None;
        }
        run
    }

    /// The client put what the agent took back after a Stop in its box: a
    /// message still waiting in the agent's queue came back with it and is
    /// no longer on its way, and the log's line for it is left out. The
    /// agent's own box holds it still, and a switch may clear it there.
    pub fn took_back(&self, text: &str) {
        if let Some(pane) = self.flags().pane.clone() {
            self.remote.took_back(&pane, text);
        }
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        let back: Vec<i32> = out
            .outbox
            .messages
            .iter()
            .filter(|message| {
                (message.state == AgentOutboxState::Queued
                    || message.state == AgentOutboxState::Sent)
                    && Self::same_text(&message.text, text)
            })
            .map(|message| message.id)
            .collect();
        for id in back {
            out.remove(id);
        }
        let all = out
            .transcript
            .as_deref()
            .map_or(&[][..], |transcript| &transcript.entries[..]);
        if let Some(last) = all.last()
            && last.kind == SessionTranscriptEntryKind::User
            && Self::same_text(&last.text, text)
        {
            out.taken_back = Some(TakenBack {
                index: all.len() as i32 - 1,
                text: last.text.clone(),
                replaced_by: None,
            });
        }
        out.revision += 1;
        out.rows += 1;
    }

    /// Message `id` reached the agent.
    pub fn sent(&self, id: i32) {
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        let in_log = out.outbox.state(id).is_none();
        if out.outbox.state(id) == Some(AgentOutboxState::Sending) {
            out.outbox = out.outbox.with_state(AgentOutboxState::Sent, id);
            out.revision += 1;
        }
        if let Some(text) = out.texts.remove(&id)
            && !ClaudeScreens::is_side_question(&text)
        {
            out.turns = out.turns.sent(&text, Some(id), in_log);
        }
    }

    /// Message `id` did not reach the agent; the client puts it back in its
    /// box. The next look reads the screen: what the agent asks there may be
    /// why, and Herdr doesn't see every question.
    pub fn unsent(&self, id: i32) {
        self.flags().screen_due = true;
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        out.remove(id);
        out.texts.remove(&id);
        if let Some(back) = &mut out.taken_back
            && back.replaced_by == Some(id)
        {
            back.replaced_by = None;
        }
        out.revision += 1;
    }

    /// A side question (`/btw`) went from a client: its panel shows on
    /// Claude Code's screen only.
    pub fn side_asked(&self) {
        self.flags().side_asked_at = Some(time::now_millis());
    }

    /// Asks the next look for the stretch of the log before what was read:
    /// the one that holds `matching`, for Find, or else the one just
    /// before.
    pub fn want_earlier(&self, matching: Option<String>) {
        self.flags().earlier = Some(matching);
    }

    /// How many entries the conversation had when last read: where a
    /// command sent now goes.
    pub fn entries(&self) -> i32 {
        lock(&self.outgoing)
            .transcript
            .as_ref()
            .map_or(0, |transcript| transcript.entries.len() as i32)
    }

    /// Counts the changes to the messages on their way.
    pub fn revision(&self) -> i32 {
        lock(&self.outgoing).revision
    }

    /// Counts the changes to the rows: the log, what commands printed, the
    /// line taken back.
    pub fn rows_revision(&self) -> u64 {
        lock(&self.outgoing).rows
    }

    /// The log's entries as a client shows them: without the line the agent
    /// took back after a Stop, and with what Codex's commands printed where
    /// they were sent (as the person's message, then a note). Empty with
    /// nothing read nor printed.
    pub fn shown_entries(&self) -> Vec<SessionTranscriptEntry> {
        let (shown, outputs, back) = {
            let out = lock(&self.outgoing);
            (
                out.transcript.clone(),
                out.command_outputs.clone(),
                out.taken_back.clone(),
            )
        };
        let mut entries = shown
            .as_deref()
            .map_or(&[][..], |transcript| &transcript.entries[..]);
        if let Some(back) = &back
            && entries.len() as i32 == back.index + 1
            && entries.last().is_some_and(|last| last.text == back.text)
        {
            entries = &entries[..entries.len() - 1];
        }
        Self::with_command_outputs(entries, &outputs)
    }

    /// The rows a client shows ([`AgentConversation::shown_entries`]), with
    /// the agent whose words sum up each run of tool calls and, while it
    /// works, where the run under way starts.
    pub fn rows(&self) -> AgentConversationRows {
        let entries = self.shown_entries();
        let working = self.flags().agent_working;
        let transcript = lock(&self.outgoing).transcript.clone();
        let agent = transcript
            .as_deref()
            .map_or(SessionTranscriptAgent::of(self.kind), |transcript| {
                transcript.agent
            });
        let under_way = transcript.as_deref().and_then(|transcript| {
            TranscriptFold::run_under_way(&entries, &transcript.open_calls, working)
        });
        AgentConversationRows {
            entries,
            agent,
            under_way,
        }
    }

    /// The line the agent took back after a Stop, left out of the rows until
    /// the log moves on: where it sits in the log, and its text.
    pub fn taken_back(&self) -> Option<(i32, String)> {
        lock(&self.outgoing)
            .taken_back
            .as_ref()
            .map(|back| (back.index, back.text.clone()))
    }

    /// What Codex's slash commands sent from a client printed, where each
    /// went.
    pub fn command_outputs(&self) -> Vec<AgentCommandOutput> {
        lock(&self.outgoing).command_outputs.clone()
    }

    /// Whether the log was read, or a command printed something: a client
    /// shows rows then.
    pub fn has_rows(&self) -> bool {
        let out = lock(&self.outgoing);
        out.transcript.is_some() || !out.command_outputs.is_empty()
    }

    /// Whether a message is on its way or a command printed something.
    pub fn waiting(&self) -> bool {
        let out = lock(&self.outgoing);
        !out.outbox.is_empty() || !out.command_outputs.is_empty()
    }

    /// The conversation as last read, with the messages on their way.
    pub fn shown(&self) -> AgentConversationShown {
        let (transcript, outbox, revision) = {
            let out = lock(&self.outgoing);
            let rows: Vec<(AgentOutboxMessage, Option<String>)> = out
                .outbox
                .messages
                .iter()
                .map(|message| (message.clone(), out.tags.get(&message.id).cloned()))
                .collect();
            (out.transcript.clone(), rows, out.revision)
        };
        let messages: Vec<AgentOutboxMessage> =
            outbox.iter().map(|(message, _)| message.clone()).collect();
        // Not the reader: a look holds it while it reads, and the messages
        // on their way show at once.
        let (session, has_earlier) = {
            let flags = self.flags();
            (flags.session.clone(), flags.has_earlier)
        };
        AgentConversationShown {
            queued: Self::desk_queued(transcript.as_deref(), &messages),
            transcript,
            session,
            outbox,
            revision,
            has_earlier,
        }
    }

    /// The log with what Codex's slash commands printed where they were
    /// sent: the command as the person's message, its output as a note, as
    /// Claude Code's own commands show and as the apps show them.
    pub fn with_command_outputs(
        entries: &[SessionTranscriptEntry],
        outputs: &[AgentCommandOutput],
    ) -> Vec<SessionTranscriptEntry> {
        let mut out = entries.to_vec();
        for output in outputs.iter().rev() {
            let at = usize::try_from(output.after.max(0))
                .unwrap_or(0)
                .min(out.len());
            let pair = [
                SessionTranscriptEntry::new(
                    SessionTranscriptEntryKind::User,
                    output.command.clone(),
                ),
                SessionTranscriptEntry::new(SessionTranscriptEntryKind::Note, output.text.clone()),
            ];
            out.splice(at..at, pair);
        }
        out
    }
}

/// Looks for the conversation a message sent from a client began, a few
/// times over; [`run`](Self::run) blocks, so a client runs it off its
/// thread and looks again once it returns. While it runs, looks leave the
/// conversation before it alone.
pub struct AgentConversationFollow {
    conversation: Arc<AgentConversation>,
    tries: usize,
    find: FindConversation,
}

/// One look for the conversation a message began: its session id once found.
type FindConversation = Box<dyn Fn(&AgentConversation) -> Result<Option<String>> + Send>;

impl AgentConversationFollow {
    /// The conversation found, which looks now show; None when none was
    /// found, and the client goes on with the one it has.
    pub fn run(self) -> Option<String> {
        let mut found = None;
        for attempt in 0..self.tries {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(750));
            }
            found = (self.find)(&self.conversation).ok().flatten();
            if found.is_some() {
                break;
            }
        }
        if let Some(target) = &found {
            self.conversation
                .move_to(AgentConversationTarget::Session(target.clone()));
        }
        found
    }
}

impl Drop for AgentConversationFollow {
    fn drop(&mut self) {
        self.conversation.flags().following = false;
    }
}

/// Reads what a Codex slash command sent from a client printed on its
/// screen; [`run`](Self::run) blocks for up to 20 s. A message sent
/// meanwhile cancels it.
pub struct AgentConversationCommandRead {
    conversation: Arc<AgentConversation>,
    agent: HerdrAgent,
    command: String,
    before: Option<Vec<String>>,
    outbox_id: Option<i32>,
    at: i32,
    cancelled: Arc<AtomicBool>,
}

impl AgentConversationCommandRead {
    /// Whether the output came in and the rows changed.
    pub fn run(self) -> bool {
        let asked = self.cancelled.clone();
        let output = self
            .conversation
            .remote
            .codex_command_output(
                &self.agent,
                &self.command,
                self.before.as_deref(),
                20_000,
                move || asked.load(Ordering::SeqCst),
            )
            .ok()
            .flatten();
        let mut guard = lock(&self.conversation.outgoing);
        if self.cancelled.load(Ordering::SeqCst) {
            return false;
        }
        let out = &mut *guard;
        out.command_read = None;
        if let Some(output) = output {
            if let Some(id) = self.outbox_id {
                out.remove(id);
            }
            if self.command.split(' ').next() == Some("/ps") {
                self.conversation.flags().codex_background_commands =
                    CodexCommandOutput::background_commands(&output).unwrap_or_default();
            }
            out.command_outputs.push(AgentCommandOutput {
                after: self.at,
                command: self.command.clone(),
                text: output,
            });
        }
        out.revision += 1;
        out.rows += 1;
        true
    }
}

impl AgentConversation {
    /// Reads what a Codex slash command sent from a client
    /// (`CodexCommandOutput`) printed on its screen, read `before` it was
    /// sent too, and shows it where the command went (`at` entries in): the
    /// command as the person's message from then on, its output as a note
    /// under it. The read runs when the client runs the job.
    pub fn read_command_output(
        self: &Arc<Self>,
        agent: HerdrAgent,
        command: String,
        before: Option<Vec<String>>,
        outbox_id: Option<i32>,
        at: i32,
    ) -> AgentConversationCommandRead {
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Some(previous) = lock(&self.outgoing).command_read.replace(cancelled.clone()) {
            previous.store(true, Ordering::SeqCst);
        }
        AgentConversationCommandRead {
            conversation: self.clone(),
            agent,
            command,
            before,
            outbox_id,
            at,
            cancelled,
        }
    }

    /// A message sent from a client that begins a new conversation in the
    /// same process: Claude Code's `/new`, `/clear` or `/reset`, Grok
    /// Build's `/new`, the Antigravity CLI's `/new` or `/clear`, Codex's
    /// `/new`, `/clear` or `/fork`. The client moves to that conversation
    /// once it is found, as the apps' screen gives way to it; the one before
    /// stays in the list. Codex writes the new log with the first message,
    /// so its client follows the terminal until then (and no job comes
    /// back). Gives the job that looks for the new conversation.
    pub fn follow_if_new(
        self: &Arc<Self>,
        agent: &HerdrAgent,
        text: &str,
        sent_at_ms: i64,
    ) -> Option<AgentConversationFollow> {
        let before = self.session_id();
        if self.kind == AgentKind::Codex && CodexNewSession::starts(text) {
            self.follow_fresh_thread(agent, sent_at_ms);
            None
        } else if AgentProcessSession::moves_on(self.kind)
            && AgentProcessSession::starts_new(text, self.kind)
        {
            let old = before?;
            let agent = agent.clone();
            Some(self.follow(10, move |conversation| {
                conversation.remote.session_after_new(&agent, &old)
            }))
        } else if self.kind == AgentKind::Claude && ClaudeNewSession::starts(text) {
            let old = before?;
            let log = self
                .flags()
                .session
                .as_ref()
                .map(|session| session.path.clone())?;
            let agent = agent.clone();
            // Claude Code writes the new log at once; a slow link gets a few
            // looks.
            Some(self.follow(8, move |conversation| {
                conversation
                    .remote
                    .session_after_clear(&agent, &old, &log, sent_at_ms)
            }))
        } else {
            None
        }
    }

    /// Codex began a new thread in the same process: `/new`, `/clear` or
    /// `/fork`, or "Yes, clear context and implement" under its plan. It
    /// writes the new log with the thread's first message, so the client
    /// follows the terminal until then.
    pub fn follow_fresh_thread(&self, agent: &HerdrAgent, sent_at_ms: i64) {
        let before = self.session_id();
        self.memory
            .await_new(&agent.id(), before.as_deref(), sent_at_ms);
        if let Some(before) = &before {
            self.memory.forget_opened(self.kind, before);
        }
        self.move_to(AgentConversationTarget::Terminal(agent.id()));
    }

    /// The sessions `/resume` offers in this conversation: the folder's
    /// others, newest first, as the CLI's own picker lists them, at most
    /// `limit`. With `words`, those whose title or prompts hold them. A log
    /// without a message yet is left out. Blocking.
    pub fn resumable(&self, words: &str, limit: usize) -> Result<AgentResumable> {
        let known = lock(&self.resumable).clone();
        let listed = self.remote.sessions(&self.home, &known, 0)?;
        let current = self.session_id();
        let is_current = |session: &AgentSession| {
            current
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(&session.id))
        };
        let own = match listed.iter().find(|session| is_current(session)) {
            Some(own) => self
                .remote
                .with_details(std::slice::from_ref(own), std::slice::from_ref(own))?
                .pop(),
            None => None,
        };
        let agents = match self.uses_herdr.then(|| self.remote.live_state()) {
            Some(Ok(AgentLiveState::Running { agents })) => agents,
            _ => Vec::new(),
        };
        let pane = self
            .flags()
            .pane
            .clone()
            .or_else(|| self.terminal().map(str::to_string));
        let running = self
            .memory
            .by_session(self.kind, &agents, Some(&self.home), false);
        // Before the first look only its session tells which pane it is in.
        let cwd = agents
            .iter()
            .find(|agent| Some(agent.id()) == pane)
            .or_else(|| running.get(&current.as_ref()?.to_lowercase()))
            .and_then(|agent| agent.cwd.clone());
        let in_folder =
            |session: &AgentSession| AgentResume::in_folder(session, own.as_ref(), cwd.as_deref());
        let candidates: Vec<AgentSession> = listed
            .into_iter()
            .filter(|session| !is_current(session) && in_folder(session) != Some(false))
            .collect();
        let mut found: Vec<AgentSession> = Vec::new();
        for batch in candidates.chunks(Self::RESUMABLE_BATCH) {
            let read = self.remote.with_details(batch, batch)?;
            let mut known = lock(&self.resumable);
            for session in &read {
                known.insert(session.path.clone(), session.clone());
            }
            drop(known);
            found.extend(read.into_iter().filter(|session| {
                let untitled = session.display_title().is_none();
                // One that only ran `/clear` has nothing to go back to; in a
                // long one the title is out of reach.
                let long = session.size > i64::from(AgentSessionScan::TAIL_BYTES);
                in_folder(session) == Some(true)
                    && (!untitled || long)
                    && (words.trim().is_empty()
                        || AgentSessionSearch::title_matches(session, words))
            }));
            if found.len() > limit {
                break;
            }
        }
        let more = found.len() > limit;
        found.truncate(limit);
        Ok(AgentResumable {
            running: found
                .iter()
                .filter_map(|session| {
                    let id = session.id.to_lowercase();
                    let agent = running.get(&id)?.clone();
                    if Some(agent.id()) == pane && self.cleared(&agent, &id) {
                        return None;
                    }
                    Some((id, agent))
                })
                .collect(),
            sessions: found,
            more,
        })
    }

    /// How many logs `resumable` reads at a time.
    const RESUMABLE_BATCH: usize = 60;

    /// Goes back to session `id`, which `/resume` named or a client's list of
    /// `resumable` gave: in `agent`'s own terminal, with its own `/resume`,
    /// when it rests there; then looks show that session. A session that runs
    /// in another terminal is left there, and an agent at work is not taken
    /// off it: the client opens that session by itself. Blocking.
    pub fn resume(&self, agent: Option<&HerdrAgent>, id: &str) -> Result<AgentResumed> {
        let id = id.to_lowercase();
        let Some(session) = self.remote.session(&self.home, &id)? else {
            return Err(AgentError::herdr(
                HerdrError::NO_SESSION,
                "No session has that id",
            ));
        };
        let old = self.session_id();
        let apart = |agent| Ok(AgentResumed::Apart { agent });
        if !self.uses_herdr {
            return apart(None);
        }
        // No other page may type a message between this look and the move.
        let _keys = agent.map(|agent| self.remote.keys_of(agent));
        let AgentLiveState::Running { agents } = self.remote.live_state()? else {
            return apart(None);
        };
        let running = self
            .memory
            .by_session(self.kind, &agents, Some(&self.home), true)
            .shift_remove(&id)
            .filter(|it| !(agent.is_some_and(|own| own.id() == it.id()) && self.cleared(it, &id)));
        if running.is_some() {
            return apart(running);
        }
        let now = agent.and_then(|agent| agents.iter().find(|other| other.id() == agent.id()));
        let Some(agent) = now else {
            return apart(None);
        };
        let own = self.flags().session.clone();
        let here = AgentResume::in_folder(&session, own.as_ref(), agent.cwd.as_deref());
        let rests = matches!(
            self.shown_agent(agent.clone()).status,
            HerdrAgentStatus::Idle | HerdrAgentStatus::Done
        ) && !self.left_work();
        if here != Some(true) || !rests {
            return apart(None);
        }
        if let Some(holder) = self.remote.codex_holder(&agents, agent, &id) {
            return apart(Some(holder));
        }
        self.flags().following = true;
        let went = self
            .remote
            .resume_in_place(agent, &self.home, old.as_deref(), &id);
        if went.is_ok() {
            if let Some(old) = &old {
                self.memory.forget_opened(self.kind, old);
            }
            self.memory.awaited(&agent.id());
            self.memory.opened(self.kind, &id, agent);
            self.memory.forget_closed_idle(self.kind, &id);
            self.move_to(AgentConversationTarget::Session(id.clone()));
        }
        self.flags().following = false;
        went.map(|()| AgentResumed::Here)
    }

    /// Whether `agent` left session `id` for a new one that has no log yet:
    /// Herdr may go on naming `id` for a Codex after its `/new`.
    fn cleared(&self, agent: &HerdrAgent, id: &str) -> bool {
        let awaiting = self.memory.awaiting(&agent.id());
        awaiting.is_some_and(|it| it.cleared.as_deref() == Some(id))
    }

    fn follow(
        self: &Arc<Self>,
        tries: usize,
        find: impl Fn(&AgentConversation) -> Result<Option<String>> + Send + 'static,
    ) -> AgentConversationFollow {
        self.flags().following = true;
        AgentConversationFollow {
            conversation: self.clone(),
            tries,
            find: Box::new(find),
        }
    }

    fn move_to(&self, target: AgentConversationTarget) {
        self.flags().moved_to = Some(target);
    }

    /// One look: what the log, Herdr and the messages on their way show
    /// now. `live` gives Herdr's answer, where the server keeps sessions
    /// running in Herdr; a client may ask Herdr while the log is read and
    /// hand the answer over here. Blocking.
    pub fn look(
        &self,
        live: Option<impl FnOnce() -> Result<AgentLiveState> + Send>,
    ) -> Result<AgentConversationLook> {
        let mut guard = lock(&self.look);
        let look = &mut *guard;
        let mut found = AgentConversationLook::default();
        let (moved_to, following) = {
            let flags = self.flags();
            (flags.moved_to.clone(), flags.following)
        };
        if moved_to.is_some() {
            found.moved_to = moved_to;
            return Ok(found);
        }
        if following {
            found.following = true;
            return Ok(found);
        }
        // Herdr is asked, and the conversation's agent picked out of its
        // answer, while the log is read: on a slow link the waits overlap.
        // The screen's first look follows a /clear typed at the desk at once.
        let first = look.looks == 0;
        let session = self.session_id();
        let found = std::thread::scope(|scope| {
            let asked = live.filter(|_| self.uses_herdr).map(|live| {
                let session = session.as_deref();
                scope.spawn(move || {
                    let state = live();
                    let agent = match &state {
                        Ok(AgentLiveState::Running { agents }) => {
                            self.agent_in(agents, session, first)
                        }
                        _ => None,
                    };
                    (state, agent)
                })
            });
            let landed = self.look_at_log(look, &mut found)?;
            found.live = match asked {
                Some(asked) => {
                    let (state, agent) = asked.join().unwrap_or_else(|_| {
                        (
                            Err(AgentError::Other("Herdr's answer was lost".into())),
                            None,
                        )
                    });
                    self.live(look, state, agent)
                }
                None => self.off(),
            };
            Ok::<_, AgentError>((found, landed))
        })?;
        let (mut found, landed) = found;
        found.runs = self.runs();
        found.take_back = self.flags().take_back_text.take();
        // A turn a client started is followed to its end once the log was
        // read to its end.
        let status = self.flags().last_status;
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        if let Some(landed) = landed {
            out.turns = out.turns.looked(status, out.transcript.as_deref(), &landed);
        }
        found.turns_finished = out.turns.finished;
        Ok(found)
    }

    /// The log's part of a look: the session found or looked up, what is new
    /// in its log read, earlier text asked for read, and the messages on
    /// their way matched against it. Gives the ones that landed, once the log
    /// was read to its end. Blocking.
    fn look_at_log(
        &self,
        look: &mut LookState,
        found: &mut AgentConversationLook,
    ) -> Result<Option<IndexSet<i32>>> {
        if self.session_id().is_none()
            && let Some(session) = self.find_session().ok().flatten()
        {
            found.found = Some(session);
        }
        let wanted = self.session_id();
        // A log found before its first message (a session started from a
        // client) has no folder or title yet: it is read again until it has.
        let unfinished = self
            .flags()
            .session
            .as_ref()
            .is_none_or(|session| session.cwd.is_none() || session.display_title().is_none());
        // Codex begins a new file when a thread is opened again, and Grok
        // Build 2 moves a session of Grok Build 1 into its own place, so
        // their files are listed again now and then.
        let moves = self.kind == AgentKind::Codex || self.kind == AgentKind::Grok;
        if let Some(wanted) = &wanted
            && (unfinished || (moves && look.looks % 15 == 14))
            && let Some(session) = self.remote.session(&self.home, wanted)?
        {
            self.flags().session = Some(session);
        }
        look.looks += 1;
        let current = self.flags().session.clone();
        found.has_session = current.is_some();
        let mut landed: Option<IndexSet<i32>> = None;
        if let Some(current) = &current {
            let run = |lines: &[String]| self.remote.run_packed(lines, 60);
            let mut read_to_end = false;
            match self.reader().read_more(&current.parts(), &run)? {
                AgentLogReaderOutcome::Read { transcript, .. } => {
                    self.read(transcript, false);
                    read_to_end = true;
                }
                AgentLogReaderOutcome::Missing => self.flags().session = None,
                AgentLogReaderOutcome::Unchanged => read_to_end = true,
            }
            let asked = self.flags().earlier.take();
            if let Some(matching) = asked {
                let mut error = None;
                let earlier = match &matching {
                    Some(matching) => self.reader().read_earlier_matching(&run, matching),
                    None => self.reader().read_earlier(&run),
                };
                let earlier = earlier.unwrap_or_else(|failed| {
                    error = Some(failed.message().to_string());
                    None
                });
                // Find waits for this answer, even when nothing further back
                // holds its words.
                found.earlier = Some(AgentConversationEarlier {
                    found: earlier.is_some(),
                    error,
                    entries: earlier.as_ref().map_or(0, |earlier| earlier.entries),
                });
                if let Some(earlier) = earlier {
                    let before = {
                        let mut out = lock(&self.outgoing);
                        let before = users(out.transcript.as_deref());
                        // What a command printed stays where it was sent.
                        for output in &mut out.command_outputs {
                            output.after += earlier.entries;
                        }
                        // The line taken back moves down with the rest.
                        if let Some(back) = &mut out.taken_back {
                            back.index += earlier.entries;
                        }
                        before
                    };
                    self.read(earlier.transcript, true);
                    // What was sent from here still waits after the same
                    // messages.
                    let mut guard = lock(&self.outgoing);
                    let out = &mut *guard;
                    out.outbox = out
                        .outbox
                        .shifted(users(out.transcript.as_deref()) - before);
                    found.from_start = true;
                }
            }
            if read_to_end {
                landed = Some(self.reconcile());
                // The message sent after the one taken back is in the log
                // now, in its place; or the log moved on.
                self.forget_taken_back();
            }
            let more = self.reader().has_earlier();
            self.flags().has_earlier = more;
            // The first look opens the conversation, and has no screen yet.
            if more && look.looks > 1 && self.kind == AgentKind::Claude {
                self.seek_ultracode(&run);
            }
        }
        Ok(landed)
    }

    /// Where the box's edge holds the session's name, nothing on the screen
    /// tells of Ultracode, and the log's last word on it can lie before what
    /// was read: it is looked for there, once.
    fn seek_ultracode(&self, run: &dyn AgentLogReaderRunner) {
        let said = self.run().ultracode.is_some();
        {
            let mut flags = self.flags();
            let known = said || flags.screen_runs.knows_ultracode();
            if flags.ultracode_sought || flags.screen_due || known {
                return;
            }
            flags.ultracode_sought = true;
        }
        if let Ok(before) = self.reader().ultracode_before(run) {
            self.flags().ultracode_before = before;
        }
    }

    /// Matches the messages on their way against the log just read.
    fn reconcile(&self) -> IndexSet<i32> {
        let idle = self.flags().agent_idle;
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        // A command whose output is being read waits for it, rather than
        // leaving as a message the log never got.
        let (next, landed) = out.outbox.reconciling(
            out.transcript.as_deref(),
            idle && out.command_read.is_none(),
        );
        if next != out.outbox {
            out.revision += 1;
        }
        out.outbox = next;
        for id in &landed {
            out.tags.remove(id);
            out.texts.remove(id);
        }
        landed
    }

    /// Lets go of the message taken back once the one sent in its place
    /// has landed or the log moved on.
    fn forget_taken_back(&self) {
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        let Some(back) = &out.taken_back else {
            return;
        };
        let all = out
            .transcript
            .as_deref()
            .map_or(&[][..], |transcript| &transcript.entries[..]);
        let gone = back
            .replaced_by
            .is_some_and(|id| out.outbox.state(id).is_none())
            || all.len() as i32 != back.index + 1
            || all.last().is_some_and(|last| last.text != back.text);
        if gone {
            out.taken_back = None;
            out.rows += 1;
        }
    }

    /// The session of the terminal started from a client, once there is
    /// one: the one Herdr names, or for a Codex, which takes no session id,
    /// the thread begun in its folder since it started that no other agent
    /// runs; Herdr is then told, as its hook would. Blocking.
    fn find_session(&self) -> Result<Option<String>> {
        let Some(id) = self.terminal() else {
            return Ok(None);
        };
        let AgentLiveState::Running { agents } = self.remote.live_state()? else {
            return Ok(None);
        };
        let Some(agent) = agents.iter().find(|agent| agent.id() == id) else {
            return Ok(None);
        };
        // After a /new sent from a client Herdr may go on naming the
        // conversation before it.
        let waiting = self.memory.awaiting(id);
        let cleared = waiting.as_ref().and_then(|waiting| waiting.cleared.clone());
        let named = agent
            .session_id
            .as_ref()
            .map(|session| session.to_lowercase())
            .filter(|session| cleared.as_ref() != Some(session));
        let found = match named {
            Some(found) => found,
            None => {
                let Some(cwd) = &agent.cwd else {
                    return Ok(None);
                };
                if self.kind != AgentKind::Codex {
                    return Ok(None);
                }
                // Only a thread begun since the /new, or for a Codex started
                // from a client, since a little before it opened the
                // conversation (its start comes first).
                let since_ms = waiting
                    .as_ref()
                    .map_or(self.opened_at, |waiting| waiting.since_ms);
                let since = (time::now_millis() - since_ms) as f64 / 1000.0;
                let mut claimed: IndexSet<String> = agents
                    .iter()
                    .filter_map(|agent| agent.session_id.as_ref().map(|id| id.to_lowercase()))
                    .collect();
                claimed.extend(cleared);
                let born = if waiting.is_some() {
                    since
                } else {
                    since + 10.0
                };
                let thread = self.remote.new_codex_session(
                    &self.home,
                    cwd,
                    (since / 60.0) as i32 + 2,
                    &claimed,
                    Some(born),
                )?;
                let Some(thread) = thread.map(|thread| thread.to_lowercase()) else {
                    return Ok(None);
                };
                // A pane that has a session moves on only with "clear".
                let source = agent.session_id.as_ref().map(|_| "clear");
                let _ = self.remote.report(agent, self.kind, &thread, source);
                thread
            }
        };
        self.memory.awaited(id);
        self.memory.opened(self.kind, &found, agent);
        self.flags().session_id = Some(found.clone());
        Ok(Some(found))
    }

    /// Takes the log as it reads now: with what came at its end, or with
    /// `earlier` text before what was read.
    fn read(&self, next: Option<SessionTranscript>, earlier: bool) {
        let before = self.run();
        {
            let mut out = lock(&self.outgoing);
            out.transcript = next.map(Arc::new);
            out.rows += 1;
        }
        let run = self.run();
        let screen_runs = &mut self.flags().screen_runs;
        if earlier {
            screen_runs.read_earlier(&before, &run);
        } else {
            screen_runs.settle(&run);
        }
    }

    /// The agent in `agents` that runs this conversation: the one that runs
    /// `session` (Herdr names it, or a client opened it there), else the
    /// terminal started from a client, while it runs this agent and names no
    /// session but the conversation's: none yet, or the one before a `/new`
    /// there. `first`: a screen's first look, which follows a `/clear` typed
    /// at the desk at once. Blocking.
    fn agent_in(
        &self,
        agents: &[HerdrAgent],
        session: Option<&str>,
        first: bool,
    ) -> Option<HerdrAgent> {
        session
            .and_then(|id| {
                self.memory
                    .by_session(self.kind, agents, Some(&self.home), first)
                    .shift_remove(&id.to_lowercase())
            })
            .or_else(|| {
                let terminal = self.terminal()?;
                let cleared = self
                    .memory
                    .awaiting(terminal)
                    .and_then(|waiting| waiting.cleared)
                    .map(|id| id.to_lowercase());
                agents
                    .iter()
                    .find(|agent| {
                        agent.id() == terminal
                            && agent.kind() == Some(self.kind)
                            && agent.session_id.as_ref().is_none_or(|named| {
                                let named = named.to_lowercase();
                                session.is_none() || cleared.as_ref() == Some(&named)
                            })
                    })
                    .cloned()
            })
    }

    fn live(
        &self,
        look: &mut LookState,
        state: Result<AgentLiveState>,
        agent: Option<HerdrAgent>,
    ) -> Option<AgentConversationLive> {
        let state = match state {
            Ok(state) => state,
            Err(error) => {
                // Unknown, so a message on its way is not given up on.
                let was = {
                    let mut flags = self.flags();
                    flags.agent_idle = false;
                    std::mem::replace(&mut flags.agent_working, false)
                };
                self.working_changed(was, false);
                return Some(AgentConversationLive::Unreachable(
                    error.message().to_string(),
                ));
            }
        };
        // One look without the agent holds what was shown: Herdr leaves a
        // pane out of its list now and then.
        let running = matches!(state, AgentLiveState::Running { .. });
        if agent.is_none() && running && look.had_agent && !look.missed {
            look.missed = true;
            return None;
        }
        look.had_agent = agent.is_some();
        look.missed = false;
        if agent.is_none() {
            // What starts there next is another process.
            look.pane = None;
        }
        if let (AgentLiveState::Running { agents }, Some(agent)) = (&state, &agent)
            && self.kind == AgentKind::Codex
        {
            self.find_holder(agents, agent);
        }
        let agent = agent.map(|agent| self.shown_agent(agent));
        let status = agent.as_ref().map(|shown| shown.status);
        let (was, working) = {
            let mut flags = self.flags();
            flags.last_status = status;
            // A turn that ended may have left work running in the background,
            // and the desk may have switched something while it ran.
            let ended = flags.agent_working && status.is_some_and(HerdrAgentStatus::accepts_prompt);
            flags.screen_due |= ended;
            flags.agent_idle = status.is_none_or(HerdrAgentStatus::accepts_prompt);
            let working = status == Some(HerdrAgentStatus::Working);
            let was = std::mem::replace(&mut flags.agent_working, working);
            (was, working)
        };
        self.working_changed(was, working);
        Some(match (&state, agent) {
            (AgentLiveState::NotInstalled, _) => AgentConversationLive::NotInstalled,
            (AgentLiveState::NotRunning, _) => AgentConversationLive::NotRunning {
                resumes: self.resumes(),
            },
            (AgentLiveState::Running { .. }, Some(shown)) => {
                AgentConversationLive::Agent(self.agent_live(look, shown))
            }
            (AgentLiveState::Running { .. }, None) => AgentConversationLive::Running {
                resumes: self.resumes(),
            },
        })
    }

    /// After a `/new` typed at Codex's desk Herdr goes on naming the
    /// conversation before it, and a message sent from a client meanwhile
    /// went to the new one. A message the log still lacks after a few
    /// seconds is looked for in the threads begun since; the conversation
    /// moves to the one that holds it, and Herdr is told, as its hook would.
    fn find_holder(&self, agents: &[HerdrAgent], agent: &HerdrAgent) {
        let now = time::now_millis();
        let (sent, at) = {
            let flags = self.flags();
            if now - flags.holder_searched_at <= Self::HOLDER_SEARCH_MS {
                return;
            }
            match (&flags.last_sent, flags.last_sent_at) {
                (Some(sent), Some(at)) => (sent.clone(), at),
                _ => return,
            }
        };
        let age = now - at;
        if age <= Self::HOLDER_AFTER_MS || age >= Self::HOLDER_UNTIL_MS {
            return;
        }
        // A slash command never reaches the log; its output is read off the
        // screen.
        if CodexNewSession::starts(&sent) || CodexCommandOutput::is_command(&sent) {
            return;
        }
        let (Some(wanted), Some(cwd)) = (self.session_id(), agent.cwd.clone()) else {
            return;
        };
        if self.flags().session.is_none() {
            return;
        }
        let logged = lock(&self.outgoing)
            .transcript
            .as_deref()
            .is_some_and(|log| {
                log.entries.iter().rev().take(30).any(|entry| {
                    entry.kind == SessionTranscriptEntryKind::User
                        && Self::same_text(&entry.text, &sent)
                })
            });
        if logged {
            return;
        }
        self.flags().holder_searched_at = now;
        let mut claimed: IndexSet<String> = agents
            .iter()
            .filter_map(|agent| agent.session_id.as_ref().map(|id| id.to_lowercase()))
            .collect();
        claimed.insert(wanted.to_lowercase());
        let Ok(Some(holder)) = self
            .remote
            .codex_session_holding(&self.home, &sent, &cwd, &claimed, at, 10)
        else {
            return;
        };
        let _ = self.remote.report(agent, self.kind, &holder, Some("clear"));
        self.flags().moved_to = Some(AgentConversationTarget::Session(holder));
    }

    /// This server closed the session's tab after it sat idle past the
    /// prompt cache: the box stays, as if the tab had, and a message resumes
    /// the session in a new one, as in the apps.
    fn resumes(&self) -> bool {
        let Some(id) = self.session_id() else {
            return false;
        };
        let folder = self
            .flags()
            .session
            .as_ref()
            .is_some_and(|session| session.cwd.is_some());
        folder && self.memory.closed_idle(self.kind, &id)
    }

    /// What the agent put back in its own box after a Stop, to go back to
    /// the client's; None if nothing should.
    fn take_back(&self, input: Option<&ClaudeInputBox>) -> Option<String> {
        let input = input.filter(|input| !input.is_empty())?;
        let sent = self.flags().last_sent.clone();
        match sent {
            Some(sent) if input.shows(&sent) => Some(sent),
            // Typed at the desk: as close as the screen shows it.
            _ if !input.has_stand_ins() => Some(input.text.clone()),
            _ => None,
        }
    }

    fn off(&self) -> Option<AgentConversationLive> {
        let was = {
            let mut flags = self.flags();
            flags.agent_idle = true;
            std::mem::replace(&mut flags.agent_working, false)
        };
        self.working_changed(was, false);
        Some(AgentConversationLive::Off)
    }

    /// Herdr's word on whether the agent works changed: the run under way
    /// reads as running, or no longer, so the rows are made again.
    fn working_changed(&self, was: bool, working: bool) {
        if was != working {
            lock(&self.outgoing).rows += 1;
        }
    }

    /// Whether the log's last turn left agents or workflows running.
    fn left_work(&self) -> bool {
        let log = lock(&self.outgoing).transcript.clone();
        log.is_some_and(|log| log.waits_for_background())
    }

    /// `agent` with the screen of a Claude Code that Herdr says works or is
    /// blocked, and what it is by that. While agents or workflows it started go
    /// on after its turn, its terminal's title, which Herdr goes by, still says
    /// it works; but it waits at its prompt, and takes a message or a switch as
    /// ever. So it does with a panel left open, which herdr-core and Rex may
    /// call blocked (`ClaudeScreens::esc_closes`). Over the detailed transcript
    /// Herdr keeps to its last word.
    fn shown_agent(&self, agent: HerdrAgent) -> ShownAgent {
        let mut status = agent.status;
        let blocked = status == HerdrAgentStatus::Blocked;
        if self.kind != AgentKind::Claude || !blocked && status != HerdrAgentStatus::Working {
            return ShownAgent {
                agent,
                status,
                screen: None,
            };
        }
        let screen = self.remote.ansi_screen(&agent).ok();
        if let Some(coloured) = &screen {
            let shown = ClaudeInputBox::plain_text(coloured);
            if let Some(under) = ClaudeScreens::under_transcript(&shown) {
                status = under;
            } else if blocked && self.flags().switching && ClaudeScreens::switch_menu(&shown) {
                // The client that switches shows that question itself.
                status = HerdrAgentStatus::Working;
            } else if blocked {
                if AgentRemote::has_panel_open(&shown) && !self.remote.asks_behind(&agent) {
                    status = HerdrAgentStatus::Idle;
                }
            } else if self.waits(&shown) {
                status = HerdrAgentStatus::Idle;
            }
        }
        // A switch from a client covers what tells that it waits for a moment.
        if status == HerdrAgentStatus::Working {
            let flags = self.flags();
            if flags.switching && flags.agent_idle {
                status = HerdrAgentStatus::Idle;
            }
        }
        ShownAgent {
            agent,
            status,
            screen,
        }
    }

    /// Whether a Claude Code that Herdr says works waits at its prompt, by its
    /// screen, `shown` without its colours. Where that may leave out the signs
    /// of a turn the log tells; and so it does in a low window, where neither
    /// the rows of the work show nor the words for it.
    fn waits(&self, shown: &str) -> bool {
        if ClaudeScreens::hides_turn(shown) {
            return self.left_work();
        }
        ClaudeScreens::waits_for_background(shown)
            || ClaudeScreens::at_prompt(shown) && self.left_work()
    }

    /// How many agents and workflows go on in the background, by the log.
    fn others_logged(&self) -> i32 {
        let log = lock(&self.outgoing).transcript.clone();
        let tasks = log.iter().flat_map(|log| &log.background);
        let others = tasks.filter(|task| task.kind != SessionTranscriptBackgroundTaskKind::Shell);
        others.count() as i32
    }

    /// Takes what Claude Code's screen shows of its work in the background.
    /// While something stands over its box nothing does; what was last read
    /// holds then, but for agents and workflows that the log has seen end.
    fn note_background(&self, coloured: &str) {
        let shown = ClaudeScreens::background(coloured);
        if shown.is_some() {
            self.flags().claude_background = shown;
            return;
        }
        let runs = self.left_work() || self.others_logged() > 0;
        if !runs && let Some(work) = &mut self.flags().claude_background {
            work.agents.clear();
            work.more_agents = 0;
            work.workflows.clear();
        }
    }

    /// The agent as its terminal shows it: the dialog it waits at, with the
    /// keys that answer it, or the working line its log never holds.
    fn agent_live(&self, look: &mut LookState, shown: ShownAgent) -> AgentConversationAgent {
        let kind = self.kind;
        let remote = &self.remote;
        let ShownAgent {
            agent,
            mut status,
            screen: coloured_now,
        } = shown;
        // Another terminal than before (the session was continued in a new
        // one): what the last one showed, and ran in the background, ended
        // with it.
        let pane = agent.id();
        if look.pane.as_ref() != Some(&pane) {
            let continued = look.pane.replace(pane.clone()).is_some();
            look.box_seen = false;
            let before = self.run().model_said;
            let mut flags = self.flags();
            flags.pane = Some(pane);
            if continued {
                flags.model_let_go = Some(before);
            }
            flags.screen_due = true;
            flags.screen_runs = AgentScreenRuns::default();
            flags.claude_background = None;
            flags.codex_background = 0;
            flags.codex_background_commands = Vec::new();
        }
        let mut dialog: Option<String> = None;
        let mut layout: Option<AgentDialogLayout> = None;
        let mut working: Option<ClaudeScreensActivity> = None;
        let mut side: Option<ClaudeScreensSideQuestion> = None;
        let (switching, due) = {
            let flags = self.flags();
            (flags.switching, flags.screen_due && !flags.switching)
        };
        if status == HerdrAgentStatus::Blocked {
            let read = match &coloured_now {
                Some(coloured) => {
                    let shown = ClaudeInputBox::plain_text(coloured);
                    Ok(AgentRemote::dialog_on(Some(kind), &shown))
                }
                None => remote.dialog_read(&agent),
            };
            if let Ok(read) = read {
                layout = read.layout;
                dialog = Some(read.text);
            }
        } else if status.accepts_prompt()
            && !switching
            && (kind == AgentKind::Codex || kind == AgentKind::Grok)
        {
            // Codex's pickers and questions, Grok's trust question: Herdr
            // reads them as idle.
            let shown = remote.screen(&agent).ok();
            if let Some(shown) = &shown {
                self.read_runs(shown, false);
            }
            if let Some(asked) = shown
                .as_deref()
                .and_then(|shown| AgentScreens::idle_dialog(kind, shown))
            {
                dialog = Some(asked);
                status = HerdrAgentStatus::Blocked;
            }
            // Codex's line over its box: "1 background terminal running".
            if kind == AgentKind::Codex
                && let Some(count) = shown
                    .as_deref()
                    .and_then(CodexScreens::background_terminals)
            {
                let mut flags = self.flags();
                // Another count: the list `/ps` gave no longer holds.
                if usize::try_from(count).ok() != Some(flags.codex_background_commands.len()) {
                    flags.codex_background_commands = Vec::new();
                }
                flags.codex_background = count;
            }
        } else if status.accepts_prompt()
            && (due
                || kind == AgentKind::Claude
                    && (coloured_now.is_some()
                        || !look.box_seen
                        || self.watches_side()
                        || self.watches_background(look)))
        {
            // Nothing while a menu is up: the next look reads it again. Read
            // with its colours, which tell a workflow that ended.
            if let Some(coloured) = coloured_now.or_else(|| remote.ansi_screen(&agent).ok()) {
                let shown = ClaudeInputBox::plain_text(&coloured);
                // Herdr may miss what the detailed transcript's footer says.
                if kind == AgentKind::Claude
                    && let Some(under) = ClaudeScreens::under_transcript(&shown)
                    && !under.accepts_prompt()
                {
                    let shown = ShownAgent {
                        agent,
                        status: under,
                        screen: Some(coloured),
                    };
                    return self.agent_live(look, shown);
                }
                if kind == AgentKind::Claude {
                    self.note_background(&coloured);
                    side = self.note_side(ClaudeScreens::side_question(&shown));
                    if !switching {
                        dialog = AgentScreens::idle_dialog(kind, &shown);
                    }
                    if dialog.is_some() {
                        layout = AgentDialogLayout::claude(&shown);
                        status = HerdrAgentStatus::Blocked;
                        // Read again until its box is back.
                        self.flags().screen_due = true;
                    }
                    look.box_seen |= AgentScreens::input_box(kind, &shown, true).is_some();
                }
                if !switching && self.read_runs(&coloured, false) {
                    self.flags().screen_due = false;
                }
            }
        } else if status == HerdrAgentStatus::Working {
            // Claude Code's screen with its colours: they tell the steps
            // under way over the working line from calls that have ended, and
            // a workflow under way from one that has.
            let coloured = coloured_now;
            let shown = match &coloured {
                Some(coloured) => Some(ClaudeInputBox::plain_text(coloured)),
                None => remote.screen(&agent).ok(),
            };
            if kind == AgentKind::Claude {
                if let Some(coloured) = &coloured {
                    self.note_background(coloured);
                }
                if let Some(shown) = &shown {
                    side = self.note_side(ClaudeScreens::side_question(shown));
                    // What Claude Code asks before a switch made during a
                    // turn, which Herdr sees once the turn is over.
                    if !switching {
                        dialog = AgentScreens::idle_dialog(kind, shown);
                    }
                    if dialog.is_some() {
                        layout = AgentDialogLayout::claude(shown);
                    }
                }
            }
            if let Some(shown) = coloured.as_ref().or(shown.as_ref()).filter(|_| !switching) {
                self.read_runs(shown, true);
            }
            let read = coloured
                .as_deref()
                .and_then(ClaudeScreens::activity_from_ansi)
                .or_else(|| {
                    shown
                        .as_deref()
                        .and_then(|shown| AgentScreens::activity(kind, shown))
                });
            if let Some(mut activity) = read {
                // What the terminal draws under a call still running shows
                // with it.
                let in_call = lock(&self.outgoing)
                    .transcript
                    .as_ref()
                    .and_then(|log| log.entries.last())
                    .is_some_and(|last| {
                        matches!(last.kind, SessionTranscriptEntryKind::Tool { .. })
                    });
                if !in_call {
                    activity.progress = Vec::new();
                }
                working = Some(activity);
            }
            // Only the panel is up: the turn before it ended, and Claude Code
            // waits there as at its prompt.
            if side.is_some() && working.is_none() {
                status = HerdrAgentStatus::Idle;
            }
            if dialog.is_some() {
                status = HerdrAgentStatus::Blocked;
                working = None;
            }
        }
        // After a Stop from a client, what the agent put back in its own box
        // goes to the client's.
        let take_back = {
            let mut flags = self.flags();
            let due = flags.take_back_after_stop && status.accepts_prompt();
            if due {
                flags.take_back_after_stop = false;
            }
            due
        };
        if take_back {
            let input = remote.input_box(&agent).ok().flatten();
            let text = self.take_back(input.as_ref());
            self.flags().take_back_text = text;
        }
        // A terminal with no log, nor a session to look for, shows its
        // screen, as in the apps.
        let screen = match self.terminal() {
            Some(terminal)
                if self.session_id().is_none() && self.memory.awaiting(terminal).is_none() =>
            {
                remote.screen(&agent).ok()
            }
            _ => None,
        };
        let offer_hook = screen.is_some() && self.hook_helps(&agent);
        // Claude Code's side-question panel takes its box's place, as a
        // dialog does, with its own keys.
        let dialog = match (side, dialog) {
            (Some(panel), _) => Some(AgentConversationDialog::Side(panel)),
            (None, Some(text)) => Some(AgentConversationDialog::Asked {
                keys: AgentScreens::dialog_keys(kind, &text),
                text,
                layout,
            }),
            (None, None) => None,
        };
        AgentConversationAgent {
            agent,
            status,
            screen,
            offer_hook,
            dialog,
            working,
            background: self.background(),
        }
    }

    /// Notes what `screen` says the session runs; false when it doesn't say.
    fn read_runs(&self, screen: &str, working: bool) -> bool {
        let run = self.run();
        let mut flags = self.flags();
        flags.screen_runs.read(self.kind, screen, working, &run)
    }

    /// Whether Herdr's hook would tie this terminal to its log, as the apps
    /// offer it: for Claude Code and Codex in Herdr's TUI (herdr-core and
    /// Rex have no hooks), and not for a Codex started from a client, which
    /// is being matched to its log, in its first minute.
    fn hook_helps(&self, agent: &HerdrAgent) -> bool {
        if self.kind != AgentKind::Claude && self.kind != AgentKind::Codex {
            return false;
        }
        if agent.known_by_process() {
            return false;
        }
        if self.kind == AgentKind::Codex && self.memory.started_recently(&agent.id()) {
            return false;
        }
        matches!(
            self.memory.integration(self.kind),
            Some(HerdrIntegrationState::NotInstalled | HerdrIntegrationState::Outdated)
        )
    }

    /// Whether a resting Claude Code's screen is read for its side-question
    /// panel: while one shows, or was just asked.
    fn watches_side(&self) -> bool {
        let flags = self.flags();
        flags.side_shown
            || flags
                .side_asked_at
                .is_some_and(|at| time::now_millis() - at < Self::SIDE_WAIT_MS)
    }

    /// Notes what a read of Claude Code's screen showed of its
    /// side-question panel; gives the panel.
    fn note_side(
        &self,
        side: Option<ClaudeScreensSideQuestion>,
    ) -> Option<ClaudeScreensSideQuestion> {
        self.flags().side_shown = side.is_some();
        if side.is_some() {
            self.flags().side_asked_at = None;
            // The panel shows the side question sent from here; the log never
            // will.
            let mut guard = lock(&self.outgoing);
            let out = &mut *guard;
            let asked: Vec<i32> = out
                .outbox
                .messages
                .iter()
                .filter(|message| ClaudeScreens::is_side_question(&message.text))
                .map(|message| message.id)
                .collect();
            for id in &asked {
                out.remove(*id);
            }
            if !asked.is_empty() {
                out.revision += 1;
            }
        }
        side
    }

    /// Whether a resting Claude Code's screen is read for what it runs in
    /// the background: every other look while the log or the screen says
    /// work went there.
    fn watches_background(&self, look: &LookState) -> bool {
        let logged = lock(&self.outgoing)
            .transcript
            .as_ref()
            .is_some_and(|transcript| !transcript.background.is_empty());
        let shown = self
            .flags()
            .claude_background
            .as_ref()
            .is_some_and(|work| !work.is_empty());
        look.looks % 2 == 0 && (logged || shown)
    }

    /// What the agent still runs in the background, for the block under the
    /// conversation; None when nothing. Claude Code's screen counts the
    /// shell commands and lists the agents and the workflows, and the log
    /// gives the commands' words (the log alone can't tell work that ended
    /// with an earlier process). Codex's screen counts its background
    /// terminals, and a `/ps` sent from a client names them.
    fn background(&self) -> Option<AgentConversationBackground> {
        match self.kind {
            AgentKind::Claude => {
                let work = self
                    .flags()
                    .claude_background
                    .clone()
                    .filter(|work| !work.is_empty())?;
                let mut titles: Vec<String> = if work.shells == 0 {
                    Vec::new()
                } else {
                    lock(&self.outgoing)
                        .transcript
                        .iter()
                        .flat_map(|transcript| &transcript.background)
                        .filter(|task| task.kind == SessionTranscriptBackgroundTaskKind::Shell)
                        .map(|task| task.title.clone())
                        .collect()
                };
                let logged = i32::try_from(titles.len()).unwrap_or(i32::MAX);
                titles.retain(|title| !title.is_empty());
                // The footer counts what a low window has no rows for among the
                // rest. The log knows of it.
                let unseen = (self.others_logged() - work.count() + work.shells)
                    .clamp(0, (work.shells - logged.max(1)).max(0));
                let shells = work.shells - unseen;
                Some(AgentConversationBackground::Claude {
                    agents: work.agents,
                    more_agents: work.more_agents + unseen,
                    workflows: work.workflows,
                    shells: logged.clamp(shells, shells + work.more_shells),
                    titles,
                })
            }
            AgentKind::Codex => {
                let (count, commands) = {
                    let flags = self.flags();
                    (
                        flags.codex_background,
                        flags.codex_background_commands.clone(),
                    )
                };
                if count <= 0 {
                    return None;
                }
                let named = usize::try_from(count).ok() == Some(commands.len());
                Some(AgentConversationBackground::Codex {
                    shells: count,
                    commands: named.then_some(commands),
                })
            }
            _ => None,
        }
    }

    /// The messages queued at the desk, as the log holds them, without the
    /// ones sent from a client: the log may have one while it is still being
    /// handed over, and a long one the log cut with an ellipsis counts by its
    /// start.
    pub fn desk_queued(
        transcript: Option<&SessionTranscript>,
        outbox: &[AgentOutboxMessage],
    ) -> Vec<String> {
        let mut queue: Vec<String> = transcript
            .map(|transcript| transcript.queued.clone())
            .unwrap_or_default();
        for message in outbox {
            if message.state == AgentOutboxState::Waiting {
                continue;
            }
            let typed = squashed(&message.text);
            let index = queue.iter().position(|logged| {
                let held = squashed(logged);
                held == typed
                    || (held.ends_with('…')
                        && text::utf16_len(&held) > 1
                        && typed.starts_with(held.strip_suffix('…').unwrap_or(&held).trim()))
            });
            if let Some(index) = index {
                queue.remove(index);
            }
        }
        queue
    }

    /// Whether the log's line for a message is the message typed: the same
    /// but for tags and white space.
    pub fn same_text(logged: &str, typed: &str) -> bool {
        static TAG: LazyLock<Regex> =
            LazyLock::new(|| Regex::new("<[^>\n]*>").expect("a valid pattern"));
        let squeezed = |text: &str| -> String {
            TAG.replace_all(text, "")
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect()
        };
        squeezed(logged) == squeezed(typed)
    }
}

fn users(transcript: Option<&SessionTranscript>) -> i32 {
    transcript.map_or(0, |transcript| {
        transcript
            .entries
            .iter()
            .filter(|entry| entry.kind == SessionTranscriptEntryKind::User)
            .count() as i32
    })
}

const JAVA_SPACE: &str = r"[ \t\n\x0B\f\r]";

/// A message as the agent's queue shows it: without the tags of what was
/// pasted, its white space squashed to single spaces.
fn squashed(text: &str) -> String {
    static PASTE_TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"</?pasted_content({JAVA_SPACE}[^>]*)?>")).expect("a valid pattern")
    });
    static SPACES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!("{JAVA_SPACE}+")).expect("a valid pattern"));
    let untagged = PASTE_TAG.replace_all(text, " ");
    SPACES.replace_all(untagged.trim(), " ").into_owned()
}
