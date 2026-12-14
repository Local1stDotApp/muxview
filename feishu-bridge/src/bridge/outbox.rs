//! Messages typed in Feishu that the session log does not show yet, matched
//! against the log by the core's `AgentOutbox`, as in every client; this
//! keeps what only the bridge needs: the Feishu message each came from, the
//! mark under it, and the looks that found Claude Code gone.
//!
//! The agent writes a message into its log only once it takes it: at once
//! at its prompt, after its current step when it is busy. Until then the
//! message waits here with a mark on it in Feishu. A message leaves when the
//! log shows it as the person's, at or after the place it was typed, and the
//! log's line says which of the log's messages came from Feishu, so they are
//! not posted again as typed at the desk.

use muxview_core::{AgentOutbox, AgentOutboxMessage, AgentOutboxState};
use serde::{Deserialize, Serialize};

use crate::transcript::{EntryKind, Transcript};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    /// Held until the agent is at its prompt (a session starting).
    Waiting,
    /// Being handed to the agent.
    Sending,
    /// Handed over; the agent has not written it down yet.
    Sent,
    /// The agent is busy and holds it for its next step.
    Queued,
}

impl State {
    fn core(self) -> AgentOutboxState {
        match self {
            State::Waiting => AgentOutboxState::Waiting,
            State::Sending => AgentOutboxState::Sending,
            State::Sent => AgentOutboxState::Sent,
            State::Queued => AgentOutboxState::Queued,
        }
    }

    fn of(state: AgentOutboxState) -> State {
        match state {
            AgentOutboxState::Waiting => State::Waiting,
            AgentOutboxState::Sending => State::Sending,
            AgentOutboxState::Sent => State::Sent,
            AgentOutboxState::Queued => State::Queued,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// The Feishu message it came from.
    pub message_id: String,
    pub text: String,
    pub state: State,
    /// The mark under the Feishu message, to take off when it lands.
    #[serde(default)]
    pub reaction_id: Option<String>,
    /// The person's messages the log had when this one was typed; only a
    /// later one can be this one.
    after: usize,
    /// The messages Claude Code had taken back by then. Each one it takes
    /// back later moves this one's place up by one.
    taken_back: usize,
    /// Reads in a row that found the agent idle and this message nowhere.
    misses: usize,
    /// Looks in a row that found neither the agent nor its log.
    #[serde(default)]
    unseen: usize,
}

/// What `reconcile` found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Messages now in the log, with the place (among the person's
    /// messages) that holds each.
    pub landed: Vec<(Message, usize)>,
    /// Messages that went somewhere the log does not show (a command such
    /// as /clear) and leave.
    pub lost: Vec<Message>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outbox {
    pub messages: Vec<Message>,
}

impl Message {
    /// The core's message, `id` its place in the outbox.
    fn core(&self, id: i32) -> AgentOutboxMessage {
        AgentOutboxMessage {
            taken_back: count(self.taken_back),
            misses: count(self.misses),
            ..AgentOutboxMessage::new(id, self.text.as_str(), self.state.core(), count(self.after))
        }
    }
}

fn count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

fn users(transcript: Option<&Transcript>) -> usize {
    transcript.map_or(0, |t| {
        t.entries
            .iter()
            .filter(|e| e.kind == EntryKind::User)
            .count()
    })
}

impl Outbox {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// One look that found neither the agent nor its log: Claude Code quit
    /// before it wrote anything. Returns, and lets go of, the messages
    /// handed to it that have gone `looks` looks in a row like this. (The
    /// bridge's own: the apps keep no outbox for a session that never
    /// started.)
    pub fn unread_by_a_quit_agent(&mut self, looks: usize) -> Vec<Message> {
        for message in &mut self.messages {
            if message.state == State::Sent {
                message.unseen += 1;
            }
        }
        let (gone, kept) = std::mem::take(&mut self.messages)
            .into_iter()
            .partition(|m| m.state == State::Sent && m.unseen >= looks);
        self.messages = kept;
        gone
    }

    /// Adds a message after everything the log has so far.
    pub fn add(
        &mut self,
        message_id: &str,
        text: &str,
        state: State,
        transcript: Option<&Transcript>,
    ) {
        self.messages.push(Message {
            message_id: message_id.to_string(),
            text: text.to_string(),
            state,
            reaction_id: None,
            after: users(transcript),
            taken_back: transcript.map_or(0, |t| t.taken_back_messages),
            misses: 0,
            unseen: 0,
        });
    }

    /// The session went on in a new log (a `/clear`, `/new` or `/reset`):
    /// the command that began it leaves, as it arrived, and each message
    /// still waiting may be any of the new log's. Returns the commands.
    pub fn moved_on(&mut self) -> Vec<Message> {
        let (commands, kept) = std::mem::take(&mut self.messages)
            .into_iter()
            .partition(|m| muxview_core::ClaudeNewSession::starts(&m.text));
        self.messages = kept;
        for message in &mut self.messages {
            message.after = 0;
            message.taken_back = 0;
            message.misses = 0;
        }
        commands
    }

    /// Whether a look found the agent gone since it was last seen.
    pub fn missed_the_agent(&self) -> bool {
        self.messages.iter().any(|m| m.unseen > 0)
    }

    /// The agent is there after all: the looks start again.
    pub fn saw_the_agent(&mut self) {
        for message in &mut self.messages {
            message.unseen = 0;
        }
    }

    pub fn get_mut(&mut self, message_id: &str) -> Option<&mut Message> {
        self.messages
            .iter_mut()
            .find(|m| m.message_id == message_id)
    }

    pub fn set_state(&mut self, message_id: &str, state: State) {
        if let Some(message) = self.get_mut(message_id) {
            message.state = state;
            message.misses = 0;
        }
    }

    pub fn remove(&mut self, message_id: &str) -> Option<Message> {
        let index = self
            .messages
            .iter()
            .position(|m| m.message_id == message_id)?;
        Some(self.messages.remove(index))
    }

    /// Takes out what the log now shows as the person's own message and
    /// marks what the agent holds in its queue. `agent_idle` says the agent
    /// was at its prompt (or gone) on this read, with the log read to its end.
    pub fn reconcile(&mut self, transcript: Option<&Transcript>, agent_idle: bool) -> Reconciled {
        let mut found = Reconciled::default();
        if self.messages.is_empty() {
            return found;
        }
        // The core's outbox, each message's id its place here plus one.
        let core = AgentOutbox::of(
            (1..)
                .zip(&self.messages)
                .map(|(id, message)| message.core(id))
                .collect(),
        );
        let read = match transcript {
            Some(t) => core.reconciled_log(
                &t.entries,
                &t.queued,
                count(t.taken_back_messages),
                agent_idle,
            ),
            None => core.reconciled_log(&[], &[], 0, agent_idle),
        };
        let mut mine: Vec<Option<Message>> = std::mem::take(&mut self.messages)
            .into_iter()
            .map(Some)
            .collect();
        let mut take = |id: i32| {
            usize::try_from(id - 1)
                .ok()
                .and_then(|index| mine.get_mut(index))
                .and_then(Option::take)
        };
        for (id, ordinal) in read.landed {
            if let Some(message) = take(id) {
                found
                    .landed
                    .push((message, usize::try_from(ordinal).unwrap_or(0)));
            }
        }
        for lost in read.lost {
            if let Some(message) = take(lost.id) {
                found.lost.push(message);
            }
        }
        for next in read.outbox.messages {
            if let Some(mut message) = take(next.id) {
                message.state = State::of(next.state);
                message.misses = usize::try_from(next.misses).unwrap_or(0);
                self.messages.push(message);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::Entry;

    fn transcript(users: &[&str], queued: &[&str], taken_back: usize) -> Transcript {
        Transcript {
            title: None,
            entries: users
                .iter()
                .map(|u| Entry::new(EntryKind::User, u.to_string()))
                .collect(),
            run: Default::default(),
            queued: queued.iter().map(|q| q.to_string()).collect(),
            taken_back_messages: taken_back,
            background: Vec::new(),
            call: Default::default(),
        }
    }

    #[test]
    fn a_message_lands_when_the_log_shows_it_after_its_place() {
        let mut outbox = Outbox::default();
        let before = transcript(&["fix it"], &[], 0);
        outbox.add("om_1", "fix it", State::Sent, Some(&before));
        // The earlier "fix it" is not this one.
        assert!(outbox.reconcile(Some(&before), false).landed.is_empty());
        let after = transcript(&["fix it", "fix   it"], &[], 0);
        let found = outbox.reconcile(Some(&after), false);
        assert_eq!(found.landed.len(), 1);
        assert_eq!(found.landed[0].1, 1);
        assert!(outbox.is_empty());
    }

    #[test]
    fn a_busy_agent_queues_it() {
        let mut outbox = Outbox::default();
        outbox.add("om_1", "next", State::Sent, None);
        outbox.reconcile(Some(&transcript(&[], &["next"], 0)), false);
        assert_eq!(outbox.messages[0].state, State::Queued);
    }

    #[test]
    fn a_message_the_idle_agent_never_logs_is_lost() {
        let mut outbox = Outbox::default();
        outbox.add("om_1", "/clear", State::Sent, None);
        for _ in 0..AgentOutbox::MISS_LIMIT - 1 {
            assert!(
                outbox
                    .reconcile(Some(&transcript(&[], &[], 0)), true)
                    .lost
                    .is_empty()
            );
        }
        assert_eq!(
            outbox
                .reconcile(Some(&transcript(&[], &[], 0)), true)
                .lost
                .len(),
            1
        );
    }

    #[test]
    fn a_taken_back_message_moves_the_place_up() {
        let mut outbox = Outbox::default();
        outbox.add(
            "om_1",
            "again",
            State::Sent,
            Some(&transcript(&["first"], &[], 0)),
        );
        // "first" was taken back (Esc), and "again" took its place.
        let found = outbox.reconcile(Some(&transcript(&["again"], &[], 1)), false);
        assert_eq!(found.landed[0].1, 0);
    }

    #[test]
    fn waiting_messages_stay() {
        let mut outbox = Outbox::default();
        outbox.add("om_1", "hi", State::Waiting, None);
        let found = outbox.reconcile(Some(&transcript(&["hi"], &[], 0)), true);
        assert!(found.landed.is_empty() && found.lost.is_empty());
        assert_eq!(outbox.messages.len(), 1);
    }

    #[test]
    fn normalizes_and_matches_as_the_apps_do() {
        assert_eq!(AgentOutbox::normalized("a  b\n c "), "a b c");
        assert_eq!(
            AgentOutbox::normalized(r#"<pasted_content id="x">hello</pasted_content> there"#),
            "hello there"
        );
        assert_eq!(
            AgentOutbox::normalized("a <b> <pasted_contents> c"),
            "a <b> <pasted_contents> c"
        );
        assert!(AgentOutbox::matches(
            "long message…",
            "long message that goes on"
        ));
        assert!(!AgentOutbox::matches("other…", "long message"));
        assert!(!AgentOutbox::matches("…", "anything"));
    }
}
