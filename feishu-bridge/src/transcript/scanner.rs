//! `SessionTranscriptScanner`'s Claude Code half: feeds on file chunks and
//! keeps the conversation found in them.

use std::collections::{HashMap, HashSet, VecDeque};
use std::mem;
use std::time::SystemTime;

use serde_json::Value;

use super::screen::{
    SHOWN_RESULT_TOOLS, ShownCall, WEB_FETCH_NAME, advisor_result, attachment_mark,
    attachment_note, duration, is_web_fetch, model_name, shown_result, stop_hook_note, tool_input,
    turn_verb, web_fetch_result,
};
use super::text::{
    Object, TaskNotice, clip, clipped, compact_summary, element, is_true, note_text, objects,
    parse_time, removing_spans, result_text, span, string, task_notification, trim, unwrapping,
};
use super::{
    BackgroundKind, BackgroundTask, Entry, EntryKind, LINE_LIMIT, MESSAGE_LIMIT, NOTE_LIMIT, Run,
    TITLE_LIMIT, TOOL_RESULT_LIMIT, Transcript, UNFILTERED_LINE_LIMIT, rules,
};

/// What every marker starts with.
const MARKER_PREFIX: &[u8] = br#""type":""#;

/// A longer line is parsed only when one of these types follows a
/// `"type":"`. The list is the apps' (Codex's types included), so the same
/// long lines are read on all three.
const MARKER_TYPES: [&[u8]; 7] = [
    b"user\"",
    b"assistant\"",
    b"response_item\"",
    b"message\"",
    b"queued_command\"",
    b"queue-operation\"",
    b"compacted\"",
];

/// A compaction waiting for its summary, and for the command that asked
/// for it, which Claude Code writes after the break.
#[derive(Clone, Debug)]
struct Compaction {
    automatic: bool,
    summary: String,
}

/// Feeds on chunks of a Claude Code session log and keeps the conversation
/// found in them, not the lines. A chunk may end anywhere, inside a line or
/// inside a UTF-8 character.
#[derive(Clone, Debug, Default)]
pub struct Scanner {
    /// The main conversation's entries.
    entries: Vec<Entry>,
    /// Subagent turns. In a main session they are noise between the turns;
    /// a subagent's own log holds nothing else, so there they are the
    /// conversation.
    side_entries: Vec<Entry>,
    saw_message: bool,
    saw_side_message: bool,
    on_sidechain: bool,
    /// A line only Claude Code writes was seen.
    claude: bool,
    title: Option<String>,
    run: Run,
    /// Claude Code's queue of messages sent while it works.
    queued: VecDeque<String>,
    /// The time on the line being read.
    line_at: Option<SystemTime>,
    /// The start of a line whose end has not arrived yet.
    pending: Vec<u8>,
    /// The line under way is past `LINE_LIMIT`; its bytes are dropped up
    /// to its end.
    dropping_line: bool,
    compaction: Option<Compaction>,
    /// Where each typed message began in `entries`, by the line it follows
    /// (`parentUuid`, "" for none), with its own `uuid`. Claude Code takes
    /// a message back when it is stopped before it answers (into its input
    /// box), and on a rewind; the next message then follows the same line,
    /// and what the taken-back message started is no longer the
    /// conversation.
    prompt_starts: HashMap<String, (String, usize)>,
    /// The person's messages dropped that way so far.
    taken_back_messages: usize,
    /// Background work not reported back yet.
    background: Vec<BackgroundTask>,
    /// What each background call said it does, by call id, until it starts.
    background_titles: HashMap<String, String>,
    /// Calls whose result Claude Code shows from what they were given (an
    /// edit's diff, a written file), by call id, until the result comes.
    shown_calls: HashMap<String, ShownCall>,
    /// Calls to Claude Code's web-fetch agent, by call id, until the result
    /// comes: it shows as a fetch ("Received 5.5KB").
    web_fetches: HashSet<String>,
    /// The advisor's model as Claude Code names it ("Fable 5.2"), from its
    /// latest word on the tool (an `advisor_tool` attachment).
    advisor_model: Option<String>,
}

impl Scanner {
    /// Reads the lines `chunk` completes. What follows the last line end is
    /// kept until the rest of its line arrives.
    pub fn feed(&mut self, chunk: &[u8]) {
        let mut start = 0;
        while let Some(offset) = chunk[start..].iter().position(|&b| b == b'\n') {
            let newline = start + offset;
            if self.dropping_line {
                self.dropping_line = false;
            } else if self.pending.is_empty() {
                self.consume(&chunk[start..newline]);
            } else {
                let mut line = mem::take(&mut self.pending);
                line.extend_from_slice(&chunk[start..newline]);
                self.consume(&line);
                self.pending = line;
            }
            self.clear_pending();
            start = newline + 1;
        }
        if start >= chunk.len() || self.dropping_line {
            return;
        }
        self.pending.extend_from_slice(&chunk[start..]);
        if self.pending.len() > LINE_LIMIT {
            self.pending = Vec::new();
            self.dropping_line = true;
        }
    }

    /// The conversation in the lines read so far, as [`Scanner::finish`]
    /// would give it, except that a last line without its line end is left
    /// for a later [`Scanner::feed`]: a log being written is read whole
    /// lines at a time. The scanner is left as it was.
    pub fn snapshot(&self) -> Option<Transcript> {
        if !self.claude || !self.has_conversation() {
            return None;
        }
        let entries = if self.saw_message {
            let mut entries = Vec::with_capacity(self.entries.len() + 1);
            entries.extend_from_slice(&self.entries);
            // The break a compaction left, as `add_compaction` would add it.
            if let Some(compaction) = &self.compaction {
                entries.push(Entry::new(
                    EntryKind::Compacted {
                        automatic: compaction.automatic,
                    },
                    compaction.summary.clone(),
                ));
            }
            entries
        } else {
            self.side_entries.clone()
        };
        Some(Transcript {
            title: self.title.clone(),
            entries,
            run: self.run.clone(),
            queued: self.queued.iter().cloned().collect(),
            taken_back_messages: self.taken_back_messages,
            background: self.background.clone(),
        })
    }

    /// Ends the reading: what is left without a line end counts as the last
    /// line (Swift's `finish()`). `None` when the log holds no Claude Code
    /// conversation.
    pub fn finish(mut self) -> Option<Transcript> {
        let pending = mem::take(&mut self.pending);
        if !pending.is_empty() && !self.dropping_line {
            self.consume(&pending);
        }
        self.add_compaction();
        if !self.claude || !self.has_conversation() {
            return None;
        }
        Some(Transcript {
            title: self.title,
            entries: if self.saw_message {
                self.entries
            } else {
                self.side_entries
            },
            run: self.run,
            queued: self.queued.into(),
            taken_back_messages: self.taken_back_messages,
            background: self.background,
        })
    }

    /// True once a user or assistant message has been seen.
    fn has_conversation(&self) -> bool {
        self.saw_message || self.saw_side_message
    }

    fn clear_pending(&mut self) {
        // A long line's buffer is not kept for the short ones that follow.
        if self.pending.capacity() > 64 * 1024 {
            self.pending = Vec::new();
        } else {
            self.pending.clear();
        }
    }

    // MARK: - Lines

    fn consume(&mut self, line: &[u8]) {
        if line.len() <= 1 {
            return;
        }
        if line.len() > UNFILTERED_LINE_LIMIT && !has_marker(line) {
            return;
        }
        let line = line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line);
        let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let Some(kind) = string(&object, "type") else {
            return;
        };
        self.line_at = string(&object, "timestamp").and_then(parse_time);

        match kind {
            "user" | "assistant" => {
                if let Some(Value::Object(message)) = object.get("message") {
                    self.claude_message(&object, message, kind == "user");
                }
            }
            "system" => self.claude_system(&object),
            "attachment" => {
                let Some(Value::Object(attachment)) = object.get("attachment") else {
                    return;
                };
                if string(attachment, "type") == Some("queued_command") {
                    // A message sent while Claude Code worked, read in the middle of its turn.
                    self.claude_queued_command(&object, attachment);
                } else if string(attachment, "type") == Some("advisor_tool") {
                    // The advisor came or went, or changed model.
                    if !is_true(&object, "isSidechain") {
                        self.advisor_model = string(attachment, "model")
                            .filter(|_| is_true(attachment, "available"))
                            .map(model_name);
                    }
                } else if !is_true(&object, "isSidechain")
                    && let Some(note) = attachment_note(attachment)
                {
                    // What Claude Code prints for the files, skills and hooks it read in.
                    self.claude = true;
                    let mark = attachment_mark(attachment);
                    self.add(EntryKind::Note { mark: Some(mark) }, clip(note, NOTE_LIMIT));
                }
            }
            "queue-operation" => self.claude_queue(&object),
            "ai-title" => {
                if let Some(text) = string(&object, "aiTitle")
                    && !text.is_empty()
                {
                    self.title = Some(text.to_owned());
                }
            }
            "summary" => {
                if self.title.is_none()
                    && let Some(text) = string(&object, "summary")
                    && !text.is_empty()
                {
                    self.title = Some(text.to_owned());
                }
            }
            "permission-mode" => {
                if let Some(mode) = string(&object, "permissionMode")
                    && !mode.is_empty()
                {
                    self.run.permission_mode = Some(mode.to_owned());
                }
            }
            // Codex's lines (`response_item`, `event_msg`, `turn_context`,
            // `compacted`…) are the apps' other half, not read here.
            _ => {}
        }
    }

    /// Adds an entry after the break a compaction left, if one is waiting.
    fn add(&mut self, kind: EntryKind, text: String) {
        self.add_compaction();
        self.push_entry(Entry::new(kind, text));
    }

    /// The same for a call or its result, with the call's id.
    fn add_call(&mut self, kind: EntryKind, text: String, call: Option<&str>) {
        self.add_compaction();
        self.push_entry(Entry {
            call: call.map(str::to_owned),
            ..Entry::new(kind, text)
        });
    }

    /// Adds an entry where it goes: the main conversation, or a subagent's.
    fn push_entry(&mut self, entry: Entry) {
        let is_message = matches!(entry.kind, EntryKind::User | EntryKind::Assistant);
        if self.on_sidechain {
            // Once the main conversation has begun these are never shown.
            if self.saw_message {
                return;
            }
            self.side_entries.push(entry);
            if is_message {
                self.saw_side_message = true;
            }
        } else {
            self.entries.push(entry);
            if is_message && !self.saw_message {
                self.saw_message = true;
                self.side_entries = Vec::new();
            }
        }
    }

    /// The break a compaction left, once what follows it is known.
    fn add_compaction(&mut self) {
        let Some(compaction) = self.compaction.take() else {
            return;
        };
        let side = mem::replace(&mut self.on_sidechain, false);
        self.push_entry(Entry::new(
            EntryKind::Compacted {
                automatic: compaction.automatic,
            },
            compaction.summary,
        ));
        self.on_sidechain = side;
    }

    // MARK: - Claude Code

    /// Lines Claude Code writes about the session itself: a compaction, the
    /// commands typed into it, its notices (`informational`), the recap it
    /// writes while the person is away (`away_summary`), how long each turn
    /// took and stop hooks that had something to say.
    fn claude_system(&mut self, line: &Object) {
        if is_true(line, "isSidechain") {
            return;
        }
        match string(line, "subtype") {
            Some("turn_duration") => {
                // "✻ Cogitated for 1m 2s · done 6:05 PM", its verb picked by the line's id.
                let Some(ms) = line.get("durationMs").and_then(Value::as_f64) else {
                    return;
                };
                self.claude = true;
                let verb = turn_verb(string(line, "uuid").unwrap_or(""));
                self.add(
                    EntryKind::Turn { at: self.line_at },
                    format!("{verb} for {}", duration(ms)),
                );
            }
            Some("stop_hook_summary") => {
                let Some(note) = stop_hook_note(line) else {
                    return;
                };
                self.claude = true;
                self.add(EntryKind::Note { mark: Some("●") }, clip(note, NOTE_LIMIT));
            }
            Some("compact_boundary") => {
                self.add_compaction();
                let trigger = line
                    .get("compactMetadata")
                    .and_then(Value::as_object)
                    .and_then(|m| string(m, "trigger"));
                self.compaction = Some(Compaction {
                    automatic: trigger == Some("auto"),
                    summary: String::new(),
                });
            }
            Some("local_command") => {
                // A command handled by Claude Code itself (/fast, /restart) or what it printed.
                let Some(text) = string(line, "content") else {
                    return;
                };
                self.claude = true;
                self.add_message(true, text, None, None);
            }
            Some(kind @ ("informational" | "away_summary")) => {
                // "Goal still active · the API was unavailable…", and the
                // recap Claude Code writes while the person is away, which it
                // shows as "※ recap: …".
                let Some(text) = string(line, "content")
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                else {
                    return;
                };
                self.claude = true;
                let (mark, note) = if kind == "away_summary" {
                    ("※", format!("recap: {text}"))
                } else {
                    ("●", text.to_owned())
                };
                self.add(EntryKind::Note { mark: Some(mark) }, clip(note, NOTE_LIMIT));
            }
            _ => {}
        }
    }

    fn claude_message(&mut self, line: &Object, message: &Object, user: bool) {
        // Notes the client wrote for the model are not the conversation. A
        // message from another session is marked so too, yet the screen shows it.
        if is_true(line, "isMeta") && origin(line) != Some("peer") {
            return;
        }
        if is_true(line, "isCompactSummary") {
            // The summary that replaced a compacted history: kept with the break.
            let summary = compact_summary(message.get("content"));
            self.compaction
                .get_or_insert(Compaction {
                    automatic: false,
                    summary: String::new(),
                })
                .summary = summary;
            return;
        }
        self.claude = true;
        self.on_sidechain = is_true(line, "isSidechain");
        self.claude_turn(line, message, user);
        self.on_sidechain = false;
    }

    fn claude_turn(&mut self, line: &Object, message: &Object, user: bool) {
        let content = message.get("content");
        if !self.on_sidechain && user {
            self.note_background_start(line, content);
            if let Some(Value::String(text)) = content
                && let Some(notice) = task_notification(text)
            {
                // Background work reporting back starts a turn of its own;
                // Claude Code shows it as a line of its own, not as the person's.
                self.run.prompt_at = self.line_at.or(self.run.prompt_at);
                self.finish_background(&notice);
                return;
            }
        }
        let origin = origin(line);
        let sender = sender(line);
        let sender = sender.as_deref();
        if !self.on_sidechain {
            if !user {
                // "<synthetic>" marks a message Claude Code wrote itself.
                if let Some(model) = string(message, "model")
                    && !model.is_empty()
                    && !model.starts_with('<')
                {
                    self.run.model = Some(model.to_owned());
                }
                if let Some(effort) = string(line, "effort")
                    && !effort.is_empty()
                {
                    self.run.effort = Some(effort.to_owned());
                }
            } else if is_typed(content) {
                self.run.prompt_at = self.line_at.or(self.run.prompt_at);
                self.take_back(line);
            }
        }

        if let Some(Value::String(text)) = content {
            self.add_message(user, text, origin, sender);
            return;
        }
        let Some(blocks) = objects(content) else {
            return;
        };
        // A pasted image shows under the person's message: "⎿ [Image #1]".
        let images = if user && origin.is_none_or(|o| rules::PERSON_ORIGINS.contains(&o)) {
            blocks
                .iter()
                .filter(|block| string(block, "type") == Some("image"))
                .count()
        } else {
            0
        };
        for block in blocks {
            match string(block, "type") {
                Some("text") => {
                    if let Some(text) = string(block, "text") {
                        self.add_message(user, text, origin, sender);
                    }
                }
                Some("tool_use") => {
                    let mut name = string(block, "name").unwrap_or("tool").to_owned();
                    let input = block.get("input");
                    let id = string(block, "id");
                    let web_fetch = is_web_fetch(&name, input);
                    if let Some(id) = id {
                        if !self.on_sidechain
                            && let Some(Value::Object(input)) = input
                            && is_true(input, "run_in_background")
                        {
                            let said = string(input, "description")
                                .or_else(|| string(input, "command"))
                                .unwrap_or("");
                            self.background_titles
                                .insert(id.to_owned(), clipped(said, TITLE_LIMIT));
                        }
                        if SHOWN_RESULT_TOOLS.contains(&name.as_str()) {
                            self.shown_calls
                                .insert(id.to_owned(), ShownCall::new(&name, input));
                        }
                        if web_fetch {
                            self.web_fetches.insert(id.to_owned());
                        }
                    }
                    // The screen names a fetch by its address, not by what
                    // it is doing, on a line of its own.
                    if !self.on_sidechain && !web_fetch {
                        self.run.call_at = self.line_at;
                        self.run.call_doing = call_doing(input);
                    }
                    let text = tool_input(&name, input);
                    if web_fetch {
                        name = WEB_FETCH_NAME.to_owned();
                    }
                    self.add_call(EntryKind::Tool { name }, text, id);
                }
                Some("tool_result") => {
                    let failed = is_true(block, "is_error");
                    let mut text = result_text(block.get("content"));
                    let id = string(block, "tool_use_id");
                    let call = id.and_then(|id| self.shown_calls.remove(id));
                    let web_fetch = id.is_some_and(|id| self.web_fetches.remove(id));
                    let result = line.get("toolUseResult");
                    if !failed && let Some(shown) = shown_result(call.as_ref(), result, &text) {
                        // What Claude Code shows under the call: an edit's diff,
                        // the lines written, the size of an image read.
                        text = clip(shown, TOOL_RESULT_LIMIT);
                    }
                    if web_fetch
                        && !failed
                        && let Some(fetched) = web_fetch_result(result)
                    {
                        // A fetch's line ("Received 5.5KB"), then what an
                        // agent's detailed view shows.
                        text = if text.is_empty() {
                            fetched
                        } else {
                            clip(format!("{fetched}\n\n{text}"), TOOL_RESULT_LIMIT)
                        };
                    }
                    if !text.is_empty() || failed {
                        self.add_call(EntryKind::ToolResult { failed }, text, id);
                    }
                }
                Some("thinking") => {
                    // Empty or redacted thinking has nothing to read.
                    if let Some(text) = string(block, "thinking")
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                    {
                        self.add(EntryKind::Thinking, clipped(text, MESSAGE_LIMIT));
                    }
                }
                Some("server_tool_use") => {
                    // A tool the API runs itself. The advisor's row keeps the
                    // model Claude Code names beside it ("Advising using Fable
                    // 5.2"); it takes no input worth showing.
                    let name = string(block, "name").unwrap_or("tool").to_owned();
                    let text = if name == "advisor" {
                        self.advisor_model.clone().unwrap_or_default()
                    } else {
                        tool_input(&name, block.get("input"))
                    };
                    self.add_call(EntryKind::Tool { name }, text, string(block, "id"));
                }
                Some("advisor_tool_result") => {
                    // Encrypted; Claude Code says only how the call went.
                    if let Some((text, failed)) = advisor_result(block.get("content")) {
                        let id = string(block, "tool_use_id");
                        self.add_call(EntryKind::ToolResult { failed }, text, id);
                    }
                }
                // `redacted_thinking` is encrypted. A kind of block this reader
                // does not know yet still shows its text, if it has any.
                _ => {
                    if let Some(text) = string(block, "text") {
                        self.add_message(user, text, origin, sender);
                    }
                }
            }
        }
        self.add_image_notes(images);
    }

    /// "[Image #1]", "[Image #2]"…: the images pasted with a message.
    fn add_image_notes(&mut self, images: usize) {
        for number in 1..=images {
            self.add(
                EntryKind::Note { mark: Some("⎿") },
                format!("[Image #{number}]"),
            );
        }
    }

    /// Claude Code reads a message sent while it works at its next step,
    /// and logs it as an attachment to that step rather than as a user
    /// line. Task notifications and messages from other sessions arrive the
    /// same way, and read as they do on a line of their own.
    fn claude_queued_command(&mut self, line: &Object, attachment: &Object) {
        let sidechain = is_true(line, "isSidechain");
        if !sidechain
            && let Some(prompt) = string(attachment, "prompt")
            && let Some(notice) = task_notification(prompt)
        {
            // Background work reporting back in the middle of a turn.
            self.claude = true;
            self.finish_background(&notice);
            return;
        }
        let origin = origin(attachment);
        let sender = sender(attachment);
        if origin.is_none()
            && let Some(mode) = string(attachment, "commandMode")
            && mode != "prompt"
        {
            return;
        }
        let text = match attachment.get("prompt") {
            Some(Value::String(prompt)) => prompt.clone(),
            prompt => {
                let Some(blocks) = objects(prompt) else {
                    return;
                };
                let texts: Vec<&str> = blocks
                    .iter()
                    .filter(|block| string(block, "type") == Some("text"))
                    .filter_map(|block| string(block, "text"))
                    .collect();
                texts.join("\n")
            }
        };
        self.claude = true;
        self.on_sidechain = sidechain;
        self.add_message(true, &text, origin, sender.as_deref());
        let images = attachment
            .get("imagePasteIds")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        self.add_image_notes(images);
        self.on_sidechain = false;
    }

    /// The queue as Claude Code logs it: a message joins it as it arrives
    /// and leaves it when read (`dequeue` for the next turn, `remove`
    /// mid-turn) or when the person takes the queue back to edit (`popAll`).
    fn claude_queue(&mut self, line: &Object) {
        self.claude = true;
        match string(line, "operation") {
            Some("enqueue") => self
                .queued
                .push_back(string(line, "content").unwrap_or("").to_owned()),
            Some("dequeue") => {
                self.queued.pop_front();
            }
            Some("remove") => {
                let index = string(line, "content")
                    .and_then(|content| self.queued.iter().position(|q| q == content));
                match index {
                    Some(index) => {
                        self.queued.remove(index);
                    }
                    None => {
                        self.queued.pop_front();
                    }
                }
            }
            Some("popAll") => self.queued.clear(),
            _ => {}
        }
    }

    /// A call that went to the background: a shell command
    /// (`backgroundTaskId`) or an agent (`async_launched`).
    fn note_background_start(&mut self, line: &Object, content: Option<&Value>) {
        let Some(Value::Object(result)) = line.get("toolUseResult") else {
            return;
        };
        let task = if let Some(id) = string(result, "backgroundTaskId")
            && !id.is_empty()
        {
            let call = objects(content)
                .and_then(|blocks| {
                    blocks
                        .into_iter()
                        .find(|block| string(block, "type") == Some("tool_result"))
                })
                .and_then(|block| string(block, "tool_use_id"));
            let title = call
                .and_then(|call| self.background_titles.remove(call))
                .unwrap_or_default();
            BackgroundTask {
                id: id.to_owned(),
                kind: BackgroundKind::Shell,
                title,
            }
        } else if string(result, "status") == Some("async_launched")
            && let Some(id) = string(result, "agentId")
            && !id.is_empty()
        {
            let title = string(result, "description").unwrap_or("").to_owned();
            BackgroundTask {
                id: id.to_owned(),
                kind: BackgroundKind::Agent,
                title,
            }
        } else {
            return;
        };
        self.background.retain(|running| running.id != task.id);
        self.background.push(task);
    }

    /// Claude Code's word that background work ended, shown as its summary
    /// ("Background command "Run tests" completed (exit code 0)").
    fn finish_background(&mut self, notice: &TaskNotice<'_>) {
        if let Some(id) = notice.id {
            self.background.retain(|running| running.id != id);
        }
        if !notice.summary.is_empty() {
            self.add(
                EntryKind::Note { mark: Some("●") },
                clipped(notice.summary, MESSAGE_LIMIT),
            );
        }
    }

    /// Drops what a message Claude Code took back left, once a typed
    /// message follows the same line as it. Logs without `parentUuid`
    /// (older ones, hand-made ones) are read as they are.
    fn take_back(&mut self, line: &Object) {
        let Some(uuid) = string(line, "uuid") else {
            return;
        };
        // Present but null is the start of the session.
        let Some(parent) = line.get("parentUuid") else {
            return;
        };
        let key = parent.as_str().unwrap_or("").to_owned();
        if let Some((earlier, index)) = self.prompt_starts.get(&key)
            && earlier != uuid
            && *index <= self.entries.len()
        {
            let index = *index;
            let dropped = self.entries.split_off(index);
            self.taken_back_messages += dropped
                .iter()
                .filter(|entry| entry.kind == EntryKind::User)
                .count();
            // A compaction break written in front of the message stays.
            self.entries.extend(
                dropped
                    .into_iter()
                    .filter(|entry| matches!(entry.kind, EntryKind::Compacted { .. })),
            );
            self.prompt_starts.retain(|_, (_, start)| *start < index);
        }
        self.prompt_starts
            .insert(key, (uuid.to_owned(), self.entries.len()));
    }

    /// Adds a message's text. A user line is the person's only when Claude
    /// Code marks it so (`origin`), or, unmarked, when it is none of the
    /// shapes the CLI writes; the lists are spec/transcripts/rules.json.
    fn add_message(&mut self, user: bool, raw: &str, origin: Option<&str>, sender: Option<&str>) {
        if !user {
            let text = trim(raw);
            if !text.is_empty() {
                self.add(EntryKind::Assistant, clipped(text, MESSAGE_LIMIT));
            }
            return;
        }
        if let Some(origin) = origin
            && !rules::PERSON_ORIGINS.contains(&origin)
        {
            // Written into the conversation for the model: a background
            // task that ended, a message from another session. The screen
            // shows those two; other kinds it keeps to itself.
            if let Some(tag) = lookup(rules::NOTE_ORIGINS, origin)
                && let Some(inner) = element(tag, raw)
            {
                let note = note_text(inner);
                if !note.is_empty() {
                    let (mark, note) = match sender {
                        Some(sender) => ("›", format!("Message from @{sender}: {note}")),
                        None if origin == "peer" => ("›", note),
                        None => ("●", note),
                    };
                    self.add(EntryKind::Note { mark: Some(mark) }, note);
                }
            }
            return;
        }
        let mut text = raw.to_owned();
        for tag in rules::REMOVED_TAGS {
            text = removing_spans(tag, &text);
        }
        if let Some(command) = span("command-name", &text) {
            // A slash command arrives wrapped in tags; show what was typed.
            let compact = command == "/compact";
            text = match span("command-args", &text) {
                Some(arguments) if !arguments.is_empty() => format!("{command} {arguments}"),
                _ => command.to_owned(),
            };
            if compact && self.compaction.is_some() {
                // Written after the break it caused; it goes above it.
                self.push_entry(Entry::new(EntryKind::User, clip(text, MESSAGE_LIMIT)));
                return;
            }
        } else if is_output(&text) {
            // What a command printed, as the terminal greys it under the command.
            let output: Vec<&str> = rules::OUTPUT_TAGS
                .iter()
                .filter_map(|tag| span(tag, &text))
                .collect();
            if self.compaction.is_some() {
                // "Compacted (ctrl+o to see full summary)": the break says it.
                self.add_compaction();
                return;
            }
            let note = note_text(&output.join("\n"));
            if !note.is_empty() {
                self.add(EntryKind::Note { mark: Some("⎿") }, note);
            }
            return;
        } else if let Some(input) = rules::INPUT_TAGS
            .iter()
            .find_map(|(tag, prefix)| span(tag, &text).map(|inner| format!("{prefix}{inner}")))
        {
            // A shell command run from the prompt ("! git status").
            text = input;
        } else if origin.is_none() {
            // Older logs don't say who wrote a line; the shapes the CLI writes tell.
            let trimmed = trim(&text);
            let note_tag = rules::NOTE_TAGS_WITHOUT_ORIGIN.iter().find(|(tag, _)| {
                trimmed
                    .strip_prefix('<')
                    .and_then(|rest| rest.strip_prefix(tag))
                    .is_some_and(|rest| rest.starts_with('>'))
            });
            if let Some((_, inner)) = note_tag {
                let note = span(inner, trimmed).map(note_text).unwrap_or_default();
                if !note.is_empty() {
                    self.add(EntryKind::Note { mark: Some("●") }, note);
                }
                return;
            }
            if rules::NOTE_TEXTS_WITHOUT_ORIGIN.contains(&trimmed) {
                // "[Request interrupted by user]", as Claude Code words it
                // under the message.
                let note = "Interrupted · What should Claude do instead?".to_owned();
                self.add(EntryKind::Note { mark: Some("⎿") }, note);
                return;
            }
            if rules::HIDDEN_PREFIXES_WITHOUT_ORIGIN
                .iter()
                .any(|prefix| trimmed.starts_with(prefix))
            {
                return;
            }
        }
        for tag in rules::UNWRAPPED_TAGS {
            text = unwrapping(tag, &text);
        }
        let text = trim(&text);
        if !text.is_empty() {
            self.add(EntryKind::User, clipped(text, MESSAGE_LIMIT));
        }
    }
}

/// Who Claude Code says wrote a line or attachment (`origin.kind`, 2.1.296
/// on); `None` in older logs and on lines it leaves unmarked.
/// What Claude Code says a call is doing while it runs: the question it
/// asks, or its description.
fn call_doing(input: Option<&Value>) -> Option<String> {
    let Some(Value::Object(input)) = input else {
        return None;
    };
    let question = input
        .get("questions")
        .and_then(Value::as_array)
        .and_then(|questions| questions.first())
        .and_then(Value::as_object)
        .and_then(|question| string(question, "question"));
    match question {
        Some(question) => Some(question.split_whitespace().collect::<Vec<_>>().join(" ")),
        None => string(input, "description").and_then(super::verbs::doing),
    }
}

fn origin(object: &Object) -> Option<&str> {
    match object.get("origin") {
        Some(Value::Object(origin)) => string(origin, "kind"),
        Some(Value::String(origin)) => Some(origin),
        _ => None,
    }
}

/// The other session a message came from, as Claude Code names it
/// ("Message from @…"): its name, or its socket's.
fn sender(object: &Object) -> Option<String> {
    let Some(Value::Object(origin)) = object.get("origin") else {
        return None;
    };
    if string(origin, "kind") != Some("peer") {
        return None;
    }
    if let Some(name) = string(origin, "name").filter(|n| !n.is_empty()) {
        return Some(name.to_owned());
    }
    let from = string(origin, "from").filter(|f| !f.is_empty())?;
    let last = from
        .split('/')
        .rfind(|part| !part.is_empty())
        .unwrap_or(from);
    Some(last.strip_suffix(".sock").unwrap_or(last).to_owned())
}

/// A user line someone typed, as opposed to a tool's result sent back.
fn is_typed(content: Option<&Value>) -> bool {
    if let Some(Value::String(text)) = content {
        return !is_output(text);
    }
    let Some(blocks) = objects(content) else {
        return false;
    };
    let has = |kind: &str| {
        blocks
            .iter()
            .any(|block| string(block, "type") == Some(kind))
    };
    !has("tool_result") && has("text")
}

/// What a command printed, which Claude Code logs as a user line.
fn is_output(text: &str) -> bool {
    rules::OUTPUT_TAGS
        .iter()
        .any(|tag| text.contains(&format!("<{tag}>")))
}

fn lookup(pairs: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    pairs
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, value)| *value)
}

/// Whether a long line carries a turn marker, without parsing it.
fn has_marker(line: &[u8]) -> bool {
    let mut at = 0;
    while let Some(offset) = line[at..].iter().position(|&b| b == b'"') {
        let start = at + offset;
        let rest = &line[start..];
        if let Some(after) = rest.strip_prefix(MARKER_PREFIX)
            && MARKER_TYPES.iter().any(|kind| after.starts_with(kind))
        {
            return true;
        }
        at = start + 1;
    }
    false
}
