// Port of agent/AgentTurnWatch.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G2

use crate::prelude::*;

/// The turns the person starts from the phone on one session screen, and
/// which of them ended the way a turn should: the agent back at its prompt
/// with its answer under the message. A turn stopped from here or at the
/// desk, one that ended in an error, and a message the log never shows do not
/// count. A finished turn counts towards the rating prompt like a finished
/// copy does.
///
/// An immutable value, like the Swift struct it ports.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AgentTurnWatch {
    /// The message sent from here whose turn is under way, as typed.
    pub awaiting: Option<String>,
    /// Its place in the outbox, which says when the log has it.
    outbox_id: Option<i32>,
    /// The turn is known to have begun: the log has the message, or the agent
    /// was seen at work (or at a question) since it went. Until then the
    /// log's last answer may belong to the turn before, which can have been
    /// sent with the same words ("go on").
    begun: bool,
    /// Looks in a row that found the agent resting with no answer to count.
    resting_looks: i32,
    /// Turns sent from here that ended with the agent's answer.
    pub finished: i32,
}

impl AgentTurnWatch {
    /// A resting agent that shows no answer after this many looks (two
    /// seconds apart on the session screen) ended its turn another way, or
    /// took the message somewhere the log does not show (a command).
    pub const RESTING_LIMIT: i32 = 5;

    /// A message reached the agent from here: typed, or the first message of
    /// a New Session or a Continue. `outbox_id` is its place in the outbox;
    /// `in_log` says the log already had it when the send returned (Kotlin's
    /// default is false).
    pub fn sent(&self, text: &str, outbox_id: Option<i32>, in_log: bool) -> AgentTurnWatch {
        AgentTurnWatch {
            awaiting: Some(text.to_string()),
            outbox_id,
            begun: in_log,
            resting_looks: 0,
            finished: self.finished,
        }
    }

    /// Stop was tapped: the turn under way does not count.
    pub fn cancelled(&self) -> AgentTurnWatch {
        AgentTurnWatch {
            awaiting: None,
            outbox_id: None,
            begun: false,
            resting_looks: 0,
            finished: self.finished,
        }
    }

    /// One look at the agent and its log, after the outbox was reconciled
    /// with it (`landed`: the outbox messages it found in the log, empty in
    /// Kotlin's default). `finished` goes up by one when the turn sent from
    /// here has just ended with the agent's answer.
    pub fn looked(
        &self,
        status: Option<HerdrAgentStatus>,
        transcript: Option<&SessionTranscript>,
        landed: &IndexSet<i32>,
    ) -> AgentTurnWatch {
        let Some(text) = self.awaiting.as_deref() else {
            return self.clone();
        };
        let begun = self.begun || self.outbox_id.is_some_and(|id| landed.contains(&id));
        // The agent is gone: the session ended or never came up.
        let Some(status) = status else {
            return self.cancelled();
        };
        match status {
            // At work, or at a question: the turn goes on.
            HerdrAgentStatus::Working | HerdrAgentStatus::Blocked => {
                return AgentTurnWatch {
                    begun: true,
                    resting_looks: 0,
                    ..self.clone()
                };
            }
            HerdrAgentStatus::Unknown => {
                return AgentTurnWatch {
                    begun,
                    ..self.clone()
                };
            }
            HerdrAgentStatus::Idle | HerdrAgentStatus::Done => {}
        }
        if begun {
            match Self::ending(transcript, text) {
                AgentTurnWatchEnding::Answered => {
                    return AgentTurnWatch {
                        finished: self.finished.wrapping_add(1),
                        ..self.cancelled()
                    };
                }
                AgentTurnWatchEnding::Stopped => return self.cancelled(),
                AgentTurnWatchEnding::Open => {}
            }
        }
        let looks = self.resting_looks.wrapping_add(1);
        if looks >= Self::RESTING_LIMIT {
            self.cancelled()
        } else {
            AgentTurnWatch {
                begun,
                resting_looks: looks,
                ..self.clone()
            }
        }
    }

    /// How the turn of `sent`, the person's latest message in the log, ended.
    pub fn ending(transcript: Option<&SessionTranscript>, sent: &str) -> AgentTurnWatchEnding {
        let Some(transcript) = transcript else {
            return AgentTurnWatchEnding::Open;
        };
        let entries = &transcript.entries;
        let Some(user) = entries
            .iter()
            .rposition(|entry| entry.kind == SessionTranscriptEntryKind::User)
        else {
            return AgentTurnWatchEnding::Open;
        };
        let logged = AgentOutbox::normalized(&entries[user].text);
        if !AgentOutbox::matches(&logged, &AgentOutbox::normalized(sent)) {
            return AgentTurnWatchEnding::Open;
        }
        for entry in entries[user + 1..].iter().rev() {
            match &entry.kind {
                SessionTranscriptEntryKind::Assistant => {
                    return if Self::is_error(entry) {
                        AgentTurnWatchEnding::Stopped
                    } else {
                        AgentTurnWatchEnding::Answered
                    };
                }
                SessionTranscriptEntryKind::Note => {
                    if Self::is_stop(entry) {
                        return AgentTurnWatchEnding::Stopped;
                    }
                }
                // Ended in a call: still at work, or stopped in the middle of
                // it.
                SessionTranscriptEntryKind::Tool { .. }
                | SessionTranscriptEntryKind::ToolResult { .. } => {
                    return AgentTurnWatchEnding::Open;
                }
                SessionTranscriptEntryKind::User => return AgentTurnWatchEnding::Open,
                // Grok Build's "Turn cancelled by user in 3.2s.".
                SessionTranscriptEntryKind::Turn { .. } => {
                    if GrokTurnEnds::is_stop(&entry.text) {
                        return AgentTurnWatchEnding::Stopped;
                    }
                }
                SessionTranscriptEntryKind::Thinking
                | SessionTranscriptEntryKind::Compacted { .. } => {}
            }
        }
        AgentTurnWatchEnding::Open
    }

    /// Claude Code writes its errors as answers of its own ("API Error: …",
    /// model `<synthetic>`), and its "No response requested." the same way.
    fn is_error(entry: &SessionTranscriptEntry) -> bool {
        entry
            .reply
            .as_ref()
            .and_then(|reply| reply.model.as_deref())
            .is_some_and(|model| model.starts_with('<'))
            || entry.text.starts_with("API Error")
    }

    /// Claude Code's "Interrupted · What should Claude do instead?", Codex's
    /// red "■" lines (an interrupted turn, an error at its end) and Grok
    /// Build's failed turns, set off with a bar.
    fn is_stop(entry: &SessionTranscriptEntry) -> bool {
        matches!(entry.mark.as_deref(), Some("■" | "┃")) || entry.text.starts_with("Interrupted")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentTurnWatchEnding {
    /// The agent answered the message, and nothing stopped it after.
    Answered,
    /// Stopped (Esc at the desk, a refused permission) or ended in an error.
    Stopped,
    /// No answer yet, or the message is not the log's latest.
    Open,
}

impl AgentTurnWatchEnding {
    pub const ALL: [Self; 3] = [Self::Answered, Self::Stopped, Self::Open];
}
