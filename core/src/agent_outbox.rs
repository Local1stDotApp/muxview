// Port of agent/AgentOutbox.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G2

use crate::prelude::*;

/// Messages typed in the app that the agent's log does not show yet.
///
/// The conversation is read from the agent's log, and the agent writes a
/// message there only once it takes it: at once when it is at its prompt,
/// after its current step when it is busy. A message sent here shows at once
/// instead, marked as on its way, and leaves the outbox when the log has it.
///
/// An immutable value, like the Swift struct it ports.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentOutbox {
    pub messages: Vec<AgentOutboxMessage>,
    next_id: i32,
}

impl Default for AgentOutbox {
    fn default() -> Self {
        AgentOutbox {
            messages: Vec::new(),
            next_id: 1,
        }
    }
}

impl AgentOutbox {
    /// A sent message the agent sat idle over this many reads in a row went
    /// somewhere the log does not show (a command such as /clear), and leaves.
    pub const MISS_LIMIT: i32 = 3;

    /// An outbox holding `messages`, as a client kept them; the next message
    /// added takes an id none of them has.
    pub fn of(messages: Vec<AgentOutboxMessage>) -> AgentOutbox {
        let next_id = messages
            .iter()
            .map(|message| message.id)
            .max()
            .map_or(1, |id| id.wrapping_add(1));
        AgentOutbox { messages, next_id }
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// Adds a message after everything the log has so far; gives the outbox
    /// and the message's id.
    pub fn add(
        &self,
        text: &str,
        state: AgentOutboxState,
        after: Option<&SessionTranscript>,
    ) -> (AgentOutbox, i32) {
        let users = after.map_or(0, |transcript| {
            transcript
                .entries
                .iter()
                .filter(|entry| entry.kind == SessionTranscriptEntryKind::User)
                .count() as i32
        });
        let id = self.next_id;
        let message = AgentOutboxMessage {
            taken_back: after.map_or(0, |transcript| transcript.taken_back_messages),
            ..AgentOutboxMessage::new(id, text, state, users)
        };
        let mut messages = self.messages.clone();
        messages.push(message);
        let outbox = AgentOutbox {
            messages,
            next_id: self.next_id.wrapping_add(1),
        };
        (outbox, id)
    }

    pub fn state(&self, id: i32) -> Option<AgentOutboxState> {
        self.messages
            .iter()
            .find(|message| message.id == id)
            .map(|message| message.state)
    }

    pub fn with_state(&self, state: AgentOutboxState, id: i32) -> AgentOutbox {
        self.with_messages(
            self.messages
                .iter()
                .map(|message| {
                    if message.id == id {
                        AgentOutboxMessage {
                            state,
                            misses: 0,
                            ..message.clone()
                        }
                    } else {
                        message.clone()
                    }
                })
                .collect(),
        )
    }

    pub fn removing(&self, id: i32) -> AgentOutbox {
        self.with_messages(
            self.messages
                .iter()
                .filter(|message| message.id != id)
                .cloned()
                .collect(),
        )
    }

    /// `user_messages` messages of the person's were read in before the ones
    /// the log had: what was sent from here still waits after the same
    /// messages.
    pub fn shifted(&self, user_messages: i32) -> AgentOutbox {
        if user_messages <= 0 {
            return self.clone();
        }
        self.with_messages(
            self.messages
                .iter()
                .map(|message| AgentOutboxMessage {
                    after: message.after.wrapping_add(user_messages),
                    ..message.clone()
                })
                .collect(),
        )
    }

    /// Takes out what the log now shows as the person's own message and marks
    /// what the agent holds in its queue. `agent_idle` says the agent was at
    /// its prompt (or gone) on this read, with the log read to its end.
    pub fn reconciled(
        &self,
        transcript: Option<&SessionTranscript>,
        agent_idle: bool,
    ) -> AgentOutbox {
        self.reconciling(transcript, agent_idle).0
    }

    /// [`AgentOutbox::reconciled`], with the messages found in the log on
    /// this read, by id.
    pub fn reconciling(
        &self,
        transcript: Option<&SessionTranscript>,
        agent_idle: bool,
    ) -> (AgentOutbox, IndexSet<i32>) {
        let read = match transcript {
            Some(transcript) => self.reconciled_log(
                &transcript.entries,
                &transcript.queued,
                transcript.taken_back_messages,
                agent_idle,
            ),
            None => self.reconciled_log(&[], &[], 0, agent_idle),
        };
        let landed = read.landed.iter().map(|(id, _)| *id).collect();
        (read.outbox, landed)
    }

    /// Matches the outbox against a log read to `entries`, with `queued` the
    /// messages the agent holds for later and `taken_back_messages` the ones
    /// it took back so far: what is in the log now leaves, with the place
    /// among the person's messages that holds it; what the agent holds is
    /// marked queued; a sent message the idle agent missed `MISS_LIMIT`
    /// reads in a row leaves as lost.
    pub fn reconciled_log(
        &self,
        entries: &[SessionTranscriptEntry],
        queued: &[String],
        taken_back_messages: i32,
        agent_idle: bool,
    ) -> AgentOutboxRead {
        let mut read = AgentOutboxRead {
            outbox: self.clone(),
            landed: Vec::new(),
            lost: Vec::new(),
        };
        if self.messages.is_empty() {
            return read;
        }
        let earliest = |message: &AgentOutboxMessage| {
            0.max(
                message
                    .after
                    .wrapping_sub(0.max(taken_back_messages.wrapping_sub(message.taken_back))),
            )
        };
        let first = self.messages.iter().map(earliest).min().unwrap_or(0);
        let mut users: Vec<(i32, String)> = Vec::new();
        let mut ordinal = 0;
        for entry in entries {
            if entry.kind != SessionTranscriptEntryKind::User {
                continue;
            }
            if ordinal >= first {
                users.push((ordinal, Self::normalized(&entry.text)));
            }
            ordinal += 1;
        }
        let mut claimed: HashSet<i32> = HashSet::new();
        let mut queue: Vec<String> = queued
            .iter()
            .map(|queued| Self::normalized(queued))
            .collect();
        let mut kept = Vec::new();
        for message in &self.messages {
            if message.state == AgentOutboxState::Waiting {
                kept.push(message.clone());
                continue;
            }
            let text = Self::normalized(&message.text);
            let found = users.iter().find(|(at, logged)| {
                *at >= earliest(message) && !claimed.contains(at) && Self::matches(logged, &text)
            });
            if let Some((at, _)) = found {
                // In the conversation now; the log's own line takes its place.
                claimed.insert(*at);
                read.landed.push((message.id, *at));
                continue;
            }
            if message.state != AgentOutboxState::Sending {
                if let Some(index) = queue.iter().position(|queued| Self::matches(queued, &text)) {
                    queue.remove(index);
                    kept.push(AgentOutboxMessage {
                        state: AgentOutboxState::Queued,
                        misses: 0,
                        ..message.clone()
                    });
                    continue;
                }
            }
            // Read off the queue; its line in the conversation may be a read
            // away.
            let mut next = if message.state == AgentOutboxState::Queued {
                AgentOutboxMessage {
                    state: AgentOutboxState::Sent,
                    ..message.clone()
                }
            } else {
                message.clone()
            };
            if next.state == AgentOutboxState::Sent {
                next.misses = if agent_idle {
                    next.misses.wrapping_add(1)
                } else {
                    0
                };
                if next.misses >= Self::MISS_LIMIT {
                    read.lost.push(next);
                    continue;
                }
            }
            kept.push(next);
        }
        read.outbox = self.with_messages(kept);
        read
    }

    fn with_messages(&self, messages: Vec<AgentOutboxMessage>) -> AgentOutbox {
        AgentOutbox {
            messages,
            next_id: self.next_id,
        }
    }

    /// Runs of spaces and line breaks as one space: the agent may keep what
    /// was typed with different spacing. Claude Code 2.1.3xx also logs a
    /// message handed to it as a paste inside `<pasted_content id="…">`
    /// tags; they are not part of what was typed.
    pub fn normalized(raw: &str) -> String {
        let text = if raw.contains("pasted_content") {
            PASTE_TAG.replace_all(raw, " ")
        } else {
            std::borrow::Cow::Borrowed(raw)
        };
        let mut out = String::with_capacity(text.len());
        let mut space = false;
        for ch in text.chars() {
            if AgentText::is_whitespace(ch) {
                space = !out.is_empty();
            } else {
                if space {
                    out.push(' ');
                }
                space = false;
                out.push(ch);
            }
        }
        out
    }

    /// The log keeps the start of a long message, cut with an ellipsis.
    pub fn matches(logged: &str, typed: &str) -> bool {
        if logged == typed {
            return true;
        }
        let Some(cut) = logged.strip_suffix('…') else {
            return false;
        };
        let start = AgentText::trim_spaces(cut);
        !start.is_empty() && typed.starts_with(start)
    }
}

static PASTE_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"</?pasted_content(?:[ \t\n\x0B\x0C\r][^>]*)?>").expect("paste tag")
});

/// What one read of the log did to the outbox
/// ([`AgentOutbox::reconciled_log`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentOutboxRead {
    pub outbox: AgentOutbox,
    /// The messages now in the log, by id, each with the place among the
    /// person's messages that holds it.
    pub landed: Vec<(i32, i32)>,
    /// The sent messages that went somewhere the log does not show (a
    /// command such as /clear), and left.
    pub lost: Vec<AgentOutboxMessage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentOutboxState {
    /// Held until the agent is at its prompt (a session just started).
    Waiting,
    /// Being handed to the agent.
    Sending,
    /// Handed over; the agent has not written it down yet.
    Sent,
    /// The agent is busy and holds it for its next step.
    Queued,
}

impl AgentOutboxState {
    pub const ALL: [Self; 4] = [Self::Waiting, Self::Sending, Self::Sent, Self::Queued];

    /// The Kotlin enum's `name`, which the web server sends lowercased.
    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "WAITING",
            Self::Sending => "SENDING",
            Self::Sent => "SENT",
            Self::Queued => "QUEUED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentOutboxMessage {
    pub id: i32,
    pub text: String,
    pub state: AgentOutboxState,
    /// The person's messages the log had when this one was typed; only a
    /// later one can be this one.
    pub after: i32,
    /// The messages Claude Code had taken back by then. Each one it takes
    /// back later moves this one's place up by one: a message sent after Stop
    /// takes the place of the stopped one.
    pub taken_back: i32,
    /// Reads in a row that found the agent idle and this message nowhere.
    pub misses: i32,
}

impl AgentOutboxMessage {
    /// A message nothing was taken back before and no read has missed yet
    /// (Kotlin's defaults).
    pub fn new(id: i32, text: impl Into<String>, state: AgentOutboxState, after: i32) -> Self {
        AgentOutboxMessage {
            id,
            text: text.into(),
            state,
            after,
            taken_back: 0,
            misses: 0,
        }
    }
}
