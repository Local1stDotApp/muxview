//! A Claude Code session log read as a conversation: the core's
//! `SessionTranscriptScanner` (core/src/transcript/session_transcript.rs),
//! which every Muxview client reads logs with, and what the cards read from
//! the log beyond it (`scanner.rs`).
//!
//! Which user lines are the person's and which the CLI wrote comes from
//! spec/transcripts/rules.json, and the tests run spec/transcripts/cases.json
//! as the core's do.

mod scanner;
mod verbs;

#[cfg(test)]
mod tests;

use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use muxview_core::{
    SessionTranscriptBackgroundTask, SessionTranscriptEntry as Entry,
    SessionTranscriptEntryKind as EntryKind, SessionTranscriptRun,
};
pub use scanner::Scanner;

/// What Claude Code says when the advisor would not advise, in its warning
/// colour (the core's `advisor_result` words it so).
pub const ADVISOR_DECLINED: &str = "Advisor declined to advise on this request";

/// Which reading of a log this is: a hash of the shared rules and cases and
/// of the reader's code. The same log can read as other entries after any
/// of them changes (a line the screen shows that was dropped before), so a
/// count of entries is only good for the reader that made it.
pub static READER: LazyLock<u64> = LazyLock::new(|| {
    let sources = [
        include_str!("../../../spec/transcripts/rules.json"),
        include_str!("../../../spec/transcripts/cases.json"),
        include_str!("../../../core/src/transcript/session_transcript.rs"),
        include_str!("../../../core/src/transcript/claude_pick.rs"),
        include_str!("../../../core/src/transcript/claude_transcript_rules.rs"),
        include_str!("mod.rs"),
        include_str!("scanner.rs"),
    ];
    // FNV-1a: the same on every build of the same sources.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in sources.iter().flat_map(|s| s.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
});

/// A Claude Code session as its log tells it, as of the last line read:
/// the core's reading, with the call under way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transcript {
    /// The title Claude Code gave the session (`ai-title`), or an older
    /// log's `summary`.
    pub title: Option<String>,
    /// The core's entries. A result also keeps the id of the call it
    /// answers, which pairs them: calls made together end in any order, and
    /// the log writes each result as its call ends. An `advisor` call's
    /// text is the model Claude Code names beside it ("Fable 5.2"), empty
    /// when the log doesn't say.
    pub entries: Vec<Entry>,
    pub run: SessionTranscriptRun,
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
    pub background: Vec<SessionTranscriptBackgroundTask>,
    pub call: Call,
}

/// The latest call the main conversation made, which the screen shows
/// under way until its result comes. A fetch doesn't count: the screen
/// names it by its address, on a line of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Call {
    /// When its line was written.
    pub at: Option<SystemTime>,
    /// What Claude Code says it is doing while it runs, from its
    /// description ("Waiting for emulator boot and checking installed app"),
    /// or the question it asks.
    pub doing: Option<String>,
}

impl Transcript {
    /// A whole log's conversation; `None` when it holds none.
    #[cfg(test)]
    pub fn parse(text: &str) -> Option<Transcript> {
        let mut scanner = Scanner::default();
        scanner.feed(text.as_bytes());
        scanner.finish()
    }
}

/// A time the core gives in ms since 1970.
pub fn time(millis: i64) -> Option<SystemTime> {
    match u64::try_from(millis) {
        Ok(after) => UNIX_EPOCH.checked_add(Duration::from_millis(after)),
        Err(_) => UNIX_EPOCH.checked_sub(Duration::from_millis(millis.unsigned_abs())),
    }
}
