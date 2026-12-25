use crate::prelude::*;
use SessionTranscriptEntryKind as Kind;
use std::fmt::{self, Write};

/// A coding agent's session log (Claude Code, Codex, Grok Build, the
/// Antigravity CLI) read as a conversation. These are JSON Lines files, often
/// tens of megabytes, where most bytes are bookkeeping; only the turns are
/// kept, with tool output cut short.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTranscript {
    pub agent: SessionTranscriptAgent,
    pub title: Option<String>,
    pub entries: Vec<SessionTranscriptEntry>,
    /// What the log says about the run itself, as of its last line.
    pub run: SessionTranscriptRun,
    /// Messages sent while the agent was busy that it holds for later, oldest
    /// first. Claude Code logs them as they arrive and writes them into the
    /// conversation once it reads them.
    pub queued: Vec<String>,
    /// The person's messages Claude Code took back so far (stopped before an
    /// answer, or rewound), which are no longer in `entries`. A message that
    /// replaces one sits where the taken-back one was.
    pub taken_back_messages: i32,
    /// Background work started and not yet reported back, oldest first. The
    /// log cannot tell a task that died with an earlier process from one that
    /// runs; Claude Code's screen can (`ClaudeScreens::background`).
    pub background: Vec<SessionTranscriptBackgroundTask>,
    /// The calls the log holds without their result, by id: under way, or cut
    /// off with the process that made them. They tell a run of steps still
    /// going from one that is done (`TranscriptFold::run_under_way`).
    pub open_calls: IndexSet<String>,
}

impl SessionTranscript {
    /// The file extensions a session log has.
    pub const EXTENSIONS: &[&str] = &["jsonl", "ndjson"];

    /// A transcript with the other fields at their defaults: no run
    /// details, nothing queued, taken back or in the background, no open calls.
    pub fn new(
        agent: SessionTranscriptAgent,
        title: Option<String>,
        entries: Vec<SessionTranscriptEntry>,
    ) -> Self {
        SessionTranscript {
            agent,
            title,
            entries,
            run: SessionTranscriptRun::default(),
            queued: Vec::new(),
            taken_back_messages: 0,
            background: Vec::new(),
            open_calls: IndexSet::new(),
        }
    }

    /// Whether Claude Code's last turn ended while agents or workflows it
    /// started went on ("Waiting for 1 dynamic workflow to finish"), with only
    /// notes and commands since.
    pub fn waits_for_background(&self) -> bool {
        let since = |entry: &&SessionTranscriptEntry| match entry.kind {
            SessionTranscriptEntryKind::Note | SessionTranscriptEntryKind::Compacted { .. } => true,
            SessionTranscriptEntryKind::User => entry.text.starts_with('/'),
            _ => false,
        };
        let last = self.entries.iter().rev().find(|entry| !since(entry));
        last.is_some_and(|entry| {
            matches!(entry.kind, SessionTranscriptEntryKind::Turn { .. })
                && entry.text.starts_with("Waiting for ")
        })
    }
}

/// The agent whose log it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionTranscriptAgent {
    ClaudeCode,
    Codex,
    Grok,
    Antigravity,
}

impl SessionTranscriptAgent {
    pub const ALL: [Self; 4] = [Self::ClaudeCode, Self::Codex, Self::Grok, Self::Antigravity];

    /// The app's kind of agent that writes such logs.
    pub fn kind(self) -> AgentKind {
        match self {
            Self::ClaudeCode => AgentKind::Claude,
            Self::Codex => AgentKind::Codex,
            Self::Grok => AgentKind::Grok,
            Self::Antigravity => AgentKind::Agy,
        }
    }

    /// The logs an agent of `kind` writes.
    pub fn of(kind: AgentKind) -> Self {
        match kind {
            AgentKind::Claude => Self::ClaudeCode,
            AgentKind::Codex => Self::Codex,
            AgentKind::Grok => Self::Grok,
            AgentKind::Agy => Self::Antigravity,
        }
    }
}

/// Work Claude Code started in the background (a shell command, an agent, a
/// workflow) that has not reported back yet.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionTranscriptBackgroundTask {
    pub id: String,
    pub kind: SessionTranscriptBackgroundTaskKind,
    /// The call's own description ("Run the full test suite"); may be empty.
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionTranscriptBackgroundTaskKind {
    Shell,
    Agent,
    Workflow,
}

impl SessionTranscriptBackgroundTaskKind {
    pub const ALL: [Self; 3] = [Self::Shell, Self::Agent, Self::Workflow];
}

/// What the log says about the run itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct SessionTranscriptRun {
    /// The model of the latest answer, as the API names it
    /// (`claude-opus-5-5`); for Codex, the one set since.
    pub model: Option<String>,
    /// The model picked in Claude Code's `/model` since that answer, as
    /// Claude Code names it ("Opus 5.5").
    pub picked_model: Option<String>,
    /// When Claude Code's log last named a model.
    pub model_said: SessionTranscriptSaid,
    /// The effort the latest answer ran at, or the one set since (`low` …
    /// `max`); None where the agent keeps to its default.
    pub effort: Option<String>,
    /// When Claude Code's log last named an effort.
    pub effort_said: SessionTranscriptSaid,
    /// Claude Code's permission mode (`default`, `bypassPermissions`…), or
    /// the preset of Codex's `/permissions`.
    pub permission_mode: Option<String>,
    /// Codex is in Plan mode.
    pub plan: bool,
    /// Whether Claude Code's Ultracode is on, as its log last said; None
    /// where it never did. It ends with the process, which the log doesn't
    /// say before the next message.
    pub ultracode: Option<bool>,
    /// When the log last said so, in ms since 1970.
    pub ultracode_at_millis: Option<i64>,
    /// When the latest message was typed, in ms since 1970: the start of the
    /// turn in progress.
    pub prompt_at_millis: Option<i64>,
}

/// When Claude Code's log last named the model or the effort: what its screen
/// said before then may no longer hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SessionTranscriptSaid {
    /// In ms since 1970; None while it never did.
    pub at_millis: Option<i64>,
    /// When the message was typed whose turn's answer said it. Such an answer
    /// tells nothing of a pick made during its turn: the effort holds for a
    /// whole turn, and an answer under way keeps its model. For a pick the log
    /// has itself, when it was made.
    pub turn_at_millis: Option<i64>,
}

/// One turn of the conversation. Equality is only its kind and text: when
/// and how the terminal heads it (`reply`, `mark`, `call`) is not part of
/// what the entry is.
#[derive(Debug, Clone)]
pub struct SessionTranscriptEntry {
    pub kind: SessionTranscriptEntryKind,
    pub text: String,
    /// When an answer was given and by which model, as Claude Code's detailed
    /// view (ctrl+o) heads each one ("06:00 PM claude-opus-5-5"). Equality
    /// ignores it.
    pub reply: Option<SessionTranscriptEntryReply>,
    /// The mark the terminal puts before a note, where it sets it in the
    /// conversation: "⎿" under the line before, "●", "◯", "›", "※", Codex's
    /// "■", "•", "⚠". Equality ignores it too.
    pub mark: Option<String>,
    /// The id the log gives a call (a tool entry), which its result names:
    /// what tells a call still under way from one that has come back
    /// (`SessionTranscript::open_calls`). Equality ignores it too.
    pub call: Option<String>,
}

impl SessionTranscriptEntry {
    /// An entry with no reply heading, mark or call id.
    pub fn new(kind: SessionTranscriptEntryKind, text: impl Into<String>) -> Self {
        SessionTranscriptEntry {
            kind,
            text: text.into(),
            reply: None,
            mark: None,
            call: None,
        }
    }
}

impl PartialEq for SessionTranscriptEntry {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.text == other.text
    }
}

impl Eq for SessionTranscriptEntry {}

impl std::hash::Hash for SessionTranscriptEntry {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.kind.hash(state);
        self.text.hash(state);
    }
}

/// When an answer was given (ms since 1970) and by which model.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionTranscriptEntryReply {
    pub at_millis: Option<i64>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SessionTranscriptEntryKind {
    User,
    Assistant,
    /// What the agent thought on the way, as its log keeps it: Claude Code's
    /// thinking, Codex's reasoning summary. The desktop shows it, so the
    /// session screen does too.
    Thinking,
    /// A tool call; the text is the argument worth showing (a command, a path).
    Tool {
        name: String,
    },
    ToolResult {
        failed: bool,
    },
    /// What a command typed in the session printed ("Fast mode OFF").
    Note,
    /// The conversation above was compacted; the text is the summary that
    /// replaced it, and `automatic` says no one asked for it.
    Compacted {
        automatic: bool,
    },
    /// The line Claude Code prints as a turn ends, "✻ Cogitated for 1m 2s ·
    /// done 6:05 PM": the text is its words before the dot, `at_millis` when
    /// the turn ended (the screen writes the clock time).
    Turn {
        at_millis: Option<i64>,
    },
}

/// Feeds on file chunks and keeps the conversation found in them. A chunk may
/// end anywhere, inside a line or inside a UTF-8 character.
///
/// Not thread-safe: use it from one thread at a time.
#[derive(Debug, Clone)]
pub struct SessionTranscriptScanner {
    main_entries: Vec<SessionTranscriptEntry>,
    /// The turns that say they wait for background work, by their place in
    /// `main_entries`, with what they say once nothing runs.
    waiting: Vec<(usize, String, Option<i64>)>,
    /// Subagent turns. In a main session they are noise between the turns; a
    /// subagent's own log holds nothing else, so there they are the
    /// conversation.
    side_entries: Vec<SessionTranscriptEntry>,
    saw_side_message: bool,
    saw_side: bool,
    on_sidechain: bool,
    /// Set only by the scanner.
    pub title: Option<String>,
    /// Set only by the scanner.
    pub agent: Option<SessionTranscriptAgent>,
    /// Set only by the scanner.
    pub run: SessionTranscriptRun,
    /// Claude Code's queue of messages sent while it works.
    queue: Vec<String>,
    /// The time on the line being read.
    line_at: Option<i64>,
    /// The start of a line whose end has not come yet.
    pending: Vec<u8>,
    dropping_line: bool,
    saw_message: bool,
    /// The main conversation has begun: an entry of it, of any kind. The
    /// subagents' turns read before it are dropped then.
    saw_main: bool,
    /// A compaction waiting for its summary, and for the command that asked
    /// for it, which Claude Code writes after the break.
    compaction: Option<SessionTranscriptScannerCompaction>,
    /// The Codex turn under way began with the person's message: a compaction
    /// inside it is Codex's own, not a `/compact`.
    codex_turn_prompted: bool,
    /// Where each typed Claude Code message began in the entries, by the line
    /// it follows (`parentUuid`, "" for none).
    prompt_starts: HashMap<String, (String, i32)>,
    /// The person's messages dropped that way so far.
    taken_back_messages: i32,
    /// Background work not reported back yet.
    background: Vec<SessionTranscriptBackgroundTask>,
    /// Where each of the person's prompts to Grok Build began in
    /// `main_entries`, by its `prompt_index`, for the ends of the turns
    /// (`GrokTurnEnds`).
    grok_prompts: Vec<(i32, i32)>,
    /// What each background call said it does, by call id, until it starts.
    background_titles: HashMap<String, String>,
    /// Calls whose result Claude Code shows from what they were given (an
    /// edit's diff, a written file), by call id, until the result comes.
    shown_calls: HashMap<String, SessionTranscriptScannerShownCall>,
    /// Calls to Claude Code's web-fetch agent, by call id, until the result
    /// comes: it shows as a fetch ("Received 5.5KB").
    web_fetches: HashSet<String>,
    /// Calls of the main conversation whose result has not come yet, by id.
    open_calls: IndexSet<String>,
    /// The Codex `exec` script under way: where its row is, and whether Codex
    /// has reported what it did (`item_completed`).
    codex_script: Option<SessionTranscriptScannerCodexScript>,
    /// The heading of the answer being read (its time and model), for the
    /// first of its lines that shows, and the id of the last one headed.
    pending_reply: Option<SessionTranscriptEntryReply>,
    replied_message: Option<String>,
    /// The command each Codex terminal runs, by its process id, for the later
    /// writes to it.
    codex_terminals: HashMap<String, String>,
    /// How far Codex's usage limits had gone when it last warned, as its
    /// screen tracks it (`RATE_LIMIT_WARNING_THRESHOLDS`).
    limit_warned_primary: i32,
    limit_warned_secondary: i32,
}

impl SessionTranscriptScanner {
    /// A message, and a compaction's summary, show whole; sessions hold
    /// pasted files and long reports. This only bounds an odd log.
    pub const MESSAGE_LIMIT: i32 = 1024 * 1024;

    /// A tool call's input is kept whole, in its own lines, for its row to
    /// open in full; folded, the row shows it on one line (`one_line`).
    pub const TOOL_INPUT_LIMIT: i32 = 1024 * 1024;

    /// A background command's name in the list of what is running.
    pub const TITLE_LIMIT: i32 = 400;

    /// How much of a tool call's input a folded row shows.
    pub const ONE_LINE_LIMIT: i32 = 800;

    /// A tool's output is kept whole, for its row to open in full; Claude
    /// Code cuts what it logs to tens of KB. This only bounds an odd log.
    pub const TOOL_RESULT_LIMIT: i32 = 2 * 1024 * 1024;

    /// A command's output between the turns is kept whole too.
    pub const NOTE_LIMIT: i32 = 1024 * 1024;

    /// A longer line is parsed only when it carries a turn marker.
    pub const UNFILTERED_LINE_LIMIT: i32 = 256 * 1024;

    /// A line past this is dropped unread (an embedded image, a request dump).
    pub const LINE_LIMIT: i32 = 16 * 1024 * 1024;

    /// What a line must hold to be parsed past `UNFILTERED_LINE_LIMIT`.
    const MARKERS: &[&[u8]] = &[
        b"\"type\":\"user\"",
        b"\"type\":\"assistant\"",
        b"\"type\":\"response_item\"",
        b"\"type\":\"message\"",
        b"\"type\":\"queued_command\"",
        b"\"type\":\"queue-operation\"",
        b"\"type\":\"compacted\"",
        // Grok and the Antigravity CLI put a space after each colon.
        b"\"type\": \"user\"",
        b"\"type\": \"assistant\"",
        b"\"type\": \"tool_result\"",
        b"\"type\": \"USER_INPUT\"",
        b"\"type\": \"PLANNER_RESPONSE\"",
        b"\"type\": \"GENERIC\"",
        b"\"type\": \"CHECKPOINT\"",
    ];

    /// The step types of an Antigravity CLI transcript.
    pub const AGY_STEP_TYPES: &[&str] = &[
        "USER_INPUT",
        "PLANNER_RESPONSE",
        "GENERIC",
        "SYSTEM_MESSAGE",
        "ERROR_MESSAGE",
        "CHECKPOINT",
    ];

    /// The input fields a tool call is summed up by, in order of preference.
    const SUMMARY_KEYS: &[&str] = &[
        "command",
        "file_path",
        "path",
        "pattern",
        "query",
        "url",
        "description",
        "prompt",
        "skill",
    ];

    /// How Claude Code words a monitor's end in its last event.
    const MONITOR_ENDS: &[&str] = &["expired", "stopped", "timed out"];

    /// The verbs of the line that ends a Claude Code turn.
    const TURN_VERBS: &[&str] = &[
        "Baked",
        "Brewed",
        "Churned",
        "Cogitated",
        "Cooked",
        "Crunched",
        "Sautéed",
        "Worked",
    ];

    /// The attachments `attachment_note` shows.
    pub const SHOWN_ATTACHMENT_TYPES: &[&str] = &[
        "file",
        "already_read_file",
        "directory",
        "compact_file_reference",
        "pdf_reference",
        "nested_memory",
        "invoked_skills",
        "skill_listing",
        "agent_listing_delta",
        "plan_file_reference",
        "mcp_resource",
        "task_status",
        "goal_status",
        "hook_blocking_error",
        "hook_non_blocking_error",
        "hook_error_during_execution",
        "hook_stopped_continuation",
        "hook_cancelled",
        "hook_system_message",
        "hook_permission_decision",
    ];

    /// Tools whose result Claude Code draws from the call: the change an edit
    /// made, the lines written.
    pub const SHOWN_RESULT_TOOLS: &[&str] = &["Edit", "MultiEdit", "Write"];

    /// The name of Claude Code's built-in agent that fetches web pages, which
    /// stands in for `WebFetch` where a session has no such tool of its own.
    pub const WEB_FETCH_AGENT: &str = "web-fetch";

    /// What Claude Code calls a call to its web-fetch agent: its main view
    /// draws one as it draws a fetch, "● Fetch(https://…)", on a line of its
    /// own (2.1.335).
    pub const WEB_FETCH_NAME: &str = "Fetch";

    /// The start of the notes Claude Code adds after an agent's report.
    const HARNESS_NOTE: &str = "[Harness note, not part of the agent's report: ";

    /// Tools whose steps Codex reports, or that are drawn here from the
    /// script; a script calling any other keeps its row as well.
    const REPORTED_SCRIPT_TOOLS: &[&str] = &[
        "exec_command",
        "apply_patch",
        "view_image",
        "web__run",
        "clock__sleep",
        "update_plan",
        "write_stdin",
    ];

    /// A JSON string literal, unrolled. A backtracking engine needs possessive
    /// quantifiers so a long one doesn't overflow its stack; this engine
    /// doesn't backtrack, and as the literal can end in one place only, the
    /// plain quantifiers match the same. `.` stops at line breaks.
    const STRING_LITERAL: &str = r#""[^"\\]*(?:\\[^\n\r\x{85}\x{2028}\x{2029}][^"\\]*)*""#;

    /// The turns of the main conversation so far.
    pub fn entries(&self) -> &[SessionTranscriptEntry] {
        &self.main_entries
    }

    /// True once a user or assistant message has been seen: what makes a whole
    /// file a conversation (tool traffic alone may be any program's).
    pub fn has_conversation(&self) -> bool {
        self.saw_message || self.saw_side_message
    }
}

/// A compaction waiting for its summary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SessionTranscriptScannerCompaction {
    automatic: bool,
    summary: String,
}

/// A call whose result Claude Code shows from what it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTranscriptScannerShownCall {
    pub name: String,
    pub input: IndexMap<String, String>,
}

/// The Codex `exec` script under way.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SessionTranscriptScannerCodexScript {
    call_id: String,
    row: i32,
    keeps_row: bool,
    reported: bool,
}

/// A hunk of a patch: where it starts in the old and new file, and its lines.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionTranscriptScannerHunk {
    pub old_start: i32,
    pub new_start: i32,
    pub lines: Vec<String>,
}

/// Claude Code's word on work in the background.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionTranscriptScannerTaskNotice {
    /// The tasks it is about: more than one when a new process finds them gone.
    pub ids: Vec<String>,
    /// Whether they ended. A monitor reports what it saw the same way.
    pub ended: bool,
    /// What Claude Code shows of it, on one line; what a monitor saw below it
    /// if that has more than one.
    pub summary: String,
}

impl SessionTranscript {
    /// Whether a file of this name may be a session log (`a.jsonl`).
    pub fn may_contain(name: &str) -> bool {
        let trimmed = name.trim_end_matches('/');
        let last = trimmed
            .rfind('/')
            .map_or(trimmed, |slash| &trimmed[slash + 1..]);
        let Some(dot) = last.rfind('.') else {
            return false;
        };
        dot > 0 && Self::EXTENSIONS.contains(&last[dot + 1..].to_lowercase().as_str())
    }

    /// Each call in a run on a line of its own, as Codex heads its steps
    /// ("Ran  git status", "Explored  Read README.md"), cut to one line.
    pub fn step_headings(run: &[SessionTranscriptEntry]) -> Vec<String> {
        run.iter()
            .filter_map(|entry| {
                let Kind::Tool { name } = &entry.kind else {
                    return None;
                };
                let line = if entry.text.is_empty() {
                    name.clone()
                } else {
                    format!(
                        "{name}  {}",
                        SessionTranscriptScanner::one_line(&entry.text)
                    )
                };
                Some(if text::utf16_len(&line) > 90 {
                    format!("{}…", take_utf16(&line, 89))
                } else {
                    line
                })
            })
            .collect()
    }

    pub fn parse(text: &str) -> Option<SessionTranscript> {
        let mut scanner = SessionTranscriptScanner::new();
        scanner.feed(text.as_bytes());
        scanner.finish(None, false)
    }
}

/// The first `units` UTF-16 units of `text`, less half an emoji the cut
/// would leave (a cut counted in UTF-16 units would keep its first half).
fn take_utf16(text: &str, units: usize) -> &str {
    let mut count = 0;
    for (at, c) in text.char_indices() {
        count += c.len_utf16();
        if count > units {
            return &text[..at];
        }
    }
    text
}

type Compaction = SessionTranscriptScannerCompaction;
type ShownCall = SessionTranscriptScannerShownCall;
type CodexScript = SessionTranscriptScannerCodexScript;
type TaskNotice = SessionTranscriptScannerTaskNotice;
type Agent = SessionTranscriptAgent;

impl SessionTranscriptScanner {
    pub fn new() -> Self {
        SessionTranscriptScanner {
            main_entries: Vec::new(),
            waiting: Vec::new(),
            side_entries: Vec::new(),
            saw_side_message: false,
            saw_side: false,
            on_sidechain: false,
            title: None,
            agent: None,
            run: SessionTranscriptRun::default(),
            queue: Vec::new(),
            line_at: None,
            pending: Vec::new(),
            dropping_line: false,
            saw_message: false,
            saw_main: false,
            compaction: None,
            codex_turn_prompted: false,
            prompt_starts: HashMap::new(),
            taken_back_messages: 0,
            background: Vec::new(),
            grok_prompts: Vec::new(),
            background_titles: HashMap::new(),
            shown_calls: HashMap::new(),
            web_fetches: HashSet::new(),
            open_calls: IndexSet::new(),
            codex_script: None,
            pending_reply: None,
            replied_message: None,
            codex_terminals: HashMap::new(),
            limit_warned_primary: 0,
            limit_warned_secondary: 0,
        }
    }

    /// Reads the log's next bytes, cut anywhere: inside a line, or inside a
    /// character.
    pub fn feed(&mut self, mut chunk: &[u8]) {
        while let Some(newline) = memchr::memchr(b'\n', chunk) {
            let (line, rest) = chunk.split_at(newline);
            chunk = &rest[1..];
            if self.dropping_line {
                self.dropping_line = false;
            } else if self.pending.is_empty() {
                self.consume(line);
            } else {
                self.pending.extend_from_slice(line);
                let pending = std::mem::take(&mut self.pending);
                self.consume(&pending);
                self.pending = pending;
            }
            self.clear_pending();
        }
        if self.dropping_line {
            return;
        }
        self.pending.extend_from_slice(chunk);
        if self.pending.len() > Self::LINE_LIMIT as usize {
            self.clear_pending();
            self.dropping_line = true;
        }
    }

    /// Ends the reading: what is left without a line end counts as the last
    /// line. For a log that may still grow, call `snapshot` instead and keep
    /// feeding.
    ///
    /// `from_inside`: the lines are a stretch of a log known to be a
    /// session's, read from inside it (the session screen reads a log from
    /// its end). Whatever of the conversation they hold shows then, a run of
    /// tool calls with nothing said too. (Usually no turn ends,
    /// not from inside.)
    pub fn finish(
        &mut self,
        turn_ends: Option<&GrokTurnEnds>,
        from_inside: bool,
    ) -> Option<SessionTranscript> {
        if !self.pending.is_empty() && !self.dropping_line {
            let pending = std::mem::take(&mut self.pending);
            self.consume(&pending);
            self.pending = pending;
        }
        self.clear_pending();
        self.add_compaction();
        let agent = self.agent?;
        if !(self.has_conversation() || (from_inside && (self.saw_main || self.saw_side))) {
            return None;
        }
        let mut shown = if self.saw_main {
            self.main_entries.clone()
        } else {
            self.side_entries.clone()
        };
        // How Grok Build's turns ended, read from its updates file, each
        // under its turn.
        if let Some(ends) = turn_ends.filter(|_| agent == Agent::Grok && self.saw_main) {
            shown = Self::placing(ends, &shown, &self.grok_prompts);
        }
        Some(SessionTranscript {
            agent,
            title: self.title.clone(),
            entries: shown,
            run: self.run.clone(),
            queued: self.queue.iter().filter_map(|raw| typed(raw)).collect(),
            taken_back_messages: self.taken_back_messages,
            background: self.background.clone(),
            open_calls: self.open_calls.clone(),
        })
    }

    /// The conversation read so far, as `finish` would give it, while this
    /// scanner keeps a half-written last line for the next `feed`.
    pub fn snapshot(
        &self,
        turn_ends: Option<&GrokTurnEnds>,
        from_inside: bool,
    ) -> Option<SessionTranscript> {
        self.copy().finish(turn_ends, from_inside)
    }

    /// An independent scanner in the same state, except that it leaves out
    /// whether the Codex turn under way began with the person's message, so a
    /// copy takes a compaction in it for a `/compact`.
    pub fn copy(&self) -> SessionTranscriptScanner {
        let mut other = self.clone();
        other.codex_turn_prompted = false;
        other
    }

    // region Lines

    fn clear_pending(&mut self) {
        self.pending.clear();
        // A long line's buffer is not kept for the short ones that follow.
        if self.pending.capacity() > 64 * 1024 {
            self.pending = Vec::new();
        }
    }

    fn claim(&mut self, agent: Agent) {
        if self.agent.is_none() {
            self.agent = Some(agent);
        }
    }

    fn consume(&mut self, bytes: &[u8]) {
        let length = bytes.len();
        if length <= 1 {
            return;
        }
        if length > Self::UNFILTERED_LINE_LIMIT as usize
            && !Self::MARKERS.iter().any(|marker| contains(bytes, marker))
        {
            return;
        }
        let Some(text) = decode_utf8(bytes) else {
            return;
        };
        let Some(Json::Object(line)) = parse_json(text) else {
            return;
        };
        let Some(kind) = line.get("type").string() else {
            return;
        };
        self.line_at = line
            .get("timestamp")
            .string()
            .or_else(|| line.get("created_at").string())
            .and_then(time::parse_millis);

        if Self::AGY_STEP_TYPES.contains(&kind) && line.get("step_index").is_some() {
            self.agy_step(&line, kind);
            return;
        }
        match kind {
            "user" | "assistant" => {
                let Some(message) = line.get("message").object() else {
                    // Grok writes the message itself as the line.
                    if line.get("content").is_some() {
                        self.grok_line(&line, kind);
                    }
                    return;
                };
                // A message says the mode it was typed in, and Claude Code no
                // longer writes a record of its own for each change.
                if !line.get("isSidechain").is_true() {
                    self.claude_mode(&line);
                }
                self.claude_message(&line, message, kind);
            }
            "system" => {
                // Grok's log opens with its system prompt, as a line of its
                // own.
                if line.get("subtype").is_none()
                    && matches!(line.get("content"), Some(Json::String(_)))
                {
                    self.claim(Agent::Grok);
                    return;
                }
                self.claude_system(&line);
            }
            "tool_result" | "backend_tool_call" => self.grok_line(&line, kind),
            "attachment" => {
                let Some(attachment) = line.get("attachment").object() else {
                    return;
                };
                if attachment.get("type").string() == Some("queued_command") {
                    // A message sent while Claude Code worked, read in the
                    // middle of its turn.
                    self.claude_queued_command(&line, attachment);
                } else if let Some(on) = Self::ultracode_attachment(attachment) {
                    // Written with a message when Ultracode was turned on or
                    // off since the last one.
                    self.note_ultracode(on);
                } else if !line.get("isSidechain").is_true() {
                    // What Claude Code prints for the files, skills and hooks
                    // it read in.
                    let Some(note) = Self::attachment_note(attachment) else {
                        return;
                    };
                    self.claim(Agent::ClaudeCode);
                    let mark = Self::attachment_mark(attachment);
                    self.add_marked(Kind::Note, clipped(&note, Self::NOTE_LIMIT), &mark);
                }
            }
            "queue-operation" => self.claude_queue(&line),
            "ai-title" => {
                if let Some(title) = non_empty(line.get("aiTitle")) {
                    self.title = Some(title.to_string());
                }
            }
            "summary" => {
                if self.title.is_none()
                    && let Some(summary) = non_empty(line.get("summary"))
                {
                    self.title = Some(summary.to_string());
                }
            }
            "permission-mode" => self.claude_mode(&line),
            "turn_context" => {
                if let Some(payload) = line.get("payload").object() {
                    // Codex writes what each turn runs at ahead of it.
                    self.codex_runs(payload);
                }
            }
            "response_item" => {
                if let Some(payload) = line.get("payload").object() {
                    self.codex_item(payload);
                }
            }
            "event_msg" => {
                let Some(payload) = line.get("payload").object() else {
                    return;
                };
                match payload.get("type").string() {
                    Some("task_started") => self.codex_turn_prompted = false,
                    Some("thread_settings_applied") => {
                        // And again as soon as it changes, between turns too.
                        if let Some(settings) = payload.get("thread_settings").object() {
                            self.codex_runs(settings);
                        }
                    }
                    Some("turn_aborted") => {
                        // A turn stopped from the keyboard; Codex's own
                        // screen says so.
                        if payload.get("reason").string() != Some("interrupted") {
                            return;
                        }
                        self.claim(Agent::Codex);
                        self.add_marked(
                            Kind::Note,
                            "Conversation interrupted - use /feedback if something went wrong"
                                .to_string(),
                            "■",
                        );
                    }
                    Some("task_complete") => {
                        self.claim(Agent::Codex);
                        let error = payload
                            .get("error")
                            .object()
                            .and_then(|error| error.get("message"))
                            .string()
                            .or_else(|| payload.get("error").string());
                        if let Some(error) = error.filter(|error| !error.is_empty()) {
                            // "■ You've hit your usage limit…", in red on
                            // Codex's screen.
                            self.add_marked(Kind::Note, clipped(error, Self::NOTE_LIMIT), "■");
                        }
                        // "Worked for 1m 50s • 2:39 PM" under the turn's
                        // answer.
                        if let Some(ms) = payload.get("duration_ms").number() {
                            let at = payload
                                .get("completed_at")
                                .number()
                                .map(|seconds| (seconds * 1000.0) as i64)
                                .or(self.line_at);
                            let text =
                                format!("Worked for {}", Self::codex_elapsed((ms / 1000.0) as i32));
                            self.add(Kind::Turn { at_millis: at }, text);
                        }
                    }
                    Some("item_completed") => {
                        if let Some(item) = payload.get("item").object() {
                            self.codex_reported(item);
                        }
                    }
                    // "Heads up, you have less than 25% of your weekly limit
                    // left…", as Codex's screen warns while it runs.
                    Some("token_count") => {
                        if let Some(limits) = payload.get("rate_limits").object() {
                            for warning in self.codex_limit_warnings(limits) {
                                self.add_marked(Kind::Note, warning, "⚠");
                            }
                        }
                    }
                    _ => {}
                }
            }
            "compacted" => {
                // Codex replaced the history above with a summary for the
                // model ("Context compacted" on its screen). Codex 0.16x
                // keeps that summary encrypted (`message` is empty); older
                // ones wrote it out.
                self.claim(Agent::Codex);
                self.add_compaction();
                let message = line
                    .get("payload")
                    .object()
                    .and_then(|payload| payload.get("message"))
                    .string();
                let summary = trim_space_or_newline(message.unwrap_or(""));
                self.compaction = Some(Compaction {
                    automatic: self.codex_turn_prompted,
                    summary: clipped(summary, Self::MESSAGE_LIMIT),
                });
            }
            // Older Codex logs write the item itself as the line; Grok writes
            // its reasoning's summary as a line of its own.
            "message"
            | "function_call"
            | "function_call_output"
            | "local_shell_call"
            | "custom_tool_call"
            | "custom_tool_call_output"
            | "reasoning" => {
                if kind == "reasoning" && self.agent == Some(Agent::Grok) {
                    self.grok_line(&line, kind);
                } else {
                    self.codex_item(&line);
                }
            }
            _ => {}
        }
    }

    // region Grok Build

    /// A line of Grok's `chat_history.jsonl`: the messages it sends the
    /// model, as the model takes them. The person's words come wrapped in
    /// `<user_query>`, among `user` lines of context Grok writes itself.
    fn grok_line(&mut self, line: &JsonObject, kind: &str) {
        self.claim(Agent::Grok);
        match kind {
            "user" => {
                let blocks = line.get("content").objects().unwrap_or_default();
                let mut text = blocks
                    .iter()
                    .filter_map(|block| block.get("text").string())
                    .collect::<Vec<_>>()
                    .join("\n");
                if blocks.is_empty()
                    && let Some(plain) = line.get("content").string()
                {
                    text = plain.to_string();
                }
                let reason = line.get("synthetic_reason").string();
                let prompt = line.get("prompt_index").number().map(|n| n as i32);
                if let Some(prompt) = prompt.filter(|_| !self.on_sidechain) {
                    self.grok_prompts
                        .push((prompt, self.main_entries.len() as i32));
                }
                if reason == Some("compaction_meta") && !text.starts_with('<') {
                    // What replaced the conversation above when it was
                    // compacted.
                    self.add_compaction();
                    self.compaction = Some(Compaction {
                        automatic: true,
                        summary: clipped(trim_space_or_newline(&text), Self::MESSAGE_LIMIT),
                    });
                    return;
                }
                let typed = GrokUserText::typed(&text, reason, line.get("prompt_index").is_some());
                if let Some(typed) = typed {
                    if !self.on_sidechain {
                        self.run.prompt_at_millis = self.line_at.or(self.run.prompt_at_millis);
                    }
                    self.add(Kind::User, clipped(&typed, Self::MESSAGE_LIMIT));
                } else if let Some(note) = GrokUserText::note(&text, reason) {
                    self.add_marked(Kind::Note, clipped(&note, Self::NOTE_LIMIT), "•");
                }
            }
            "assistant" => {
                let model = line.get("model_id").string();
                if let Some(model) = model.filter(|model| !model.is_empty()) {
                    self.run.model = Some(model.to_string());
                }
                if let Some(effort) = non_empty(line.get("reasoning_effort")) {
                    self.run.effort = Some(effort.to_string());
                }
                let content = line.get("content");
                let said = content
                    .string()
                    .map_or_else(|| Self::result_text(content), str::to_string);
                let text = trim_space_or_newline(&said);
                if !text.is_empty() {
                    self.pending_reply = Some(SessionTranscriptEntryReply {
                        at_millis: self.line_at,
                        model: model.map(str::to_string),
                    });
                    self.add(Kind::Assistant, clipped(text, Self::MESSAGE_LIMIT));
                }
                for call in line.get("tool_calls").objects().unwrap_or_default() {
                    let arguments = call.get("arguments");
                    let parsed = arguments.string().and_then(parse_json);
                    let input = parsed.as_ref().or(arguments);
                    let name = call.get("name").string().unwrap_or("tool");
                    self.add(
                        tool(&Self::grok_tool_name(name)),
                        Self::grok_tool_input(name, input),
                    );
                }
            }
            "reasoning" => {
                // Grok keeps its reasoning encrypted; the summary is what it
                // shows.
                let text = line
                    .get("summary")
                    .objects()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|part| part.get("text").string().map(trim_space_or_newline))
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if !text.is_empty() {
                    self.add(Kind::Thinking, clipped(&text, Self::MESSAGE_LIMIT));
                }
            }
            "tool_result" => {
                let mut text = Self::result_text(line.get("content"));
                let mut failed = line.get("is_error").is_true();
                // A command's result starts with its exit code: `exit: 0`.
                if let Some(rest) = text.strip_prefix("exit: ") {
                    let first_end = text.find(is_newline_char).unwrap_or(text.len());
                    let digits = &rest[..first_end - "exit: ".len()];
                    if let Ok(code) = digits.trim_matches([' ', '\t']).parse::<i32>() {
                        failed = failed || code != 0;
                        text = text[first_end..].trim_matches(is_newline_char).to_string();
                    }
                }
                if !text.is_empty() || failed {
                    self.add(Kind::ToolResult { failed }, text);
                }
            }
            "backend_tool_call" => {
                // A search the model ran on xAI's side.
                let call = line.get("kind").object();
                let action = call.and_then(|call| call.get("action")).object();
                let query = action
                    .and_then(|action| action.get("query"))
                    .string()
                    .unwrap_or("");
                let name = call
                    .and_then(|call| call.get("tool_type"))
                    .string()
                    .unwrap_or("web_search");
                self.add(tool(name), query.to_string());
            }
            _ => {}
        }
    }

    // endregion

    // region Antigravity CLI

    /// A step of an Antigravity CLI conversation, as its
    /// `transcript_full.jsonl` keeps it: what was asked, what the model said
    /// and called, what each call gave back.
    fn agy_step(&mut self, step: &JsonObject, kind: &str) {
        self.claim(Agent::Antigravity);
        match kind {
            "USER_INPUT" => {
                let Some(typed) = AgyUserText::typed(step.get("content").string().unwrap_or(""))
                else {
                    return;
                };
                if !self.on_sidechain {
                    self.run.prompt_at_millis = self.line_at.or(self.run.prompt_at_millis);
                }
                self.add(Kind::User, clipped(&typed, Self::MESSAGE_LIMIT));
            }
            "PLANNER_RESPONSE" => {
                let model = step.get("model").string();
                if let Some(id) = model.filter(|model| !model.is_empty()) {
                    // It ends in the effort: `gemini-4-neon-high`.
                    let split = id
                        .rsplit_once('-')
                        .filter(|(_, effort)| AgentStartOptions::AGY_EFFORTS.contains(effort));
                    self.run.model = Some(split.map_or(id, |(model, _)| model).to_string());
                    self.run.effort = split.map(|(_, effort)| effort.to_string());
                }
                if let Some(thinking) = trimmed_non_empty(step.get("thinking")) {
                    self.add(Kind::Thinking, clipped(thinking, Self::MESSAGE_LIMIT));
                }
                if let Some(content) = trimmed_non_empty(step.get("content")) {
                    self.pending_reply = Some(SessionTranscriptEntryReply {
                        at_millis: self.line_at,
                        model: model.map(str::to_string),
                    });
                    self.add(Kind::Assistant, clipped(content, Self::MESSAGE_LIMIT));
                }
                for call in step.get("tool_calls").objects().unwrap_or_default() {
                    let name = call.get("name").string().unwrap_or("tool");
                    self.add(
                        tool(&Self::agy_tool_name(name)),
                        Self::agy_tool_input(name, call.get("args")),
                    );
                }
            }
            "GENERIC" => {
                // A call's result; the CLI heads a command's with its times.
                let mut failed = step.get("status").string() == Some("ERROR");
                let result = Self::result_text(step.get("content"));
                let kept = AgentText::lines(&result, false)
                    .into_iter()
                    .filter(|line| {
                        !line.starts_with("Created At: ") && !line.starts_with("Completed At: ")
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    .replace('\r', "");
                let mut text = trim_space_or_newline(&kept).to_string();
                if let Some(code) = Self::agy_exit_code(&text) {
                    failed = failed || code != 0;
                }
                if let Some(error) = trimmed_non_empty(step.get("error")) {
                    failed = true;
                    text = if text.is_empty() {
                        error.to_string()
                    } else {
                        format!("{text}\n{error}")
                    };
                }
                if !text.is_empty() || failed {
                    self.add(
                        Kind::ToolResult { failed },
                        clipped(&text, Self::TOOL_RESULT_LIMIT),
                    );
                }
            }
            "ERROR_MESSAGE" => {
                // An API error the CLI shows and retries ("No capacity
                // available…").
                let Some(error) = trimmed_non_empty(step.get("error")) else {
                    return;
                };
                self.add_marked(Kind::Note, clipped(error, Self::NOTE_LIMIT), "⚠");
            }
            "CHECKPOINT" => {
                // The summary a compaction left in place of the conversation
                // above.
                let summary = trim_space_or_newline(step.get("content").string().unwrap_or(""));
                self.add_compaction();
                self.compaction = Some(Compaction {
                    automatic: true,
                    summary: clipped(summary, Self::MESSAGE_LIMIT),
                });
            }
            // SYSTEM_MESSAGE: notes the CLI writes for the model alone.
            _ => {}
        }
    }

    // endregion

    fn add(&mut self, kind: SessionTranscriptEntryKind, text: String) {
        self.add_entry(kind, text, None, None, false);
    }

    fn add_marked(&mut self, kind: SessionTranscriptEntryKind, text: String, mark: &str) {
        self.add_entry(kind, text, Some(mark.to_string()), None, false);
    }

    fn add_entry(
        &mut self,
        kind: SessionTranscriptEntryKind,
        text: String,
        mark: Option<String>,
        call: Option<String>,
        keeping_compaction: bool,
    ) {
        if !keeping_compaction {
            self.add_compaction();
        }
        let is_message = kind == Kind::User || kind == Kind::Assistant;
        if self.on_sidechain {
            // Once the main conversation has begun these are never shown.
            if self.saw_main {
                return;
            }
            self.side_entries.push(SessionTranscriptEntry {
                kind,
                text,
                reply: None,
                mark,
                call,
            });
            self.saw_side = true;
            if is_message {
                self.saw_side_message = true;
            }
        } else {
            let reply = if kind == Kind::Assistant {
                self.pending_reply.take()
            } else {
                None
            };
            self.main_entries.push(SessionTranscriptEntry {
                kind,
                text,
                reply,
                mark,
                call,
            });
            if is_message {
                self.saw_message = true;
            }
            if !self.saw_main {
                self.saw_main = true;
                self.side_entries.clear();
            }
        }
    }

    /// The break a compaction left, once what follows it is known.
    fn add_compaction(&mut self) {
        let Some(compaction) = self.compaction.take() else {
            return;
        };
        let side = self.on_sidechain;
        self.on_sidechain = false;
        let kind = Kind::Compacted {
            automatic: compaction.automatic,
        };
        self.add_entry(kind, compaction.summary, None, None, true);
        self.on_sidechain = side;
    }

    // endregion

    // region Claude Code

    /// Lines Claude Code writes about the session itself: a compaction, the
    /// commands typed into it, its notices (the API retrying), the recap it
    /// writes while the person is away, how long each turn took and stop
    /// hooks that had something to say.
    fn claude_system(&mut self, line: &JsonObject) {
        if line.get("isSidechain").is_true() {
            return;
        }
        match line.get("subtype").string() {
            Some("turn_duration") => {
                // "✻ Cogitated for 1m 2s · done 6:05 PM", its verb picked by
                // the line's id.
                let Some(ms) = line.get("durationMs").number() else {
                    return;
                };
                self.claim(Agent::ClaudeCode);
                let verb = Self::turn_verb(line.get("uuid").string().unwrap_or(""));
                let text = format!("{verb} for {}", Self::duration(ms));
                if let Some(work) = Self::pending_work(line) {
                    // "✻ Waiting for 1 dynamic workflow to finish": the turn
                    // goes on when the work reports back.
                    self.add(
                        Kind::Turn { at_millis: None },
                        format!("Waiting for {work} to finish"),
                    );
                    self.waiting
                        .push((self.main_entries.len() - 1, text, self.line_at));
                    return;
                }
                self.nothing_waits();
                self.add(
                    Kind::Turn {
                        at_millis: self.line_at,
                    },
                    text,
                );
            }
            Some("stop_hook_summary") => {
                let Some(note) = Self::stop_hook_note(line) else {
                    return;
                };
                self.claim(Agent::ClaudeCode);
                self.add_marked(Kind::Note, clipped(&note, Self::NOTE_LIMIT), "●");
            }
            Some("compact_boundary") => {
                // A log's end may begin here: the break shows, with what
                // follows.
                self.claim(Agent::ClaudeCode);
                self.add_compaction();
                let trigger = line
                    .get("compactMetadata")
                    .object()
                    .and_then(|meta| meta.get("trigger"))
                    .string();
                self.compaction = Some(Compaction {
                    automatic: trigger == Some("auto"),
                    summary: String::new(),
                });
            }
            Some("local_command") => {
                // A command handled by Claude Code itself (/fast, /restart)
                // or what it printed.
                let Some(text) = line.get("content").string() else {
                    return;
                };
                self.claim(Agent::ClaudeCode);
                self.add_message(Kind::User, text, None, None);
            }
            Some(subtype @ ("informational" | "away_summary")) => {
                // "● Goal still active · the API was unavailable…", "※ recap:
                // …".
                let Some(text) = line.get("content").string() else {
                    return;
                };
                self.claim(Agent::ClaudeCode);
                self.went_on_without(line);
                let note = Self::note_text(text);
                if note.is_empty() {
                    return;
                }
                if subtype == "away_summary" {
                    self.add_marked(Kind::Note, format!("recap: {note}"), "※");
                } else {
                    self.add_marked(Kind::Note, note, "●");
                }
            }
            _ => {}
        }
    }

    /// The work in the background a turn ended with: "2 background agents and
    /// 1 dynamic workflow". None for a turn that left none.
    fn pending_work(line: &JsonObject) -> Option<String> {
        let pending = |key: &str, noun: &str| {
            let count = line.get(key).number().map(|count| count as i32);
            count
                .filter(|&count| count > 0)
                .map(|count| counted(count, noun))
        };
        let agents = pending("pendingBackgroundAgentCount", "background agent");
        let workflows = pending("pendingWorkflowCount", "dynamic workflow");
        let work: Vec<String> = agents.into_iter().chain(workflows).collect();
        (!work.is_empty()).then(|| work.join(" and "))
    }

    /// Drops what a message Claude Code took back left, once a typed message
    /// follows the same line as it. Logs without `parentUuid` (older ones,
    /// hand-made ones) are read as they are.
    fn take_back(&mut self, before: &JsonObject) {
        let Some(uuid) = before.get("uuid").string() else {
            return;
        };
        let Some(parent) = before.get("parentUuid") else {
            return;
        };
        let key = parent.as_str().unwrap_or("").to_string();
        if let Some((first, start)) = self.prompt_starts.get(&key).cloned()
            && first != uuid
        {
            self.drop_from(start);
        }
        self.prompt_starts
            .insert(key, (uuid.to_string(), self.main_entries.len() as i32));
    }

    /// Drops a message stopped before its answer once Claude Code itself goes
    /// on from the line in front of it: with a command run since (`/effort`),
    /// with work in the background reporting back, or with a note. The
    /// person's next message follows that, and no longer tells. One that was
    /// answered stays: only the person goes back past an answer.
    fn went_on_without(&mut self, line: &JsonObject) {
        let Some(uuid) = line.get("uuid").string() else {
            return;
        };
        let Some(parent) = line.get("parentUuid") else {
            return;
        };
        let Some((first, start)) = self.prompt_starts.get(parent.as_str().unwrap_or("")) else {
            return;
        };
        let since = self.main_entries.get(*start as usize..);
        let is_unanswered = since.is_some_and(|since| {
            since
                .iter()
                .all(|entry| matches!(entry.kind, Kind::User | Kind::Note | Kind::Compacted { .. }))
        });
        if first != uuid && is_unanswered {
            self.drop_from(*start);
        }
    }

    /// Drops a message taken back, whose entries begin at `start`, and what
    /// came after it.
    fn drop_from(&mut self, start: i32) {
        if !(0..=self.main_entries.len() as i64).contains(&i64::from(start)) {
            return;
        }
        let dropped: Vec<SessionTranscriptEntry> =
            self.main_entries.drain(start as usize..).collect();
        let users = dropped
            .iter()
            .filter(|entry| entry.kind == Kind::User)
            .count() as i32;
        self.taken_back_messages += users;
        // A compaction break written in front of the message stays.
        self.main_entries.extend(
            dropped
                .into_iter()
                .filter(|entry| matches!(entry.kind, Kind::Compacted { .. })),
        );
        self.prompt_starts.retain(|_, (_, at)| *at < start);
        self.waiting.retain(|(at, ..)| *at < start as usize);
    }

    fn claude_message(&mut self, line: &JsonObject, message: &JsonObject, role: &str) {
        // Notes the client wrote for the model are not the conversation.
        // Another session's message is marked so too, and Claude Code shows
        // it all the same ("› Message from @…").
        if line.get("isMeta").is_true() && origin(line) != Some("peer") {
            if !line.get("isSidechain").is_true() {
                self.went_on_without(line);
            }
            return;
        }
        if line.get("isCompactSummary").is_true() {
            // The summary that replaced a compacted history: kept with the
            // break.
            let summary = Self::compact_summary(message.get("content"));
            let automatic = self
                .compaction
                .as_ref()
                .is_some_and(|compaction| compaction.automatic);
            self.compaction = Some(Compaction { automatic, summary });
            return;
        }
        self.claim(Agent::ClaudeCode);
        self.on_sidechain = line.get("isSidechain").is_true();
        self.claude_message_content(line, message, role);
        self.on_sidechain = false;
    }

    fn claude_message_content(&mut self, line: &JsonObject, message: &JsonObject, role: &str) {
        let kind = if role == "user" {
            Kind::User
        } else {
            Kind::Assistant
        };
        let content = message.get("content");
        if !self.on_sidechain && kind == Kind::User {
            self.note_background_start(line, content);
            if let Some(notice) = content.string().and_then(Self::task_notification) {
                // Background work reporting back starts a turn of its own;
                // Claude Code shows it as a line of its own, not as the
                // person's.
                self.went_on_without(line);
                self.run.prompt_at_millis = self.line_at.or(self.run.prompt_at_millis);
                self.note_background(notice);
                return;
            }
        }
        let origin = origin(line);
        let sender = sender(line);
        let sender = sender.as_deref();
        if !self.on_sidechain {
            if kind == Kind::Assistant {
                // "<synthetic>" marks a message Claude Code wrote itself.
                let model = message.get("model").string();
                if let Some(model) =
                    model.filter(|model| !model.is_empty() && !model.starts_with('<'))
                {
                    self.run.model = Some(model.to_string());
                    self.run.picked_model = None;
                    self.run.effort = non_empty(line.get("effort")).map(str::to_string);
                    let said = SessionTranscriptSaid {
                        at_millis: self.line_at,
                        turn_at_millis: self.run.prompt_at_millis,
                    };
                    self.run.model_said = said;
                    self.run.effort_said = said;
                }
                // One heading per answer, over the first of its lines that
                // shows.
                let id = message.get("id").string();
                if id.is_none() || id != self.replied_message.as_deref() {
                    self.replied_message = id.map(str::to_string);
                    self.pending_reply = Some(SessionTranscriptEntryReply {
                        at_millis: self.line_at,
                        model: model.map(str::to_string),
                    });
                }
            } else if is_typed(content) {
                self.run.prompt_at_millis = self.line_at.or(self.run.prompt_at_millis);
                self.take_back(line);
            }
        }
        if let Some(text) = content.string() {
            self.add_message(kind, text, origin, sender);
            return;
        }
        let Some(blocks) = content.objects() else {
            return;
        };
        for block in &blocks {
            match block.get("type").string() {
                Some("text") => {
                    if let Some(text) = block.get("text").string() {
                        self.add_message(kind.clone(), text, origin, sender);
                    }
                }
                Some("thinking") => {
                    // Most are empty: only a signature, nothing to read.
                    let text = trim_space_or_newline(block.get("thinking").string().unwrap_or(""));
                    if !text.is_empty() {
                        self.add(Kind::Thinking, clipped(text, Self::MESSAGE_LIMIT));
                    }
                }
                // A tool the API runs (the advisor); its result comes back
                // encrypted.
                Some("server_tool_use") => {
                    let name = block.get("name").string().unwrap_or("tool");
                    self.add(tool(name), Self::input_summary(block.get("input")));
                }
                // Encrypted; Claude Code says only how the call went.
                Some("advisor_tool_result") => {
                    if let Some((text, failed)) = Self::advisor_result(block.get("content")) {
                        self.add(Kind::ToolResult { failed }, text);
                    }
                }
                Some("tool_use") => self.claude_tool_use(block),
                Some("tool_result") => self.claude_tool_result(line, block),
                // A kind of block this reader does not know yet: its text
                // still shows (an image, an encrypted result has none).
                _ => {
                    if let Some(text) = block.get("text").string() {
                        self.add_message(kind.clone(), text, origin, sender);
                    }
                }
            }
        }
        // A pasted image: "⎿ [Image #1]" under the message, one per image.
        if kind == Kind::User
            && origin.is_none_or(|origin| ClaudeTranscriptRules::PERSON_ORIGINS.contains(&origin))
        {
            let images = blocks
                .iter()
                .filter(|block| block.get("type").string() == Some("image"))
                .count();
            for number in 1..=images {
                self.add_marked(Kind::Note, format!("[Image #{number}]"), "⎿");
            }
        }
    }

    fn claude_tool_use(&mut self, block: &JsonObject) {
        let name = block.get("name").string().unwrap_or("tool");
        let input_value = block.get("input");
        let input = input_value.object();
        let id = block.get("id").string();
        let web_fetch = Self::is_web_fetch(name, input_value);
        if let Some(id) = id {
            let on_main = !self.on_sidechain;
            if let Some(input) = input.filter(|input| {
                on_main && (input.get("run_in_background").is_true() || name == "Monitor")
            }) {
                let said = input
                    .get("description")
                    .string()
                    .or_else(|| input.get("command").string())
                    .unwrap_or("");
                self.background_titles
                    .insert(id.to_string(), clipped(said, Self::TITLE_LIMIT));
            }
            if Self::SHOWN_RESULT_TOOLS.contains(&name) {
                let strings: IndexMap<String, String> = input
                    .map(|input| {
                        input
                            .iter()
                            .filter_map(|(key, value)| {
                                value.as_str().map(|text| (key.clone(), text.to_string()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let call = ShownCall {
                    name: name.to_string(),
                    input: strings,
                };
                self.shown_calls.insert(id.to_string(), call);
            }
            if web_fetch {
                self.web_fetches.insert(id.to_string());
            }
            if on_main {
                self.open_calls.insert(id.to_string());
            }
        }
        let shown_name = if web_fetch {
            Self::WEB_FETCH_NAME
        } else {
            name
        };
        let text = Self::tool_input(name, input_value);
        self.add_entry(tool(shown_name), text, None, id.map(str::to_string), false);
    }

    fn claude_tool_result(&mut self, line: &JsonObject, block: &JsonObject) {
        let failed = block.get("is_error").is_true();
        let mut text = Self::result_text(block.get("content"));
        let id = block.get("tool_use_id").string();
        if let Some(id) = id {
            self.open_calls.shift_remove(id);
        }
        let call = id.and_then(|id| self.shown_calls.remove(id));
        let web_fetch = id.is_some_and(|id| self.web_fetches.remove(id));
        if !failed && Self::is_workflow_launch(line.get("toolUseResult")) {
            // In place of what the model is told: the run's files, and how to
            // start it again.
            text = "Running in background".to_string();
        } else if let Some((_, task)) = Self::stopped_task(line) {
            text = format!("{task} · stopped");
        } else if !failed {
            // What Claude Code shows under the call: an edit's diff, the
            // lines written, the size of an image read.
            if let Some(shown) = Self::shown_result(call.as_ref(), line.get("toolUseResult"), &text)
            {
                text = clipped(&shown, Self::TOOL_RESULT_LIMIT);
            }
        }
        if web_fetch && !failed {
            // A fetch's line ("Received 5.5KB"), then what an agent's
            // detailed view shows.
            if let Some(fetched) = Self::web_fetch_result(line.get("toolUseResult")) {
                text = if text.is_empty() {
                    fetched
                } else {
                    clipped(&format!("{fetched}\n\n{text}"), Self::TOOL_RESULT_LIMIT)
                };
            }
        }
        if !text.is_empty() || failed {
            self.add(Kind::ToolResult { failed }, text);
        }
    }

    /// Claude Code reads a message sent while it works at its next step, and
    /// logs it as an attachment to that step rather than as a user line.
    /// Task notifications and messages from other sessions arrive the same
    /// way, and read as they do on a line of their own.
    fn claude_queued_command(&mut self, line: &JsonObject, attachment: &JsonObject) {
        let notice = if line.get("isSidechain").is_true() {
            None
        } else {
            attachment
                .get("prompt")
                .string()
                .and_then(Self::task_notification)
        };
        if let Some(notice) = notice {
            // Background work reporting back in the middle of a turn.
            self.claim(Agent::ClaudeCode);
            self.note_background(notice);
            return;
        }
        let origin = origin(attachment);
        let sender = sender(attachment);
        if origin.is_none() {
            let mode = attachment.get("commandMode").string();
            if mode.is_some_and(|mode| mode != "prompt") {
                return;
            }
        }
        let prompt = attachment.get("prompt");
        let text = match prompt.string() {
            Some(text) => text.to_string(),
            None => {
                let Some(blocks) = prompt.objects() else {
                    return;
                };
                blocks
                    .iter()
                    .filter(|block| block.get("type").string() == Some("text"))
                    .filter_map(|block| block.get("text").string())
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        };
        self.claim(Agent::ClaudeCode);
        self.on_sidechain = line.get("isSidechain").is_true();
        self.add_message(Kind::User, &text, origin, sender.as_deref());
        let images = attachment
            .get("imagePasteIds")
            .and_then(Json::as_array)
            .map_or(0, <[Json]>::len);
        for number in 1..=images {
            self.add_marked(Kind::Note, format!("[Image #{number}]"), "⎿");
        }
        self.on_sidechain = false;
    }

    /// The permission mode a line says the session is in.
    fn claude_mode(&mut self, line: &JsonObject) {
        if let Some(mode) = non_empty(line.get("permissionMode")) {
            self.run.permission_mode = Some(mode.to_string());
        }
    }

    /// A call that went to the background: a shell command
    /// (`backgroundTaskId`), a monitor's among them, or an agent
    /// (`async_launched`). Also one that stopped such work, which logs no
    /// notice of its end.
    fn note_background_start(&mut self, line: &JsonObject, content: Option<&Json>) {
        let Some(result) = line.get("toolUseResult").object() else {
            return;
        };
        if let Some((stopped, _)) = Self::stopped_task(line) {
            self.background.retain(|task| task.id != stopped);
            return;
        }
        let monitor =
            || non_empty(result.get("taskId")).filter(|_| result.contains_key("persistent"));
        let shell = non_empty(result.get("backgroundTaskId")).or_else(monitor);
        let launched = result.get("status").string() == Some("async_launched");
        let agent_id = non_empty(result.get("agentId")).filter(|_| launched);
        let is_workflow = |kind: &str| kind.ends_with("_workflow");
        let workflow = non_empty(result.get("taskId"))
            .filter(|_| launched && result.get("taskType").string().is_some_and(is_workflow));
        let task = if let Some(shell) = shell {
            let call = content
                .objects()
                .and_then(|blocks| {
                    blocks
                        .into_iter()
                        .find(|block| block.get("type").string() == Some("tool_result"))
                })
                .and_then(|block| block.get("tool_use_id").string());
            let title = call
                .and_then(|call| self.background_titles.remove(call))
                .unwrap_or_default();
            SessionTranscriptBackgroundTask {
                id: shell.to_string(),
                kind: SessionTranscriptBackgroundTaskKind::Shell,
                title,
            }
        } else if let Some(agent_id) = agent_id {
            SessionTranscriptBackgroundTask {
                id: agent_id.to_string(),
                kind: SessionTranscriptBackgroundTaskKind::Agent,
                title: result.get("description").string().unwrap_or("").to_string(),
            }
        } else if let Some(workflow) = workflow {
            SessionTranscriptBackgroundTask {
                id: workflow.to_string(),
                kind: SessionTranscriptBackgroundTaskKind::Workflow,
                title: result.get("summary").string().unwrap_or("").to_string(),
            }
        } else {
            return;
        };
        self.background.retain(|other| other.id != task.id);
        self.background.push(task);
    }

    /// Claude Code's word on background work, shown as its summary
    /// ("Background command "Run tests" completed (exit code 0)").
    fn note_background(&mut self, notice: TaskNotice) {
        if notice.ended {
            self.ended(&notice.ids);
            let shell = SessionTranscriptBackgroundTaskKind::Shell;
            if self.background.iter().all(|task| task.kind == shell) {
                self.nothing_waits();
            }
        }
        if !notice.summary.is_empty() {
            self.add_marked(
                Kind::Note,
                clipped(&notice.summary, Self::MESSAGE_LIMIT),
                "●",
            );
        }
    }

    fn ended(&mut self, tasks: &[String]) {
        self.background.retain(|task| !tasks.contains(&task.id));
    }

    /// No agent and no workflow runs any more: a turn that said it waits for
    /// them says how long it took, as Claude Code words it from then on.
    fn nothing_waits(&mut self) {
        for (at, text, at_millis) in std::mem::take(&mut self.waiting) {
            if let Some(entry) = self.main_entries.get_mut(at) {
                entry.text = text;
                entry.kind = Kind::Turn { at_millis };
            }
        }
    }

    /// What `/model` and `/effort` say of the model, the effort and Ultracode,
    /// set at the desk or from a client, as Claude Code printed it. It logs
    /// the line at once, while the session rests. False when it says nothing
    /// of them.
    fn note_pick(&mut self, printed: &str) -> bool {
        let said = SessionTranscriptSaid {
            at_millis: self.line_at,
            turn_at_millis: self.line_at,
        };
        let mut set = false;
        for pick in printed.lines().filter_map(ClaudePick::logged) {
            if let Some(model) = pick.model {
                self.run.picked_model = Some(model);
                self.run.model_said = said;
            }
            if let Some(effort) = pick.effort {
                self.run.effort = effort;
                self.run.effort_said = said;
            }
            if let Some(on) = pick.ultracode {
                self.note_ultracode(on);
            }
            set = true;
        }
        set
    }

    /// Whether an attachment says that Ultracode is on, or no longer is; None
    /// for another kind.
    fn ultracode_attachment(attachment: &JsonObject) -> Option<bool> {
        match attachment.get("type").string()? {
            "ultra_effort_enter" => Some(true),
            "ultra_effort_exit" => Some(false),
            _ => None,
        }
    }

    fn note_ultracode(&mut self, on: bool) {
        self.run.ultracode = Some(on);
        self.run.ultracode_at_millis = self.line_at;
    }

    /// The queue as Claude Code logs it: a message joins it as it arrives and
    /// leaves it when read (`dequeue` for the next turn, `remove` mid-turn)
    /// or when the person takes the queue back to edit (`popAll`).
    fn claude_queue(&mut self, line: &JsonObject) {
        self.claim(Agent::ClaudeCode);
        match line.get("operation").string() {
            Some("enqueue") => {
                let content = line.get("content").string().unwrap_or("");
                // The work has ended by now; the notice shows once Claude
                // Code reads it, at the turn's next step or after it.
                if let Some(notice) = Self::task_notification(content).filter(|it| it.ended) {
                    self.ended(&notice.ids);
                }
                self.queue.push(content.to_string());
            }
            Some("dequeue") => {
                if !self.queue.is_empty() {
                    self.queue.remove(0);
                }
            }
            Some("remove") => {
                let content = line.get("content").string();
                match content
                    .and_then(|content| self.queue.iter().position(|queued| queued == content))
                {
                    Some(index) => {
                        self.queue.remove(index);
                    }
                    None => {
                        if !self.queue.is_empty() {
                            self.queue.remove(0);
                        }
                    }
                }
            }
            Some("popAll") => self.queue.clear(),
            _ => {}
        }
    }

    /// Adds a message's text. A user line is the person's only when Claude
    /// Code marks it so (`origin`), or, unmarked, when it is none of the
    /// shapes the CLI writes; the lists are spec/transcripts/rules.json.
    fn add_message(
        &mut self,
        kind: SessionTranscriptEntryKind,
        raw: &str,
        origin: Option<&str>,
        sender: Option<&str>,
    ) {
        type Rules = ClaudeTranscriptRules;
        let mut text = raw.to_string();
        if kind == Kind::User {
            if let Some(origin) = origin.filter(|origin| !Rules::PERSON_ORIGINS.contains(origin)) {
                // Written into the conversation for the model: a background
                // task that ended, a message from another session. The
                // screen shows those two; other kinds it keeps to itself.
                let tag = Rules::NOTE_ORIGINS
                    .iter()
                    .find(|(key, _)| *key == origin)
                    .map(|(_, tag)| *tag);
                if let Some(inner) = tag.and_then(|tag| Self::element(tag, &text)) {
                    let note = Self::note_text(&inner);
                    if !note.is_empty() {
                        let said = match sender {
                            Some(sender) => format!("Message from @{sender}: {note}"),
                            None => note,
                        };
                        self.add_marked(Kind::Note, said, if origin == "peer" { "›" } else { "●" });
                    }
                }
                return;
            }
            for tag in Rules::REMOVED_TAGS {
                text = removing_spans(tag, &text);
            }
            if let Some(command) = span("command-name", &text) {
                // A slash command arrives wrapped in tags; show what was typed.
                let arguments = span("command-args", &text).unwrap_or_default();
                text = if arguments.is_empty() {
                    command.clone()
                } else {
                    format!("{command} {arguments}")
                };
                if command == "/compact" && self.compaction.is_some() {
                    // Written after the break it caused; it goes above it.
                    self.add_entry(
                        Kind::User,
                        clipped(&text, Self::MESSAGE_LIMIT),
                        None,
                        None,
                        true,
                    );
                    return;
                }
            } else if is_output(&text) {
                // What a command printed, as the terminal greys it under the
                // command.
                let output = Rules::OUTPUT_TAGS
                    .iter()
                    .filter_map(|tag| span(tag, &text))
                    .collect::<Vec<_>>()
                    .join("\n");
                if self.compaction.is_some() {
                    // "Compacted (ctrl+o to see full summary)": the break
                    // says it.
                    self.add_compaction();
                    return;
                }
                let mut note = Self::note_text(&output);
                // What is logged for a command that printed nothing
                // (`/exit`, then "Stay"); the screen shows nothing.
                if !note.is_empty() && note != "(no content)" {
                    if text.contains("<local-command-stdout>") && self.note_pick(&note) {
                        // Claude Code's screen draws the names plain.
                        note = note.replace('`', "");
                    }
                    self.add_marked(Kind::Note, note, "⎿");
                }
                return;
            } else {
                let input = Rules::INPUT_TAGS.iter().find_map(|(tag, prefix)| {
                    span(tag, &text).map(|inner| format!("{prefix}{inner}"))
                });
                if let Some(input) = input {
                    // A shell command run from the prompt ("! git status").
                    text = input;
                } else if origin.is_none() {
                    // Older logs don't say who wrote a line; the shapes the
                    // CLI writes tell.
                    let trimmed = trim_space_or_newline(&text);
                    let inner = Rules::NOTE_TAGS_WITHOUT_ORIGIN
                        .iter()
                        .find(|(tag, _)| trimmed.starts_with(&format!("<{tag}>")))
                        .map(|(_, inner)| *inner);
                    if let Some(inner) = inner {
                        let note = span(inner, trimmed)
                            .map(|said| Self::note_text(&said))
                            .unwrap_or_default();
                        if !note.is_empty() {
                            self.add_marked(Kind::Note, note, "●");
                        }
                        return;
                    }
                    if Rules::NOTE_TEXTS_WITHOUT_ORIGIN.contains(&trimmed) {
                        // "[Request interrupted by user]", as Claude Code
                        // words it under the message.
                        self.add_marked(
                            Kind::Note,
                            "Interrupted · What should Claude do instead?".to_string(),
                            "⎿",
                        );
                        return;
                    }
                    if Rules::HIDDEN_PREFIXES_WITHOUT_ORIGIN
                        .iter()
                        .any(|prefix| trimmed.starts_with(prefix))
                    {
                        return;
                    }
                }
            }
            for tag in Rules::UNWRAPPED_TAGS {
                text = Self::unwrapping(tag, &text);
            }
        }
        let text = trim_space_or_newline(&text);
        if text.is_empty() {
            return;
        }
        self.add(kind, clipped(text, Self::MESSAGE_LIMIT));
    }

    // endregion

    // region Codex

    /// What Codex runs from here on, as a turn's context or its changed
    /// settings name it. Neither names an effort while Codex keeps to the
    /// model's default.
    fn codex_runs(&mut self, settings: &JsonObject) {
        if let Some(model) = non_empty(settings.get("model")) {
            self.run.model = Some(model.to_string());
        }
        let collaboration = settings.get("collaboration_mode").object();
        self.run.plan = collaboration
            .and_then(|mode| mode.get("mode"))
            .string()
            .is_some_and(|mode| mode == "plan");
        let effort = non_empty(settings.get("effort")).or_else(|| {
            let within = collaboration.and_then(|mode| mode.get("settings")).object();
            non_empty(within.and_then(|within| within.get("reasoning_effort")))
        });
        self.run.effort = effort.map(str::to_string);
        // The sandbox as a turn names it, or by the permission profile.
        let type_of = |key: &str| {
            let named = settings.get(key).object();
            named.and_then(|named| named.get("type")).string()
        };
        let profile = settings
            .get("active_permission_profile")
            .object()
            .and_then(|profile| profile.get("id"))
            .string();
        let sandbox = match (type_of("sandbox_policy"), profile) {
            (Some(sandbox), _) => Some(sandbox),
            (None, Some(":workspace")) => Some("workspace-write"),
            (None, Some(profile)) => Some(profile.trim_start_matches(':')),
            (None, None) => {
                (type_of("permission_profile") == Some("disabled")).then_some("danger-full-access")
            }
        };
        // None of the presets, such as a profile of the person's own: none
        // shows.
        if sandbox.is_some() {
            self.run.permission_mode = AgentStartOptions::codex_preset(
                settings.get("approval_policy").string(),
                settings.get("approvals_reviewer").string(),
                sandbox,
            );
        }
    }

    fn codex_item(&mut self, item: &JsonObject) {
        match item.get("type").string() {
            Some("message") => {
                let role = item.get("role").string();
                if role != Some("user") && role != Some("assistant") {
                    return;
                }
                let Some(blocks) = item.get("content").objects() else {
                    return;
                };
                self.claim(Agent::Codex);
                let texts: Vec<&str> = blocks
                    .iter()
                    .filter_map(|block| block.get("text").string())
                    .collect();
                if role == Some("user") {
                    // Codex and its apps also send setup in the user's name.
                    let Some(typed) = CodexUserText::typed(&texts) else {
                        return;
                    };
                    if !self.on_sidechain {
                        self.run.prompt_at_millis = self.line_at.or(self.run.prompt_at_millis);
                    }
                    self.codex_turn_prompted = true;
                    self.add(Kind::User, clipped(&typed, Self::MESSAGE_LIMIT));
                } else {
                    // A plan from Plan mode comes in tags; Codex's screen
                    // shows it as "Proposed Plan". Memory citations are for
                    // the app; Codex's screen leaves them out.
                    let plan = Self::unwrapping("proposed_plan", &texts.join("\n"));
                    let said = removing_spans("oai-mem-citation", &plan);
                    let text = trim_space_or_newline(&said);
                    if !text.is_empty() {
                        self.add(Kind::Assistant, clipped(text, Self::MESSAGE_LIMIT));
                    }
                }
            }
            Some("function_call") => {
                self.claim(Agent::Codex);
                let arguments = item.get("arguments");
                let parsed = arguments.string().and_then(parse_json);
                let input = parsed.as_ref().or(arguments);
                let name = item.get("name").string().unwrap_or("tool");
                // A question Codex asks shows as its titles and choices, not
                // as JSON.
                let questions = if name.starts_with("request_user_input") {
                    Self::codex_questions(input)
                } else {
                    None
                };
                self.add(
                    tool(name),
                    questions.unwrap_or_else(|| Self::input_summary(input)),
                );
            }
            Some("reasoning") => {
                // The summary Codex shows of its reasoning ("**Reading the
                // log**"); the reasoning itself is encrypted.
                let mut parts = item.get("summary").objects().unwrap_or_default();
                parts.extend(item.get("content").objects().unwrap_or_default());
                let text = parts
                    .iter()
                    .filter_map(|part| part.get("text").string().map(trim_space_or_newline))
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if text.is_empty() {
                    return;
                }
                self.claim(Agent::Codex);
                self.add(Kind::Thinking, clipped(&text, Self::MESSAGE_LIMIT));
            }
            Some("local_shell_call") => {
                self.claim(Agent::Codex);
                self.add(tool("shell"), Self::input_summary(item.get("action")));
            }
            Some("custom_tool_call") => {
                self.claim(Agent::Codex);
                let name = item.get("name").string().unwrap_or("tool");
                // Codex 0.16x runs commands as a few lines of script for its
                // `exec` tool (`tools.exec_command({cmd:"…"})`); the command
                // is what it ran.
                let code = if name == "exec" {
                    item.get("input").string()
                } else {
                    None
                };
                let Some(code) = code else {
                    self.add(tool(name), Self::input_summary(item.get("input")));
                    return;
                };
                // Steps Codex logs no report for, drawn as its screen draws
                // them: a plan update, a write to a running terminal.
                let own = self.codex_own_steps(code);
                let commands = Self::codex_script_commands(code);
                // The script's row shows while its steps run, and gives way to
                // Codex's report of them, unless the script also called a tool
                // that neither reports nor is drawn here. A script of drawn
                // steps alone needs no row.
                let keeps = Self::codex_script_has_unreported_calls(code);
                let shows_row = keeps || own.is_empty() || commands.is_some();
                for entry in own {
                    self.add(entry.kind, entry.text);
                }
                let row = self.main_entries.len() as i32;
                if shows_row {
                    let text = match &commands {
                        Some(commands) => clipped(commands, Self::TOOL_INPUT_LIMIT),
                        None => Self::input_summary(item.get("input")),
                    };
                    self.add(tool(name), text);
                }
                if let Some(id) = item.get("call_id").string() {
                    self.codex_script = Some(CodexScript {
                        call_id: id.to_string(),
                        row: if shows_row { row } else { -1 },
                        keeps_row: keeps,
                        reported: !shows_row,
                    });
                }
            }
            Some("function_call_output" | "custom_tool_call_output") => {
                self.claim(Agent::Codex);
                if let Some(script) = self.codex_script.clone()
                    && item.get("call_id").string() == Some(script.call_id.as_str())
                {
                    self.codex_script = None;
                    // What the script told the model; Codex's screen showed
                    // each step instead.
                    if script.reported && !script.keeps_row {
                        return;
                    }
                }
                let raw = item.get("output");
                // The output is often a JSON string holding the text and an
                // exit code.
                let parsed = raw.string().and_then(parse_json);
                let wrapped = parsed
                    .as_ref()
                    .and_then(Json::as_object)
                    .filter(|parsed| parsed.contains_key("output"));
                let mut output = raw;
                let mut failed = false;
                if let Some(parsed) = wrapped {
                    output = parsed.get("output");
                    let code = parsed
                        .get("metadata")
                        .object()
                        .and_then(|meta| meta.get("exit_code"))
                        .number();
                    if let Some(code) = code.filter(|code| *code == (*code as i64) as f64) {
                        failed = code != 0.0;
                    }
                }
                let text = Self::result_text(output);
                if !text.is_empty() || failed {
                    self.add(Kind::ToolResult { failed }, text);
                }
            }
            _ => {}
        }
    }

    /// A step of a Codex turn as Codex reports it (`item_completed`, 0.14x
    /// on), drawn as its screen draws it: "Ran", "Explored", "Edited",
    /// "Viewed Image", "Searched", "Called", a sub-agent's progress.
    fn codex_reported(&mut self, item: &JsonObject) {
        let shown: Vec<SessionTranscriptEntry> = match item.get("type").string() {
            Some("CommandExecution") => {
                let process = item.get("process_id").string();
                let command = item.get("command").strings();
                if let (Some(process), Some(command)) = (process, command) {
                    self.codex_terminals
                        .insert(process.to_string(), command_script(&command));
                }
                Self::codex_command(item)
            }
            Some("FileChange") => Self::codex_file_change(item),
            Some("ImageView") => {
                let path = local_path(item.get("path").string().unwrap_or(""));
                vec![SessionTranscriptEntry::new(tool("Viewed Image"), path)]
            }
            Some("WebSearch") => Self::codex_search(item),
            Some("Extension") => {
                if item.get("kind").string() != Some("web.search") {
                    return;
                }
                Self::codex_search(item)
            }
            Some("McpToolCall") => Self::codex_tool_call(item),
            Some("SubAgentActivity") => {
                let Some(path) = item.get("agent_path").string() else {
                    return;
                };
                let said = match item.get("kind").string().unwrap_or("") {
                    "started" => "Started",
                    "interacted" => "Interacted with",
                    "completed" => "Completed",
                    "interrupted" => "Interrupted",
                    _ => "Updated",
                };
                vec![entry_marked(Kind::Note, format!("{said} `{path}`"), "•")]
            }
            Some("CollabAgentToolCall") => {
                if item.get("tool").string() != Some("wait") {
                    return;
                }
                let mut states: Vec<(&String, &Json)> = item
                    .get("agents_states")
                    .object()
                    .map(|states| states.iter().collect())
                    .unwrap_or_default();
                states.sort_by(|a, b| a.0.cmp(b.0));
                let mut lines = vec!["Finished waiting".to_string()];
                for (key, value) in states {
                    let status = value
                        .as_object()
                        .and_then(|state| state.get("status"))
                        .string()
                        .or_else(|| value.as_str())
                        .unwrap_or("");
                    lines.push(format!("{key}: {status}"));
                }
                vec![entry_marked(Kind::Note, lines.join("\n"), "•")]
            }
            _ => return,
        };
        if shown.is_empty() {
            return;
        }
        self.claim(Agent::Codex);
        if let Some(script) = self.codex_script.as_mut().filter(|script| !script.reported) {
            script.reported = true;
            let (keeps_row, row) = (script.keeps_row, script.row);
            let shows_exec = usize::try_from(row)
                .ok()
                .and_then(|row| self.main_entries.get(row))
                .is_some_and(|entry| entry.kind == tool("exec"));
            if !keeps_row && shows_exec {
                self.main_entries.remove(row as usize);
            }
        }
        for entry in shown {
            self.add_entry(entry.kind, entry.text, entry.mark, None, false);
        }
    }

    /// A plan update ("Updated Plan", its note and steps ✔/□) and writes to a
    /// running terminal ("↳ Interacted with background terminal · cmd",
    /// "Waited for background terminal" when nothing was sent), from the
    /// script.
    fn codex_own_steps(&self, code: &str) -> Vec<SessionTranscriptEntry> {
        let mut out = Vec::new();
        if code.contains("update_plan") {
            let steps: Vec<String> = captures_from(&PLAN_STEP, "step", code)
                .map(|found| {
                    let mark = if &found[2] == "completed" {
                        "✔ "
                    } else {
                        "□ "
                    };
                    format!("{mark}{}", literal(&found[1]))
                })
                .collect();
            let mut lines = Vec::new();
            if let Some(note) = captures_from(&PLAN_NOTE, "explanation", code)
                .next()
                .map(|found| literal(&found[1]))
                .filter(|note| !note.is_empty())
            {
                lines.push(note);
            }
            if steps.is_empty() {
                lines.push("(no steps provided)".to_string());
            } else {
                lines.extend(steps);
            }
            out.push(SessionTranscriptEntry::new(
                tool("Updated Plan"),
                lines.join("\n"),
            ));
        }
        if code.contains("write_stdin") {
            for found in captures_from(&STDIN_CALL, "write_stdin(", code) {
                let fields = found.get(1).map_or("", |fields| fields.as_str());
                let field = |pattern: &Regex, key: &str| -> Option<String> {
                    let found = captures_from(pattern, key, fields).next()?;
                    let raw = found.get(1)?.as_str();
                    Some(if raw.starts_with('"') {
                        literal(raw)
                    } else {
                        raw.to_string()
                    })
                };
                let chars = field(&STDIN_CHARS, "chars").unwrap_or_default();
                let command = field(&STDIN_SESSION, "session_id")
                    .and_then(|id| self.codex_terminals.get(&id).cloned());
                let name = if chars.is_empty() {
                    "Waited for background terminal"
                } else {
                    "Interacted with background terminal"
                };
                let typed = (!chars.is_empty()).then_some(chars);
                let text = [command, typed]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("\n");
                out.push(SessionTranscriptEntry::new(tool(name), text));
            }
        }
        out
    }

    /// Codex's usage warnings for one reading of its limits: past 75% used
    /// (50% on a Plus or Team plan's 5h window), then 90% and 95%, once each;
    /// none once a limit is reached, or when credits pay for more.
    fn codex_limit_warnings(&mut self, limits: &JsonObject) -> Vec<String> {
        if limits.get("limit_id").string().unwrap_or("codex") != "codex" {
            return Vec::new();
        }
        if limits
            .get("credits")
            .object()
            .and_then(|credits| credits.get("has_credits"))
            .is_true()
        {
            return Vec::new();
        }
        let plan = limits.get("plan_type").string();
        let window = |key: &str| -> Option<(f64, Option<i32>)> {
            let window = limits.get(key).object()?;
            let used = window.get("used_percent").number()?;
            Some((
                used,
                window.get("window_minutes").number().map(|n| n as i32),
            ))
        };
        let primary = window("primary");
        let secondary = window("secondary");
        if primary.is_some_and(|window| window.0 == 100.0)
            || secondary.is_some_and(|window| window.0 == 100.0)
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        let (said, index) = limit_warning(secondary, self.limit_warned_secondary, true, plan);
        self.limit_warned_secondary = index;
        out.extend(said);
        let (said, index) = limit_warning(primary, self.limit_warned_primary, false, plan);
        self.limit_warned_primary = index;
        out.extend(said);
        out
    }

    // endregion
}

impl Default for SessionTranscriptScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// The thresholds Codex warns at, in percent of a limit used.
const LIMIT_THRESHOLDS: [f64; 4] = [50.0, 75.0, 90.0, 95.0];

/// Whether a window of `minutes` is about `expected` minutes long.
fn near(minutes: i32, expected: i32) -> bool {
    f64::from(minutes) >= f64::from(expected) * 0.95
        && f64::from(minutes) <= f64::from(expected) * 1.05
}

fn limit_label(minutes: Option<i32>, is_secondary: bool) -> &'static str {
    if let Some(minutes) = minutes {
        let names = [
            (300, "5h"),
            (1440, "daily"),
            (10080, "weekly"),
            (43200, "monthly"),
            (525_600, "annual"),
        ];
        for (expected, name) in names {
            if near(minutes, expected) {
                return name;
            }
        }
    }
    if is_secondary {
        "secondary usage"
    } else {
        "usage"
    }
}

/// The warning for one window, if it passed a threshold since `start`, and
/// how far it has gone now.
fn limit_warning(
    window: Option<(f64, Option<i32>)>,
    start: i32,
    is_secondary: bool,
    plan: Option<&str>,
) -> (Option<String>, i32) {
    let Some((used, minutes)) = window else {
        return (None, start);
    };
    let floor = if matches!(plan, Some("plus" | "team"))
        && minutes.is_some_and(|minutes| near(minutes, 300))
    {
        50.0
    } else {
        75.0
    };
    let mut index = start;
    let mut highest = None;
    while let Some(&threshold) = usize::try_from(index)
        .ok()
        .and_then(|at| LIMIT_THRESHOLDS.get(at))
    {
        if used >= threshold {
            if threshold >= floor {
                highest = Some(threshold);
            }
            index += 1;
        } else {
            break;
        }
    }
    let said = highest.map(|threshold: f64| {
        format!(
            "Heads up, you have less than {}% of your {} limit left. Run /status for a breakdown.",
            (100.0 - threshold) as i32,
            limit_label(minutes, is_secondary)
        )
    });
    (said, index)
}

/// A JSON string literal's value; empty for anything else.
fn literal(text: &str) -> String {
    Json::parse(text)
        .ok()
        .and_then(Json::into_string)
        .unwrap_or_default()
}

/// A non-empty string member.
fn non_empty(value: Option<&Json>) -> Option<&str> {
    value.string().filter(|text| !text.is_empty())
}

/// A string member without the blank around it, when anything is left.
fn trimmed_non_empty(value: Option<&Json>) -> Option<&str> {
    value
        .string()
        .map(trim_space_or_newline)
        .filter(|text| !text.is_empty())
}

/// Who Claude Code says wrote a line or attachment (`origin.kind`, 2.1.296
/// on); `None` in older logs and on lines it leaves unmarked.
fn origin(obj: &JsonObject) -> Option<&str> {
    obj.get("origin")
        .object()
        .and_then(|origin| origin.get("kind"))
        .string()
        .or_else(|| obj.get("origin").string())
}

/// The other session a message came from, as Claude Code names it ("Message
/// from @…"): its name, or its socket's.
fn sender(obj: &JsonObject) -> Option<String> {
    let origin = obj.get("origin").object()?;
    if origin.get("kind").string() != Some("peer") {
        return None;
    }
    if let Some(name) = non_empty(origin.get("name")) {
        return Some(name.to_string());
    }
    let from = non_empty(origin.get("from"))?;
    let last = from.split('/').rfind(|part| !part.is_empty()).unwrap_or("");
    let name = if last.is_empty() { from } else { last };
    Some(name.strip_suffix(".sock").unwrap_or(name).to_string())
}

/// A user line someone typed, as opposed to a tool's result sent back.
fn is_typed(content: Option<&Json>) -> bool {
    if let Some(text) = content.string() {
        return !is_output(text);
    }
    let Some(blocks) = content.objects() else {
        return false;
    };
    let typed = |kind: &str| {
        blocks
            .iter()
            .any(|block| block.get("type").string() == Some(kind))
    };
    !typed("tool_result") && typed("text")
}

// region Bytes and JSON

fn contains(bytes: &[u8], pattern: &[u8]) -> bool {
    bytes.windows(pattern.len()).any(|window| window == pattern)
}

/// `None` for bytes that are not UTF-8, as `JSONSerialization` refuses them.
fn decode_utf8(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
}

/// A JSON object or array, or `None` for anything else, checked against
/// what `JSONSerialization` accepts: the codec takes some text that it
/// refuses (a bare `true`, an empty text, words after the value).
fn parse_json(source: &str) -> Option<Json> {
    let text = source.strip_prefix('\u{FEFF}').unwrap_or(source);
    let last = text
        .chars()
        .rev()
        .find(|&c| !matches!(c, ' ' | '\t' | '\n' | '\r'))?;
    let value = Json::parse(text).ok()?;
    match value {
        Json::Object(_) if last == '}' => Some(value),
        Json::Array(_) if last == ']' => Some(value),
        _ => None,
    }
}

// endregion

// The scanner's companion functions: what each agent's screen prints for a
// line of its log, and the text helpers they share.
impl SessionTranscriptScanner {
    /// The ends of Grok's turns, each in front of the next prompt (one sent in
    /// two lines counts once) or after the last; for a read part that starts
    /// inside a turn, that turn's end in front of the first prompt. A turn
    /// still running has no end yet. A failure carries Grok's bar. `prompts`
    /// pairs each prompt's index with where it began in `entries`.
    pub fn placing(
        ends: &GrokTurnEnds,
        entries: &[SessionTranscriptEntry],
        prompts: &[(i32, i32)],
    ) -> Vec<SessionTranscriptEntry> {
        if prompts.is_empty() || ends.by_prompt.is_empty() {
            return entries.to_vec();
        }
        let lines = |prompt: i32| -> Vec<SessionTranscriptEntry> {
            ends.by_prompt
                .get(&prompt)
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .map(|end| {
                    if end.failed {
                        entry_marked(Kind::Note, end.text.clone(), "┃")
                    } else {
                        SessionTranscriptEntry::new(
                            Kind::Turn {
                                at_millis: end.at_millis,
                            },
                            end.text.clone(),
                        )
                    }
                })
                .collect()
        };
        let mut before: HashMap<i64, Vec<SessionTranscriptEntry>> = HashMap::new();
        let first = prompts[0];
        if first.1 > 0 {
            before
                .entry(i64::from(first.1))
                .or_default()
                .extend(lines(first.0 - 1));
        }
        for (i, prompt) in prompts.iter().enumerate() {
            let next = prompts.get(i + 1);
            if next.is_some_and(|next| next.0 == prompt.0) {
                continue;
            }
            let at = next.map_or(entries.len() as i64, |next| i64::from(next.1));
            before.entry(at).or_default().extend(lines(prompt.0));
        }
        let mut out =
            Vec::with_capacity(entries.len() + before.values().map(Vec::len).sum::<usize>());
        for (i, entry) in entries.iter().enumerate() {
            if let Some(ends) = before.remove(&(i as i64)) {
                out.extend(ends);
            }
            out.push(entry.clone());
        }
        if let Some(ends) = before.remove(&(entries.len() as i64)) {
            out.extend(ends);
        }
        out
    }

    /// The shell commands in a script Codex wrote for its `exec` tool: each
    /// `tools.exec_command({cmd:"…"})`, in order. `None` when there is none.
    pub fn codex_script_commands(code: &str) -> Option<String> {
        const CALL: &str = "exec_command(";
        let mut commands = Vec::new();
        let mut rest = code;
        while let Some(at) = rest.find(CALL) {
            rest = &rest[at..];
            let command = CODEX_SCRIPT_COMMAND
                .find(rest)
                .and_then(|call| split_literal(&rest[call.end()..]));
            let Some((command, after)) = command else {
                rest = &rest[CALL.len()..];
                continue;
            };
            rest = after;
            commands.extend(Json::parse(command).ok().and_then(Json::into_string));
        }
        if commands.is_empty() {
            None
        } else {
            Some(commands.join("; "))
        }
    }

    /// The word a Grok row starts with: "Ran" for a command, as its screen
    /// says; other tools by their own names.
    pub fn grok_tool_name(name: &str) -> String {
        if name == "run_terminal_command" || name == "Shell" {
            "Ran".to_string()
        } else {
            name.to_string()
        }
    }

    pub fn grok_tool_input(name: &str, input: Option<&Json>) -> String {
        let Some(fields) = input.object() else {
            return Self::input_summary(input);
        };
        let text = |key: &str| field_text(fields, key);
        match name {
            "read_file" => {
                if let Some(file) = text("target_file") {
                    let offset = fields.get("offset").int();
                    let limit = fields.get("limit").int();
                    if offset.is_none() && limit.is_none() {
                        return file;
                    }
                    let first = offset.unwrap_or(1);
                    return format!("{file} · {}", lines_from(first, limit));
                }
            }
            // Grok Build 2's own names begin with a capital.
            "Read" => {
                if let Some(file) = text("path") {
                    let offset = fields.get("offset").int();
                    let limit = fields.get("limit").int();
                    return match (offset, limit) {
                        (None, None) => file,
                        _ => format!("{file} · {}", lines_from(offset.unwrap_or(1), limit)),
                    };
                }
            }
            "Glob" => {
                if let Some(pattern) = text("glob_pattern") {
                    return match text("target_directory") {
                        Some(folder) => format!("{pattern} · {folder}"),
                        None => pattern,
                    };
                }
            }
            "grep" | "Grep" => {
                if let Some(pattern) = text("pattern") {
                    let place = [text("path"), text("glob")]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ");
                    return if place.is_empty() {
                        pattern
                    } else {
                        format!("{pattern} · {place}")
                    };
                }
            }
            "list_dir" => {
                if let Some(folder) = text("target_directory") {
                    return folder;
                }
            }
            "spawn_subagent" | "Task" => {
                if let Some(description) = text("description") {
                    return match text("prompt") {
                        Some(prompt) => format!("{description}\n\nPrompt:\n{prompt}"),
                        None => description,
                    };
                }
            }
            "get_command_or_subagent_output" => {
                if let Some(ids) = fields
                    .get("task_ids")
                    .strings()
                    .filter(|ids| !ids.is_empty())
                {
                    return ids.join(", ");
                }
            }
            "use_tool" => {
                if let Some(tool) = text("tool_name") {
                    return tool;
                }
            }
            "kill_command_or_subagent" => {
                if let Some(task) = text("task_id") {
                    return task;
                }
            }
            _ => {}
        }
        Self::input_summary(input)
    }

    /// "Ran" for a command, as the CLI's screen says (`● Ran (ls -la)`);
    /// other tools by their own names.
    pub fn agy_tool_name(name: &str) -> String {
        if name == "run_command" {
            "Ran".to_string()
        } else {
            name.to_string()
        }
    }

    pub fn agy_tool_input(name: &str, input: Option<&Json>) -> String {
        let Some(fields) = input.object() else {
            return Self::input_summary(input);
        };
        let text = |key: &str| field_text(fields, key);
        match name {
            "run_command" => {
                if let Some(command) = text("CommandLine") {
                    return command;
                }
            }
            "view_file" | "read_file" => {
                if let Some(file) = text("AbsolutePath").or_else(|| text("Path")) {
                    let first = fields.get("StartLine").int();
                    let last = fields.get("EndLine").int();
                    return match (first, last) {
                        (Some(first), Some(last)) => format!("{file} · lines {first}-{last}"),
                        _ => file,
                    };
                }
            }
            "replace_file_content" | "write_to_file" | "write_file" => {
                if let Some(file) = text("TargetFile").or_else(|| text("Path")) {
                    return file;
                }
            }
            "grep_search" => {
                if let Some(query) = text("Query") {
                    return match text("SearchPath") {
                        Some(path) => format!("{query} · {path}"),
                        None => query,
                    };
                }
            }
            "find_by_name" => {
                if let Some(pattern) = text("Pattern") {
                    return match text("SearchDirectory") {
                        Some(folder) => format!("{pattern} · {folder}"),
                        None => pattern,
                    };
                }
            }
            "list_dir" => {
                if let Some(folder) = text("DirectoryPath") {
                    return folder;
                }
            }
            "search_web" => {
                if let Some(query) = text("query") {
                    return query;
                }
            }
            _ => {}
        }
        // What the model said the call is for, when nothing else says it.
        let mut rest = fields.clone();
        for key in ["toolAction", "WaitMsBeforeAsync"] {
            rest.shift_remove(key);
        }
        if let Some(summary) = text("toolSummary")
            && rest.len() <= 2
        {
            return summary;
        }
        rest.shift_remove("toolSummary");
        Self::input_summary(Some(&Json::Object(rest)))
    }

    /// The code in "Command exited with code 2.".
    pub fn agy_exit_code(text: &str) -> Option<i32> {
        let marker = "Command exited with code ";
        let at = text.find(marker)?;
        let rest = &text[at + marker.len()..];
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '-'))
            .unwrap_or(rest.len());
        rest[..end].parse::<i32>().ok()
    }

    // region What Claude Code prints

    /// The verb of the line that ends a turn: one of eight, picked by the
    /// line's id the way Claude Code picks it (a 32-bit string hash of its
    /// UTF-16 units).
    pub fn turn_verb(uuid: &str) -> String {
        let hash = uuid.encode_utf16().fold(0u32, |hash, unit| {
            hash.wrapping_mul(31).wrapping_add(u32::from(unit))
        }) as usize;
        Self::TURN_VERBS[hash % Self::TURN_VERBS.len()].to_string()
    }

    /// A span of time as Claude Code writes it: "5s", "1m 2s", "1h 2m 5s",
    /// "2d 3h 4m".
    pub fn duration(ms: f64) -> String {
        if ms < 60_000.0 {
            if ms <= 0.0 {
                return "0s".to_string();
            }
            return format!("{}s", (ms / 1000.0) as i32);
        }
        let mut days = (ms / 86_400_000.0) as i32;
        let mut hours = ((ms % 86_400_000.0) / 3_600_000.0) as i32;
        let mut minutes = ((ms % 3_600_000.0) / 60_000.0) as i32;
        // Halves go up.
        let mut seconds = ((ms % 60_000.0) / 1000.0).round() as i64 as i32;
        if seconds == 60 {
            seconds = 0;
            minutes += 1;
        }
        if minutes == 60 {
            minutes = 0;
            hours += 1;
        }
        if hours == 24 {
            hours = 0;
            days += 1;
        }
        if days > 0 {
            return format!("{days}d {hours}h {minutes}m");
        }
        if hours > 0 {
            return format!("{hours}h {minutes}m {seconds}s");
        }
        format!("{minutes}m {seconds}s")
    }

    /// A file size as Claude Code writes it: "70 bytes", "1.2KB", "3MB".
    pub fn size(bytes: i32) -> String {
        let kb = f64::from(bytes) / 1024.0;
        if kb < 1.0 {
            return format!("{bytes} bytes");
        }
        if kb < 1024.0 {
            return one_decimal(kb) + "KB";
        }
        let mb = kb / 1024.0;
        if mb < 1024.0 {
            return one_decimal(mb) + "MB";
        }
        one_decimal(mb / 1024.0) + "GB"
    }

    /// The mark Claude Code sets before an attachment's line: "●" for a
    /// task's status, the goal's own (◯ under way, ✔ achieved, ✘ failed),
    /// "⎿" under the line before for the rest.
    pub fn attachment_mark(attachment: &JsonObject) -> String {
        match attachment.get("type").string() {
            Some("task_status") => "●",
            Some("goal_status") => {
                if attachment.get("failed").is_true() {
                    "✘"
                } else if attachment.get("met").is_true() {
                    "✔"
                } else {
                    "◯"
                }
            }
            _ => "⎿",
        }
        .to_string()
    }

    /// What Claude Code prints for an attachment it shows (2.1.32x), from its
    /// renderer; `None` for one it keeps for the model only (reminders, tool
    /// lists, the date), which its screen doesn't show either.
    pub fn attachment_note(attachment: &JsonObject) -> Option<String> {
        let string = |key: &str| attachment.get(key).string().filter(|text| !text.is_empty());
        let path = string("displayPath")
            .or_else(|| string("filename"))
            .unwrap_or("");
        let hook = string("hookName")
            .or_else(|| string("hookEvent"))
            .unwrap_or("Hook");
        let stop_event = matches!(string("hookEvent"), Some("Stop" | "SubagentStop"));
        match attachment.get("type").string()? {
            "file" | "already_read_file" => {
                // A file named with @ in the message.
                let file = attachment
                    .get("content")
                    .object()
                    .and_then(|content| content.get("file").object());
                let lines = file
                    .and_then(|file| file.get("numLines").int())
                    .map_or(String::new(), |n| format!(" ({})", counted(n, "line")));
                Some(format!("Read {path}{lines}"))
            }
            "directory" => Some(format!("Listed directory {path}/")),
            "compact_file_reference" => Some(format!("Referenced file {path}")),
            "pdf_reference" => {
                let pages = attachment
                    .get("pageCount")
                    .int()
                    .map_or("page count unknown".to_string(), |n| counted(n, "page"));
                Some(format!("Referenced PDF {path} ({pages})"))
            }
            "nested_memory" => Some(format!("Loaded {path}")),
            "invoked_skills" => {
                let names: Vec<&str> = attachment
                    .get("skills")
                    .objects()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|skill| skill.get("name").string())
                    .collect();
                (!names.is_empty()).then(|| format!("Skills restored ({})", names.join(", ")))
            }
            "skill_listing" => {
                let n = attachment.get("skillCount").int()?;
                if attachment.get("isInitial").is_true() {
                    return None;
                }
                Some(format!("{} available", counted(n, "skill")))
            }
            "agent_listing_delta" => {
                if attachment.get("isInitial").is_true() {
                    return None;
                }
                let built_in = attachment
                    .get("builtInPluginTypes")
                    .strings()
                    .unwrap_or_default();
                let added: Vec<&str> = attachment
                    .get("addedTypes")
                    .strings()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|kind| !built_in.contains(kind))
                    .collect();
                if added.is_empty() {
                    return None;
                }
                let types = if added.len() == 1 { "type" } else { "types" };
                Some(format!("{} agent {types} available", added.len()))
            }
            "plan_file_reference" => Some(match string("planFilePath") {
                Some(file) => format!("Plan file referenced ({file})"),
                None => "Plan referenced".to_string(),
            }),
            "mcp_resource" => Some(format!(
                "Read MCP resource {} from {}",
                string("name").unwrap_or(""),
                string("server").unwrap_or("")
            )),
            "task_status" => {
                // Background work Claude Code checked on.
                let status = string("status").unwrap_or("");
                let said = match status {
                    "completed" => "completed in background",
                    "killed" => "stopped",
                    "running" => "still running in background",
                    _ => status,
                };
                let task = string("description")
                    .or_else(|| string("taskId"))
                    .unwrap_or("");
                Some(format!("Task \"{task}\" {said}"))
            }
            "goal_status" => {
                if attachment.get("sentinel").is_true() {
                    return None;
                }
                let failed = attachment.get("failed").is_true();
                let met = attachment.get("met").is_true();
                let mut parts = Vec::new();
                if met || failed {
                    if let Some(ms) = attachment.get("durationMs").number() {
                        parts.push(most_significant(ms));
                    }
                    if let Some(turns) = attachment.get("iterations").int() {
                        parts.push(counted(turns, "turn"));
                    }
                    if let Some(tokens) = attachment.get("tokens").int() {
                        parts.push(compact(tokens) + " tokens");
                    }
                }
                let state = if failed {
                    "Goal couldn't be achieved"
                } else if met {
                    "Goal achieved"
                } else {
                    "Goal not yet met… continuing"
                };
                let mut lines = vec![if parts.is_empty() {
                    state.to_string()
                } else {
                    format!("{state} ({})", parts.join(" · "))
                }];
                if let Some(condition) = string("condition") {
                    lines.push(format!("Goal: {condition}"));
                }
                if let Some(reason) = string("reason") {
                    lines.push(format!("Reason: {reason}"));
                }
                Some(lines.join("\n"))
            }
            "hook_blocking_error" => {
                if stop_event {
                    return None;
                }
                let reason = attachment
                    .get("blockingError")
                    .object()
                    .and_then(|error| error.get("blockingError").string())
                    .unwrap_or("");
                Some(joined_lines(&[
                    Some(&format!("{hook} hook reported a problem")),
                    Some(reason),
                ]))
            }
            "hook_non_blocking_error" => (!stop_event).then(|| {
                joined_lines(&[
                    Some(&format!("{hook} hook failed")),
                    string("stderr"),
                    string("stdout"),
                ])
            }),
            "hook_error_during_execution" => (!stop_event)
                .then(|| joined_lines(&[Some(&format!("{hook} hook failed")), string("content")])),
            "hook_stopped_continuation" => (!stop_event).then(|| {
                joined_lines(&[
                    Some(&format!("{hook} hook stopped Claude")),
                    string("message"),
                ])
            }),
            "hook_cancelled" => {
                if string("hookEvent") != Some("UserPromptSubmit")
                    || !attachment.get("timedOut").is_true()
                {
                    return None;
                }
                let command =
                    string("command").map_or(String::new(), |command| format!(" [{command}]"));
                let after = attachment
                    .get("timeoutMs")
                    .number()
                    .map_or(String::new(), |ms| {
                        if ms < 1000.0 {
                            format!(" after {}ms", ms as i32)
                        } else {
                            format!(" after {}", Self::duration(ms))
                        }
                    });
                Some(format!(
                    "{hook} hook{command} timed out{after}\nIts output was discarded. Raise the hook's \"timeout\" to allow more time."
                ))
            }
            "hook_system_message" => {
                string("content").map(|content| format!("{hook} says: {content}"))
            }
            "hook_permission_decision" => {
                let decision = if string("decision") == Some("allow") {
                    "Allowed"
                } else {
                    "Denied"
                };
                Some(format!(
                    "{decision} by {} hook",
                    string("hookEvent").unwrap_or("")
                ))
            }
            _ => None,
        }
    }

    /// Stop hooks Claude Code reports at the end of a turn: only those that
    /// failed, gave feedback or stopped it; a quiet run shows nothing.
    pub fn stop_hook_note(line: &JsonObject) -> Option<String> {
        let errors: Vec<&str> = line
            .get("hookErrors")
            .strings()
            .unwrap_or_default()
            .into_iter()
            .filter(|error| !error.is_empty())
            .collect();
        let feedback: Vec<&str> = line
            .get("hookAdditionalContext")
            .strings()
            .unwrap_or_default()
            .into_iter()
            .filter(|said| !said.is_empty())
            .collect();
        let prevented = line.get("preventedContinuation").is_true();
        if errors.is_empty() && feedback.is_empty() && !prevented {
            return None;
        }
        let infos = line.get("hookInfos").objects().unwrap_or_default();
        let n = line.get("hookCount").int().unwrap_or(infos.len() as i32);
        let mut out = vec![format!(
            "Ran {n} stop {}",
            if n == 1 { "hook" } else { "hooks" }
        )];
        out.extend(
            infos
                .iter()
                .filter_map(|info| info.get("command").string())
                .filter(|command| !command.is_empty())
                .map(str::to_string),
        );
        if prevented
            && let Some(reason) = line
                .get("stopReason")
                .string()
                .filter(|reason| !reason.is_empty())
        {
            out.push(reason.to_string());
        }
        if !errors.is_empty() {
            out.push("Stop hook reported a problem".to_string());
        }
        out.extend(errors.iter().map(|error| error.to_string()));
        out.extend(
            feedback
                .iter()
                .map(|said| format!("Stop hook feedback: {said}")),
        );
        Some(out.join("\n"))
    }

    /// What an advisor call came to: Claude Code can't read the advice either.
    pub fn advisor_result(content: Option<&Json>) -> Option<(String, bool)> {
        let obj = content.object()?;
        Some(match obj.get("type").string() {
            Some("advisor_tool_result_error") => {
                let code = obj
                    .get("error_code")
                    .string()
                    .map_or(String::new(), |code| format!(" ({code})"));
                (format!("Advisor unavailable{code}"), true)
            }
            Some("advisor_declined_result") => (
                "Advisor declined to advise on this request".to_string(),
                false,
            ),
            _ => (
                "Advisor has reviewed the conversation and will apply the feedback".to_string(),
                false,
            ),
        })
    }

    /// Whether a call is to Claude Code's web-fetch agent.
    pub fn is_web_fetch(name: &str, input: Option<&Json>) -> bool {
        (name == "Agent" || name == "Task")
            && input
                .object()
                .and_then(|fields| fields.get("subagent_type").string())
                == Some(Self::WEB_FETCH_AGENT)
    }

    /// The first web address in `text`, as Claude Code picks one to name a
    /// fetch by: from "http://" or "https://" up to a space, a quote, an angle
    /// bracket, a backslash, "…" or a control character, less the punctuation
    /// that ends a sentence and a closing bracket opened before the address.
    pub fn first_url(text: &str) -> Option<String> {
        let mut from = 0;
        while let Some(found) = text[from..].find("http") {
            let start = from + found;
            let rest = &text[start + 4..];
            let after = if rest.starts_with("s://") {
                Some(start + 8)
            } else if rest.starts_with("://") {
                Some(start + 7)
            } else {
                None
            };
            if let Some(after) = after {
                let end = text[after..]
                    .find(stops_url)
                    .map_or(text.len(), |stop| after + stop);
                if end > after {
                    return Some(url_without_trail(&text[start..end]));
                }
            }
            from = start + 4;
        }
        None
    }

    /// What Claude Code's main view shows under a call to its web-fetch agent
    /// once it has come back: "Received 5.5KB", the size of the agent's
    /// report without the notes Claude Code adds after it, or "Fetching in
    /// background" for one sent there. `None` for one that failed, whose
    /// error shows.
    pub fn web_fetch_result(result: Option<&Json>) -> Option<String> {
        let obj = result.object()?;
        match obj.get("status").string() {
            Some("async_launched") => return Some("Fetching in background".to_string()),
            Some("completed") => {}
            _ => return None,
        }
        let mut parts: Vec<&str> = obj
            .get("content")
            .objects()?
            .iter()
            .filter_map(|part| part.get("text").string())
            .collect();
        // The note on files saved, and the one on a report cut short before it.
        let saved = format!("{}WebFetch saved ", Self::HARNESS_NOTE);
        if parts.last().is_some_and(|part| part.starts_with(&saved)) {
            parts.pop();
            if parts
                .last()
                .is_some_and(|part| part.starts_with(Self::HARNESS_NOTE))
            {
                parts.pop();
            }
        }
        let bytes: usize = parts.iter().map(|part| part.len()).sum();
        Some(format!("Received {}", Self::size(bytes as i32)))
    }

    /// The task a call stopped, as its result says: its id, and what it was
    /// ("sleep 200", a workflow's description).
    fn stopped_task(line: &JsonObject) -> Option<(&str, &str)> {
        let result = line.get("toolUseResult").object()?;
        let said = result.get("message").string()?;
        if !said.starts_with("Successfully stopped") {
            return None;
        }
        let id = result.get("task_id").string()?;
        Some((id, result.get("command").string().unwrap_or(id)))
    }

    /// Whether a call's result says a workflow now runs in the background; how
    /// it went comes as a notice when it ends.
    pub fn is_workflow_launch(result: Option<&Json>) -> bool {
        result.object().is_some_and(|obj| {
            obj.get("status").string() == Some("async_launched")
                && obj.get("taskType").string() == Some("local_workflow")
        })
    }

    /// A tool call's input as its row keeps it: the argument that says what
    /// it did, with what Claude Code shows beside it in its detailed view (a
    /// Read's lines, a Fetch's prompt). A call to the web-fetch agent puts the
    /// address its line shows first, then what an agent's row keeps.
    pub fn tool_input(name: &str, input: Option<&Json>) -> String {
        let agent = agent_input(name, input);
        if !Self::is_web_fetch(name, input) {
            return agent;
        }
        let Some(url) = input.object().and_then(web_fetch_url) else {
            return agent;
        };
        if agent.is_empty() {
            url
        } else {
            format!("{url}\n{agent}")
        }
    }

    /// What Claude Code shows under a call in place of what the model was
    /// told: an edit's diff ("Added 1 line, removed 1 line"), the lines a
    /// Write wrote, the size of an image or PDF read. `None` keeps the output.
    pub fn shown_result(
        call: Option<&SessionTranscriptScannerShownCall>,
        result: Option<&Json>,
        text: &str,
    ) -> Option<String> {
        let obj = result.object();
        if let Some(obj) = obj.filter(|_| text.is_empty())
            && let Some(file) = obj.get("file").object()
        {
            let size = || Self::size(file.get("originalSize").number().map_or(0, |n| n as i32));
            match obj.get("type").string() {
                Some("image") => return Some(format!("Read image ({})", size())),
                Some("pdf") => return Some(format!("Read PDF ({})", size())),
                _ => {}
            }
        }
        let uses = obj
            .and_then(|obj| obj.get("totalToolUseCount").number())
            .map(|n| n as i32);
        if let (Some(obj), Some(uses)) = (obj, uses)
            && obj.get("status").string() == Some("completed")
        {
            // A subagent's end: "Done (5 tool uses · 45.8k tokens · 27s)",
            // then what it said.
            let mut parts = vec![counted(uses, "tool use")];
            if let Some(tokens) = obj.get("totalTokens").number() {
                parts.push(compact(tokens as i32) + " tokens");
            }
            if let Some(ms) = obj.get("totalDurationMs").number() {
                parts.push(Self::duration(ms));
            }
            let said = if text.is_empty() {
                String::new()
            } else {
                format!("\n\n{text}")
            };
            return Some(format!("Done ({}){said}", parts.join(" · ")));
        }
        // Without the call (a line read alone, as search reads it), the result
        // says what it was: a patch, or a file created.
        let from_result;
        let call = match call {
            Some(call) => call,
            None => {
                from_result = call_from_result(obj?)?;
                &from_result
            }
        };
        let hunks = obj
            .and_then(|obj| obj.get("structuredPatch").objects())
            .unwrap_or_default();
        if call.name == "Write" && hunks.is_empty() {
            let content = obj
                .and_then(|obj| obj.get("content").string())
                .or_else(|| call.input.get("content").map(String::as_str))
                .unwrap_or("");
            let path = call
                .input
                .get("file_path")
                .map(String::as_str)
                .or_else(|| obj.and_then(|obj| obj.get("filePath").string()))
                .unwrap_or("");
            let mut lines: Vec<&str> = content.split('\n').collect();
            if lines.last() == Some(&"") {
                lines.pop();
            }
            let width = lines.len().to_string().len();
            let mut out = vec![format!(
                "Wrote {} to {path}",
                counted(lines.len() as i32, "line")
            )];
            out.extend(
                lines
                    .iter()
                    .enumerate()
                    .map(|(index, line)| format!("{:>width$} {line}", index + 1)),
            );
            return Some(out.join("\n"));
        }
        if !hunks.is_empty() {
            return Some(Self::diff_of(&hunks_of(&hunks)));
        }
        // Older logs keep no patch: the strings the edit swapped.
        let old = call
            .input
            .get("old_string")
            .or_else(|| call.input.get("old_str"))?;
        let new = call
            .input
            .get("new_string")
            .or_else(|| call.input.get("new_str"))?;
        let removed: Vec<&str> = if old.is_empty() {
            Vec::new()
        } else {
            old.split('\n').collect()
        };
        let added: Vec<&str> = if new.is_empty() {
            Vec::new()
        } else {
            new.split('\n').collect()
        };
        let mut out = vec![change_summary(added.len() as i32, removed.len() as i32)];
        out.extend(removed.iter().map(|line| format!("-{line}")));
        out.extend(added.iter().map(|line| format!("+{line}")));
        Some(out.join("\n"))
    }

    pub fn diff_of(hunks: &[SessionTranscriptScannerHunk]) -> String {
        struct Row<'a> {
            number: i32,
            sign: char,
            text: &'a str,
        }
        let mut rows: Vec<Row> = Vec::new();
        let mut added = 0i32;
        let mut removed = 0i32;
        let mut gaps: HashSet<usize> = HashSet::new();
        for (index, hunk) in hunks.iter().enumerate() {
            if index > 0 {
                gaps.insert(rows.len());
            }
            let mut old = hunk.old_start;
            let mut new = hunk.new_start;
            for line in &hunk.lines {
                let mut chars = line.chars();
                let sign = chars.next().unwrap_or(' ');
                let text = chars.as_str();
                match sign {
                    '-' => {
                        rows.push(Row {
                            number: old,
                            sign: '-',
                            text,
                        });
                        old = old.saturating_add(1);
                        removed += 1;
                    }
                    '+' => {
                        rows.push(Row {
                            number: new,
                            sign: '+',
                            text,
                        });
                        new = new.saturating_add(1);
                        added += 1;
                    }
                    '\\' => continue,
                    _ => {
                        rows.push(Row {
                            number: new,
                            sign: ' ',
                            text,
                        });
                        old = old.saturating_add(1);
                        new = new.saturating_add(1);
                    }
                }
            }
        }
        let width = rows
            .iter()
            .map(|row| row.number)
            .max()
            .unwrap_or(0)
            .to_string()
            .len();
        let mut out = vec![change_summary(added, removed)];
        for (index, row) in rows.iter().enumerate() {
            if gaps.contains(&index) {
                out.push(format!("{} …", " ".repeat(width)));
            }
            out.push(format!("{:>width$} {}{}", row.number, row.sign, row.text));
        }
        out.join("\n")
    }

    // endregion

    // region What Codex prints

    pub fn codex_script_has_unreported_calls(code: &str) -> bool {
        captures_from(&SCRIPT_TOOL_CALL, "tools.", code).any(|found| {
            let tool = &found[1];
            !Self::REPORTED_SCRIPT_TOOLS.contains(&tool) && !tool.starts_with("mcp__")
        })
    }

    /// "1m 50s", "41s", "<1s", as Codex writes how long a turn took.
    pub fn codex_elapsed(seconds: i32) -> String {
        let hours = seconds / 3600;
        let minutes = (seconds % 3600) / 60;
        let rest = seconds % 60;
        if hours > 0 {
            return format!("{hours}h {minutes}m {rest}s");
        }
        if minutes > 0 {
            return format!("{minutes}m {rest}s");
        }
        if rest == 0 {
            "<1s".to_string()
        } else {
            format!("{rest}s")
        }
    }

    /// "0ms", "2.47s", "1m 05s", as Codex writes how long a command ran.
    pub fn codex_duration(ms: i32) -> String {
        if ms < 1000 {
            return format!("{ms}ms");
        }
        if ms < 60_000 {
            return format!("{}s", text::fixed(f64::from(ms) / 1000.0, 2));
        }
        format!("{}m {:02}s", ms / 60_000, (ms % 60_000) / 1000)
    }

    /// A command: "Ran" and what ran, or "Explored" and what it read, then its
    /// output and "✓ • 2.47s" / "✗ (1) • 0ms", as Codex's transcript ends it.
    pub fn codex_command(item: &JsonObject) -> Vec<SessionTranscriptEntry> {
        let command = item.get("command").strings().unwrap_or_default();
        let script = command_script(&command);
        let parsed = item.get("parsed_cmd").objects().unwrap_or_default();
        let exploring = !parsed.is_empty()
            && parsed.iter().all(|step| {
                matches!(
                    step.get("type").string().unwrap_or(""),
                    "read" | "search" | "list_files"
                )
            });
        let call = if exploring {
            let steps: Vec<String> = parsed
                .iter()
                .map(|step| match step.get("type").string() {
                    Some("read") => format!(
                        "Read {}",
                        step.get("name")
                            .string()
                            .or_else(|| step.get("path").string())
                            .unwrap_or("")
                    ),
                    Some("search") => format!(
                        "Search {}{}",
                        step.get("query").string().unwrap_or(""),
                        step.get("path")
                            .string()
                            .map_or(String::new(), |path| format!(" in {path}"))
                    ),
                    _ => format!("List {}", step.get("path").string().unwrap_or(".")),
                })
                .collect();
            SessionTranscriptEntry::new(tool("Explored"), steps.join("\n"))
        } else {
            SessionTranscriptEntry::new(tool("Ran"), whole(&script))
        };
        let code = item.get("exit_code").number().map(|n| n as i32);
        let failed = code.unwrap_or(0) != 0 || item.get("status").string() == Some("failed");
        let mut result = trim_space_or_newline(
            item.get("aggregated_output")
                .string()
                .or_else(|| item.get("formatted_output").string())
                .unwrap_or(""),
        )
        .to_string();
        let duration = milliseconds(item.get("duration"));
        if duration.is_some() || failed {
            let mark = if failed {
                format!("✗ ({})", code.unwrap_or(1))
            } else {
                "✓".to_string()
            };
            if !result.is_empty() {
                result.push('\n');
            }
            result.push_str(&mark);
            if let Some(ms) = duration {
                result.push_str(" • ");
                result.push_str(&Self::codex_duration(ms));
            }
        }
        vec![
            call,
            SessionTranscriptEntry::new(
                Kind::ToolResult { failed },
                clipped(&result, Self::TOOL_RESULT_LIMIT),
            ),
        ]
    }

    /// A patch: "Edited 2 files (+5 -1)" or "Added a.txt (+3 -0)", and each
    /// file's diff, numbered.
    pub fn codex_file_change(item: &JsonObject) -> Vec<SessionTranscriptEntry> {
        let Some(changes) = item
            .get("changes")
            .object()
            .filter(|changes| !changes.is_empty())
        else {
            return Vec::new();
        };
        let mut changes: Vec<(&String, &Json)> = changes.iter().collect();
        changes.sort_by(|a, b| a.0.cmp(b.0));
        let mut added = 0i32;
        let mut removed = 0i32;
        let mut bodies: Vec<String> = Vec::new();
        let mut kinds: HashSet<&str> = HashSet::new();
        for (path, raw) in &changes {
            let Some(change) = raw.as_object() else {
                continue;
            };
            let kind = change.get("type").string().unwrap_or("update");
            kinds.insert(kind);
            let hunks = match kind {
                "add" | "delete" => {
                    let mut lines: Vec<&str> = change
                        .get("content")
                        .string()
                        .unwrap_or("")
                        .split('\n')
                        .collect();
                    if lines.last() == Some(&"") {
                        lines.pop();
                    }
                    let sign = if kind == "add" { "+" } else { "-" };
                    vec![SessionTranscriptScannerHunk {
                        old_start: 1,
                        new_start: 1,
                        lines: lines.iter().map(|line| format!("{sign}{line}")).collect(),
                    }]
                }
                _ => Self::unified_hunks(change.get("unified_diff").string().unwrap_or("")),
            };
            let lines = hunks.iter().flat_map(|hunk| hunk.lines.iter());
            let plus = lines.clone().filter(|line| line.starts_with('+')).count() as i32;
            let minus = lines.filter(|line| line.starts_with('-')).count() as i32;
            added += plus;
            removed += minus;
            let moved = change
                .get("move_path")
                .string()
                .map_or(String::new(), |to| format!(" → {to}"));
            let diff = Self::diff_of(&hunks);
            let body = diff.split_once('\n').map_or("", |(_, body)| body);
            let mut said = format!("{path}{moved} (+{plus} -{minus})");
            if !body.is_empty() {
                said.push('\n');
                said.push_str(body);
            }
            bodies.push(said);
        }
        let verb = if kinds.len() == 1 && kinds.contains("add") {
            "Added"
        } else if kinds.len() == 1 && kinds.contains("delete") {
            "Deleted"
        } else {
            "Edited"
        };
        let paths = changes
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let failed = item.get("status").string() == Some("failed");
        let said = if changes.len() == 1 {
            paths
        } else {
            format!("{} files (+{added} -{removed})\n{paths}", changes.len())
        };
        vec![
            SessionTranscriptEntry::new(tool(verb), said),
            SessionTranscriptEntry::new(
                Kind::ToolResult { failed },
                clipped(&bodies.join("\n\n"), Self::TOOL_RESULT_LIMIT),
            ),
        ]
    }

    /// `@@ -27,2 +27,4 @@` hunks of a unified diff, as structured patch hunks.
    pub fn unified_hunks(text: &str) -> Vec<SessionTranscriptScannerHunk> {
        let mut hunks = Vec::new();
        let mut lines: Vec<String> = Vec::new();
        let mut start: Option<(i32, i32)> = None;
        for line in text.split('\n') {
            if line.starts_with("@@") {
                if let Some((old_start, new_start)) = start {
                    hunks.push(SessionTranscriptScannerHunk {
                        old_start,
                        new_start,
                        lines: std::mem::take(&mut lines),
                    });
                }
                lines.clear();
                let numbers: Vec<i32> = line
                    .split(' ')
                    .filter(|part| !part.is_empty())
                    .skip(1)
                    .take(2)
                    .map(|part| {
                        part.get(1..)
                            .unwrap_or_default()
                            .split(',')
                            .find(|number| !number.is_empty())
                            .and_then(|number| number.parse::<i32>().ok())
                            .unwrap_or(1)
                    })
                    .collect();
                start = Some((
                    numbers.first().copied().unwrap_or(1),
                    numbers.get(1).copied().unwrap_or(1),
                ));
            } else if start.is_some() && !line.is_empty() {
                lines.push(line.to_string());
            }
        }
        if let Some((old_start, new_start)) = start {
            hunks.push(SessionTranscriptScannerHunk {
                old_start,
                new_start,
                lines,
            });
        }
        hunks
    }

    /// "Searched the web" and the query, "Opened" and the page, as Codex heads
    /// a search.
    pub fn codex_search(item: &JsonObject) -> Vec<SessionTranscriptEntry> {
        let action = item.get("action").object();
        let query = item.get("query").string().unwrap_or("");
        let action_string = |key: &str| action.and_then(|action| action.get(key).string());
        match action_string("type") {
            Some("open_page") => {
                let url = action_string("url").unwrap_or(query);
                let name = if url.is_empty() {
                    "Opened page"
                } else {
                    "Opened"
                };
                vec![SessionTranscriptEntry::new(tool(name), url)]
            }
            Some("find_in_page") => {
                let pattern = action_string("pattern").unwrap_or("");
                let name = if pattern.is_empty() {
                    "Searched page"
                } else {
                    "Searched for"
                };
                vec![SessionTranscriptEntry::new(tool(name), pattern)]
            }
            _ => {
                let queries = action
                    .and_then(|action| action.get("queries").strings())
                    .unwrap_or_default();
                let detail = if queries.len() > 1 {
                    queries.join(" · ")
                } else {
                    action_string("query").unwrap_or(query).to_string()
                };
                vec![SessionTranscriptEntry::new(
                    tool("Searched the web"),
                    detail,
                )]
            }
        }
    }

    /// "Called server.tool({args})" and what it returned.
    pub fn codex_tool_call(item: &JsonObject) -> Vec<SessionTranscriptEntry> {
        let server = item.get("server").string().unwrap_or("");
        let tool_name = item.get("tool").string().unwrap_or("tool");
        let arguments = match item.get("arguments") {
            None | Some(Json::Null) => String::new(),
            Some(args) => json_start(args),
        };
        let result_obj = item.get("result").object();
        let failed = item.get("status").string() == Some("failed")
            || result_obj
                .and_then(|result| result.get("isError"))
                .is_true();
        let mut result = Self::result_text(result_obj.and_then(|result| result.get("content")));
        let error = item.get("error").string().or_else(|| {
            item.get("error")
                .object()
                .and_then(|error| error.get("message").string())
        });
        if let Some(error) = error.filter(|error| !error.is_empty()) {
            result = if result.is_empty() {
                error.to_string()
            } else {
                format!("{result}\n{error}")
            };
        }
        let name = if server.is_empty() {
            tool_name.to_string()
        } else {
            format!("{server}.{tool_name}")
        };
        let mut out = vec![SessionTranscriptEntry::new(
            tool("Called"),
            whole(&format!("{name}({arguments})")),
        )];
        if failed || !result.is_empty() {
            out.push(SessionTranscriptEntry::new(
                Kind::ToolResult { failed },
                result,
            ));
        }
        out
    }

    /// The questions Codex asks, with their choices, as its screen lists them.
    pub fn codex_questions(input: Option<&Json>) -> Option<String> {
        let questions = input
            .object()?
            .get("questions")
            .objects()
            .filter(|questions| !questions.is_empty())?;
        Some(
            questions
                .iter()
                .map(|question| {
                    let title = question
                        .get("question")
                        .string()
                        .or_else(|| question.get("header").string())
                        .unwrap_or("");
                    let mut lines = vec![title.to_string()];
                    for option in question.get("options").objects().unwrap_or_default() {
                        let Some(label) = option.get("label").string() else {
                            continue;
                        };
                        let description = option
                            .get("description")
                            .string()
                            .filter(|description| !description.is_empty())
                            .map_or(String::new(), |description| format!(" — {description}"));
                        lines.push(format!("- {label}{description}"));
                    }
                    lines.join("\n")
                })
                .collect::<Vec<_>>()
                .join("\n\n"),
        )
    }

    // endregion

    /// The text inside the first `tag` element, which may carry attributes
    /// (`<cross-session-message from="…">`).
    pub fn element(tag: &str, text: &str) -> Option<String> {
        let open_prefix = format!("<{tag}");
        let close_tag = format!("</{tag}>");
        let mut at = 0;
        loop {
            let open = at + text[at..].find(&open_prefix)?;
            let after_index = open + open_prefix.len();
            let after = text.as_bytes().get(after_index).copied();
            let tag_end = text[after_index..].find('>').map(|end| after_index + end);
            let close = tag_end.and_then(|end| {
                text[end + 1..]
                    .find(&close_tag)
                    .map(|close| end + 1 + close)
            });
            if let (Some(b'>' | b' ' | b'\n'), Some(tag_end), Some(close)) = (after, tag_end, close)
            {
                return Some(trim_space_or_newline(&text[tag_end + 1..close]).to_string());
            }
            at = after_index;
        }
    }

    // region Text

    /// The one argument that says what a tool call did, whole and in its own
    /// lines (`one_line` folds it).
    pub fn input_summary(input: Option<&Json>) -> String {
        if let Some(text) = input.string() {
            return whole(text);
        }
        let Some(value @ Json::Object(fields)) = input else {
            return String::new();
        };
        for key in Self::SUMMARY_KEYS {
            let field = fields.get(*key);
            if let Some(text) = field.string().filter(|text| !text.is_empty()) {
                return whole(text);
            }
            if let Some(parts) = field.strings().filter(|parts| !parts.is_empty()) {
                // ["bash", "-lc", "the command"]: the script is what ran.
                return whole(&command_script(&parts));
            }
        }
        if fields.is_empty() {
            return String::new();
        }
        clipped(&json_start(value), Self::TOOL_INPUT_LIMIT)
    }

    /// A command's output without its terminal colours.
    pub fn note_text(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        let mut chars = raw.chars();
        while let Some(c) = chars.next() {
            if c != '\u{1B}' {
                out.push(c);
                continue;
            }
            // ESC [ parameters final-byte: a colour or cursor code.
            if chars.next() != Some('[') {
                continue;
            }
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
        clipped(
            trim_space_or_newline(&removing_spans("system-reminder", &out)),
            Self::NOTE_LIMIT,
        )
    }

    /// The summary Claude Code wrote for the model, without its notes to the
    /// model before and after it.
    pub fn compact_summary(content: Option<&Json>) -> String {
        let mut text = removing_spans("system-reminder", &content_text(content));
        if text.starts_with("This session is being continued from a previous conversation")
            && let Some(end) = text.find("\n\n")
        {
            text = text[end + 2..].to_string();
        }
        if let Some(tail) = text.find("\nIf you need specific details from before compaction") {
            text.truncate(tail);
        }
        let trimmed = trim_space_or_newline(&text);
        let trimmed = trimmed.strip_prefix("Summary:").unwrap_or(trimmed);
        clipped(trim_space_or_newline(trimmed), Self::MESSAGE_LIMIT)
    }

    pub fn result_text(content: Option<&Json>) -> String {
        let text = removing_spans("system-reminder", &content_text(content));
        clipped(trim_space_or_newline(&text), Self::TOOL_RESULT_LIMIT)
    }

    /// A tool call's input on one line, its lines joined by ⏎, as its folded
    /// row shows it.
    pub fn one_line(text: &str) -> String {
        // Cut first so a long script is not walked end to end.
        clipped(text, Self::ONE_LINE_LIMIT)
            .split(is_newline_char)
            .map(|line| line.trim_matches(is_space))
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" ⏎ ")
    }

    /// At most `limit` characters of `text`, with an ellipsis when cut. Counts
    /// code points, so an emoji is never cut in half.
    pub fn clipped(text: &str, limit: i32) -> String {
        clipped(text, limit)
    }

    /// The text inside each `tag` wrapper, without the wrapper. Claude Code
    /// 2.1.3xx sends a paste, and a prompt given at start, as
    /// `<pasted_content id="313e">…</pasted_content id="313e">`; the text
    /// inside is what the person sent. A tag with no matching close is left
    /// as written, so a paste that quotes the tag is not cut.
    pub fn unwrapping(tag: &str, text: &str) -> String {
        let open_prefix = format!("<{tag}");
        if !text.contains(&open_prefix) {
            return text.to_string();
        }
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while let Some(open) = text[at..].find(&open_prefix).map(|open| at + open) {
            let attributes_start = open + open_prefix.len();
            let Some(tag_end) = text[attributes_start..]
                .find('>')
                .map(|end| attributes_start + end)
            else {
                break;
            };
            let attributes = &text[attributes_start..tag_end];
            let body_start = tag_end + 1;
            let mut close_tag = format!("</{tag}{attributes}>");
            let mut close = None;
            if attributes.chars().next().is_none_or(char::is_whitespace) {
                close = text[body_start..]
                    .find(&close_tag)
                    .map(|close| body_start + close);
                if close.is_none() {
                    close_tag = format!("</{tag}>");
                    close = text[body_start..]
                        .find(&close_tag)
                        .map(|close| body_start + close);
                }
            }
            let Some(close) = close else {
                out.push_str(&text[at..body_start]);
                at = body_start;
                continue;
            };
            let mut body_from = body_start;
            let mut body_to = close;
            // The tags sit on their own lines.
            if text[body_from..].starts_with("\r\n") && body_from + 2 <= body_to {
                body_from += 2;
            } else if body_from < body_to && bytes[body_from] == b'\n' {
                body_from += 1;
            }
            if body_from < body_to && bytes[body_to - 1] == b'\n' {
                body_to -= 1;
            }
            if body_from < body_to && bytes[body_to - 1] == b'\r' {
                body_to -= 1;
            }
            out.push_str(&text[at..open]);
            out.push_str(&text[body_from..body_to]);
            at = close + close_tag.len();
        }
        out.push_str(&text[at..]);
        out
    }

    /// `<task-notification><task-id>…</task-id>…<summary>…</summary>…`.
    pub fn task_notification(text: &str) -> Option<SessionTranscriptScannerTaskNotice> {
        let trimmed = trim_space_or_newline(text);
        if !trimmed.starts_with("<task-notification>") {
            return None;
        }
        // Without a summary there is nothing to show; a bare status ("failed")
        // says nothing on its own.
        let summary = span("summary", trimmed).unwrap_or_default();
        let mut summary = unescaped(&summary)
            .split_ascii_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !summary.is_empty()
            && let Some(usage) = span("usage", trimmed)
        {
            let count = |tag: &str| span(tag, &usage)?.parse::<f64>().ok();
            if let Some(ms) = count("duration_ms") {
                summary.push_str(&format!(" · {}", Self::duration(ms)));
            }
            // A workflow's agents and tokens, which Claude Code puts under the
            // call that started it once it has ended.
            if let Some(agents) = count("agent_count").filter(|&agents| agents > 0.0) {
                summary.push_str(&format!(" · {}", counted(agents as i32, "agent")));
                if let Some(tokens) = count("subagent_tokens") {
                    summary.push_str(&format!(" · {} tokens", compact(tokens as i32)));
                }
            }
        }
        // What a monitor saw: on one row with what it watches, as in Claude
        // Code's main view, or line by line under that, as in its detailed one.
        let event = span("event", trimmed).map(|event| unescaped(&event));
        if let Some(event) = event.as_deref().filter(|event| !event.is_empty())
            && !summary.is_empty()
        {
            let watched = summary.strip_prefix("Monitor event: \"");
            summary = match watched.and_then(|rest| rest.strip_suffix('"')) {
                Some(watched) if !event.contains('\n') => {
                    format!("Monitor event: {event} · {watched}")
                }
                _ => format!("{summary}\n{event}"),
            };
        }
        let mut ids = Vec::new();
        let mut rest = trimmed;
        while let Some(id) = span("task-id", rest) {
            ids.push(id);
            rest = rest.split_once("</task-id>").map_or("", |(_, rest)| rest);
        }
        Some(SessionTranscriptScannerTaskNotice {
            ids,
            // Only an end has a status, a monitor's last words with it or not.
            // Without one, work goes on (what a monitor saw, a command that
            // seems to wait for input), except where a monitor's event is its
            // end: "[Monitor expired after 5m with 2 events delivered…]".
            // It stands before the summary; a command's own output can come
            // after the notice.
            ended: trimmed
                .split("<summary>")
                .next()
                .is_some_and(|head| head.contains("<status>"))
                || event.is_some_and(|event| {
                    let end = event.strip_prefix("[Monitor ").unwrap_or("");
                    Self::MONITOR_ENDS.iter().any(|word| end.starts_with(word))
                }),
            summary,
        })
    }

    // endregion
}

// The scanner's patterns, with their ASCII classes spelled out: `\s` is
// SPACE, `\w` is WORD and `\d` is [0-9].
const SPACE: &str = r"[ \t\n\x0B\x0C\r]";
const WORD: &str = "[A-Za-z0-9_]";

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the scanner's patterns are valid")
}

/// Every match of `pattern`, which starts with `word`, in `text`. The engine
/// reads slowly, so the word is looked up and the engine reads on from there
/// (`^`).
fn captures_from<'t>(
    pattern: &'t Regex,
    word: &'t str,
    text: &'t str,
) -> impl Iterator<Item = Captures<'t>> {
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            rest = &rest[rest.find(word)?..];
            let found = pattern.captures(rest);
            let read = found.as_ref().map_or(word.len(), |found| found[0].len());
            rest = &rest[read..];
            if found.is_some() {
                return found;
            }
        }
    })
}

/// The string literal `text` starts with, as `STRING_LITERAL` has it, and
/// what comes after. The engine would read a long command slowly.
fn split_literal(text: &str) -> Option<(&str, &str)> {
    if !text.starts_with('"') {
        return None;
    }
    let mut at = 1;
    loop {
        at += memchr::memchr2(b'"', b'\\', &text.as_bytes()[at..])?;
        if text.as_bytes()[at] == b'"' {
            return Some(text.split_at(at + 1));
        }
        let escaped = text[at + 1..].chars().next()?;
        if matches!(escaped, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            return None;
        }
        at += 1 + escaped.len_utf8();
    }
}

/// Up to the string literal, which `split_literal` reads.
static CODEX_SCRIPT_COMMAND: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"^exec_command\({SPACE}*\{{{SPACE}*cmd{SPACE}*:{SPACE}*"
    ))
});

static PLAN_STEP: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"^step"?{SPACE}*:{SPACE}*({}){SPACE}*,{SPACE}*"?status"?{SPACE}*:{SPACE}*"({WORD}+)""#,
        SessionTranscriptScanner::STRING_LITERAL
    ))
});

static PLAN_NOTE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r#"^explanation"?{SPACE}*:{SPACE}*({})"#,
        SessionTranscriptScanner::STRING_LITERAL
    ))
});

static STDIN_CALL: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"^write_stdin\({SPACE}*\{{([^{{}}]*)\}}")));

static SCRIPT_TOOL_CALL: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"^tools\.({WORD}+){SPACE}*\(")));

/// A field of a `write_stdin` call: a string literal or a number.
fn stdin_field(key: &str) -> Regex {
    pattern(&format!(
        r#"^{key}"?{SPACE}*:{SPACE}*({}|[0-9]+)"#,
        SessionTranscriptScanner::STRING_LITERAL
    ))
}

static STDIN_CHARS: LazyLock<Regex> = LazyLock::new(|| stdin_field("chars"));
static STDIN_SESSION: LazyLock<Regex> = LazyLock::new(|| stdin_field("session_id"));

/// Reads a JSON member that may be missing.
trait Field<'a>: Copy {
    fn string(self) -> Option<&'a str>;
    fn is_true(self) -> bool;
    fn object(self) -> Option<&'a JsonObject>;
    /// The items of an array of objects; `None` when any item is something
    /// else.
    fn objects(self) -> Option<Vec<&'a JsonObject>>;
    /// The same for strings.
    fn strings(self) -> Option<Vec<&'a str>>;
    fn number(self) -> Option<f64>;
    /// A number that is whole and fits.
    fn int(self) -> Option<i32>;
}

impl<'a> Field<'a> for Option<&'a Json> {
    fn string(self) -> Option<&'a str> {
        self?.as_str()
    }

    fn is_true(self) -> bool {
        self.and_then(Json::as_bool) == Some(true)
    }

    fn object(self) -> Option<&'a JsonObject> {
        self?.as_object()
    }

    fn objects(self) -> Option<Vec<&'a JsonObject>> {
        self?.as_array()?.iter().map(Json::as_object).collect()
    }

    fn strings(self) -> Option<Vec<&'a str>> {
        self?.as_array()?.iter().map(Json::as_str).collect()
    }

    fn number(self) -> Option<f64> {
        self?.as_f64()
    }

    fn int(self) -> Option<i32> {
        let n = self.number()?;
        (n == n.floor() && !n.is_infinite() && n >= f64::from(i32::MIN) && n <= f64::from(i32::MAX))
            .then_some(n as i32)
    }
}

/// An entry with the mark the terminal sets before it.
fn entry_marked(
    kind: SessionTranscriptEntryKind,
    text: impl Into<String>,
    mark: &str,
) -> SessionTranscriptEntry {
    SessionTranscriptEntry {
        mark: Some(mark.to_string()),
        ..SessionTranscriptEntry::new(kind, text)
    }
}

fn tool(name: &str) -> SessionTranscriptEntryKind {
    Kind::Tool {
        name: name.to_string(),
    }
}

/// A member's text, whole, when it is a non-empty string.
fn field_text(fields: &JsonObject, key: &str) -> Option<String> {
    fields
        .get(key)
        .string()
        .filter(|text| !text.is_empty())
        .map(whole)
}

/// "lines 3-7" from line 3 for 5 lines, "from line 3" without a count.
fn lines_from(first: i32, limit: Option<i32>) -> String {
    match limit {
        Some(limit) => format!(
            "lines {first}-{}",
            first.saturating_add(limit).saturating_sub(1)
        ),
        None => format!("from line {first}"),
    }
}

/// ["bash", "-lc", "the command"]: the script is what ran.
fn command_script(parts: &[&str]) -> String {
    if parts.len() == 3 && parts[1].starts_with('-') {
        parts[2].to_string()
    } else {
        parts.join(" ")
    }
}

/// A string's text, or the text blocks of an array of objects joined by line
/// ends.
fn content_text(content: Option<&Json>) -> String {
    if let Some(text) = content.string() {
        return text.to_string();
    }
    content
        .objects()
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block.get("text").string())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn one_decimal(value: f64) -> String {
    let text = text::fixed(value, 1);
    match text.strip_suffix(".0") {
        Some(whole) => whole.to_string(),
        None => text,
    }
}

fn counted(n: i32, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn joined_lines(parts: &[Option<&str>]) -> String {
    parts
        .iter()
        .flatten()
        .map(|part| trim_space_or_newline(part))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// "2h", "5m": the largest unit only.
fn most_significant(ms: f64) -> String {
    let seconds = (ms / 1000.0) as i32;
    if seconds >= 86_400 {
        format!("{}d", seconds / 86_400)
    } else if seconds >= 3600 {
        format!("{}h", seconds / 3600)
    } else if seconds >= 60 {
        format!("{}m", seconds / 60)
    } else {
        format!("{seconds}s")
    }
}

/// "5k", "1.2m": a count the way Claude Code shortens it.
fn compact(n: i32) -> String {
    if n >= 1_000_000_000 {
        one_decimal(f64::from(n) / 1e9) + "b"
    } else if n >= 1_000_000 {
        one_decimal(f64::from(n) / 1e6) + "m"
    } else if n >= 1000 {
        one_decimal(f64::from(n) / 1e3) + "k"
    } else {
        n.to_string()
    }
}

/// What the CLI's pattern stops at: JavaScript's `\s` and the rest.
fn stops_url(c: char) -> bool {
    c <= ' '
        || ('\u{2000}'..='\u{200A}').contains(&c)
        || "\"'<>\\…\u{A0}\u{1680}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}".contains(c)
}

/// An address without the "." or ")" after it that belongs to the words
/// around it.
fn url_without_trail(address: &str) -> String {
    let mut url = address;
    while let Some(last) = url.chars().next_back() {
        if ".,;:!?".contains(last) {
            url = &url[..url.len() - 1];
            continue;
        }
        let open = match last {
            ')' => '(',
            ']' => '[',
            '}' => '{',
            _ => break,
        };
        if url.matches(last).count() <= url.matches(open).count() {
            break;
        }
        url = &url[..url.len() - 1];
    }
    url.to_string()
}

/// The address Claude Code's main view names a call to its web-fetch agent
/// by: the first in its prompt, else in its description. Without one it shows
/// the description, as for any agent.
fn web_fetch_url(fields: &JsonObject) -> Option<String> {
    let prompt = fields
        .get("prompt")
        .string()
        .filter(|text| !text.is_empty());
    let description = fields
        .get("description")
        .string()
        .filter(|text| !text.is_empty());
    prompt
        .and_then(SessionTranscriptScanner::first_url)
        .or_else(|| description.and_then(SessionTranscriptScanner::first_url))
}

/// A workflow as Claude Code's main view names it: by what its script says it
/// does, else the script's file or the saved workflow's name. Then the script
/// and its arguments, for its detailed view (ctrl+o) shows the script.
fn workflow_input(fields: &JsonObject) -> Option<String> {
    let given = |key: &str| {
        let said = fields.get(key).string().map(whole);
        said.filter(|said| !said.is_empty())
    };
    let script = given("script");
    let path = given("scriptPath");
    let title = script
        .as_deref()
        .and_then(workflow_description)
        .or_else(|| {
            let path = path.as_deref()?;
            path.rsplit(['/', '\\']).next().map(str::to_string)
        })
        .or_else(|| Some(format!("dynamic workflow: {}", given("name")?)));
    let args = fields.get("args").map(|args| match args {
        Json::String(said) => whole(said),
        other => whole(&other.to_string()),
    });
    // A script that names nothing is its own title, and not said twice.
    let below = script.clone().filter(|_| title.is_some());
    let parts = [
        title.or(script)?,
        path.map_or_else(String::new, |path| format!("Script file:\n{path}")),
        args.map_or_else(String::new, |args| format!("Args:\n{args}")),
        below.map_or_else(String::new, |script| format!("Script:\n{script}")),
    ];
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    Some(parts.join("\n\n"))
}

/// The `description` in the literal a workflow's script starts with
/// (`export const meta = { name: 'check', description: 'Check the notes' }`).
fn workflow_description(script: &str) -> Option<String> {
    let meta = &script[script.find("meta")?..];
    // The word may stand in the name, or in a comment, before the key.
    let said = meta.match_indices("description").find_map(|(at, word)| {
        let said = &meta[at + word.len()..];
        let said = said.trim_start_matches(['"', '\'']).trim_start();
        js_string(said.strip_prefix(':')?.trim_start())
    })?;
    let said = said.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    (!said.is_empty()).then_some(said)
}

/// The JavaScript string `text` starts with, in any of its three quotes.
fn js_string(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let quote = chars.next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let mut said = String::new();
    while let Some(c) = chars.next() {
        if c == quote {
            return Some(said);
        }
        if c != '\\' {
            said.push(c);
            continue;
        }
        match chars.next()? {
            'n' | 'r' | 't' => said.push(' '),
            'u' => {
                // \u{1F331}, \u2026, or a pair of halves: \uD83C\uDF31.
                let unit = |rest: &str| -> Option<(u32, usize)> {
                    let (hex, len) = match rest.strip_prefix('{') {
                        Some(inner) => {
                            inner.split_once('}').map(|(hex, _)| (hex, hex.len() + 2))?
                        }
                        None => (rest.get(..4)?, 4),
                    };
                    Some((u32::from_str_radix(hex, 16).ok()?, len))
                };
                let rest = chars.as_str();
                let (mut code, mut len) = unit(rest)?;
                if (0xD800..0xDC00).contains(&code)
                    && let Some(low) = rest[len..].strip_prefix("\\u").and_then(unit)
                    && (0xDC00..0xE000).contains(&low.0)
                {
                    code = 0x10000 + ((code - 0xD800) << 10) + (low.0 - 0xDC00);
                    len += 2 + low.1;
                }
                said.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                chars = rest[len..].chars();
            }
            other => said.push(other),
        }
    }
    None
}

fn agent_input(name: &str, input: Option<&Json>) -> String {
    let mut text = SessionTranscriptScanner::input_summary(input);
    let Some(fields) = input.object() else {
        return text;
    };
    match name {
        "Workflow" => return workflow_input(fields).unwrap_or(text),
        // It goes by what it watches; the command is under that.
        "Monitor" => {
            let watched = fields.get("description").string().map(whole);
            if let Some(watched) = watched.filter(|it| !it.is_empty() && *it != text) {
                text = format!("{watched}\n{text}");
            }
        }
        // Its result says what it stopped.
        "TaskStop" => return String::new(),
        "Read" => {
            let offset = fields.get("offset").number().map(|n| n as i32);
            let limit = fields.get("limit").number().map(|n| n as i32);
            let pages = fields.get("pages").string();
            if let Some(pages) = pages.filter(|pages| !pages.is_empty()) {
                text.push_str(&format!(" · pages {pages}"));
            } else if offset.is_some() || limit.is_some() {
                text.push_str(" · ");
                text.push_str(&lines_from(offset.unwrap_or(1), limit));
            }
        }
        "WebFetch" => {
            if let Some(prompt) = fields
                .get("prompt")
                .string()
                .filter(|prompt| !prompt.is_empty())
                && !text.is_empty()
            {
                text.push('\n');
                text.push_str(&whole(prompt));
            }
        }
        // Its ctrl+o view shows the whole prompt under the description.
        "Agent" | "Task" => {
            if let Some(prompt) = fields
                .get("prompt")
                .string()
                .filter(|prompt| !prompt.is_empty())
            {
                let prompt = whole(prompt);
                if !text.is_empty() && text != prompt {
                    text.push_str("\n\nPrompt:\n");
                    text.push_str(&prompt);
                }
            }
        }
        _ => {}
    }
    text
}

/// The edit or write a `toolUseResult` came from, when it says.
fn call_from_result(result: &JsonObject) -> Option<SessionTranscriptScannerShownCall> {
    let path = result.get("filePath").string().unwrap_or("");
    let content = result.get("content").string();
    if let (Some("create"), Some(content)) = (result.get("type").string(), content) {
        let mut input = IndexMap::new();
        input.insert("file_path".to_string(), path.to_string());
        input.insert("content".to_string(), content.to_string());
        return Some(SessionTranscriptScannerShownCall {
            name: "Write".to_string(),
            input,
        });
    }
    let patched = result
        .get("structuredPatch")
        .and_then(Json::as_array)
        .is_some_and(|hunks| !hunks.is_empty());
    let old = result.get("oldString").string();
    if !patched && old.is_none() {
        return None;
    }
    let mut input = IndexMap::new();
    input.insert("file_path".to_string(), path.to_string());
    if let Some(old) = old {
        input.insert("old_string".to_string(), old.to_string());
    }
    if let Some(new) = result.get("newString").string() {
        input.insert("new_string".to_string(), new.to_string());
    }
    Some(SessionTranscriptScannerShownCall {
        name: "Edit".to_string(),
        input,
    })
}

/// "Added 1 line, removed 1 line".
fn change_summary(added: i32, removed: i32) -> String {
    let mut parts = Vec::new();
    if added > 0 {
        parts.push(format!("Added {}", counted(added, "line")));
    }
    if removed > 0 {
        let verb = if parts.is_empty() {
            "Removed"
        } else {
            "removed"
        };
        parts.push(format!("{verb} {}", counted(removed, "line")));
    }
    if parts.is_empty() {
        "No changes".to_string()
    } else {
        parts.join(", ")
    }
}

/// Structured patch hunks as they are logged.
fn hunks_of(hunks: &[&JsonObject]) -> Vec<SessionTranscriptScannerHunk> {
    hunks
        .iter()
        .map(|hunk| SessionTranscriptScannerHunk {
            old_start: hunk.get("oldStart").number().map_or(1, |n| n as i32),
            new_start: hunk.get("newStart").number().map_or(1, |n| n as i32),
            lines: hunk
                .get("lines")
                .strings()
                .unwrap_or_default()
                .into_iter()
                .map(str::to_string)
                .collect(),
        })
        .collect()
}

/// `file:///a/b` → `/a/b`.
fn local_path(text: &str) -> String {
    if !text.starts_with("file://") {
        return text.to_string();
    }
    uri_path(text).unwrap_or_else(|| text["file://".len()..].to_string())
}

/// The path of a `file://` address as a strict URI parser gives it: the path
/// after the authority, up to a query or fragment, with its escapes decoded;
/// `None` where such a parser refuses the address.
fn uri_path(text: &str) -> Option<String> {
    let rest = &text["file://".len()..];
    let (before_fragment, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let (hierarchical, query) = before_fragment
        .split_once('?')
        .unwrap_or((before_fragment, ""));
    // A URI needs an authority or a path after "//".
    if hierarchical.is_empty() {
        return None;
    }
    let path = hierarchical
        .find('/')
        .map_or("", |slash| &hierarchical[slash..]);
    // RFC 2396's characters, and the others a URI parser lets through.
    let legal = |c: char| {
        c.is_ascii_alphanumeric()
            || "-_.!~*'();:@&=+$,/%".contains(c)
            || (!c.is_ascii() && !c.is_control() && !c.is_whitespace())
    };
    let brackets = |c: char| c == '[' || c == ']';
    let fine = hierarchical
        .chars()
        .all(|c| legal(c) || (brackets(c) && !path.contains(c)))
        && query.chars().all(|c| legal(c) || brackets(c) || c == '?')
        && fragment
            .chars()
            .all(|c| legal(c) || brackets(c) || c == '?');
    if !fine || !escapes_are_whole(rest) {
        return None;
    }
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            decoded.push((hex_value(bytes[at + 1]) << 4) | hex_value(bytes[at + 2]));
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    Some(String::from_utf8_lossy(&decoded).into_owned())
}

/// Each `%` followed by two hex digits, as a URI parser wants.
fn escapes_are_whole(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let digits = bytes.get(at + 1..at + 3);
            if !digits.is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit)) {
                return false;
            }
            at += 3;
        } else {
            at += 1;
        }
    }
    true
}

fn hex_value(digit: u8) -> u8 {
    match digit {
        b'0'..=b'9' => digit - b'0',
        b'a'..=b'f' => digit - b'a' + 10,
        _ => digit - b'A' + 10,
    }
}

fn milliseconds(duration: Option<&Json>) -> Option<i32> {
    if let Some(ms) = duration.number() {
        return Some(ms as i32);
    }
    let parts = duration.object()?;
    let secs = parts.get("secs").number().map_or(0, |n| n as i32);
    let nanos = parts.get("nanos").number().map_or(0, |n| n as i32);
    Some(secs.saturating_mul(1000).saturating_add(nanos / 1_000_000))
}

/// A tool call's input as it was given, without the blank lines around it.
fn whole(text: &str) -> String {
    // Cut first so a huge argument is not walked end to end.
    trim_space_or_newline(&clipped(text, SessionTranscriptScanner::TOOL_INPUT_LIMIT)).to_string()
}

/// At most `limit` characters of `text`, with an ellipsis when cut. Counts
/// code points, so an emoji is never cut in half.
fn clipped(text: &str, limit: i32) -> String {
    let limit = limit.max(0) as usize;
    // As many bytes are at least as many characters.
    if text.len() <= limit {
        return text.to_string();
    }
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

/// What a command printed, which Claude Code logs as a user line.
/// What a person typed in a line that doesn't say who wrote it; None for the
/// shapes the CLI writes itself (a task that ended, another session's
/// message), which its queue holds too.
fn typed(raw: &str) -> Option<String> {
    type Rules = ClaudeTranscriptRules;
    let mut text = raw.to_string();
    for tag in Rules::REMOVED_TAGS {
        text = removing_spans(tag, &text);
    }
    let trimmed = trim_space_or_newline(&text);
    let written_by_cli = Rules::NOTE_TEXTS_WITHOUT_ORIGIN.contains(&trimmed)
        || Rules::NOTE_TAGS_WITHOUT_ORIGIN
            .iter()
            .any(|(tag, _)| trimmed.starts_with(&format!("<{tag}>")))
        || Rules::HIDDEN_PREFIXES_WITHOUT_ORIGIN
            .iter()
            .any(|prefix| trimmed.starts_with(prefix));
    if written_by_cli {
        return None;
    }
    for tag in Rules::UNWRAPPED_TAGS {
        text = SessionTranscriptScanner::unwrapping(tag, &text);
    }
    let text = trim_space_or_newline(&text);
    (!text.is_empty()).then(|| text.to_string())
}

fn is_output(text: &str) -> bool {
    ClaudeTranscriptRules::OUTPUT_TAGS
        .iter()
        .any(|tag| text.contains(&format!("<{tag}>")))
}

/// What an element's text says, its entities read back: Claude Code escapes
/// the words it puts into a notice.
fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn span(tag: &str, text: &str) -> Option<String> {
    let start = text.find(&format!("<{tag}>"))? + tag.len() + 2;
    let close = start + text[start..].find(&format!("</{tag}>"))?;
    Some(trim_space_or_newline(&text[start..close]).to_string())
}

fn removing_spans(tag: &str, text: &str) -> String {
    let open_tag = format!("<{tag}>");
    let close_tag = format!("</{tag}>");
    let mut out = text.to_string();
    while let Some(open) = out.find(&open_tag) {
        let body = open + open_tag.len();
        match out[body..].find(&close_tag) {
            None => {
                out.truncate(open);
                break;
            }
            Some(close) => out.replace_range(open..body + close + close_tag.len(), ""),
        }
    }
    out
}

/// Foundation's `CharacterSet.whitespaces`, which differs from Unicode
/// whitespace by a few characters.
fn is_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200B}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// Foundation's `CharacterSet.whitespacesAndNewlines`.
fn is_space_or_newline(c: char) -> bool {
    is_space(c) || matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// A line break: `\n` to `\r`, NEL, LS or PS.
fn is_newline_char(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

fn trim_space_or_newline(text: &str) -> &str {
    text.trim_matches(is_space_or_newline)
}

/// `value` as compact JSON, members in the log's order, as a CLI prints what
/// it gave a tool; the start of it when it is long, since a tool can be handed
/// megabytes.
fn json_start(value: &Json) -> String {
    struct Start(String);
    impl Write for Start {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.0.push_str(text);
            // A UTF-16 unit is at most three bytes: past this there is more
            // than a summary shows.
            let enough = SessionTranscriptScanner::TOOL_INPUT_LIMIT as usize * 4;
            (self.0.len() < enough).then_some(()).ok_or(fmt::Error)
        }
    }
    let mut start = Start(String::new());
    // An error is only "enough".
    let _ = write!(start, "{value}");
    start.0
}

/// The person's words in a `user` line of Grok's log. Grok wraps them in
/// `<user_query>` and sends its own context the same way: the folder and
/// rules (`<user_info>`), reminders, and reports of work that finished,
/// marked with a `synthetic_reason`.
pub struct GrokUserText;

impl GrokUserText {
    /// The `synthetic_reason`s of the reports `note` shows.
    pub const NOTE_REASONS: &[&str] =
        &["task_completed", "subagent_completed", "notification_drain"];

    /// What the person typed; `None` for a line Grok wrote. A message typed
    /// while Grok worked, or after a stop, comes inside Grok's own words ("The
    /// user sent a message while you were working:").
    pub fn typed(text: &str, reason: Option<&str>, prompted: bool) -> Option<String> {
        if let Some(query) = SessionTranscriptScanner::element("user_query", text) {
            let typed = query.trim();
            let images = Self::image_files(text);
            if typed.is_empty() && images.is_empty() {
                return None;
            }
            let mut lines: Vec<String> = images
                .iter()
                .map(|path| format!("[Image: {path}]"))
                .collect();
            if !typed.is_empty() {
                lines.push(typed.to_string());
            }
            return Some(lines.join("\n"));
        }
        // A subagent's prompt, and messages from Grok builds that did not wrap
        // them, come plain.
        if reason.is_some() || !prompted {
            return None;
        }
        let plain = text.trim();
        if plain.is_empty() || plain.starts_with('<') {
            return None;
        }
        Some(plain.to_string())
    }

    /// What a report Grok put in the conversation says, without its tags: a
    /// background command or subagent that finished, a monitor's events.
    pub fn note(text: &str, reason: Option<&str>) -> Option<String> {
        if !Self::NOTE_REASONS.contains(&reason?) {
            return None;
        }
        let mut body = text.to_string();
        for tag in [
            "system-reminder",
            "subagent_meta",
            "subagent_result",
            "monitor-event",
            "monitor",
        ] {
            body = SessionTranscriptScanner::unwrapping(tag, &body);
        }
        let body = body.trim();
        (!body.is_empty()).then(|| body.to_string())
    }

    /// The images Grok saved for a message (`<image_files>`), by path.
    pub fn image_files(text: &str) -> Vec<String> {
        let Some(list) = SessionTranscriptScanner::element("image_files", text) else {
            return Vec::new();
        };
        list.split(['\n', '\r'])
            .filter_map(|line| {
                let trimmed = line.trim_matches([' ', '\t']);
                let dot = trimmed.find('.')?;
                if dot == 0 || !trimmed[..dot].bytes().all(|byte| byte.is_ascii_digit()) {
                    return None;
                }
                let path = trimmed[dot + 1..].trim_matches([' ', '\t']);
                path.starts_with('/').then(|| path.to_string())
            })
            .collect()
    }
}

/// The person's words in an Antigravity CLI `USER_INPUT` step: the CLI wraps
/// them in `<USER_REQUEST>` and adds notes for the model after them
/// (`<ADDITIONAL_METADATA>`, `<USER_SETTINGS_CHANGE>`).
pub struct AgyUserText;

impl AgyUserText {
    pub fn typed(content: &str) -> Option<String> {
        let request = SessionTranscriptScanner::element("USER_REQUEST", content);
        let trimmed = request.as_deref().unwrap_or(content).trim();
        // Without the wrapper, a tagged block is the CLI's own.
        if trimmed.is_empty() || (request.is_none() && trimmed.starts_with('<')) {
            return None;
        }
        Some(trimmed.to_string())
    }
}

/// What the person typed in a Codex user message.
///
/// Codex and its apps send more than that in the user's name: the
/// environment, AGENTS.md, lists of plugins, the page open beside the chat.
/// Each of those is a tagged block, or AGENTS.md under its own heading, and
/// one message may carry several. And when files or review guidelines come
/// with a message, the app lists them first and puts what was typed under
/// "## My request:" (the IDE extensions: "## My request for Codex:").
pub struct CodexUserText;

impl CodexUserText {
    /// The headings what was typed sits under when files come with it.
    const REQUEST_HEADINGS: &[&str] = &["## My request for Codex:", "## My request:"];

    /// The message's own blocks as the person wrote them; `None` when the
    /// client wrote all of it.
    pub fn typed(blocks: &[impl AsRef<str>]) -> Option<String> {
        let kept: Vec<String> = blocks
            .iter()
            .filter_map(|block| Self::typed_block(block.as_ref()))
            .collect();
        if kept.is_empty() {
            None
        } else {
            Some(kept.join("\n\n"))
        }
    }

    /// One block as the person wrote it, with the files that came with it on
    /// their own lines; `None` for one the client wrote.
    pub fn typed_block(raw: &str) -> Option<String> {
        let text = raw.trim_matches(AgentText::is_space_or_newline);
        if text.is_empty() || text.starts_with("# AGENTS.md instructions for ") {
            return None;
        }
        if let Some(names) = Self::element_names(text) {
            // An answer to a question the agent asked through the app.
            return if names == ["send_user_message_question_reply"] {
                Self::answers(text)
            } else {
                None
            };
        }
        let request = Self::request(text);
        if request.is_empty() {
            return None;
        }
        let files = Self::attached_files(text);
        if files.is_empty() {
            return Some(request);
        }
        let files = files
            .iter()
            .map(|file| format!("📎 {file}"))
            .collect::<Vec<_>>();
        Some(format!("{request}\n\n{}", files.join("\n")))
    }

    /// What follows the last "## My request…:" heading, or the whole text
    /// without one; image tags give way to their names ("[Image #1]").
    pub fn request(text: &str) -> String {
        let mut best: Option<(usize, usize)> = None;
        for heading in Self::REQUEST_HEADINGS {
            // The last one that starts a line.
            let found = text
                .match_indices(heading)
                .map(|(at, _)| at)
                .filter(|&at| at == 0 || text[..at].chars().next_back().is_some_and(is_newline))
                .last();
            if let Some(found) = found
                && best.is_none_or(|(start, _)| found > start)
            {
                best = Some((found, found + heading.len()));
            }
        }
        let body = best.map_or(text, |(_, end)| &text[end..]);
        Self::replacing_image_tags(body)
            .trim_matches(AgentText::is_space_or_newline)
            .to_string()
    }

    /// The names under "# Files mentioned by the user:" or "# Files pasted by
    /// the user:", one "## name: path" line each.
    pub fn attached_files(text: &str) -> Vec<String> {
        if !text.starts_with("# Files mentioned by the user:")
            && !text.starts_with("# Files pasted by the user:")
        {
            return Vec::new();
        }
        let mut names = Vec::new();
        for line in AgentText::lines(text, true).into_iter().skip(1) {
            if Self::REQUEST_HEADINGS
                .iter()
                .any(|heading| line.starts_with(heading))
            {
                break;
            }
            let Some(mut name) = line.strip_prefix("## ") else {
                continue;
            };
            if let Some(cut) = name.rfind(": /").or_else(|| name.rfind(": ")) {
                name = &name[..cut];
            }
            let trimmed = AgentText::trim_spaces(name);
            if !trimmed.is_empty() {
                names.push(trimmed.to_string());
            }
        }
        names
    }

    /// The names of the tagged blocks the whole message is made of; `None`
    /// when anything else is in it. Codex's own tags are snake_case (or
    /// `skill`), which keeps a person's pasted `<div>…</div>` a message.
    pub fn element_names(text: &str) -> Option<Vec<String>> {
        let mut names = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let inner = rest.strip_prefix('<')?;
            let length = inner
                .find(|c: char| !(c.is_ascii_lowercase() || c == '_'))
                .unwrap_or(inner.len());
            let name = &inner[..length];
            if name.is_empty() || !(name.contains('_') || name == "skill") {
                return None;
            }
            if !matches!(inner.as_bytes().get(length), Some(b'>' | b' ' | b'\n')) {
                return None;
            }
            let close = rest.find(&format!("</{name}>"))?;
            names.push(name.to_string());
            rest = rest[close + name.len() + 3..].trim_start_matches(AgentText::is_whitespace);
        }
        (!names.is_empty()).then_some(names)
    }

    /// `[{"question": …, "answer": …}]` between the tags, as the answers.
    fn answers(text: &str) -> Option<String> {
        let open = text.find('[')?;
        let close = text.rfind(']').filter(|&close| close > open)?;
        let items = Json::parse(&text[open..=close]).ok()?.into_array()?;
        let answers: Vec<&str> = items
            .iter()
            .filter_map(|item| item.get("answer").string())
            .map(|answer| answer.trim_matches(AgentText::is_space_or_newline))
            .filter(|answer| !answer.is_empty())
            .collect();
        (!answers.is_empty()).then(|| answers.join("\n"))
    }

    /// `<image name=[Image #1] path="…"></image>` → `[Image #1]`.
    fn replacing_image_tags(text: &str) -> String {
        if !text.contains("<image") {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(open) = rest.find("<image") {
            let tail_start = open + 6;
            if !matches!(rest.as_bytes().get(tail_start), Some(b' ' | b'>' | b'/')) {
                out.push_str(&rest[..tail_start]);
                rest = &rest[tail_start..];
                continue;
            }
            out.push_str(&rest[..open]);
            let end = ["</image>", "/>", ">"].iter().find_map(|mark| {
                rest[tail_start..]
                    .find(mark)
                    .map(|at| tail_start + at + mark.len())
            });
            let Some(end) = end else {
                rest = "";
                break;
            };
            let tag = &rest[open..end];
            if let Some(name) = tag.find("name=") {
                let value = &tag[name + 5..];
                if value.starts_with('[') {
                    if let Some(closing) = value.find(']') {
                        out.push_str(&value[..=closing]);
                    }
                } else if let Some(quoted) = value.strip_prefix('"')
                    && let Some(closing) = quoted.find('"')
                {
                    out.push_str(&quoted[..closing]);
                }
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        out
    }
}

/// A line break: `\n` to `\r`, NEL, LS or PS.
fn is_newline(c: char) -> bool {
    matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}
