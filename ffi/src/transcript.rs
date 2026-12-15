//! The transcript family for the apps: a session log's conversation as
//! records, the scanner that reads it, and what the screens do with it
//! (folding, Find, Markdown, long tool output, the head of a file).
//!
//! Rows and matches name entries by their index, so what crosses back to
//! the apps is small: they keep the entries they already hold.

use std::sync::{Arc, Mutex, MutexGuard};

use indexmap::{IndexMap, IndexSet};
use muxview_core::{
    GrokTurnEnds, GrokTurnEndsEnd, Json, MarkdownBlock, MarkdownBlockMarker, MarkdownDocument,
    MarkdownInline, SessionTranscript, SessionTranscriptAgent, SessionTranscriptBackgroundTask,
    SessionTranscriptBackgroundTaskKind, SessionTranscriptEntry, SessionTranscriptEntryKind,
    SessionTranscriptEntryReply, SessionTranscriptRun, SessionTranscriptScanner, TextHead,
    ToolOutput, ToolOutputSpan, TranscriptFold, TranscriptFoldRow, TranscriptSearch,
    TranscriptSearchMatch, TranscriptSearchPlace,
};

// region The conversation

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum FfiTranscriptAgent {
    ClaudeCode,
    Codex,
    Grok,
    Antigravity,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct FfiTranscriptRun {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission_mode: Option<String>,
    pub prompt_at_millis: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum FfiBackgroundTaskKind {
    Shell,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct FfiBackgroundTask {
    pub id: String,
    pub kind: FfiBackgroundTaskKind,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct FfiEntryReply {
    pub at_millis: Option<i64>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum FfiEntryKind {
    User,
    Assistant,
    Thinking,
    Tool { name: String },
    ToolResult { failed: bool },
    Note,
    Compacted { automatic: bool },
    Turn { at_millis: Option<i64> },
}

/// An entry with every field, `reply`, `mark` and `call` included (the
/// core's equality leaves those out; this one doesn't).
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct FfiEntry {
    pub kind: FfiEntryKind,
    pub text: String,
    pub reply: Option<FfiEntryReply>,
    pub mark: Option<String>,
    pub call: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTranscript {
    pub agent: FfiTranscriptAgent,
    pub title: Option<String>,
    pub entries: Vec<FfiEntry>,
    pub run: FfiTranscriptRun,
    pub queued: Vec<String>,
    pub taken_back_messages: i32,
    pub background: Vec<FfiBackgroundTask>,
    pub open_calls: Vec<String>,
}

impl From<SessionTranscriptAgent> for FfiTranscriptAgent {
    fn from(agent: SessionTranscriptAgent) -> Self {
        match agent {
            SessionTranscriptAgent::ClaudeCode => FfiTranscriptAgent::ClaudeCode,
            SessionTranscriptAgent::Codex => FfiTranscriptAgent::Codex,
            SessionTranscriptAgent::Grok => FfiTranscriptAgent::Grok,
            SessionTranscriptAgent::Antigravity => FfiTranscriptAgent::Antigravity,
        }
    }
}

impl From<FfiTranscriptAgent> for SessionTranscriptAgent {
    fn from(agent: FfiTranscriptAgent) -> Self {
        match agent {
            FfiTranscriptAgent::ClaudeCode => SessionTranscriptAgent::ClaudeCode,
            FfiTranscriptAgent::Codex => SessionTranscriptAgent::Codex,
            FfiTranscriptAgent::Grok => SessionTranscriptAgent::Grok,
            FfiTranscriptAgent::Antigravity => SessionTranscriptAgent::Antigravity,
        }
    }
}

impl From<&SessionTranscriptRun> for FfiTranscriptRun {
    fn from(run: &SessionTranscriptRun) -> Self {
        FfiTranscriptRun {
            model: run.model.clone(),
            effort: run.effort.clone(),
            permission_mode: run.permission_mode.clone(),
            prompt_at_millis: run.prompt_at_millis,
        }
    }
}

impl From<FfiTranscriptRun> for SessionTranscriptRun {
    fn from(run: FfiTranscriptRun) -> Self {
        SessionTranscriptRun {
            model: run.model,
            effort: run.effort,
            permission_mode: run.permission_mode,
            prompt_at_millis: run.prompt_at_millis,
        }
    }
}

impl From<&SessionTranscriptBackgroundTask> for FfiBackgroundTask {
    fn from(task: &SessionTranscriptBackgroundTask) -> Self {
        FfiBackgroundTask {
            id: task.id.clone(),
            kind: match task.kind {
                SessionTranscriptBackgroundTaskKind::Shell => FfiBackgroundTaskKind::Shell,
                SessionTranscriptBackgroundTaskKind::Agent => FfiBackgroundTaskKind::Agent,
            },
            title: task.title.clone(),
        }
    }
}

impl From<FfiBackgroundTask> for SessionTranscriptBackgroundTask {
    fn from(task: FfiBackgroundTask) -> Self {
        SessionTranscriptBackgroundTask {
            id: task.id,
            kind: match task.kind {
                FfiBackgroundTaskKind::Shell => SessionTranscriptBackgroundTaskKind::Shell,
                FfiBackgroundTaskKind::Agent => SessionTranscriptBackgroundTaskKind::Agent,
            },
            title: task.title,
        }
    }
}

impl From<&SessionTranscriptEntryKind> for FfiEntryKind {
    fn from(kind: &SessionTranscriptEntryKind) -> Self {
        match kind {
            SessionTranscriptEntryKind::User => FfiEntryKind::User,
            SessionTranscriptEntryKind::Assistant => FfiEntryKind::Assistant,
            SessionTranscriptEntryKind::Thinking => FfiEntryKind::Thinking,
            SessionTranscriptEntryKind::Tool { name } => FfiEntryKind::Tool { name: name.clone() },
            SessionTranscriptEntryKind::ToolResult { failed } => {
                FfiEntryKind::ToolResult { failed: *failed }
            }
            SessionTranscriptEntryKind::Note => FfiEntryKind::Note,
            SessionTranscriptEntryKind::Compacted { automatic } => FfiEntryKind::Compacted {
                automatic: *automatic,
            },
            SessionTranscriptEntryKind::Turn { at_millis } => FfiEntryKind::Turn {
                at_millis: *at_millis,
            },
        }
    }
}

impl From<FfiEntryKind> for SessionTranscriptEntryKind {
    fn from(kind: FfiEntryKind) -> Self {
        match kind {
            FfiEntryKind::User => SessionTranscriptEntryKind::User,
            FfiEntryKind::Assistant => SessionTranscriptEntryKind::Assistant,
            FfiEntryKind::Thinking => SessionTranscriptEntryKind::Thinking,
            FfiEntryKind::Tool { name } => SessionTranscriptEntryKind::Tool { name },
            FfiEntryKind::ToolResult { failed } => {
                SessionTranscriptEntryKind::ToolResult { failed }
            }
            FfiEntryKind::Note => SessionTranscriptEntryKind::Note,
            FfiEntryKind::Compacted { automatic } => {
                SessionTranscriptEntryKind::Compacted { automatic }
            }
            FfiEntryKind::Turn { at_millis } => SessionTranscriptEntryKind::Turn { at_millis },
        }
    }
}

impl From<&SessionTranscriptEntry> for FfiEntry {
    fn from(entry: &SessionTranscriptEntry) -> Self {
        FfiEntry {
            kind: FfiEntryKind::from(&entry.kind),
            text: entry.text.clone(),
            reply: entry.reply.as_ref().map(|reply| FfiEntryReply {
                at_millis: reply.at_millis,
                model: reply.model.clone(),
            }),
            mark: entry.mark.clone(),
            call: entry.call.clone(),
        }
    }
}

impl From<FfiEntry> for SessionTranscriptEntry {
    fn from(entry: FfiEntry) -> Self {
        SessionTranscriptEntry {
            kind: entry.kind.into(),
            text: entry.text,
            reply: entry.reply.map(|reply| SessionTranscriptEntryReply {
                at_millis: reply.at_millis,
                model: reply.model,
            }),
            mark: entry.mark,
            call: entry.call,
        }
    }
}

impl From<&SessionTranscript> for FfiTranscript {
    fn from(transcript: &SessionTranscript) -> Self {
        FfiTranscript {
            agent: transcript.agent.into(),
            title: transcript.title.clone(),
            entries: transcript.entries.iter().map(FfiEntry::from).collect(),
            run: FfiTranscriptRun::from(&transcript.run),
            queued: transcript.queued.clone(),
            taken_back_messages: transcript.taken_back_messages,
            background: transcript
                .background
                .iter()
                .map(FfiBackgroundTask::from)
                .collect(),
            open_calls: transcript.open_calls.iter().cloned().collect(),
        }
    }
}

impl From<FfiTranscript> for SessionTranscript {
    fn from(transcript: FfiTranscript) -> Self {
        SessionTranscript {
            agent: transcript.agent.into(),
            title: transcript.title,
            entries: entries(transcript.entries),
            run: transcript.run.into(),
            queued: transcript.queued,
            taken_back_messages: transcript.taken_back_messages,
            background: transcript.background.into_iter().map(Into::into).collect(),
            open_calls: transcript.open_calls.into_iter().collect(),
        }
    }
}

pub(crate) fn entries(entries: Vec<FfiEntry>) -> Vec<SessionTranscriptEntry> {
    entries.into_iter().map(Into::into).collect()
}

/// How Grok Build's turns ended, read from its updates file.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiGrokTurnEnd {
    pub text: String,
    pub at_millis: Option<i64>,
    pub failed: bool,
}

/// The ends of the turns that answered one prompt, in the order they ended.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiGrokPromptEnds {
    pub prompt: i32,
    pub ends: Vec<FfiGrokTurnEnd>,
}

pub(crate) fn grok_turn_ends(prompts: Vec<FfiGrokPromptEnds>) -> GrokTurnEnds {
    let mut by_prompt = IndexMap::new();
    for prompt in prompts {
        let ends = prompt
            .ends
            .into_iter()
            .map(|end| GrokTurnEndsEnd {
                text: end.text,
                at_millis: end.at_millis,
                failed: end.failed,
            })
            .collect();
        by_prompt.insert(prompt.prompt, ends);
    }
    GrokTurnEnds { by_prompt }
}

// endregion

// region The scanner

/// Feeds on a log's bytes as they come, a chunk at a time (a chunk may end
/// inside a line or a character), and keeps the conversation found in them.
/// Calls take turns.
#[derive(uniffi::Object)]
pub struct FfiTranscriptScanner {
    scanner: Mutex<SessionTranscriptScanner>,
}

impl FfiTranscriptScanner {
    fn scanner(&self) -> MutexGuard<'_, SessionTranscriptScanner> {
        self.scanner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[uniffi::export]
impl FfiTranscriptScanner {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(FfiTranscriptScanner {
            scanner: Mutex::new(SessionTranscriptScanner::new()),
        })
    }

    pub fn feed(&self, chunk: Vec<u8>) {
        let length = chunk.len() as i32;
        self.scanner().feed(&chunk, 0, length);
    }

    /// The conversation once the log has been read to its end; null when it
    /// holds none. `turn_ends`: how Grok Build's turns ended.
    pub fn finish(
        &self,
        turn_ends: Option<Vec<FfiGrokPromptEnds>>,
        from_inside: bool,
    ) -> Option<FfiTranscript> {
        let ends = turn_ends.map(grok_turn_ends);
        self.scanner()
            .finish(ends.as_ref(), from_inside)
            .map(|transcript| FfiTranscript::from(&transcript))
    }

    /// What `finish` would give now, while a half-written last line waits.
    pub fn snapshot(
        &self,
        turn_ends: Option<Vec<FfiGrokPromptEnds>>,
        from_inside: bool,
    ) -> Option<FfiTranscript> {
        let ends = turn_ends.map(grok_turn_ends);
        self.scanner()
            .snapshot(ends.as_ref(), from_inside)
            .map(|transcript| FfiTranscript::from(&transcript))
    }

    /// An independent scanner in exactly the same state, for the iOS
    /// app, whose scanner is a value that is copied on write.
    pub fn duplicate(&self) -> Arc<Self> {
        Arc::new(FfiTranscriptScanner {
            scanner: Mutex::new(self.scanner().clone()),
        })
    }

    /// An independent scanner in the same state, for the Android app's
    /// `copy()`: that one leaves out whether the Codex turn under way began
    /// with the person's message.
    pub fn copy(&self) -> Arc<Self> {
        Arc::new(FfiTranscriptScanner {
            scanner: Mutex::new(self.scanner().copy()),
        })
    }

    pub fn has_conversation(&self) -> bool {
        self.scanner().has_conversation()
    }

    pub fn title(&self) -> Option<String> {
        self.scanner().title.clone()
    }

    pub fn agent(&self) -> Option<FfiTranscriptAgent> {
        self.scanner().agent.map(Into::into)
    }

    pub fn run(&self) -> FfiTranscriptRun {
        FfiTranscriptRun::from(&self.scanner().run)
    }

    /// The conversation's entries so far.
    pub fn entries(&self) -> Vec<FfiEntry> {
        self.scanner()
            .entries()
            .iter()
            .map(FfiEntry::from)
            .collect()
    }
}

/// The conversation in a whole log's text; null when it holds none.
#[uniffi::export]
pub fn transcript_parse(text: String) -> Option<FfiTranscript> {
    SessionTranscript::parse(&text).map(|transcript| FfiTranscript::from(&transcript))
}

/// Whether a file of this name may hold a session log.
#[uniffi::export]
pub fn transcript_may_contain(name: String) -> bool {
    SessionTranscript::may_contain(&name)
}

/// Each call in a run on a line of its own ("Ran  git status").
#[uniffi::export]
pub fn transcript_step_headings(run: Vec<FfiEntry>) -> Vec<String> {
    SessionTranscript::step_headings(&entries(run))
}

/// The text on one line, as the screens head a call with it.
#[uniffi::export]
pub fn transcript_one_line(text: String) -> String {
    SessionTranscriptScanner::one_line(&text)
}

/// A turn's length as Claude Code writes it ("1m 2s").
#[uniffi::export]
pub fn transcript_duration(ms: f64) -> String {
    SessionTranscriptScanner::duration(ms)
}

/// The text of the first `<tag>…</tag>` in `text`.
#[uniffi::export]
pub fn transcript_element(tag: String, text: String) -> Option<String> {
    SessionTranscriptScanner::element(&tag, &text)
}

/// The text of every `<tag>…</tag>` wrapped around `text`, unwrapped.
#[uniffi::export]
pub fn transcript_unwrapping(tag: String, text: String) -> String {
    SessionTranscriptScanner::unwrapping(&tag, &text)
}

/// `text` cut to `limit` UTF-16 units, as the scanner cuts what it keeps.
#[uniffi::export]
pub fn transcript_clipped(text: String, limit: i32) -> String {
    SessionTranscriptScanner::clipped(&text, limit)
}

/// The commands a Codex script runs, one per line.
#[uniffi::export]
pub fn transcript_codex_script_commands(code: String) -> Option<String> {
    SessionTranscriptScanner::codex_script_commands(&code)
}

/// A tool call's input (JSON text) as the line that heads it.
#[uniffi::export]
pub fn transcript_input_summary(input_json: Option<String>) -> String {
    let input = input_json.and_then(|json| Json::parse(&json).ok());
    SessionTranscriptScanner::input_summary(input.as_ref())
}

/// What a command typed in the session printed, as the note shows it.
#[uniffi::export]
pub fn transcript_note_text(raw: String) -> String {
    SessionTranscriptScanner::note_text(&raw)
}

/// A tool result's content (JSON text) as text.
#[uniffi::export]
pub fn transcript_result_text(content_json: Option<String>) -> String {
    let content = content_json.and_then(|json| Json::parse(&json).ok());
    SessionTranscriptScanner::result_text(content.as_ref())
}

/// What the scanner keeps at most, in UTF-16 units, and the names it gives.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTranscriptConstants {
    pub message_limit: i32,
    pub tool_input_limit: i32,
    pub tool_result_limit: i32,
    pub unfiltered_line_limit: i32,
    pub shown_attachment_types: Vec<String>,
    pub web_fetch_agent: String,
    pub web_fetch_name: String,
}

#[uniffi::export]
pub fn transcript_constants() -> FfiTranscriptConstants {
    FfiTranscriptConstants {
        message_limit: SessionTranscriptScanner::MESSAGE_LIMIT,
        tool_input_limit: SessionTranscriptScanner::TOOL_INPUT_LIMIT,
        tool_result_limit: SessionTranscriptScanner::TOOL_RESULT_LIMIT,
        unfiltered_line_limit: SessionTranscriptScanner::UNFILTERED_LINE_LIMIT,
        shown_attachment_types: SessionTranscriptScanner::SHOWN_ATTACHMENT_TYPES
            .iter()
            .map(|name| name.to_string())
            .collect(),
        web_fetch_agent: SessionTranscriptScanner::WEB_FETCH_AGENT.to_string(),
        web_fetch_name: SessionTranscriptScanner::WEB_FETCH_NAME.to_string(),
    }
}

// endregion

// region Folding

/// A row of the conversation as the session screen shows it. Rows name
/// entries by index: `Tools` is the run of `count` entries from `start`, and
/// a compaction's summary is its entry's text.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum FfiFoldRow {
    Message {
        index: i32,
    },
    Tools {
        start: i32,
        count: i32,
        expanded: bool,
    },
    Compaction {
        index: i32,
        automatic: bool,
        expanded: bool,
    },
    Summary {
        index: i32,
        text: String,
    },
    OutputHead {
        index: i32,
        lines: i32,
        failed: bool,
        open: bool,
    },
    Output {
        index: i32,
        part: FfiSpan,
        folded: bool,
        last: bool,
    },
}

impl From<&TranscriptFoldRow> for FfiFoldRow {
    fn from(row: &TranscriptFoldRow) -> Self {
        match row {
            TranscriptFoldRow::Message { index, .. } => FfiFoldRow::Message { index: *index },
            TranscriptFoldRow::Tools {
                start,
                entries,
                expanded,
            } => FfiFoldRow::Tools {
                start: *start,
                count: entries.len() as i32,
                expanded: *expanded,
            },
            TranscriptFoldRow::Compaction {
                index,
                automatic,
                expanded,
                ..
            } => FfiFoldRow::Compaction {
                index: *index,
                automatic: *automatic,
                expanded: *expanded,
            },
            TranscriptFoldRow::Summary { index, text } => FfiFoldRow::Summary {
                index: *index,
                text: text.clone(),
            },
            TranscriptFoldRow::OutputHead {
                index,
                lines,
                failed,
                open,
            } => FfiFoldRow::OutputHead {
                index: *index,
                lines: *lines,
                failed: *failed,
                open: *open,
            },
            TranscriptFoldRow::Output(output) => FfiFoldRow::Output {
                index: output.index,
                part: FfiSpan::from(&output.part),
                folded: output.folded,
                last: output.last,
            },
        }
    }
}

/// The rows the session screen shows for `entries`: runs of tool calls
/// folded unless their start is in `expanded`, long outputs open in full
/// when their index is in `open_outputs`.
#[uniffi::export]
pub fn fold_rows(
    entries: Vec<FfiEntry>,
    expanded: Vec<i32>,
    open_outputs: Vec<i32>,
) -> Vec<FfiFoldRow> {
    let entries = self::entries(entries);
    let expanded: IndexSet<i32> = expanded.into_iter().collect();
    let open_outputs: IndexSet<i32> = open_outputs.into_iter().collect();
    TranscriptFold::rows(&entries, &expanded, &open_outputs)
        .iter()
        .map(FfiFoldRow::from)
        .collect()
}

/// A folded run's line, in the agent's own words ("Read 3 files").
#[uniffi::export]
pub fn fold_summary(run: Vec<FfiEntry>, agent: FfiTranscriptAgent, running: bool) -> String {
    TranscriptFold::summary(&entries(run), agent.into(), running)
}

/// Where the run of tool calls under way starts in `entries`, if one is.
#[uniffi::export]
pub fn fold_run_under_way(
    entries: Vec<FfiEntry>,
    open_calls: Vec<String>,
    working: bool,
) -> Option<i32> {
    let open_calls: IndexSet<String> = open_calls.into_iter().collect();
    TranscriptFold::run_under_way(&self::entries(entries), &open_calls, working)
}

/// How many of a run's results failed.
#[uniffi::export]
pub fn fold_failed_count(run: Vec<FfiEntry>) -> i32 {
    TranscriptFold::failed_count(&entries(run))
}

// endregion

// region Find

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum FfiSearchPlace {
    Title,
    Entry { index: i32 },
    Outgoing { index: i32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct FfiSearchMatch {
    pub place: FfiSearchPlace,
    pub occurrence: i32,
}

/// A stretch of text in UTF-16 units: `start` up to (not including) `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Record)]
pub struct FfiRange {
    pub start: i32,
    pub end: i32,
}

impl From<&TranscriptSearchPlace> for FfiSearchPlace {
    fn from(place: &TranscriptSearchPlace) -> Self {
        match place {
            TranscriptSearchPlace::Title => FfiSearchPlace::Title,
            TranscriptSearchPlace::Entry { index } => FfiSearchPlace::Entry { index: *index },
            TranscriptSearchPlace::Outgoing { index } => FfiSearchPlace::Outgoing { index: *index },
        }
    }
}

impl From<FfiSearchPlace> for TranscriptSearchPlace {
    fn from(place: FfiSearchPlace) -> Self {
        match place {
            FfiSearchPlace::Title => TranscriptSearchPlace::Title,
            FfiSearchPlace::Entry { index } => TranscriptSearchPlace::Entry { index },
            FfiSearchPlace::Outgoing { index } => TranscriptSearchPlace::Outgoing { index },
        }
    }
}

/// Every place `query` is found, in reading order: the title, each entry's
/// text as Find reads it (`search_text`), and the messages on their way
/// (`outgoing`).
#[uniffi::export]
pub fn search_matches(
    query: String,
    title: Option<String>,
    entries: Vec<FfiEntry>,
    outgoing: Vec<String>,
) -> Vec<FfiSearchMatch> {
    TranscriptSearch::matches_in(&query, title.as_deref(), &self::entries(entries), &outgoing)
        .iter()
        .map(|found| FfiSearchMatch {
            place: FfiSearchPlace::from(&found.place),
            occurrence: found.occurrence,
        })
        .collect()
}

/// An entry's text as Find reads it: a call's tool name, then its input.
#[uniffi::export]
pub fn search_text(entry: FfiEntry) -> String {
    TranscriptSearch::text(&entry.into())
}

/// Where `needle` is found in `text`, as Find finds it.
#[uniffi::export]
pub fn search_ranges(needle: String, text: String) -> Vec<FfiRange> {
    TranscriptSearch::ranges(&needle, &text)
        .into_iter()
        .map(|range| FfiRange {
            start: range.start,
            end: range.end,
        })
        .collect()
}

#[uniffi::export]
pub fn search_count(needle: String, text: String) -> i32 {
    TranscriptSearch::count(&needle, &text)
}

/// The match Find starts at: the last one at or before `near`, else the
/// last of all.
#[uniffi::export]
pub fn search_start_index(
    matches: Vec<FfiSearchMatch>,
    near: Option<FfiSearchPlace>,
) -> Option<i32> {
    let matches: Vec<TranscriptSearchMatch> = matches
        .into_iter()
        .map(|found| TranscriptSearchMatch {
            place: found.place.into(),
            occurrence: found.occurrence,
        })
        .collect();
    let near = near.map(TranscriptSearchPlace::from);
    TranscriptSearch::start_index(&matches, near.as_ref())
}

/// The match after `current` (or before it), going round.
#[uniffi::export]
pub fn search_step(current: i32, delta: i32, count: i32) -> i32 {
    TranscriptSearch::step(current, delta, count)
}

// endregion

// region Markdown

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum FfiMarkdownMarker {
    Bullet,
    Ordered { number: String },
    Task { checked: bool, line: i32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum FfiMarkdownBlock {
    Heading {
        level: i32,
        text: String,
    },
    Paragraph {
        text: String,
    },
    ListItem {
        depth: i32,
        marker: FfiMarkdownMarker,
        text: String,
    },
    Code {
        language: Option<String>,
        text: String,
    },
    Quote {
        text: String,
    },
    Rule,
    Table {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct FfiInlineRun {
    pub text: String,
    pub strong: bool,
    pub emphasis: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
}

impl From<MarkdownBlock> for FfiMarkdownBlock {
    fn from(block: MarkdownBlock) -> Self {
        match block {
            MarkdownBlock::Heading(heading) => FfiMarkdownBlock::Heading {
                level: heading.level,
                text: heading.text,
            },
            MarkdownBlock::Paragraph { text } => FfiMarkdownBlock::Paragraph { text },
            MarkdownBlock::ListItem(item) => FfiMarkdownBlock::ListItem {
                depth: item.depth,
                marker: match item.marker {
                    MarkdownBlockMarker::Bullet => FfiMarkdownMarker::Bullet,
                    MarkdownBlockMarker::Ordered { number } => {
                        FfiMarkdownMarker::Ordered { number }
                    }
                    MarkdownBlockMarker::Task { checked, line } => {
                        FfiMarkdownMarker::Task { checked, line }
                    }
                },
                text: item.text,
            },
            MarkdownBlock::Code { language, text } => FfiMarkdownBlock::Code { language, text },
            MarkdownBlock::Quote { text } => FfiMarkdownBlock::Quote { text },
            MarkdownBlock::Rule => FfiMarkdownBlock::Rule,
            MarkdownBlock::Table { header, rows } => FfiMarkdownBlock::Table { header, rows },
        }
    }
}

/// A message's Markdown as the blocks the screens draw.
#[uniffi::export]
pub fn markdown_parse(source: String) -> Vec<FfiMarkdownBlock> {
    MarkdownDocument::parse(&source)
        .into_iter()
        .map(FfiMarkdownBlock::from)
        .collect()
}

/// A block's text as runs of one style each.
#[uniffi::export]
pub fn markdown_inline_runs(text: String) -> Vec<FfiInlineRun> {
    MarkdownInline::runs(&text)
        .into_iter()
        .map(|run| FfiInlineRun {
            text: run.text,
            strong: run.strong,
            emphasis: run.emphasis,
            code: run.code,
            strike: run.strike,
            link: run.link,
        })
        .collect()
}

/// Whether a link opens when tapped (web and mail links do).
#[uniffi::export]
pub fn markdown_is_openable(link: String) -> bool {
    MarkdownInline::is_openable(&link)
}

// endregion

// region Long tool output

/// Where a stretch of a tool's output starts and ends, in UTF-16 units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Record)]
pub struct FfiSpan {
    pub start: i32,
    pub end: i32,
}

impl From<&ToolOutputSpan> for FfiSpan {
    fn from(span: &ToolOutputSpan) -> Self {
        FfiSpan {
            start: span.start,
            end: span.end,
        }
    }
}

impl From<FfiSpan> for ToolOutputSpan {
    fn from(span: FfiSpan) -> Self {
        ToolOutputSpan {
            start: span.start,
            end: span.end,
        }
    }
}

/// Past `preview_length` UTF-16 units an output folds even in a few lines;
/// a row of an open output holds at most `part_lines` lines and
/// `part_length` units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiToolOutputConstants {
    pub preview_length: i32,
    pub part_lines: i32,
    pub part_length: i32,
}

#[uniffi::export]
pub fn tool_output_constants() -> FfiToolOutputConstants {
    FfiToolOutputConstants {
        preview_length: ToolOutput::PREVIEW_LENGTH,
        part_lines: ToolOutput::PART_LINES,
        part_length: ToolOutput::PART_LENGTH,
    }
}

/// How many lines a folded output shows.
#[uniffi::export]
pub fn tool_output_preview_lines(failed: bool) -> i32 {
    ToolOutput::preview_lines(failed)
}

#[uniffi::export]
pub fn tool_output_line_count(text: String) -> i32 {
    ToolOutput::line_count(&text)
}

/// Whether an output is long enough to fold.
#[uniffi::export]
pub fn tool_output_folds(text: String, failed: bool) -> bool {
    ToolOutput::folds(&text, failed)
}

/// What a folded output shows.
#[uniffi::export]
pub fn tool_output_preview(text: String, failed: bool) -> FfiSpan {
    FfiSpan::from(&ToolOutput::preview(&text, failed))
}

/// An open output, cut into stretches of whole lines.
#[uniffi::export]
pub fn tool_output_parts(text: String) -> Vec<FfiSpan> {
    ToolOutput::parts(&text).iter().map(FfiSpan::from).collect()
}

/// Which of a part's matches the output's `occurrence` is, when it falls in
/// that part; `starts` are where each match starts.
#[uniffi::export]
pub fn tool_output_occurrence_in(part: FfiSpan, starts: Vec<i32>, occurrence: i32) -> Option<i32> {
    ToolOutput::occurrence_in(&part.into(), &starts, occurrence)
}

// endregion

// region The head of a file

/// The longest start of `data` that ends at a line, or at least at a whole
/// UTF-8 character.
#[uniffi::export]
pub fn text_head_cut_at_boundary(data: Vec<u8>) -> Vec<u8> {
    TextHead::cut_at_boundary(&data)
}

// endregion
