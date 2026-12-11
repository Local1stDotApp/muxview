//! The conversations open on pages: each one's log read from the end as the
//! agent writes it, what Herdr shows of the agent running it, and the
//! messages typed on the page that the log does not show yet.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use indexmap::{IndexMap, IndexSet};
use muxview_core::json::{Json, JsonVal};
use muxview_core::{
    AgentError, AgentHome, AgentKind, AgentLiveState, AgentLogReader, AgentLogReaderOutcome,
    AgentOutbox, AgentOutboxState, AgentProcessSession, AgentScreens, AgentSession, ClaudeInputBox,
    ClaudeNewSession, ClaudeScreens, ClaudeScreensBackground, ClaudeScreensSideQuestion,
    CodexCommandOutput, CodexNewSession, CodexScreens, HerdrAgent, HerdrAgentStatus,
    HerdrIntegrationState, Result, SessionTranscript, SessionTranscriptBackgroundTaskKind,
    SessionTranscriptEntryKind, kt,
};
use regex::Regex;
use tokio::sync::Notify;

use crate::hosts::{AGENT_PREFIX, Host, terminal_id};
use crate::obj;
use crate::views::{self, CommandOutput};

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
    fn json(&self) -> JsonVal {
        obj! {
            "id" => self.id,
            "nonce" => self.nonce.clone(),
            "text" => &self.text,
            "state" => &self.state,
        }
    }
}

/// A message the agent took back after a Stop: its log line, where it sits,
/// and the message sent in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TakenBack {
    index: i32,
    text: String,
    replaced_by: Option<i32>,
}

/// What one look works on; one look at a time.
#[derive(Default)]
struct Look {
    looks: i32,
    items: Arc<Vec<String>>,
    sent_items: Arc<Vec<String>>,
    sent_head: Option<String>,
    sent_live: Option<String>,
    sent_missing: bool,
    sent_moved: bool,
    background_looked: bool,
}

/// What a message sent from the page needs, held only briefly so a send
/// never waits for a look's reads: the conversation as last read, the
/// messages on their way, and a revision that counts their changes.
#[derive(Default)]
struct Outgoing {
    transcript: Option<Arc<SessionTranscript>>,
    outbox: AgentOutbox,
    nonces: HashMap<i32, String>,
    revision: i32,
    /// What Codex's own slash commands sent from the page printed, where
    /// each went.
    command_outputs: Vec<CommandOutput>,
    /// Stops the screen read for the last command's output, while it runs.
    command_read: Option<Arc<AtomicBool>>,
    /// The message the agent took back after a Stop, as its log line reads,
    /// and where the line sits. The log keeps it until the next message
    /// replaces it; it is left out meanwhile, as the agent's own screen
    /// leaves it out.
    taken_back: Option<TakenBack>,
}

/// What sends and looks read without waiting for each other. The lock is
/// only ever held for a moment, and nothing else is locked while it is.
#[derive(Default)]
struct Flags {
    /// The session shown; for a terminal started here, None until its log
    /// is found.
    session_id: Option<String>,
    session: Option<AgentSession>,
    /// A command's output came in since the rows were last made.
    outputs_changed: bool,
    /// Where the page goes next: the conversation a `/new` (or the like)
    /// sent from it began, or `agent:<id>` while that one has no log yet.
    moved_to: Option<String>,
    /// A `/new` sent from the page is being followed; the conversation
    /// before it is not looked at meanwhile.
    following: bool,
    /// Whether the agent sat at its prompt (or was gone) on the last look.
    agent_idle: bool,
    agent_working: bool,
    /// Herdr's word on the agent at the last look, and since when a blocked
    /// one has read unknown.
    last_status: Option<HerdrAgentStatus>,
    blocked_unknown_since: Option<i64>,
    /// Stop went from the page: once the agent is back at its prompt, what
    /// it put back in its own box goes to the page's.
    take_back_after_stop: bool,
    /// The last message sent from the page, exactly as typed.
    last_sent: Option<String>,
    /// What the agent put back in its box after a Stop, for the page's box;
    /// sent once.
    take_back_text: Option<String>,
    /// What Claude Code's screen last showed running in the background,
    /// under its footer; None until a read found its box.
    claude_background: Option<ClaudeScreensBackground>,
    /// Codex's count of background terminals over its box, as last read at
    /// rest.
    codex_background: i32,
    /// What a `/ps` sent from the page named; it holds while Codex's count
    /// stays the same.
    codex_background_commands: Vec<String>,
    /// When a side question (`/btw`) went from the page: Claude Code's panel
    /// for it is looked for even while Herdr calls the agent idle.
    side_asked_at: Option<i64>,
    /// Claude Code's side-question panel showed on the last read of its
    /// screen.
    side_shown: bool,
    /// Counts the connections that took the stream; only the latest one
    /// looks.
    generation: i32,
    /// When its last connection closed; None while one is open.
    closed_at: Option<i64>,
}

/// Resets `following` however the search for a new conversation ends.
struct Following(Arc<SessionStream>);

impl Drop for Following {
    fn drop(&mut self) {
        self.0.flags().following = false;
    }
}

/// One open conversation on the page: its log read from the end as the
/// agent writes it, what Herdr shows of the agent running it, and the
/// messages typed on the page that the log does not show yet. Each look
/// sends only what changed. A page whose connection drops takes the same
/// stream up again when its browser reconnects, with its earlier text and
/// its messages on their way.
///
/// Locks are taken in one order: the look's, then the outgoing messages',
/// then the flags'.
pub struct SessionStream {
    pub id: String,
    pub host: Arc<Host>,
    pub home: AgentHome,
    /// What the page opened: a session id, or `agent:<id>` for a terminal
    /// started here.
    pub opened: String,
    kind: AgentKind,
    /// The terminal followed until its session is known.
    terminal: Option<String>,
    opened_at: i64,
    /// Made at the first look that reads the log: opening, taking up and
    /// closing a stream need none.
    reader: OnceLock<AgentLogReader>,
    look: Mutex<Look>,
    outgoing: Mutex<Outgoing>,
    flags: Mutex<Flags>,
    /// For Find: the words the earlier text asked for holds; None for the
    /// stretch before.
    pub earlier_matching: Mutex<Option<String>>,
    pub earlier_wanted: AtomicBool,
    /// Wakes the stream before its next look is due: something was sent,
    /// or earlier text asked for. A wake while no look waits is kept for
    /// the next wait, once.
    pub wake: Notify,
}

impl SessionStream {
    /// Between looks while the agent works or a message is on its way, and
    /// otherwise.
    pub const FAST_LOOK: Duration = Duration::from_millis(700);
    pub const SLOW_LOOK: Duration = Duration::from_millis(2_000);

    /// How long after a side question went from the page its panel is
    /// looked for while Claude Code rests.
    pub const SIDE_WAIT_MS: i64 = 30_000;

    fn new(id: String, host: Arc<Host>, home: AgentHome, opened: String) -> SessionStream {
        let terminal = terminal_id(&opened).map(str::to_string);
        let flags = Flags {
            session_id: if terminal.is_none() {
                Some(opened.clone())
            } else {
                None
            },
            ..Flags::default()
        };
        SessionStream {
            id,
            kind: home.kind,
            host,
            home,
            opened,
            terminal,
            opened_at: kt::now_millis(),
            reader: OnceLock::new(),
            look: Mutex::new(Look::default()),
            outgoing: Mutex::new(Outgoing::default()),
            flags: Mutex::new(flags),
            earlier_matching: Mutex::new(None),
            earlier_wanted: AtomicBool::new(false),
            wake: Notify::new(),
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

    /// The session shown; for a terminal started here, None until its log
    /// is found.
    pub fn session_id(&self) -> Option<String> {
        self.flags().session_id.clone()
    }

    pub fn generation(&self) -> i32 {
        self.flags().generation
    }

    /// When its last connection closed; None while one is open.
    pub fn closed_at(&self) -> Option<i64> {
        self.flags().closed_at
    }

    /// Takes the stream for a new connection, which is sent everything
    /// again.
    pub fn attach(&self) -> i32 {
        let mut look = lock(&self.look);
        look.sent_items = Arc::default();
        look.sent_head = None;
        look.sent_live = None;
        look.sent_missing = false;
        look.sent_moved = false;
        let mut flags = self.flags();
        flags.generation += 1;
        flags.closed_at = None;
        flags.generation
    }

    /// Connection `generation` closed; a newer one may have taken the
    /// stream already.
    pub fn detach(&self, generation: i32) {
        let mut flags = self.flags();
        if generation == flags.generation {
            flags.closed_at = Some(kt::now_millis());
        }
    }

    pub fn shows(&self, host_id: &str, kind: AgentKind, id: &str) -> bool {
        self.host.config.id == host_id
            && self.home.kind == kind
            && (kt::equals_ignore_case(&self.opened, id)
                || self
                    .session_id()
                    .is_some_and(|session| kt::equals_ignore_case(&session, id)))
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

    /// A message typed on the page, shown at once as on its way until the
    /// log has it. `nonce` is the page's own name for it. Gives its id in
    /// the outbox and the first revision that holds it.
    pub fn add(&self, text: &str, nonce: Option<&str>) -> (i32, i32) {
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
        if let Some(nonce) = nonce {
            out.nonces.insert(id, nonce.to_string());
        }
        // It replaces a message the agent took back: that one stays out
        // until this one is in the log.
        if let Some(back) = &mut out.taken_back {
            back.replaced_by = Some(id);
        }
        out.revision += 1;
        (id, out.revision)
    }

    /// A message from the page reached the agent.
    pub fn note_sent(&self, text: &str) {
        self.flags().last_sent = Some(text.to_string());
    }

    /// Stop went from the page, its box empty.
    pub fn stopped(&self) {
        self.flags().take_back_after_stop = true;
        self.wake.notify_one();
    }

    /// The page put what the agent took back after a Stop in its box: a
    /// message still waiting in the agent's queue came back with it and is
    /// no longer on its way, and the log's line for it is left out.
    pub fn took_back(&self, text: &str) {
        {
            let mut guard = lock(&self.outgoing);
            let out = &mut *guard;
            let back: Vec<i32> = out
                .outbox
                .messages
                .iter()
                .filter(|message| {
                    (message.state == AgentOutboxState::Queued
                        || message.state == AgentOutboxState::Sent)
                        && same_text(&message.text, text)
                })
                .map(|message| message.id)
                .collect();
            for id in back {
                out.outbox = out.outbox.removing(id);
                out.nonces.remove(&id);
            }
            let all = out
                .transcript
                .as_deref()
                .map_or(&[][..], |transcript| &transcript.entries[..]);
            if let Some(last) = all.last()
                && last.kind == SessionTranscriptEntryKind::User
                && same_text(&last.text, text)
            {
                out.taken_back = Some(TakenBack {
                    index: all.len() as i32 - 1,
                    text: last.text.clone(),
                    replaced_by: None,
                });
            }
            out.revision += 1;
        }
        self.flags().outputs_changed = true;
        self.wake.notify_one();
    }

    /// Message `id` reached the agent.
    pub fn sent(&self, id: i32) {
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        if out.outbox.state(id) == Some(AgentOutboxState::Sending) {
            out.outbox = out.outbox.with_state(AgentOutboxState::Sent, id);
            out.revision += 1;
        }
    }

    /// A side question (`/btw`) went from the page: its panel shows on
    /// Claude Code's screen only.
    pub fn side_asked(&self) {
        self.flags().side_asked_at = Some(kt::now_millis());
        self.wake.notify_one();
    }

    /// How many entries the conversation had when last read: where a
    /// command sent now goes.
    pub fn entries(&self) -> i32 {
        lock(&self.outgoing)
            .transcript
            .as_ref()
            .map_or(0, |transcript| transcript.entries.len() as i32)
    }

    /// Reads what a Codex slash command sent from the page
    /// (`CodexCommandOutput`) printed on its screen, read `before` it was
    /// sent too, and shows it where the command went: the command as the
    /// person's message from then on, its output as a note under it.
    pub fn read_command_output(
        self: &Arc<Self>,
        agent: HerdrAgent,
        command: String,
        before: Option<Vec<String>>,
        outbox_id: Option<i32>,
        at: i32,
    ) {
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Some(previous) = lock(&self.outgoing).command_read.replace(cancelled.clone()) {
            previous.store(true, Ordering::SeqCst);
        }
        let stream = self.clone();
        tokio::task::spawn_blocking(move || {
            let asked = cancelled.clone();
            let output = stream
                .host
                .remote
                .codex_command_output(&agent, &command, before.as_deref(), 20_000, move || {
                    asked.load(Ordering::SeqCst)
                })
                .ok()
                .flatten();
            {
                let mut guard = lock(&stream.outgoing);
                if cancelled.load(Ordering::SeqCst) {
                    return;
                }
                let out = &mut *guard;
                out.command_read = None;
                if let Some(output) = output {
                    if let Some(id) = outbox_id {
                        out.outbox = out.outbox.removing(id);
                        out.nonces.remove(&id);
                    }
                    if command.split(' ').next() == Some("/ps") {
                        stream.flags().codex_background_commands =
                            CodexCommandOutput::background_commands(&output).unwrap_or_default();
                    }
                    out.command_outputs.push(CommandOutput {
                        after: at,
                        command: command.clone(),
                        text: output,
                    });
                }
                out.revision += 1;
            }
            stream.flags().outputs_changed = true;
            stream.wake.notify_one();
        });
    }

    /// Message `id` did not reach the agent; the page puts it back in its
    /// box.
    pub fn unsent(&self, id: i32) {
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        out.outbox = out.outbox.removing(id);
        out.nonces.remove(&id);
        if let Some(back) = &mut out.taken_back
            && back.replaced_by == Some(id)
        {
            back.replaced_by = None;
        }
        out.revision += 1;
    }

    /// A message sent from the page that begins a new conversation in the
    /// same process: Claude Code's `/new`, `/clear` or `/reset`, Grok
    /// Build's `/new`, the Antigravity CLI's `/new` or `/clear`, Codex's
    /// `/new`, `/clear` or `/fork`. The page moves to that conversation once
    /// it is found, as the apps' screen gives way to it; the one before
    /// stays in the list. Codex writes the new log with the first message,
    /// so its page follows the terminal until then.
    pub fn follow_if_new(self: &Arc<Self>, agent: &HerdrAgent, text: &str, sent_at_ms: i64) {
        let before = self.session_id();
        if self.kind == AgentKind::Codex && CodexNewSession::starts(text) {
            self.follow_fresh_thread(agent, sent_at_ms);
        } else if AgentProcessSession::moves_on(self.kind)
            && AgentProcessSession::starts_new(text, self.kind)
        {
            let Some(old) = before else { return };
            let agent = agent.clone();
            self.follow(10, move |stream| {
                stream.host.remote.session_after_new(&agent, &old)
            });
        } else if self.kind == AgentKind::Claude && ClaudeNewSession::starts(text) {
            let Some(old) = before else { return };
            let log = self
                .flags()
                .session
                .as_ref()
                .map(|session| session.path.clone());
            let Some(log) = log else { return };
            let agent = agent.clone();
            // Claude Code writes the new log at once; a slow link gets a few
            // looks.
            self.follow(8, move |stream| {
                stream
                    .host
                    .remote
                    .session_after_clear(&agent, &old, &log, sent_at_ms)
            });
        }
    }

    /// Codex began a new thread in the same process: `/new`, `/clear` or
    /// `/fork`, or "Yes, clear context and implement" under its plan. It
    /// writes the new log with the thread's first message, so the page
    /// follows the terminal until then.
    pub fn follow_fresh_thread(&self, agent: &HerdrAgent, sent_at_ms: i64) {
        let before = self.session_id();
        self.host
            .await_new(&agent.id(), before.as_deref(), sent_at_ms);
        if let Some(before) = &before {
            self.host.forget_opened(self.kind, before);
        }
        self.move_to(format!("{AGENT_PREFIX}{}", agent.id()));
    }

    fn follow(
        self: &Arc<Self>,
        tries: usize,
        find: impl Fn(&SessionStream) -> Result<Option<String>> + Send + 'static,
    ) {
        self.flags().following = true;
        let following = Following(self.clone());
        tokio::task::spawn_blocking(move || {
            let stream = following.0.clone();
            let mut found = None;
            for attempt in 0..tries {
                if attempt > 0 {
                    std::thread::sleep(Duration::from_millis(750));
                }
                found = find(&stream).ok().flatten();
                if found.is_some() {
                    break;
                }
            }
            drop(following);
            // Not found: the page goes on with the conversation it has.
            match found {
                Some(target) => stream.move_to(target),
                None => stream.wake.notify_one(),
            }
        });
    }

    fn move_to(&self, target: String) {
        self.flags().moved_to = Some(target);
        self.wake.notify_one();
    }

    /// What changed since the last look; None once a newer connection took
    /// the stream. Blocking.
    pub fn look(&self, generation: i32) -> Result<Option<Vec<SseEvent>>> {
        let mut guard = lock(&self.look);
        let look = &mut *guard;
        let (current_generation, moved_to, following) = {
            let flags = self.flags();
            (flags.generation, flags.moved_to.clone(), flags.following)
        };
        if generation != current_generation {
            return Ok(None);
        }
        if let Some(target) = moved_to {
            if look.sent_moved {
                return Ok(Some(Vec::new()));
            }
            look.sent_moved = true;
            let data = Json::obj(&[("id", &target)]);
            return Ok(Some(vec![SseEvent::new("moved", data)]));
        }
        if following {
            return Ok(Some(Vec::new()));
        }
        if !self.host.config.herdr {
            let none = None::<fn() -> Result<AgentLiveState>>;
            return self.changes(look, none).map(Some);
        }
        // Herdr is asked while the log is read, on a channel of its own:
        // a conversation opened only after one had waited for the other.
        std::thread::scope(|scope| {
            let live = scope.spawn(|| self.host.remote.live_state());
            let live = move || {
                live.join()
                    .unwrap_or_else(|_| Err(AgentError::other("The look at Herdr ended early")))
            };
            self.changes(look, Some(live)).map(Some)
        })
    }

    /// What the log, Herdr (`live`, where the host keeps sessions running
    /// there) and the messages on their way show that the page has not been
    /// sent.
    fn changes(
        &self,
        look: &mut Look,
        live: Option<impl FnOnce() -> Result<AgentLiveState>>,
    ) -> Result<Vec<SseEvent>> {
        let mut events = Vec::new();
        if self.session_id().is_none()
            && let Some(found) = self.find_session().ok().flatten()
        {
            events.push(SseEvent::new("session", Json::obj(&[("id", &found)])));
        }
        let wanted = self.session_id();
        let known = self.flags().session.is_some();
        // Codex begins a new file when a thread is opened again, so its
        // files are listed again now and then.
        if let Some(wanted) = &wanted
            && (!known || (self.kind == AgentKind::Codex && look.looks % 15 == 14))
            && let Some(found) = self.host.remote.session(&self.home, wanted)?
        {
            self.flags().session = Some(found);
        }
        look.looks += 1;
        let current = self.flags().session.clone();
        let mut from_start = false;
        let mut earlier_read = None;
        let mut earlier_failed: Option<String> = None;
        match &current {
            None => {
                if !look.sent_missing {
                    look.sent_missing = true;
                    events.push(SseEvent::new("missing", "{}"));
                }
            }
            Some(current) => {
                look.sent_missing = false;
                let run = |lines: &[String]| self.host.remote.run_packed(lines, 60);
                let mut read_to_end = false;
                match self.reader().read_more(&current.parts(), &run)? {
                    AgentLogReaderOutcome::Read { transcript, .. } => {
                        self.read(look, transcript);
                        read_to_end = true;
                    }
                    AgentLogReaderOutcome::Missing => self.flags().session = None,
                    AgentLogReaderOutcome::Unchanged => read_to_end = true,
                }
                if self.earlier_wanted.swap(false, Ordering::SeqCst) {
                    let matching = lock(&self.earlier_matching).take();
                    let earlier = match &matching {
                        Some(matching) => self.reader().read_earlier_matching(&run, matching),
                        None => self.reader().read_earlier(&run),
                    };
                    let earlier = earlier.unwrap_or_else(|error| {
                        earlier_failed = Some(error.message().to_string());
                        None
                    });
                    // Find waits for this answer, even when nothing further
                    // back holds its words.
                    earlier_read = Some(earlier.is_some());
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
                        self.read(look, earlier.transcript);
                        // What was sent from here still waits after the same
                        // messages.
                        let mut guard = lock(&self.outgoing);
                        let out = &mut *guard;
                        out.outbox = out
                            .outbox
                            .shifted(users(out.transcript.as_deref()) - before);
                        from_start = true;
                    }
                }
                if read_to_end {
                    self.reconcile();
                    // The message sent after the one taken back is in the log
                    // now, in its place; or the log moved on.
                    if self.forget_taken_back() {
                        self.render(look);
                    }
                }
            }
        }
        if self.flags().outputs_changed {
            self.render(look);
        }
        let waiting = {
            let out = lock(&self.outgoing);
            !out.outbox.is_empty() || !out.command_outputs.is_empty()
        };
        if (current.is_some() || waiting)
            && let Some(event) = self.transcript_event(look, from_start)
        {
            events.push(event);
        }
        let live = match live {
            Some(live) => self.live_event(look, live()),
            None => self.off_event(look),
        };
        events.extend(live);
        let take_back = self.flags().take_back_text.take();
        if let Some(text) = take_back {
            events.push(SseEvent::new("takeBack", Json::obj(&[("text", &text)])));
        }
        // After the rows it read, so the page counts its matches in them
        // first.
        if let Some(found) = earlier_read {
            let data = Json::obj(&[("found", &found), ("error", &earlier_failed)]);
            events.push(SseEvent::new("earlier", data));
        }
        // A failed read is the stream's problem too, as any failed look is.
        if let Some(error) = earlier_failed {
            events.push(SseEvent::new("problem", Json::obj(&[("error", &error)])));
        }
        Ok(events)
    }

    /// Matches the messages on their way against the log just read.
    fn reconcile(&self) {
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
        for id in landed {
            out.nonces.remove(&id);
        }
    }

    /// Lets go of the message taken back once the one sent in its place
    /// has landed or the log moved on; whether it did.
    fn forget_taken_back(&self) -> bool {
        let mut guard = lock(&self.outgoing);
        let out = &mut *guard;
        let Some(back) = &out.taken_back else {
            return false;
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
        }
        gone
    }

    /// The session of the terminal started here, once there is one: the
    /// one Herdr names, or for a Codex, which takes no session id, the
    /// thread begun in its folder since it started that no other agent
    /// runs; Herdr is then told, as its hook would. Blocking.
    fn find_session(&self) -> Result<Option<String>> {
        let Some(id) = &self.terminal else {
            return Ok(None);
        };
        let AgentLiveState::Running { agents } = self.host.remote.live_state()? else {
            return Ok(None);
        };
        let Some(agent) = agents.iter().find(|agent| agent.id() == *id) else {
            return Ok(None);
        };
        // After a /new sent from a page Herdr may go on naming the
        // conversation before it.
        let waiting = self.host.awaiting(id);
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
                // here, since a little before this page opened (its start
                // comes first).
                let since_ms = waiting
                    .as_ref()
                    .map_or(self.opened_at, |waiting| waiting.since_ms);
                let since = (kt::now_millis() - since_ms) as f64 / 1000.0;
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
                let thread = self.host.remote.new_codex_session(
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
                let _ = self.host.remote.report(agent, self.kind, &thread, source);
                thread
            }
        };
        self.host.awaited(id);
        self.host.opened(self.kind, &found, agent);
        self.flags().session_id = Some(found.clone());
        Ok(Some(found))
    }

    fn read(&self, look: &mut Look, next: Option<SessionTranscript>) {
        lock(&self.outgoing).transcript = next.map(Arc::new);
        self.render(look);
    }

    /// The page's rows: the log, with what Codex's commands printed where
    /// they were sent.
    fn render(&self, look: &mut Look) {
        self.flags().outputs_changed = false;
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
        look.items = Arc::new(if shown.is_none() && outputs.is_empty() {
            Vec::new()
        } else {
            views::items(&views::with_command_outputs(entries, &outputs))
                .iter()
                .map(Json::stringify)
                .collect()
        });
    }

    fn transcript_event(&self, look: &mut Look, from_start: bool) -> Option<SseEvent> {
        let (shown, outbox, revision) = {
            let out = lock(&self.outgoing);
            let rows: Vec<OutboxRow> = out
                .outbox
                .messages
                .iter()
                .map(|message| OutboxRow {
                    id: message.id,
                    nonce: out.nonces.get(&message.id).cloned(),
                    text: message.text.clone(),
                    state: message.state.name().to_lowercase(),
                })
                .collect();
            (out.transcript.clone(), rows, out.revision)
        };
        let session = self.flags().session.clone();
        // Codex keeps a thread's name in its index, not in the log.
        let title = shown
            .as_ref()
            .and_then(|transcript| transcript.title.clone())
            .or_else(|| session.as_ref().and_then(AgentSession::display_title));
        let head = Json::stringify(&obj! {
            "title" => title,
            "run" => shown.as_deref().map(views::run),
            "queued" => desk_queued(shown.as_deref(), &outbox),
            "earlier" => self.reader().has_earlier(),
            // When the log was last written, in seconds: Continue asks first
            // when that was recent.
            "mtime" => session.as_ref().map(|session| session.mtime),
            "outbox" => outbox.iter().map(OutboxRow::json).collect::<Vec<_>>(),
            "rev" => revision,
        });
        let from = if from_start {
            0
        } else {
            first_change(&look.sent_items, &look.items)
        };
        if !from_start
            && from == look.items.len()
            && look.items.len() == look.sent_items.len()
            && look.sent_head.as_deref() == Some(head.as_str())
        {
            return None;
        }
        look.sent_items = look.items.clone();
        let mut data = format!(
            "{{\"from\":{from},\"total\":{},\"reset\":{from_start},\"head\":{head},\"items\":[",
            look.items.len()
        );
        data.push_str(&look.items[from..].join(","));
        data.push_str("]}");
        look.sent_head = Some(head);
        Some(SseEvent::new("transcript", data))
    }

    fn live_event(&self, look: &mut Look, state: Result<AgentLiveState>) -> Option<SseEvent> {
        let state = match state {
            Ok(state) => state,
            Err(error) => {
                // Unknown, so a message on its way is not given up on.
                {
                    let mut flags = self.flags();
                    flags.agent_idle = false;
                    flags.agent_working = false;
                }
                let payload = obj! { "herdr" => "unreachable", "error" => error.message() };
                return self.changed(look, payload);
            }
        };
        let agent = match &state {
            AgentLiveState::Running { agents } => self
                .session_id()
                .and_then(|id| {
                    self.host
                        .by_session(self.kind, agents)
                        .shift_remove(&id.to_lowercase())
                })
                .or_else(|| {
                    let terminal = self.terminal.as_ref()?;
                    agents.iter().find(|agent| agent.id() == *terminal).cloned()
                }),
            _ => None,
        };
        let status = agent.as_ref().map(|agent| agent.status);
        let ended = {
            let mut flags = self.flags();
            // Herdr reports a blocked agent as unknown for 3–4 s now and then
            // (seen ~20 s after a start): for up to 5 s the question stays.
            if status == Some(HerdrAgentStatus::Unknown)
                && flags.last_status == Some(HerdrAgentStatus::Blocked)
            {
                let now = kt::now_millis();
                let since = *flags.blocked_unknown_since.get_or_insert(now);
                if now - since < 5_000 {
                    return None;
                }
            } else {
                flags.blocked_unknown_since = None;
            }
            flags.last_status = status;
            // A turn that ended may have left work running in the background.
            let ended = flags.agent_working && status.is_some_and(HerdrAgentStatus::accepts_prompt);
            flags.agent_idle = status.is_none_or(HerdrAgentStatus::accepts_prompt);
            flags.agent_working = status == Some(HerdrAgentStatus::Working);
            ended
        };
        let payload = match (&state, &agent) {
            (AgentLiveState::NotInstalled, _) => obj! { "herdr" => "missing" },
            (AgentLiveState::NotRunning, _) => {
                obj! { "herdr" => "stopped", "resumes" => self.resumes() }
            }
            (AgentLiveState::Running { .. }, Some(agent)) => self.agent_live(look, agent, ended),
            (AgentLiveState::Running { .. }, None) => {
                obj! { "herdr" => "running", "resumes" => self.resumes() }
            }
        };
        self.changed(look, payload)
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
        folder && self.host.closed_idle(self.kind, &id)
    }

    /// What the agent put back in its own box after a Stop, to go back to
    /// the page's; None if nothing should.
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

    fn off_event(&self, look: &mut Look) -> Option<SseEvent> {
        {
            let mut flags = self.flags();
            flags.agent_idle = true;
            flags.agent_working = false;
        }
        self.changed(look, obj! { "herdr" => "off" })
    }

    fn changed(&self, look: &mut Look, payload: JsonVal) -> Option<SseEvent> {
        let text = Json::stringify(&payload);
        if look.sent_live.as_deref() == Some(text.as_str()) {
            return None;
        }
        look.sent_live = Some(text.clone());
        Some(SseEvent::new("live", text))
    }

    /// The agent as its terminal shows it: the dialog it waits at, with the
    /// keys that answer it, or the working line its log never holds, in
    /// parts so the page can count its time on between looks.
    fn agent_live(&self, look: &mut Look, agent: &HerdrAgent, ended: bool) -> JsonVal {
        let kind = self.kind;
        let remote = &self.host.remote;
        let mut status = agent.status;
        let mut dialog: Option<String> = None;
        // Claude Code's dialog sorted for a native card, when it sorts cleanly.
        let mut layout: Option<JsonVal> = None;
        let mut working: Option<JsonVal> = None;
        let mut side: Option<ClaudeScreensSideQuestion> = None;
        if status == HerdrAgentStatus::Blocked {
            if let Ok(read) = remote.dialog_read(agent) {
                layout = read.layout.as_ref().map(views::dialog_layout);
                dialog = Some(read.text);
            }
        } else if status.accepts_prompt() && (kind == AgentKind::Codex || kind == AgentKind::Grok) {
            // Codex's pickers and questions, Grok's trust question: Herdr
            // reads them as idle.
            let shown = remote.screen(agent).ok();
            if let Some(found) = shown
                .as_deref()
                .and_then(|shown| AgentScreens::idle_dialog(kind, shown))
            {
                dialog = Some(found);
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
            && kind == AgentKind::Claude
            && (self.watches_side() || self.watches_background(look, ended))
        {
            look.background_looked = true;
            let shown = remote.screen(agent).ok();
            if let Some(background) = shown.as_deref().and_then(ClaudeScreens::background) {
                self.flags().claude_background = Some(background);
            }
            if let Some(shown) = &shown {
                side = self.note_side(ClaudeScreens::side_question(shown));
            }
        } else if status == HerdrAgentStatus::Working {
            // Claude Code's screen with its colours: they tell the steps
            // under way over the working line from calls that have ended.
            let coloured = if kind == AgentKind::Claude {
                remote.ansi_screen(agent).ok()
            } else {
                None
            };
            let shown = match &coloured {
                Some(coloured) => Some(ClaudeInputBox::plain_text(coloured)),
                None => remote.screen(agent).ok(),
            };
            if kind == AgentKind::Claude {
                if let Some(background) = shown.as_deref().and_then(ClaudeScreens::background) {
                    self.flags().claude_background = Some(background);
                }
                if let Some(shown) = &shown {
                    side = self.note_side(ClaudeScreens::side_question(shown));
                }
            }
            let read = coloured
                .as_deref()
                .and_then(ClaudeScreens::activity_from_ansi)
                .or_else(|| {
                    shown
                        .as_deref()
                        .and_then(|shown| AgentScreens::activity(kind, shown))
                });
            if let Some(activity) = read {
                let log = lock(&self.outgoing).transcript.clone();
                // What the terminal draws under a call still running shows
                // with it.
                let ends_in_call =
                    log.as_ref()
                        .and_then(|log| log.entries.last())
                        .is_some_and(|last| {
                            matches!(last.kind, SessionTranscriptEntryKind::Tool { .. })
                        });
                // Every step the terminal draws over its line, as long as it
                // draws it: a call that has come back stays there until
                // something follows it, as at the desk.
                let steps: Vec<JsonVal> = activity
                    .steps
                    .iter()
                    .map(|step| obj! { "title" => &step.title, "under" => step.under.clone() })
                    .collect();
                working = Some(obj! {
                    "line" => activity.line(0),
                    "verb" => &activity.verb,
                    "elapsed" => activity.elapsed,
                    "details" => activity.details.clone(),
                    "codex" => activity.codex,
                    "trailing" => activity.trailing.clone(),
                    "notes" => activity.notes.clone(),
                    "progress" => if ends_in_call { activity.progress.clone() } else { Vec::new() },
                    "steps" => steps,
                });
            }
            // Only the panel is up: the turn before it ended, and Claude Code
            // waits there as at its prompt.
            if side.is_some() && working.is_none() {
                status = HerdrAgentStatus::Idle;
            }
        }
        // After a Stop from the page, what the agent put back in its own box
        // goes to the page's.
        let take_back = {
            let mut flags = self.flags();
            let due = flags.take_back_after_stop && status.accepts_prompt();
            if due {
                flags.take_back_after_stop = false;
            }
            due
        };
        if take_back {
            let input = remote.input_box(agent).ok().flatten();
            let text = self.take_back(input.as_ref());
            self.flags().take_back_text = text;
        }
        // A terminal with no log, nor a session to look for, shows its
        // screen, as in the apps.
        let screen = match &self.terminal {
            Some(terminal)
                if self.session_id().is_none() && self.host.awaiting(terminal).is_none() =>
            {
                remote.screen(agent).ok()
            }
            _ => None,
        };
        let offer_hook = screen.is_some() && self.hook_helps(agent);
        // Claude Code's side-question panel takes its box's place, as a
        // dialog does, with its own keys.
        let dialog = match (&side, &dialog) {
            (Some(panel), _) => Some(obj! {
                "text" => &panel.text,
                "keys" => panel.keys.iter().map(|key| obj! { "label" => &key.label, "key" => &key.key }).collect::<Vec<_>>(),
                "answer" => &panel.answer,
            }),
            (None, Some(text)) => Some(obj! {
                "text" => text,
                "keys" => AgentScreens::dialog_keys(kind, text)
                    .into_iter()
                    .map(|(label, key)| obj! { "label" => label, "key" => key })
                    .collect::<Vec<_>>(),
                "layout" => layout,
            }),
            (None, None) => None,
        };
        obj! {
            "herdr" => "running",
            "agent" => agent.id(),
            "status" => status.raw_value(),
            "screen" => screen,
            "offerHook" => offer_hook,
            "dialog" => dialog,
            "working" => working,
            "background" => self.background(),
        }
    }

    /// Whether Herdr's hook would tie this terminal to its log, as the apps
    /// offer it: for Claude Code and Codex in Herdr's TUI (herdr-core and
    /// Rex have no hooks), and not for a Codex started here, which is being
    /// matched to its log, in its first minute.
    fn hook_helps(&self, agent: &HerdrAgent) -> bool {
        if self.kind != AgentKind::Claude && self.kind != AgentKind::Codex {
            return false;
        }
        if agent.known_by_process() {
            return false;
        }
        if self.kind == AgentKind::Codex && self.host.started_recently(&agent.id()) {
            return false;
        }
        matches!(
            self.host.integration(self.kind),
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
                .is_some_and(|at| kt::now_millis() - at < Self::SIDE_WAIT_MS)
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
                out.outbox = out.outbox.removing(*id);
                out.nonces.remove(id);
            }
            if !asked.is_empty() {
                out.revision += 1;
            }
        }
        side
    }

    /// Whether a resting Claude Code's screen is read for what it runs in
    /// the background, as the apps read it: at first, when a turn ends, and
    /// every other look while the log or the screen says work went there.
    fn watches_background(&self, look: &Look, ended: bool) -> bool {
        if !look.background_looked || ended {
            return true;
        }
        let logged = lock(&self.outgoing)
            .transcript
            .as_ref()
            .is_some_and(|transcript| !transcript.background.is_empty());
        let shown = self
            .flags()
            .claude_background
            .as_ref()
            .map_or(0, ClaudeScreensBackground::count);
        look.looks % 2 == 0 && (logged || shown > 0)
    }

    /// What the agent still runs in the background, for the block under the
    /// conversation; None when nothing. Claude Code's screen counts the
    /// shell commands and lists the agents, and the log gives the commands'
    /// words (the log alone can't tell work that ended with an earlier
    /// process). Codex's screen counts its background terminals, and a
    /// `/ps` sent from the page names them.
    fn background(&self) -> Option<JsonVal> {
        match self.kind {
            AgentKind::Claude => {
                let work = self
                    .flags()
                    .claude_background
                    .clone()
                    .filter(|work| work.count() > 0)?;
                let titles: Vec<String> = if work.shells == 0 {
                    Vec::new()
                } else {
                    lock(&self.outgoing)
                        .transcript
                        .as_ref()
                        .map(|transcript| {
                            transcript
                                .background
                                .iter()
                                .filter(|task| {
                                    task.kind == SessionTranscriptBackgroundTaskKind::Shell
                                        && !task.title.is_empty()
                                })
                                .map(|task| task.title.clone())
                                .collect()
                        })
                        .unwrap_or_default()
                };
                let agents: Vec<JsonVal> = work
                    .agents
                    .iter()
                    .map(|agent| {
                        obj! {
                            "name" => &agent.name,
                            "activity" => (!agent.activity.is_empty()).then(|| agent.activity.clone()),
                            "elapsed" => agent.elapsed.clone(),
                        }
                    })
                    .collect();
                Some(obj! { "agents" => agents, "shells" => work.shells, "titles" => titles })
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
                Some(obj! { "shells" => count, "commands" => named.then_some(commands) })
            }
            _ => None,
        }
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

/// Java's `\s`: ASCII whitespace only, as the Kotlin server's patterns read
/// it.
const JAVA_SPACE: &str = r"[ \t\n\x0B\f\r]";

fn paste_tag() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(&format!(r"</?pasted_content({JAVA_SPACE}[^>]*)?>")).expect("a valid pattern")
    })
}

fn spaces() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(&format!("{JAVA_SPACE}+")).expect("a valid pattern"))
}

fn squashed(text: &str) -> String {
    let untagged = paste_tag().replace_all(text, " ");
    spaces().replace_all(kt::trim(&untagged), " ").into_owned()
}

/// The messages the agent holds in its queue that were not sent from this
/// page: typed at the desk, or on another device. The page's own show as
/// its messages on their way.
pub fn desk_queued(transcript: Option<&SessionTranscript>, outbox: &[OutboxRow]) -> Vec<String> {
    let mut queue: Vec<String> = transcript
        .map(|transcript| transcript.queued.clone())
        .unwrap_or_default();
    for message in outbox {
        if message.state != "queued" {
            continue;
        }
        let typed = squashed(&message.text);
        let index = queue.iter().position(|logged| {
            let held = squashed(logged);
            held == typed
                || (held.ends_with('…')
                    && kt::utf16_len(&held) > 1
                    && typed.starts_with(kt::trim(kt::drop_last(&held, 1))))
        });
        if let Some(index) = index {
            queue.remove(index);
        }
    }
    queue
}

/// Two texts alike but for tags and spaces, as a log may keep what was
/// typed.
fn same_text(logged: &str, typed: &str) -> bool {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let tag = TAG.get_or_init(|| Regex::new("<[^>\n]*>").expect("a valid pattern"));
    let squeezed = |text: &str| -> String {
        tag.replace_all(text, "")
            .chars()
            .filter(|c| !kt::is_whitespace(*c))
            .collect()
    };
    squeezed(logged) == squeezed(typed)
}

/// A random version 4 UUID, as Java's `UUID.randomUUID()` writes it.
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
        let now = kt::now_millis();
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

    /// Looks again at once on every page that shows the session.
    pub fn wake(&self, host_id: &str, kind: AgentKind, session_id: &str) {
        for stream in lock(&self.open).values() {
            if stream.shows(host_id, kind, session_id) {
                stream.wake.notify_one();
            }
        }
    }
}
