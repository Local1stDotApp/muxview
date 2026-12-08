//! The core's `SessionTranscriptScanner`, fed whole lines, and what the
//! cards read from the same lines beyond it: the call each result answers
//! (the core keeps the id on the call only), the model Claude Code names
//! beside the advisor's row, and the latest call, which the screen shows
//! under way.

use std::mem;
use std::time::SystemTime;

use muxview_core::{
    Json, JsonVal, JsonValObj, SessionTranscript, SessionTranscriptAgent,
    SessionTranscriptEntryKind, SessionTranscriptScanner, kt,
};

use super::{Call, Transcript, time, verbs};

/// A line past this is dropped unread (an embedded image, a request dump),
/// as the core drops it.
const LINE_LIMIT: usize = SessionTranscriptScanner::LINE_LIMIT as usize;
/// A longer line is read only when it carries a turn, as the core reads it.
const UNFILTERED_LINE_LIMIT: usize = SessionTranscriptScanner::UNFILTERED_LINE_LIMIT as usize;
/// The turn markers of the lines that hold calls and results.
const TURN_MARKERS: [&[u8]; 2] = [br#""type":"user""#, br#""type":"assistant""#];

/// Reads a Claude Code session log a chunk at a time.
#[derive(Clone, Debug)]
pub struct Scanner {
    core: SessionTranscriptScanner,
    /// The start of a line whose end has not arrived yet.
    pending: Vec<u8>,
    /// Set while the rest of a line too long to keep is skipped.
    dropping_line: bool,
    /// What the cards set on the core's main entries, by place.
    patches: Vec<Patch>,
    /// The advisor's model as Claude Code names it ("Fable 5.2"), from its
    /// latest word on the tool (an `advisor_tool` attachment).
    advisor_model: Option<String>,
    call: Call,
}

/// A call id, and for the advisor its model, set on an entry the core read.
#[derive(Clone, Debug)]
struct Patch {
    /// Where the entry is among the core's main entries.
    at: usize,
    /// A call (a tool the API runs itself), or else a result.
    tool: bool,
    /// The length of the text the core gave the entry: with its kind, what
    /// tells that a message taken back has not put another entry there.
    length: usize,
    call: Option<String>,
    text: Option<String>,
}

impl Default for Scanner {
    fn default() -> Self {
        Scanner {
            core: SessionTranscriptScanner::new(),
            pending: Vec::new(),
            dropping_line: false,
            patches: Vec::new(),
            advisor_model: None,
            call: Call::default(),
        }
    }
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
                self.line(&chunk[start..=newline]);
            } else {
                let mut line = mem::take(&mut self.pending);
                line.extend_from_slice(&chunk[start..=newline]);
                self.line(&line);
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
        self.transcript(self.core.snapshot(None, false)?)
    }

    /// Ends the reading: what is left without a line end counts as the last
    /// line. `None` when the log holds no conversation. The bridge reads
    /// logs that may still grow, with [`Scanner::snapshot`].
    #[cfg(test)]
    pub fn finish(mut self) -> Option<Transcript> {
        let mut last = mem::take(&mut self.pending);
        if !last.is_empty() && !self.dropping_line {
            last.push(b'\n');
            self.line(&last);
        }
        let transcript = self.core.finish(None, false)?;
        self.transcript(transcript)
    }

    fn clear_pending(&mut self) {
        // A long line's buffer is not kept for the short ones that follow.
        if self.pending.capacity() > 64 * 1024 {
            self.pending = Vec::new();
        } else {
            self.pending.clear();
        }
    }

    /// The core's reading with the cards' own parts; `None` for another
    /// agent's log.
    fn transcript(&self, transcript: SessionTranscript) -> Option<Transcript> {
        if transcript.agent != SessionTranscriptAgent::ClaudeCode {
            return None;
        }
        let mut entries = transcript.entries;
        for patch in &self.patches {
            let Some(entry) = entries.get_mut(patch.at) else {
                continue;
            };
            if patch.call.is_some() {
                entry.call.clone_from(&patch.call);
            }
            if let Some(text) = &patch.text {
                entry.text.clone_from(text);
            }
        }
        Some(Transcript {
            title: transcript.title,
            entries,
            run: transcript.run,
            queued: transcript.queued,
            taken_back_messages: usize::try_from(transcript.taken_back_messages).unwrap_or(0),
            background: transcript.background,
            call: self.call.clone(),
        })
    }

    // MARK: - Lines

    /// One whole line, with its line end.
    fn line(&mut self, line: &[u8]) {
        let Ok(length) = i32::try_from(line.len()) else {
            return;
        };
        let before = self.core.entries().len();
        let object = parse(&line[..line.len() - 1]);
        self.core.feed(line, 0, length);
        if let Some(object) = object {
            self.read(&object, before);
        }
        // A message taken back drops the entries after it.
        let entries = self.core.entries();
        while let Some(patch) = self.patches.last() {
            let fits = entries.get(patch.at).is_some_and(|entry| {
                entry.text.len() == patch.length
                    && match entry.kind {
                        SessionTranscriptEntryKind::Tool { .. } => patch.tool,
                        SessionTranscriptEntryKind::ToolResult { .. } => !patch.tool,
                        _ => false,
                    }
            });
            if fits {
                break;
            }
            self.patches.pop();
        }
    }

    /// The cards' part of a line the core has just read, which added the
    /// main entries from `before` on.
    fn read(&mut self, line: &JsonValObj, before: usize) {
        let sidechain = is_true(line, "isSidechain");
        match string(line, "type") {
            Some("attachment") => {
                let Some(attachment) = line.get("attachment").and_then(JsonVal::as_obj) else {
                    return;
                };
                if string(attachment, "type") == Some("advisor_tool") && !sidechain {
                    // The advisor came or went, or changed model.
                    self.advisor_model = string(attachment, "model")
                        .filter(|_| is_true(attachment, "available"))
                        .map(model_name);
                }
            }
            Some("user" | "assistant") => {
                // Lines the core leaves out, and a subagent's, whose calls
                // the cards don't show.
                if sidechain
                    || (is_true(line, "isMeta") && origin(line) != Some("peer"))
                    || is_true(line, "isCompactSummary")
                {
                    return;
                }
                let Some(blocks) = line
                    .get("message")
                    .and_then(JsonVal::as_obj)
                    .and_then(|message| objects(message.get("content")))
                else {
                    return;
                };
                self.blocks(line, &blocks, before);
            }
            _ => {}
        }
    }

    fn blocks(&mut self, line: &JsonValObj, blocks: &[&JsonValObj], before: usize) {
        // For each call, in order: what the cards set on its entry. The core
        // gives a `tool_use` its id itself.
        let mut tools: Vec<Option<(Option<String>, Option<String>)>> = Vec::new();
        let mut results: Vec<&JsonValObj> = Vec::new();
        for block in blocks {
            match string(block, "type") {
                Some("tool_use") => {
                    tools.push(None);
                    let name = string(block, "name").unwrap_or("tool");
                    let input = block.get("input");
                    // The screen names a fetch by its address, not by what
                    // it is doing, on a line of its own.
                    if !SessionTranscriptScanner::is_web_fetch(name, input) {
                        self.call = Call {
                            at: line_at(line),
                            doing: call_doing(input),
                        };
                    }
                }
                Some("server_tool_use") => {
                    // The advisor's row keeps the model Claude Code names
                    // beside it ("Advising using Fable 5.2").
                    let text = (string(block, "name") == Some("advisor"))
                        .then(|| self.advisor_model.clone().unwrap_or_default());
                    tools.push(Some((string(block, "id").map(str::to_owned), text)));
                }
                Some("tool_result" | "advisor_tool_result") => results.push(block),
                _ => {}
            }
        }
        if tools.is_empty() && results.is_empty() {
            return;
        }
        let entries = self.core.entries();
        let Some(added) = entries.get(before..) else {
            return;
        };
        let places = |result: bool| -> Vec<usize> {
            added
                .iter()
                .enumerate()
                .filter(|(_, entry)| match entry.kind {
                    SessionTranscriptEntryKind::Tool { .. } => !result,
                    SessionTranscriptEntryKind::ToolResult { .. } => result,
                    _ => false,
                })
                .map(|(n, _)| before + n)
                .collect()
        };
        let mut patches = Vec::new();
        let calls = places(false);
        if calls.len() == tools.len() {
            for (at, tool) in calls.into_iter().zip(tools) {
                if let Some((call, text)) = tool {
                    patches.push(Patch {
                        at,
                        tool: true,
                        length: entries[at].text.len(),
                        call,
                        text,
                    });
                }
            }
        }
        // The core leaves out a result with nothing to show.
        let answers = places(true);
        if answers.len() != results.len() {
            results.retain(|block| shows(block));
        }
        if answers.len() == results.len() {
            for (at, block) in answers.into_iter().zip(results) {
                patches.push(Patch {
                    at,
                    tool: false,
                    length: entries[at].text.len(),
                    call: string(block, "tool_use_id").map(str::to_owned),
                    text: None,
                });
            }
        }
        patches.sort_by_key(|patch| patch.at);
        self.patches.append(&mut patches);
    }
}

/// A line as the core parses it: a JSON object, its last character `}`.
/// Only the lines that may hold what the cards add are parsed.
fn parse(line: &[u8]) -> Option<JsonValObj> {
    if line.len() <= 1 || !(contains(line, b"tool_use") || contains(line, b"advisor_tool")) {
        return None;
    }
    if line.len() > UNFILTERED_LINE_LIMIT
        && !TURN_MARKERS.iter().any(|marker| contains(line, marker))
    {
        return None;
    }
    let text = std::str::from_utf8(line).ok()?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if !text
        .trim_end_matches([' ', '\t', '\n', '\r'])
        .ends_with('}')
    {
        return None;
    }
    match Json::parse(text) {
        Ok(JsonVal::Obj(object)) => Some(object),
        _ => None,
    }
}

/// Whether the core shows a result: one that failed, or has words.
fn shows(block: &JsonValObj) -> bool {
    let content = block.get("content");
    if string(block, "type") == Some("advisor_tool_result") {
        return SessionTranscriptScanner::advisor_result(content).is_some();
    }
    is_true(block, "is_error") || !SessionTranscriptScanner::result_text(content).is_empty()
}

/// When the line was written, as the core reads it.
fn line_at(line: &JsonValObj) -> Option<SystemTime> {
    string(line, "timestamp")
        .or_else(|| string(line, "created_at"))
        .and_then(kt::instant_parse_millis)
        .and_then(time)
}

/// What Claude Code says a call is doing while it runs: the question it
/// asks, or its description.
fn call_doing(input: Option<&JsonVal>) -> Option<String> {
    let input = input?.as_obj()?;
    let question = input
        .get("questions")
        .and_then(JsonVal::as_arr)
        .and_then(|questions| questions.first())
        .and_then(JsonVal::as_obj)
        .and_then(|question| string(question, "question"));
    match question {
        Some(question) => Some(question.split_whitespace().collect::<Vec<_>>().join(" ")),
        None => string(input, "description").and_then(verbs::doing),
    }
}

/// A model as Claude Code's screen names it: "claude-fable-5-2" is "Fable
/// 5.2", without a snapshot's date or a `[1m]` context tag. An id it can't
/// read stays as it is.
pub(super) fn model_name(id: &str) -> String {
    let Some(rest) = id
        .split('[')
        .next()
        .and_then(|id| id.strip_prefix("claude-"))
    else {
        return id.to_owned();
    };
    let mut family: Vec<String> = Vec::new();
    let mut version: Vec<&str> = Vec::new();
    for part in rest.split('-') {
        let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if digits && part.len() == 8 {
            // The date of a snapshot, which the screen leaves out.
            continue;
        }
        if digits {
            version.push(part);
        } else if !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            let mut chars = part.chars();
            family.extend(
                chars
                    .next()
                    .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str()),
            );
        } else {
            return id.to_owned();
        }
    }
    if family.is_empty() {
        return id.to_owned();
    }
    let mut name = family.join(" ");
    if !version.is_empty() {
        name.push(' ');
        name.push_str(&version.join("."));
    }
    name
}

// MARK: - JSON

fn string<'a>(object: &'a JsonValObj, key: &str) -> Option<&'a str> {
    object.get(key).and_then(JsonVal::as_str)
}

fn is_true(object: &JsonValObj, key: &str) -> bool {
    matches!(object.get(key), Some(JsonVal::Bool(true)))
}

/// The items of an array of objects; `None` when any item is something
/// else, as the core reads a message's blocks.
fn objects(value: Option<&JsonVal>) -> Option<Vec<&JsonValObj>> {
    value?.as_arr()?.iter().map(JsonVal::as_obj).collect()
}

/// Who Claude Code says wrote a line (`origin.kind`), as the core reads it.
fn origin(line: &JsonValObj) -> Option<&str> {
    let origin = line.get("origin")?;
    match origin {
        JsonVal::Obj(fields) => string(fields, "kind"),
        other => other.as_str(),
    }
}

fn contains(bytes: &[u8], pattern: &[u8]) -> bool {
    bytes.windows(pattern.len()).any(|window| window == pattern)
}
