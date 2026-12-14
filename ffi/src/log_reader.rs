//! A session's conversation read from its end, for the apps: the newest
//! stretch first, what the agent appends as it comes, and earlier stretches
//! when the person scrolls up. The app runs the scripts on the server.
//!
//! A reading crosses as a change to the conversation the app already holds:
//! its first `keep` entries stay, `entries` follow them. A long session's
//! text then crosses once, not on every poll.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard};

use muxview_core::{
    AgentLogReader, AgentLogReaderOutcome, AgentLogReaderRunner, Result, SessionTranscript,
    SessionTranscriptEntry,
};

use crate::error::FfiError;
use crate::transcript::FfiTranscript;

/// Runs a script on the server and returns what it printed, unpacked. The
/// app implements it; a failure it throws comes back out of the reader.
#[uniffi::export(with_foreign)]
pub trait FfiLogRunner: Send + Sync {
    fn run(&self, lines: Vec<String>) -> std::result::Result<Vec<u8>, FfiError>;
}

struct Runner<'a>(&'a dyn FfiLogRunner);

impl AgentLogReaderRunner for Runner<'_> {
    fn run(&self, lines: &[String]) -> Result<Vec<u8>> {
        self.0.run(lines.to_vec()).map_err(Into::into)
    }
}

/// A conversation as it changed since `have`: the entries after the first
/// `keep` ones of the conversation the app holds.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTranscriptChange {
    pub keep: i32,
    /// The conversation, with only the entries after `keep`.
    pub transcript: FfiTranscript,
}

// Crosses to the app once per reading; UniFFI can't box a variant's data.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FfiLogOutcome {
    /// The log is not there (yet).
    Missing,
    Unchanged,
    /// Something new was read; null while the log holds no conversation.
    /// `version` counts the reader's readings, so an older one that arrives
    /// late does not replace a newer one.
    Read {
        change: Option<FfiTranscriptChange>,
        version: i64,
    },
}

/// A reading that reaches further back than the one before it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiLogEarlier {
    pub change: Option<FfiTranscriptChange>,
    /// Entries, and messages of the person's, in front of the ones read
    /// before.
    pub entries: i32,
    pub user_messages: i32,
    pub version: i64,
}

/// What the app was last sent: a fingerprint of each entry, and the version
/// of the reading it came with.
#[derive(Default)]
struct Sent {
    entries: Vec<u64>,
    version: Option<i64>,
}

/// Sends a conversation to the app as a change to what it holds: the
/// entries it already has are kept, the rest are sent.
#[derive(Default)]
pub(crate) struct TranscriptSender {
    sent: Mutex<Sent>,
}

impl TranscriptSender {
    fn sent(&self) -> MutexGuard<'_, Sent> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `transcript` as a change to what the app holds at `have`, and that as
    /// what it holds now (at `version`).
    pub(crate) fn change(
        &self,
        transcript: Option<SessionTranscript>,
        have: Option<i64>,
        version: i64,
    ) -> Option<FfiTranscriptChange> {
        let mut sent = self.sent();
        let Some(mut transcript) = transcript else {
            *sent = Sent::default();
            return None;
        };
        let prints: Vec<u64> = transcript.entries.iter().map(fingerprint).collect();
        let keep = if have.is_some() && have == sent.version {
            prints
                .iter()
                .zip(&sent.entries)
                .take_while(|(new, old)| new == old)
                .count()
        } else {
            0
        };
        transcript.entries.drain(..keep);
        *sent = Sent {
            entries: prints,
            version: Some(version),
        };
        Some(FfiTranscriptChange {
            keep: keep as i32,
            transcript: FfiTranscript::from(&transcript),
        })
    }
}

#[derive(uniffi::Object)]
pub struct FfiLogReader {
    reader: AgentLogReader,
    sent: TranscriptSender,
}

fn fingerprint(entry: &SessionTranscriptEntry) -> u64 {
    let mut hasher = DefaultHasher::new();
    entry.kind.hash(&mut hasher);
    entry.text.hash(&mut hasher);
    entry.reply.hash(&mut hasher);
    entry.mark.hash(&mut hasher);
    entry.call.hash(&mut hasher);
    hasher.finish()
}

impl FfiLogReader {
    fn change(
        &self,
        transcript: Option<SessionTranscript>,
        have: Option<i64>,
        version: i64,
    ) -> Option<FfiTranscriptChange> {
        self.sent.change(transcript, have, version)
    }
}

#[uniffi::export]
impl FfiLogReader {
    #[uniffi::constructor]
    pub fn new(first_bytes: i64, page_bytes: i64) -> Arc<Self> {
        Arc::new(FfiLogReader {
            reader: AgentLogReader::new(first_bytes, page_bytes),
            sent: TranscriptSender::default(),
        })
    }

    /// Whether the log goes back further than what was read.
    pub fn has_earlier(&self) -> bool {
        self.reader.has_earlier()
    }

    /// The bytes of the read part, as the server sent them after filtering.
    pub fn loaded_bytes(&self) -> i32 {
        self.reader.loaded_bytes()
    }

    /// Reads what the agent appended since the last call, through the
    /// session's files (oldest first). `have`: the version of the reading
    /// whose conversation the app holds, if any.
    pub fn read_more(
        &self,
        parts: Vec<String>,
        runner: Arc<dyn FfiLogRunner>,
        have: Option<i64>,
    ) -> std::result::Result<FfiLogOutcome, FfiError> {
        let outcome = self.reader.read_more(&parts, &Runner(runner.as_ref()))?;
        Ok(match outcome {
            AgentLogReaderOutcome::Missing => FfiLogOutcome::Missing,
            AgentLogReaderOutcome::Unchanged => FfiLogOutcome::Unchanged,
            AgentLogReaderOutcome::Read {
                transcript,
                version,
            } => FfiLogOutcome::Read {
                change: self.change(transcript, have, version),
                version,
            },
        })
    }

    /// Reads the stretch before what was read; null when the log begins there.
    pub fn read_earlier(
        &self,
        runner: Arc<dyn FfiLogRunner>,
        have: Option<i64>,
    ) -> std::result::Result<Option<FfiLogEarlier>, FfiError> {
        let earlier = self.reader.read_earlier(&Runner(runner.as_ref()))?;
        Ok(earlier.map(|earlier| FfiLogEarlier {
            change: self.change(earlier.transcript, have, earlier.version),
            entries: earlier.entries,
            user_messages: earlier.user_messages,
            version: earlier.version,
        }))
    }

    /// For Find: reads back to the newest earlier line that holds `matching`.
    /// Null when no earlier line holds it; nothing is read then.
    pub fn read_earlier_matching(
        &self,
        runner: Arc<dyn FfiLogRunner>,
        matching: String,
        have: Option<i64>,
    ) -> std::result::Result<Option<FfiLogEarlier>, FfiError> {
        let earlier = self
            .reader
            .read_earlier_matching(&Runner(runner.as_ref()), &matching)?;
        Ok(earlier.map(|earlier| FfiLogEarlier {
            change: self.change(earlier.transcript, have, earlier.version),
            entries: earlier.entries,
            user_messages: earlier.user_messages,
            version: earlier.version,
        }))
    }
}

/// The reader's sizes: how much of a log the first reading takes, each
/// earlier page, how many pages the first look reads back at most while
/// what it read shows nothing, and the bytes Find reads before a line it
/// reads back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FfiLogReaderConstants {
    pub first_bytes: i64,
    pub page_bytes: i64,
    pub look_back_pages: i32,
    pub find_context: i64,
}

#[uniffi::export]
pub fn log_reader_constants() -> FfiLogReaderConstants {
    FfiLogReaderConstants {
        first_bytes: AgentLogReader::FIRST_BYTES,
        page_bytes: AgentLogReader::PAGE_BYTES,
        look_back_pages: AgentLogReader::LOOK_BACK_PAGES,
        find_context: AgentLogReader::FIND_CONTEXT,
    }
}
