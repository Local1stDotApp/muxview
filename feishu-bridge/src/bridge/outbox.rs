//! Messages typed in Feishu that the session log does not show yet: the
//! apps' `AgentOutbox` (apple/Sources/MuxviewCore/Agents/AgentOutbox.swift), kept
//! in step with it.
//!
//! The agent writes a message into its log only once it takes it: at once
//! at its prompt, after its current step when it is busy. Until then the
//! message waits here with a mark on it in Feishu. A message leaves when the
//! log shows it as the person's, at or after the place it was typed, and the
//! log's line says which of the log's messages came from Feishu, so they are
//! not posted again as typed at the desk.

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

/// A sent message the agent sat idle over this many reads in a row went
/// somewhere the log does not show, and leaves.
pub const MISS_LIMIT: usize = 3;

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
        let taken_back = transcript.map_or(0, |t| t.taken_back_messages);
        let earliest = |m: &Message| {
            m.after
                .saturating_sub(taken_back.saturating_sub(m.taken_back))
        };
        let first = self.messages.iter().map(earliest).min().unwrap_or(0);
        let mut logged: Vec<(usize, String)> = Vec::new();
        let mut ordinal = 0;
        for entry in transcript.map(|t| t.entries.as_slice()).unwrap_or_default() {
            if entry.kind != EntryKind::User {
                continue;
            }
            if ordinal >= first {
                logged.push((ordinal, normalized(&entry.text)));
            }
            ordinal += 1;
        }
        let mut claimed: Vec<usize> = Vec::new();
        let mut queue: Vec<String> = transcript
            .map(|t| t.queued.iter().map(|q| normalized(q)).collect())
            .unwrap_or_default();
        let mut kept = Vec::new();
        for mut message in std::mem::take(&mut self.messages) {
            if message.state == State::Waiting {
                kept.push(message);
                continue;
            }
            let text = normalized(&message.text);
            let place = earliest(&message);
            if let Some((ordinal, _)) = logged
                .iter()
                .find(|(o, t)| *o >= place && !claimed.contains(o) && matches(t, &text))
            {
                // In the conversation now; the log's own line takes its place.
                claimed.push(*ordinal);
                found.landed.push((message, *ordinal));
                continue;
            }
            if message.state != State::Sending
                && let Some(index) = queue.iter().position(|q| matches(q, &text))
            {
                queue.remove(index);
                message.state = State::Queued;
                message.misses = 0;
                kept.push(message);
                continue;
            }
            if message.state == State::Queued {
                // Read off the queue; its line in the conversation may be a read away.
                message.state = State::Sent;
            }
            if message.state == State::Sent {
                message.misses = if agent_idle { message.misses + 1 } else { 0 };
                if message.misses >= MISS_LIMIT {
                    found.lost.push(message);
                    continue;
                }
            }
            kept.push(message);
        }
        self.messages = kept;
        found
    }
}

/// Runs of spaces and line breaks as one space: the agent may keep what
/// was typed with different spacing. Claude Code 2.1.3xx also logs a
/// message Herdr types in, and its queue, inside `<pasted_content id="…">`
/// tags; they are not part of what was typed.
pub fn normalized(text: &str) -> String {
    let mut text = text.to_string();
    if text.contains("pasted_content") {
        text = strip_pasted_tags(&text);
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Without `<pasted_content …>` and `</pasted_content>`, each a space.
fn strip_pasted_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let name = tail.strip_prefix("</").unwrap_or(&tail[1..]);
        let is_tag = name
            .strip_prefix("pasted_content")
            .is_some_and(|after| after.starts_with(|c: char| c == '>' || c.is_whitespace()));
        match (is_tag, tail.find('>')) {
            (true, Some(end)) => {
                out.push(' ');
                rest = &tail[end + 1..];
            }
            _ => {
                out.push('<');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The log keeps the start of a long message, cut with an ellipsis.
pub fn matches(logged: &str, typed: &str) -> bool {
    if logged == typed {
        return true;
    }
    let Some(start) = logged.strip_suffix('…') else {
        return false;
    };
    let start = start.trim();
    !start.is_empty() && typed.starts_with(start)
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
        for _ in 0..MISS_LIMIT - 1 {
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
        assert_eq!(normalized("a  b\n c "), "a b c");
        assert_eq!(
            normalized(r#"<pasted_content id="x">hello</pasted_content> there"#),
            "hello there"
        );
        assert_eq!(
            normalized("a <b> <pasted_contents> c"),
            "a <b> <pasted_contents> c"
        );
        assert!(matches("long message…", "long message that goes on"));
        assert!(!matches("other…", "long message"));
        assert!(!matches("…", "anything"));
    }
}
