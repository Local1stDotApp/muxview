//! A Claude Code session log read as a conversation, the way XFiles' apps
//! read it: the Claude Code half of `SessionTranscript` and its scanner
//! (apple/Sources/MuxviewCore/Transcript/SessionTranscript.swift and its Kotlin twin);
//! keep the three in step.
//!
//! The logs are JSON Lines, often hundreds of megabytes, where most bytes
//! are bookkeeping; only the turns are kept, never the lines. Which user
//! lines are the person's and which the CLI wrote comes from
//! spec/transcripts/rules.json (`rules.rs` is generated from it), and
//! the tests run spec/transcripts/cases.json as both apps' do.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "the bridge does not read session logs yet")
)]

mod rules;
mod scanner;
mod screen;
mod text;
mod verbs;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::SystemTime;

pub use scanner::Scanner;
pub use screen::{ADVISOR_DECLINED, WEB_FETCH_NAME, duration};
pub use text::clipped;

/// A message, and a compaction's summary, show whole; sessions hold pasted
/// files and long reports (one of the owner's was 110 KB). This only
/// bounds an odd log.
const MESSAGE_LIMIT: usize = 1024 * 1024;
/// A tool call's input is kept whole, in its own lines, for its row to open
/// in full; folded, the row shows it on one line.
const TOOL_INPUT_LIMIT: usize = 1024 * 1024;
/// A background command's name in the list of what is running.
const TITLE_LIMIT: usize = 400;
/// A tool's output is kept whole, for its row to open in full; Claude Code
/// cuts what it logs to tens of KB. This only bounds an odd log.
const TOOL_RESULT_LIMIT: usize = 2 * 1024 * 1024;
/// A command's output between the turns is kept whole too.
const NOTE_LIMIT: usize = 1024 * 1024;
/// A longer line is parsed only when it carries a turn marker.
const UNFILTERED_LINE_LIMIT: usize = 256 * 1024;
/// A line past this is dropped unread (an embedded image, a request dump).
const LINE_LIMIT: usize = 16 * 1024 * 1024;
/// How much of a tool call's input a folded row shows: one line, its lines
/// joined by ⏎.
pub const ONE_LINE_LIMIT: usize = 800;

/// Which reading of a log this is: a hash of the shared rules and cases and
/// of this reader's code. The same log can read as other entries after any
/// of them changes (a line the screen shows that was dropped before), so a
/// count of entries is only good for the reader that made it.
pub static READER: LazyLock<u64> = LazyLock::new(|| {
    let sources = [
        include_str!("../../../spec/transcripts/rules.json"),
        include_str!("../../../spec/transcripts/cases.json"),
        include_str!("mod.rs"),
        include_str!("scanner.rs"),
        include_str!("screen.rs"),
        include_str!("text.rs"),
    ];
    // FNV-1a: the same on every build of the same sources.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in sources.iter().flat_map(|s| s.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
});

/// A Claude Code session as its log tells it, as of the last line read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transcript {
    /// The title Claude Code gave the session (`ai-title`), or an older
    /// log's `summary`.
    pub title: Option<String>,
    pub entries: Vec<Entry>,
    pub run: Run,
    /// Messages sent while Claude Code was busy that it holds for later,
    /// oldest first. Claude Code logs them as they arrive and writes them
    /// into the conversation once it reads them.
    pub queued: Vec<String>,
    /// The person's messages Claude Code took back so far (stopped before
    /// an answer, or rewound), which are no longer in `entries`. A message
    /// that replaces one sits where the taken-back one was.
    pub taken_back_messages: usize,
    /// Background work started and not yet reported back, oldest first. The
    /// log cannot tell a task that died with an earlier process from one
    /// that runs; Claude Code's screen can.
    pub background: Vec<BackgroundTask>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: EntryKind,
    pub text: String,
    /// On a call and on its result, the call's id in the log, which pairs
    /// them: calls made together end in any order, and the log writes each
    /// result as its call ends. Not part of what the entry is: equality
    /// ignores it, as `SessionTranscript.Entry` ignores its `reply`.
    pub call: Option<String>,
}

impl Entry {
    pub fn new(kind: EntryKind, text: String) -> Self {
        Entry {
            kind,
            text,
            call: None,
        }
    }
}

impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.text == other.text
    }
}

impl Eq for Entry {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind {
    User,
    Assistant,
    /// A tool call; the text is the argument worth showing (a command, a
    /// path). An `advisor` call's is the model Claude Code names beside it
    /// ("Fable 5.2"), empty when the log doesn't say.
    Tool {
        name: String,
    },
    ToolResult {
        failed: bool,
    },
    /// The model's thinking, where it happened. Shown, never dropped: only
    /// thinking with no readable text (empty, or redacted) is left out.
    Thinking,
    /// What a command typed in the session printed ("Fast mode OFF"),
    /// Claude Code's word that background work ended, and its own notices
    /// (an `informational` line, the `away_summary` recap). `mark` is the
    /// glyph the terminal sets before it: "⎿" under the line before, "●" a
    /// task or notice, "◯"/"✔"/"✘" the goal, "›" another session, "※" the
    /// recap (spec/transcripts/cases.json).
    Note {
        mark: Option<&'static str>,
    },
    /// The conversation above was compacted; the text is the summary that
    /// replaced it, and `automatic` says no one asked for it.
    Compacted {
        automatic: bool,
    },
    /// The line Claude Code prints as a turn ends, "✻ Cogitated for 1m 2s ·
    /// done 6:05 PM": the text is its words before the dot, `at` when the
    /// turn ended (the screen writes the clock time).
    Turn {
        at: Option<SystemTime>,
    },
}

/// What the log says about the run itself, as of its last line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// The model of the latest answer, as the API names it (`claude-opus-5-5`).
    pub model: Option<String>,
    /// The effort the latest answer ran at (`low` … `max`).
    pub effort: Option<String>,
    /// Claude Code's permission mode (`default`, `bypassPermissions`…).
    pub permission_mode: Option<String>,
    /// When the latest message was typed: the start of the turn in progress.
    pub prompt_at: Option<SystemTime>,
    /// When the latest tool call's line was written: the start of the call
    /// under way, if one is. A fetch doesn't count: the screen names it by
    /// its address, on a line of its own.
    pub call_at: Option<SystemTime>,
    /// What Claude Code says that call is doing while it runs, from its
    /// description ("Waiting for emulator boot and checking installed app").
    pub call_doing: Option<String>,
}

/// Work Claude Code started in the background (a shell command, an agent)
/// that has not reported back yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackgroundTask {
    pub id: String,
    pub kind: BackgroundKind,
    /// The call's own description ("Run the full test suite"); may be empty.
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundKind {
    Shell,
    Agent,
}

impl Transcript {
    /// A whole log's conversation; `None` when it holds none.
    pub fn parse(text: &str) -> Option<Transcript> {
        let mut scanner = Scanner::default();
        scanner.feed(text.as_bytes());
        scanner.finish()
    }

    /// One folded run of tool calls in a line, as Claude Code folds them:
    /// "Bash  git status" for one call; "Bash ×2 · Read ×3" for more, in
    /// the order they first ran. Tool names are the agent's own words.
    pub fn tools_summary(run: &[Entry]) -> String {
        let mut order: Vec<&str> = Vec::new();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut only = "";
        for entry in run {
            let EntryKind::Tool { name } = &entry.kind else {
                continue;
            };
            let count = counts.entry(name).or_default();
            if *count == 0 {
                order.push(name);
            }
            *count += 1;
            only = &entry.text;
        }
        match order.as_slice() {
            [] => "…".to_owned(),
            [name] if counts[name] == 1 && only.is_empty() => (*name).to_owned(),
            [name] if counts[name] == 1 => format!("{name}  {}", Self::one_line(only)),
            names => {
                let parts: Vec<String> = names
                    .iter()
                    .map(|name| match counts[name] {
                        1 => (*name).to_owned(),
                        count => format!("{name} ×{count}"),
                    })
                    .collect();
                parts.join(" · ")
            }
        }
    }

    /// A tool call's input on one line, as its folded row shows it: its
    /// lines trimmed and joined by ⏎, cut at [`ONE_LINE_LIMIT`] characters.
    pub fn one_line(text: &str) -> String {
        // Cut first so a long script is not walked end to end.
        let clipped = clipped(text, ONE_LINE_LIMIT);
        let lines: Vec<&str> = clipped
            .split(text::is_newline)
            .map(|line| line.trim_matches(text::is_space))
            .filter(|line| !line.is_empty())
            .collect();
        lines.join(" ⏎ ")
    }

    /// Results in the run that failed; a failure shows while the run is folded.
    pub fn failed_count(run: &[Entry]) -> usize {
        run.iter()
            .filter(|entry| entry.kind == EntryKind::ToolResult { failed: true })
            .count()
    }
}
