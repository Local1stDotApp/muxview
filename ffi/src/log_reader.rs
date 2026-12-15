//! A conversation read from its log crosses to the app as a change to the
//! one the app already holds: its first `keep` entries stay, `entries`
//! follow them. A long session's text then crosses once, not on every look
//! (`FfiAgentConversation`).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Mutex, MutexGuard};

use muxview_core::{SessionTranscript, SessionTranscriptEntry};

use crate::transcript::FfiTranscript;

/// A conversation as it changed since `have`: the entries after the first
/// `keep` ones of the conversation the app holds.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiTranscriptChange {
    pub keep: i32,
    /// The conversation, with only the entries after `keep`.
    pub transcript: FfiTranscript,
}

// Crosses to the app once per reading; UniFFI can't box a variant's data.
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

fn fingerprint(entry: &SessionTranscriptEntry) -> u64 {
    let mut hasher = DefaultHasher::new();
    entry.kind.hash(&mut hasher);
    entry.text.hash(&mut hasher);
    entry.reply.hash(&mut hasher);
    entry.mark.hash(&mut hasher);
    entry.call.hash(&mut hasher);
    hasher.finish()
}
