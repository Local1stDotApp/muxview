//! The conversations open on pages: each one followed by the core's
//! `AgentConversation` (its log read from the end as the agent writes it,
//! what Herdr shows of the agent running it, and the messages typed on the
//! page that the log does not show yet), sent to the page as server-sent
//! events with only what changed.

use std::sync::{Arc, Mutex, MutexGuard};

use indexmap::{IndexMap, IndexSet};
use muxview_core::json::Json;
use muxview_core::{
    AgentConversation, AgentConversationAgent, AgentConversationBackground,
    AgentConversationDialog, AgentConversationLive, AgentConversationTarget, AgentHome, AgentKind,
    AgentLiveState, AgentSession, ClaudeScreensActivity, ClaudeScreensWorkflowState, HerdrAgent,
    Result, time,
};
use tokio::sync::Notify;

use crate::hosts::{AGENT_PREFIX, Host, terminal_id};
use crate::obj;
use crate::views;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Where a conversation's rows first differ from the ones the page has: the
/// page keeps the rows before it and replaces the rest. Rows are compared as
/// the JSON they are sent as.
pub fn first_change(sent: &[String], items: &[String]) -> usize {
    items
        .iter()
        .zip(sent)
        .take_while(|(item, sent)| item == sent)
        .count()
}

/// One server-sent event, as written on the wire; `id` names the stream a
/// reconnecting browser asks for again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub name: String,
    pub data: String,
    pub id: Option<String>,
}

impl SseEvent {
    pub fn new(name: &str, data: impl Into<String>) -> SseEvent {
        SseEvent {
            name: name.to_string(),
            data: data.into(),
            id: None,
        }
    }

    pub fn with_id(name: &str, data: impl Into<String>, id: &str) -> SseEvent {
        SseEvent {
            id: Some(id.to_string()),
            ..SseEvent::new(name, data)
        }
    }

    pub fn text(&self) -> String {
        let id = self
            .id
            .as_ref()
            .map(|id| format!("id: {id}\n"))
            .unwrap_or_default();
        format!("{id}event: {}\ndata: {}\n\n", self.name, self.data)
    }
}

/// One message on its way, as the page reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxRow {
    pub id: i32,
    pub nonce: Option<String>,
    pub text: String,
    /// `sending`, `sent`, `queued` or `waiting`.
    pub state: String,
}

impl OutboxRow {
    fn json(&self) -> Json {
        obj! {
            "id" => self.id,
            "nonce" => self.nonce.clone(),
            "text" => &self.text,
            "state" => &self.state,
        }
    }
}

/// What the connection that has the stream was sent, so each look sends
/// only what changed; held for a whole look, one look at a time.
#[derive(Default)]
struct Sent {
    /// The conversation's rows as JSON, made at rows revision `rendered`.
    items: Arc<Vec<String>>,
    rendered: Option<u64>,
    sent_items: Arc<Vec<String>>,
    sent_head: Option<String>,
    sent_live: Option<String>,
    sent_runs: Option<String>,
    sent_missing: bool,
    sent_moved: bool,
}

/// Which connection has the stream.
#[derive(Default)]
struct Connection {
    /// Counts the connections that took the stream; only the latest one
    /// looks.
    generation: i32,
    /// When its last connection closed; None while one is open.
    closed_at: Option<i64>,
}

/// One open conversation on the page, followed by the core's
/// `AgentConversation`. Each look sends only what changed. A page whose
/// connection drops takes the same stream up again when its browser
/// reconnects, with its earlier text and its messages on their way.
///
/// Locks are taken in one order: what was sent, then the conversation's
/// own, then the connection's.
pub struct SessionStream {
    pub id: String,
    pub host: Arc<Host>,
    pub home: AgentHome,
    /// What the page opened: a session id, or `agent:<id>` for a terminal
    /// started here.
    pub opened: String,
    pub conversation: Arc<AgentConversation>,
    sent: Mutex<Sent>,
    connection: Mutex<Connection>,
    /// Wakes the stream before its next look is due: something was sent,
    /// or earlier text asked for. A wake while no look waits is kept for
    /// the next wait, once.
    pub wake: Notify,
}

impl SessionStream {
    fn new(id: String, host: Arc<Host>, home: AgentHome, opened: String) -> SessionStream {
        let target = match terminal_id(&opened) {
            Some(terminal) => AgentConversationTarget::Terminal(terminal.to_string()),
            None => AgentConversationTarget::Session(opened.clone()),
        };
        let conversation = Arc::new(AgentConversation::new(
            host.memory.clone(),
            host.remote.clone(),
            host.config.herdr,
            home.clone(),
            target,
        ));
        SessionStream {
            id,
            host,
            home,
            opened,
            conversation,
            sent: Mutex::new(Sent::default()),
            connection: Mutex::new(Connection::default()),
            wake: Notify::new(),
        }
    }

    /// The session shown; for a terminal started here, None until its log
    /// is found.
    pub fn session_id(&self) -> Option<String> {
        self.conversation.session_id()
    }

    pub fn generation(&self) -> i32 {
        lock(&self.connection).generation
    }

    /// When its last connection closed; None while one is open.
    pub fn closed_at(&self) -> Option<i64> {
        lock(&self.connection).closed_at
    }

    /// Takes the stream for a new connection, which is sent everything
    /// again.
    pub fn attach(&self) -> i32 {
        let mut sent = lock(&self.sent);
        sent.sent_items = Arc::default();
        sent.sent_head = None;
        sent.sent_live = None;
        sent.sent_runs = None;
        sent.sent_missing = false;
        sent.sent_moved = false;
        let mut connection = lock(&self.connection);
        connection.generation += 1;
        connection.closed_at = None;
        connection.generation
    }

    /// Connection `generation` closed; a newer one may have taken the
    /// stream already.
    pub fn detach(&self, generation: i32) {
        let mut connection = lock(&self.connection);
        if generation == connection.generation {
            connection.closed_at = Some(time::now_millis());
        }
    }

    pub fn shows(&self, host_id: &str, kind: AgentKind, id: &str) -> bool {
        self.host.config.id == host_id
            && self.home.kind == kind
            && (self.opened.eq_ignore_ascii_case(id)
                || self
                    .session_id()
                    .is_some_and(|session| session.eq_ignore_ascii_case(id)))
    }

    /// How long until the next look: sooner while the agent works or a
    /// message is on its way.
    pub fn pause(&self) -> std::time::Duration {
        self.conversation.pause()
    }

    /// A message typed on the page, shown at once as on its way until the
    /// log has it. `nonce` is the page's own name for it. Gives its id in
    /// the outbox and the first revision that holds it.
    pub fn add(&self, text: &str, nonce: Option<&str>) -> (i32, i32) {
        self.conversation.add(text, nonce)
    }

    /// A message from the page reached the agent.
    pub fn note_sent(&self, text: &str) {
        self.conversation.note_sent(text);
    }

    /// Stop went from the page, its box empty.
    pub fn stopped(&self) {
        self.conversation.stopped();
        self.wake.notify_one();
    }

    /// The page put what the agent took back after a Stop in its box.
    pub fn took_back(&self, text: &str) {
        self.conversation.took_back(text);
        self.wake.notify_one();
    }

    /// Message `id` reached the agent.
    pub fn sent(&self, id: i32) {
        self.conversation.sent(id);
    }

    /// A side question (`/btw`) went from the page.
    pub fn side_asked(&self) {
        self.conversation.side_asked();
        self.wake.notify_one();
    }

    /// Asks the next look for earlier text: the stretch that holds
    /// `matching` (Find), or the one just before.
    pub fn want_earlier(&self, matching: Option<String>) {
        self.conversation.want_earlier(matching);
        self.wake.notify_one();
    }

    /// How many entries the conversation had when last read: where a
    /// command sent now goes.
    pub fn entries(&self) -> i32 {
        self.conversation.entries()
    }

    /// Reads what a Codex slash command sent from the page printed on its
    /// screen, off the server's threads, and shows it where the command
    /// went.
    pub fn read_command_output(
        self: &Arc<Self>,
        agent: HerdrAgent,
        command: String,
        before: Option<Vec<String>>,
        outbox_id: Option<i32>,
        at: i32,
    ) {
        let read = self
            .conversation
            .read_command_output(agent, command, before, outbox_id, at);
        let stream = self.clone();
        tokio::task::spawn_blocking(move || {
            if read.run() {
                stream.wake.notify_one();
            }
        });
    }

    /// Message `id` did not reach the agent; the page puts it back in its
    /// box.
    pub fn unsent(&self, id: i32) {
        self.conversation.unsent(id);
    }

    /// A message sent from the page that begins a new conversation in the
    /// same process: the page moves to it once it is found
    /// (`AgentConversation::follow_if_new`).
    pub fn follow_if_new(self: &Arc<Self>, agent: &HerdrAgent, text: &str, sent_at_ms: i64) {
        match self.conversation.follow_if_new(agent, text, sent_at_ms) {
            Some(follow) => {
                let stream = self.clone();
                tokio::task::spawn_blocking(move || {
                    // Not found: the page goes on with the conversation it has.
                    follow.run();
                    stream.wake.notify_one();
                });
            }
            None => self.wake.notify_one(),
        }
    }

    /// Codex began a new thread in the same process: the page follows the
    /// terminal until its log is written.
    pub fn follow_fresh_thread(&self, agent: &HerdrAgent, sent_at_ms: i64) {
        self.conversation.follow_fresh_thread(agent, sent_at_ms);
        self.wake.notify_one();
    }

    /// What changed since the last look; None once a newer connection took
    /// the stream. Blocking.
    pub fn look(&self, generation: i32) -> Result<Option<Vec<SseEvent>>> {
        let mut guard = lock(&self.sent);
        let sent = &mut *guard;
        if generation != self.generation() {
            return Ok(None);
        }
        let none = None::<fn() -> Result<AgentLiveState>>;
        let found = if !self.host.config.herdr || self.conversation.moving() {
            self.conversation.look(none)?
        } else {
            // The core asks Herdr on a channel of its own while it reads the
            // log: a conversation opened only after one had waited for the
            // other.
            self.conversation
                .look(Some(|| self.host.remote.live_state()))?
        };
        if let Some(target) = found.moved_to {
            if sent.sent_moved {
                return Ok(Some(Vec::new()));
            }
            sent.sent_moved = true;
            let id = match target {
                AgentConversationTarget::Session(id) => id,
                AgentConversationTarget::Terminal(agent) => format!("{AGENT_PREFIX}{agent}"),
            };
            let data = obj! { "id" => id }.to_string();
            return Ok(Some(vec![SseEvent::new("moved", data)]));
        }
        if found.following {
            return Ok(Some(Vec::new()));
        }
        let mut events = Vec::new();
        if let Some(session) = &found.found {
            events.push(SseEvent::new(
                "session",
                obj! { "id" => session }.to_string(),
            ));
        }
        if found.has_session {
            sent.sent_missing = false;
        } else if !sent.sent_missing {
            sent.sent_missing = true;
            events.push(SseEvent::new("missing", "{}"));
        }
        let rows = self.conversation.rows_revision();
        if sent.rendered != Some(rows) {
            sent.rendered = Some(rows);
            sent.items = Arc::new(if self.conversation.has_rows() {
                let rows = self.conversation.rows();
                views::items(&rows.entries, rows.agent, rows.under_way)
                    .iter()
                    .map(Json::to_string)
                    .collect()
            } else {
                Vec::new()
            });
        }
        if (found.has_session || self.conversation.waiting())
            && let Some(event) = self.transcript_event(sent, found.from_start)
        {
            events.push(event);
        }
        if let Some(live) = &found.live
            && let Some(event) = Self::changed(sent, live_payload(live))
        {
            events.push(event);
        }
        let runs = views::session_runs(self.home.kind, &found.runs).to_string();
        if sent.sent_runs.as_ref() != Some(&runs) {
            events.push(SseEvent::new("runs", runs.as_str()));
            sent.sent_runs = Some(runs);
        }
        if let Some(text) = &found.take_back {
            events.push(SseEvent::new(
                "takeBack",
                obj! { "text" => text }.to_string(),
            ));
        }
        // After the rows it read, so the page counts its matches in them
        // first.
        if let Some(earlier) = &found.earlier {
            let data =
                obj! { "found" => earlier.found, "error" => earlier.error.as_ref() }.to_string();
            events.push(SseEvent::new("earlier", data));
            // A failed read is the stream's problem too, as any failed look is.
            if let Some(error) = &earlier.error {
                events.push(SseEvent::new(
                    "problem",
                    obj! { "error" => error }.to_string(),
                ));
            }
        }
        Ok(Some(events))
    }

    fn transcript_event(&self, sent: &mut Sent, from_start: bool) -> Option<SseEvent> {
        let shown = self.conversation.shown();
        let outbox: Vec<OutboxRow> = shown
            .outbox
            .iter()
            .map(|(message, tag)| OutboxRow {
                id: message.id,
                nonce: tag.clone(),
                text: message.text.clone(),
                state: message.state.name().to_lowercase(),
            })
            .collect();
        // Codex keeps a thread's name in its index, not in the log.
        let title = shown
            .transcript
            .as_ref()
            .and_then(|transcript| transcript.title.clone())
            .or_else(|| shown.session.as_ref().and_then(AgentSession::display_title));
        let head = (obj! {
            "title" => title,
            "queued" => shown.queued,
            "earlier" => shown.has_earlier,
            // When the log was last written, in seconds: Continue asks first
            // when that was recent.
            "mtime" => shown.session.as_ref().map(|session| session.mtime),
            "outbox" => outbox.iter().map(OutboxRow::json).collect::<Vec<_>>(),
            "rev" => shown.revision,
        })
        .to_string();
        let from = if from_start {
            0
        } else {
            first_change(&sent.sent_items, &sent.items)
        };
        if !from_start
            && from == sent.items.len()
            && sent.items.len() == sent.sent_items.len()
            && sent.sent_head.as_deref() == Some(head.as_str())
        {
            return None;
        }
        sent.sent_items = sent.items.clone();
        let mut data = format!(
            "{{\"from\":{from},\"total\":{},\"reset\":{from_start},\"head\":{head},\"items\":[",
            sent.items.len()
        );
        data.push_str(&sent.items[from..].join(","));
        data.push_str("]}");
        sent.sent_head = Some(head);
        Some(SseEvent::new("transcript", data))
    }

    fn changed(sent: &mut Sent, payload: Json) -> Option<SseEvent> {
        let text = payload.to_string();
        if sent.sent_live.as_deref() == Some(text.as_str()) {
            return None;
        }
        sent.sent_live = Some(text.clone());
        Some(SseEvent::new("live", text))
    }
}

/// What Herdr shows of the agent, as the page reads it.
fn live_payload(live: &AgentConversationLive) -> Json {
    match live {
        AgentConversationLive::Off => obj! { "herdr" => "off" },
        AgentConversationLive::Unreachable(error) => {
            obj! { "herdr" => "unreachable", "error" => error }
        }
        AgentConversationLive::NotInstalled => obj! { "herdr" => "missing" },
        AgentConversationLive::NotRunning { resumes } => {
            obj! { "herdr" => "stopped", "resumes" => *resumes }
        }
        AgentConversationLive::Running { resumes } => {
            obj! { "herdr" => "running", "resumes" => *resumes }
        }
        AgentConversationLive::Agent(agent) => agent_payload(agent),
    }
}

/// The agent as its terminal shows it: the dialog it waits at, with the
/// keys that answer it, or the working line its log never holds, in parts
/// so the page can count its time on between looks.
fn agent_payload(live: &AgentConversationAgent) -> Json {
    let dialog = live.dialog.as_ref().map(|dialog| match dialog {
        AgentConversationDialog::Side(panel) => obj! {
            "text" => &panel.text,
            "keys" => panel.keys.iter().map(|key| obj! { "label" => &key.label, "key" => &key.key }).collect::<Vec<_>>(),
            "answer" => &panel.answer,
        },
        AgentConversationDialog::Asked { text, keys, layout } => obj! {
            "text" => text,
            "keys" => keys
                .iter()
                .map(|(label, key)| obj! { "label" => label, "key" => key })
                .collect::<Vec<_>>(),
            "layout" => layout.as_ref().map(views::dialog_layout),
        },
    });
    obj! {
        "herdr" => "running",
        "agent" => live.agent.id(),
        "status" => live.status.raw_value(),
        "screen" => live.screen.clone(),
        "offerHook" => live.offer_hook,
        "dialog" => dialog,
        "working" => live.working.as_ref().map(working_payload),
        "background" => live.background.as_ref().map(background_payload),
    }
}

fn working_payload(activity: &ClaudeScreensActivity) -> Json {
    // Every step the terminal draws over its line, as long as it draws it:
    // a call that has come back stays there until something follows it, as
    // at the desk.
    let steps: Vec<Json> = activity
        .steps
        .iter()
        .map(|step| obj! { "title" => &step.title, "under" => step.under.clone() })
        .collect();
    obj! {
        "line" => activity.line(0),
        "verb" => &activity.verb,
        "elapsed" => activity.elapsed,
        "details" => activity.details.clone(),
        "codex" => activity.codex,
        "trailing" => activity.trailing.clone(),
        "notes" => activity.notes.clone(),
        "progress" => activity.progress.clone(),
        "steps" => steps,
    }
}

/// What the agent still runs in the background, for the block under the
/// conversation: Claude Code's agents, how many more its list keeps out of
/// sight, its workflows with how far each has got, and its shell commands;
/// or Codex's terminals.
pub fn background_payload(background: &AgentConversationBackground) -> Json {
    let said = |text: &str| (!text.is_empty()).then(|| text.to_string());
    match background {
        AgentConversationBackground::Claude {
            agents,
            more_agents,
            workflows,
            shells,
            titles,
        } => {
            let agents: Vec<Json> = agents
                .iter()
                .map(|agent| {
                    obj! {
                        "name" => &agent.name,
                        "activity" => said(&agent.activity),
                        "stats" => said(&agent.stats),
                    }
                })
                .collect();
            let workflows: Vec<Json> = workflows
                .iter()
                .map(|workflow| {
                    let state = match workflow.state {
                        ClaudeScreensWorkflowState::Running => "running",
                        ClaudeScreensWorkflowState::Completed => "completed",
                        ClaudeScreensWorkflowState::Failed => "failed",
                    };
                    obj! {
                        "name" => &workflow.name,
                        "state" => state,
                        "percent" => workflow.percent,
                        "stats" => said(&workflow.stats),
                    }
                })
                .collect();
            obj! {
                "agents" => agents,
                "moreAgents" => *more_agents,
                "workflows" => workflows,
                "shells" => *shells,
                "titles" => titles.clone(),
            }
        }
        AgentConversationBackground::Codex { shells, commands } => {
            obj! { "shells" => *shells, "commands" => commands.clone() }
        }
    }
}

pub fn random_uuid() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the system's random numbers");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The conversations open on pages right now, and for a while those whose
/// page lost its connection.
#[derive(Default)]
pub struct SessionStreams {
    open: Mutex<IndexMap<String, Arc<SessionStream>>>,
}

impl SessionStreams {
    /// A page gone longer than this does not come back to its stream; it
    /// opens a new one.
    const KEEP_MILLIS: i64 = 5 * 60_000;

    /// The stream for a page's connection and the connection's generation:
    /// the stream the page had before (`resume`, the last event id its
    /// browser sends when it connects again) when it shows the same
    /// session, or a new one. Blocking: a look under way finishes first.
    pub fn open(
        &self,
        host: &Arc<Host>,
        home: &AgentHome,
        opened: &str,
        resume: Option<&str>,
    ) -> (Arc<SessionStream>, i32) {
        self.tidy();
        let stream = {
            let mut open = lock(&self.open);
            let known = resume
                .and_then(|id| open.get(id))
                .filter(|stream| stream.shows(&host.config.id, home.kind, opened))
                .cloned();
            known.unwrap_or_else(|| {
                let stream = Arc::new(SessionStream::new(
                    random_uuid(),
                    host.clone(),
                    home.clone(),
                    opened.to_string(),
                ));
                open.insert(stream.id.clone(), stream.clone());
                stream
            })
        };
        let generation = stream.attach();
        (stream, generation)
    }

    pub fn get(&self, id: &str) -> Option<Arc<SessionStream>> {
        lock(&self.open).get(id).cloned()
    }

    pub fn close(&self, stream: &SessionStream, generation: i32) {
        stream.detach(generation);
        self.tidy();
    }

    fn tidy(&self) {
        let now = time::now_millis();
        lock(&self.open).retain(|_, stream| {
            !stream
                .closed_at()
                .is_some_and(|at| now - at > Self::KEEP_MILLIS)
        });
    }

    /// The sessions of `kind` on host `host_id` that a page shows now.
    pub fn shown(&self, host_id: &str, kind: AgentKind) -> IndexSet<String> {
        lock(&self.open)
            .values()
            .filter(|stream| {
                stream.closed_at().is_none()
                    && stream.host.config.id == host_id
                    && stream.home.kind == kind
            })
            .filter_map(|stream| stream.session_id().map(|id| id.to_lowercase()))
            .collect()
    }

    /// The streams of the pages that show the session.
    pub fn showing(
        &self,
        host_id: &str,
        kind: AgentKind,
        session_id: &str,
    ) -> Vec<Arc<SessionStream>> {
        lock(&self.open)
            .values()
            .filter(|stream| stream.shows(host_id, kind, session_id))
            .cloned()
            .collect()
    }

    /// Looks again at once on every page that shows the session.
    pub fn wake(&self, host_id: &str, kind: AgentKind, session_id: &str) {
        for stream in self.showing(host_id, kind, session_id) {
            stream.wake.notify_one();
        }
    }
}
