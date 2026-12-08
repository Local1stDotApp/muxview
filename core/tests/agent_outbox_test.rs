// Port of agent/AgentOutboxTest.kt in
// android/agent-core/src/test/kotlin/app/local1st/muxview, itself a port of
// `apple/Tests/MuxviewCoreTests/AgentOutboxTests.swift`.

use muxview_core::prelude::*;

type State = AgentOutboxState;

fn log(users: &[&str], queued: &[&str]) -> SessionTranscript {
    let entries = users
        .iter()
        .flat_map(|user| {
            [
                SessionTranscriptEntry::new(SessionTranscriptEntryKind::User, *user),
                SessionTranscriptEntry::new(
                    SessionTranscriptEntryKind::Assistant,
                    format!("Answer to {user}"),
                ),
            ]
        })
        .collect();
    SessionTranscript {
        queued: queued.iter().map(|q| q.to_string()).collect(),
        ..SessionTranscript::new(SessionTranscriptAgent::ClaudeCode, None, entries)
    }
}

#[test]
fn sent_message_leaves_when_the_log_has_it() {
    let before = log(&["Hello"], &[]);
    let (mut outbox, id) =
        AgentOutbox::default().add("Run  the\ntests", State::Sending, Some(&before));
    // On its way: nothing in the log yet.
    outbox = outbox.reconciled(Some(&before), true);
    assert_eq!(outbox.state(id), Some(State::Sending));
    outbox = outbox
        .with_state(State::Sent, id)
        .reconciled(Some(&before), false);
    assert_eq!(outbox.state(id), Some(State::Sent));
    // The log keeps it with its own spacing.
    outbox = outbox.reconciled(Some(&log(&["Hello", "Run the tests"], &[])), false);
    assert!(outbox.is_empty());
}

#[test]
fn an_earlier_identical_message_is_not_this_one() {
    let before = log(&["yes"], &[]);
    let (mut outbox, id) = AgentOutbox::default().add("yes", State::Sent, Some(&before));
    outbox = outbox.reconciled(Some(&before), false);
    assert_eq!(outbox.state(id), Some(State::Sent));
    outbox = outbox.reconciled(Some(&log(&["yes", "yes"], &[])), false);
    assert!(outbox.is_empty());
}

#[test]
fn two_identical_messages_each_need_their_own_line() {
    let before = log(&[], &[]);
    let (one, first) = AgentOutbox::default().add("go on", State::Sent, Some(&before));
    let (two, second) = one.add("go on", State::Sent, Some(&before));
    let outbox = two.reconciled(Some(&log(&["go on"], &[])), false);
    assert_eq!(outbox.state(first), None);
    assert_eq!(outbox.state(second), Some(State::Sent));
}

#[test]
fn busy_agent_queues_it_then_reads_it() {
    let before = log(&["Fix the build"], &[]);
    let (mut outbox, id) =
        AgentOutbox::default().add("Also run the tests", State::Sent, Some(&before));
    outbox = outbox.reconciled(
        Some(&log(&["Fix the build"], &["Also run the tests"])),
        false,
    );
    assert_eq!(outbox.state(id), Some(State::Queued));
    // Off the queue, its line not read yet.
    outbox = outbox.reconciled(Some(&log(&["Fix the build"], &[])), false);
    assert_eq!(outbox.state(id), Some(State::Sent));
    outbox = outbox.reconciled(
        Some(&log(&["Fix the build", "Also run the tests"], &[])),
        false,
    );
    assert!(outbox.is_empty());
}

#[test]
fn message_still_sending_is_not_marked_queued() {
    let (mut outbox, id) = AgentOutbox::default().add("Later", State::Sending, None);
    outbox = outbox.reconciled(Some(&log(&[], &["Later"])), false);
    assert_eq!(outbox.state(id), Some(State::Sending));
}

#[test]
fn idle_agent_without_the_message_lets_it_go() {
    let before = log(&["Hello"], &[]);
    let (mut outbox, id) = AgentOutbox::default().add("/clear", State::Sent, Some(&before));
    for _ in 0..AgentOutbox::MISS_LIMIT - 1 {
        outbox = outbox.reconciled(Some(&before), true);
        assert_eq!(outbox.state(id), Some(State::Sent));
    }
    // A busy read in between starts the count again.
    outbox = outbox.reconciled(Some(&before), false);
    for _ in 0..AgentOutbox::MISS_LIMIT - 1 {
        outbox = outbox.reconciled(Some(&before), true);
    }
    assert_eq!(outbox.state(id), Some(State::Sent));
    outbox = outbox.reconciled(Some(&before), true);
    assert!(outbox.is_empty());
}

#[test]
fn waiting_message_stays_until_sent() {
    let (mut outbox, id) = AgentOutbox::default().add("Start here", State::Waiting, None);
    for _ in 0..5 {
        outbox = outbox.reconciled(None, true);
    }
    assert_eq!(outbox.state(id), Some(State::Waiting));
    outbox = outbox
        .with_state(State::Sent, id)
        .reconciled(Some(&log(&["Start here"], &[])), false);
    assert!(outbox.is_empty());
}

#[test]
fn paste_tags_around_the_logged_message_still_match() {
    let wrapped = "<pasted_content id=\"313e\">\nAlso run the tests\n</pasted_content id=\"313e\">";
    let (mut outbox, id) = AgentOutbox::default().add("Also run the tests", State::Sent, None);
    outbox = outbox.reconciled(Some(&log(&[], &[wrapped])), false);
    assert_eq!(outbox.state(id), Some(State::Queued));
    outbox = outbox.reconciled(Some(&log(&[wrapped], &[])), false);
    assert!(outbox.is_empty());
}

#[test]
fn clipped_long_message_still_matches() {
    let long = "word ".repeat(5000);
    let (outbox, _) = AgentOutbox::default().add(&long, State::Sent, None);
    let clipped =
        SessionTranscriptScanner::clipped(kt::trim(&long), SessionTranscriptScanner::MESSAGE_LIMIT);
    assert!(
        outbox
            .reconciled(Some(&log(&[&clipped], &[])), false)
            .is_empty()
    );
}

// Stopped before its answer, Claude Code takes a message back; the one
// sent after it follows the same line and takes its place in the log, so
// the log has no more of the person's messages than before.
#[test]
fn a_message_sent_after_stop_takes_the_stopped_ones_place() {
    let start = [
        r#"{"parentUuid":null,"type":"user","message":{"role":"user","content":"Ship it"},"uuid":"u1"}"#,
        r#"{"parentUuid":"u1","type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Shipped."}]},"uuid":"a1"}"#,
        r#"{"parentUuid":"a1","type":"user","message":{"role":"user","content":"Fix the typo in teh title"},"uuid":"u2"}"#,
    ];
    let stopped = SessionTranscript::parse(&start.join("\n")).expect("a transcript");
    let (mut outbox, id) =
        AgentOutbox::default().add("Fix the typo in the title", State::Sent, Some(&stopped));
    outbox = outbox.reconciled(Some(&stopped), false);
    assert_eq!(outbox.state(id), Some(State::Sent));
    let mut lines = start.to_vec();
    lines.push(r#"{"parentUuid":"a1","type":"user","message":{"role":"user","content":"Fix the typo in the title"},"uuid":"u3"}"#);
    let resent = SessionTranscript::parse(&lines.join("\n")).expect("a transcript");
    assert_eq!(resent.taken_back_messages, 1);
    assert_eq!(
        resent
            .entries
            .iter()
            .filter(|entry| entry.kind == SessionTranscriptEntryKind::User)
            .count(),
        2
    );
    assert!(outbox.reconciled(Some(&resent), false).is_empty());
}

#[test]
fn the_stopped_line_is_not_the_message_sent_again_unchanged() {
    let first = r#"{"parentUuid":null,"type":"user","message":{"role":"user","content":"Go on"},"uuid":"u1"}"#;
    let stopped = SessionTranscript::parse(first).expect("a transcript");
    let (mut outbox, id) = AgentOutbox::default().add("Go on", State::Sent, Some(&stopped));
    // The stopped line still in the log reads the same, but came first.
    outbox = outbox.reconciled(Some(&stopped), false);
    assert_eq!(outbox.state(id), Some(State::Sent));
    let again = r#"{"parentUuid":null,"type":"user","message":{"role":"user","content":"Go on"},"uuid":"u2"}"#;
    let resent = SessionTranscript::parse(&format!("{first}\n{again}")).expect("a transcript");
    assert!(outbox.reconciled(Some(&resent), false).is_empty());
}
