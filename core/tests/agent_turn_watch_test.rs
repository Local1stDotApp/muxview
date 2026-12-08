// Port of agent/AgentTurnWatchTest.kt in
// android/agent-core/src/test/kotlin/app/local1st/muxview, itself a port of
// `apple/Tests/MuxviewCoreTests/AgentTurnWatchTests.swift`.

use muxview_core::prelude::*;

type Ending = AgentTurnWatchEnding;
type Kind = SessionTranscriptEntryKind;

fn entry(kind: Kind, text: &str) -> SessionTranscriptEntry {
    SessionTranscriptEntry::new(kind, text)
}

fn tool(name: &str) -> Kind {
    Kind::Tool { name: name.into() }
}

fn result() -> Kind {
    Kind::ToolResult { failed: false }
}

fn log(entries: Vec<SessionTranscriptEntry>) -> SessionTranscript {
    log_of(entries, SessionTranscriptAgent::ClaudeCode)
}

fn log_of(
    entries: Vec<SessionTranscriptEntry>,
    agent: SessionTranscriptAgent,
) -> SessionTranscript {
    SessionTranscript::new(agent, None, entries)
}

fn earlier() -> Vec<SessionTranscriptEntry> {
    vec![entry(Kind::User, "Hello"), entry(Kind::Assistant, "Hi.")]
}

fn earlier_and(more: Vec<SessionTranscriptEntry>) -> Vec<SessionTranscriptEntry> {
    let mut entries = earlier();
    entries.extend(more);
    entries
}

fn none() -> IndexSet<i32> {
    IndexSet::new()
}

fn ids(ids: &[i32]) -> IndexSet<i32> {
    ids.iter().copied().collect()
}

const IDLE: Option<HerdrAgentStatus> = Some(HerdrAgentStatus::Idle);
const WORKING: Option<HerdrAgentStatus> = Some(HerdrAgentStatus::Working);

#[test]
fn a_turn_that_ends_with_its_answer_counts_once() {
    let mut watch = AgentTurnWatch::default().sent("Run  the\ntests", Some(1), false);
    watch = watch.looked(WORKING, Some(&log(earlier())), &none());
    assert_eq!(watch.finished, 0);
    let answered = log(earlier_and(vec![
        entry(Kind::User, "Run the tests"),
        entry(Kind::Thinking, "Which runner?"),
        entry(tool("Bash"), "make test"),
        entry(result(), "ok"),
        entry(Kind::Assistant, "All 42 pass."),
        entry(Kind::Turn { at_millis: None }, "Cooked for 9s"),
    ]));
    watch = watch.looked(IDLE, Some(&answered), &none());
    assert_eq!(watch.finished, 1);
    assert_eq!(watch.awaiting, None);
    // Later looks at the same answer add nothing.
    assert_eq!(watch.looked(IDLE, Some(&answered), &none()).finished, 1);
}

#[test]
fn a_turn_faster_than_a_look_counts_once_the_log_has_the_message() {
    let answered = log(earlier_and(vec![
        entry(Kind::User, "Say hi"),
        entry(Kind::Assistant, "Hi!"),
    ]));
    let watch = AgentTurnWatch::default()
        .sent("Say hi", Some(7), false)
        .looked(IDLE, Some(&answered), &ids(&[7]));
    assert_eq!(watch.finished, 1);
}

#[test]
fn a_message_already_in_the_log_when_the_send_returned_has_begun() {
    let answered = log(earlier_and(vec![
        entry(Kind::User, "Say hi"),
        entry(Kind::Assistant, "Hi!"),
    ]));
    let watch = AgentTurnWatch::default()
        .sent("Say hi", Some(7), true)
        .looked(Some(HerdrAgentStatus::Done), Some(&answered), &none());
    assert_eq!(watch.finished, 1);
}

/// "go on" after "go on": the answer to the first is not the second's.
#[test]
fn the_same_words_as_the_turn_before_wait_for_the_new_turn() {
    let before = vec![
        entry(Kind::User, "go on"),
        entry(Kind::Assistant, "Step one done."),
    ];
    let mut watch = AgentTurnWatch::default().sent("go on", Some(2), false);
    watch = watch
        .looked(IDLE, Some(&log(before.clone())), &none())
        .looked(IDLE, Some(&log(before.clone())), &none());
    assert_eq!(watch.finished, 0);
    let mut entries = before;
    entries.extend([
        entry(Kind::User, "go on"),
        entry(Kind::Assistant, "Step two done."),
    ]);
    let after = log(entries);
    assert_eq!(watch.looked(IDLE, Some(&after), &ids(&[2])).finished, 1);
}

#[test]
fn stop_from_the_app_does_not_count() {
    let mut watch = AgentTurnWatch::default()
        .sent("Refactor the cache", Some(3), false)
        .looked(WORKING, Some(&log(earlier())), &none());
    watch = watch.cancelled();
    let answered = log(earlier_and(vec![
        entry(Kind::User, "Refactor the cache"),
        entry(Kind::Assistant, "Partly done."),
    ]));
    assert_eq!(watch.looked(IDLE, Some(&answered), &none()).finished, 0);
}

#[test]
fn a_question_keeps_the_turn_going() {
    let mut watch = AgentTurnWatch::default().sent("Create hello.txt", Some(4), false);
    for _ in 0..AgentTurnWatch::RESTING_LIMIT + 2 {
        watch = watch.looked(
            Some(HerdrAgentStatus::Blocked),
            Some(&log(earlier_and(vec![entry(
                Kind::User,
                "Create hello.txt",
            )]))),
            &none(),
        );
    }
    assert!(watch.awaiting.is_some());
    let answered = log(earlier_and(vec![
        entry(Kind::User, "Create hello.txt"),
        entry(tool("Write"), "hello.txt"),
        entry(result(), "1 line"),
        entry(Kind::Assistant, "Created hello.txt."),
    ]));
    assert_eq!(watch.looked(IDLE, Some(&answered), &none()).finished, 1);
}

/// Esc at the desk, or "No" to a permission prompt: Claude Code writes
/// "[Request interrupted by user for tool use]" under the refused call.
#[test]
fn a_turn_stopped_at_the_desk_does_not_count() {
    let lines = [
        r#"{"type":"user","message":{"role":"user","content":"Fix the crash"},"uuid":"u1"}"#,
        r#"{"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"Looking at the log."}]},"uuid":"a1"}"#,
        r#"{"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"rm -rf build"}}]},"uuid":"a2"}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"The user doesn't want to proceed with this tool use."}]},"uuid":"u2"}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]},"uuid":"u3"}"#,
    ];
    let stopped = SessionTranscript::parse(&lines.join("\n")).expect("a transcript");
    assert_eq!(
        AgentTurnWatch::ending(Some(&stopped), "Fix the crash"),
        Ending::Stopped
    );
    let watch = AgentTurnWatch::default()
        .sent("Fix the crash", Some(5), true)
        .looked(IDLE, Some(&stopped), &none());
    assert_eq!(watch.awaiting, None);
    assert_eq!(watch.finished, 0);
}

/// Claude Code writes an API error as an answer of its own.
#[test]
fn a_turn_that_ends_in_an_error_does_not_count() {
    let lines = [
        r#"{"type":"user","message":{"role":"user","content":"Fix it"},"uuid":"u1"}"#,
        r#"{"type":"assistant","isApiErrorMessage":true,"message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"API Error: 529 Overloaded"}]},"uuid":"a1"}"#,
    ];
    let failed = SessionTranscript::parse(&lines.join("\n")).expect("a transcript");
    assert_eq!(
        AgentTurnWatch::ending(Some(&failed), "Fix it"),
        Ending::Stopped
    );
    assert_eq!(
        AgentTurnWatch::ending(
            Some(&log(vec![
                entry(Kind::User, "Fix it"),
                entry(Kind::Assistant, "API Error: Request timed out"),
            ])),
            "Fix it",
        ),
        Ending::Stopped
    );
}

#[test]
fn codex_interrupted_or_failed_turns_do_not_count() {
    let lines = [
        r#"{"timestamp":"2026-11-15T02:43:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Run the build"}]}}"#,
        r#"{"timestamp":"2026-11-15T02:43:01.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Starting the build."}]}}"#,
        r#"{"timestamp":"2026-11-15T02:43:10.000Z","type":"event_msg","payload":{"type":"turn_aborted","turn_id":"t1","reason":"interrupted"}}"#,
    ];
    let aborted = SessionTranscript::parse(&lines.join("\n")).expect("a transcript");
    assert_eq!(
        AgentTurnWatch::ending(Some(&aborted), "Run the build"),
        Ending::Stopped
    );
    let codex = SessionTranscriptAgent::Codex;
    let limit = log_of(
        vec![
            entry(Kind::User, "Run the build"),
            SessionTranscriptEntry {
                mark: Some("■".into()),
                ..entry(Kind::Note, "You've hit your usage limit.")
            },
        ],
        codex,
    );
    assert_eq!(
        AgentTurnWatch::ending(Some(&limit), "Run the build"),
        Ending::Stopped
    );
    let answered = log_of(
        vec![
            entry(Kind::User, "Run the build"),
            entry(Kind::Assistant, "The build passes."),
            entry(Kind::Turn { at_millis: None }, "Worked for 1m 50s"),
        ],
        codex,
    );
    assert_eq!(
        AgentTurnWatch::ending(Some(&answered), "Run the build"),
        Ending::Answered
    );
}

#[test]
fn a_turn_ending_in_a_call_or_without_an_answer_is_still_open() {
    assert_eq!(
        AgentTurnWatch::ending(Some(&log(vec![entry(Kind::User, "Go")])), "Go"),
        Ending::Open
    );
    assert_eq!(
        AgentTurnWatch::ending(
            Some(&log(vec![
                entry(Kind::User, "Go"),
                entry(tool("Bash"), "ls")
            ])),
            "Go"
        ),
        Ending::Open
    );
    // Another message is the log's latest: not this turn's answer.
    assert_eq!(
        AgentTurnWatch::ending(
            Some(&log(vec![
                entry(Kind::User, "Go"),
                entry(Kind::Assistant, "Gone."),
            ])),
            "Stop"
        ),
        Ending::Open
    );
    assert_eq!(AgentTurnWatch::ending(None, "Go"), Ending::Open);
    // The log keeps the start of a long message, cut with an ellipsis.
    assert_eq!(
        AgentTurnWatch::ending(
            Some(&log(vec![
                entry(Kind::User, "Explain the cache…"),
                entry(Kind::Assistant, "Sure."),
            ])),
            "Explain the cache eviction order in detail",
        ),
        Ending::Answered
    );
}

/// A command the log never shows (`/model`): after a few resting looks the
/// watch lets it go.
#[test]
fn a_message_the_log_never_shows_is_let_go() {
    let mut watch = AgentTurnWatch::default().sent("/model", Some(6), false);
    for _ in 0..AgentTurnWatch::RESTING_LIMIT - 1 {
        watch = watch.looked(IDLE, Some(&log(earlier())), &none());
        assert!(watch.awaiting.is_some());
    }
    assert_eq!(
        watch.looked(IDLE, Some(&log(earlier())), &none()).awaiting,
        None
    );
}

#[test]
fn the_agent_going_away_ends_the_turn_uncounted() {
    let gone = AgentTurnWatch::default()
        .sent("Run it", Some(8), false)
        .looked(WORKING, Some(&log(earlier())), &none())
        .looked(None, Some(&log(earlier())), &none());
    assert_eq!(gone.awaiting, None);
    // An unknown state waits.
    assert!(
        AgentTurnWatch::default()
            .sent("Run it", Some(9), false)
            .looked(
                Some(HerdrAgentStatus::Unknown),
                Some(&log(earlier())),
                &none()
            )
            .awaiting
            .is_some()
    );
}

#[test]
fn outbox_reports_the_messages_it_found_in_the_log() {
    let before = log(earlier());
    let (outbox, id) = AgentOutbox::default().add("Say hi", AgentOutboxState::Sent, Some(&before));
    let (still, none) = outbox.reconciling(Some(&before), false);
    assert!(none.is_empty());
    let (empty, landed) = still.reconciling(
        Some(&log(earlier_and(vec![entry(Kind::User, "Say hi")]))),
        false,
    );
    assert_eq!(landed, ids(&[id]));
    assert!(empty.is_empty());
}
