// Claude Code takes a message back when it is stopped before it answers (the
// message goes back into its input box) and on a rewind; the log keeps the
// old line, and the next message follows the same line it did. Shapes from
// Claude Code 2.1.325 logs, 2026-11-14.

use SessionTranscriptEntryKind as Kind;
use muxview_core::prelude::*;

fn entry(kind: Kind, text: &str) -> SessionTranscriptEntry {
    SessionTranscriptEntry::new(kind, text)
}

fn user(uuid: &str, parent: Option<&str>, text: &str) -> String {
    let parent_json = parent
        .map(|it| format!("\"{it}\""))
        .unwrap_or_else(|| "null".to_string());
    format!(
        r#"{{"parentUuid":{parent_json},"isSidechain":false,"type":"user","message":{{"role":"user","content":"{text}"}},"uuid":"{uuid}"}}"#
    )
}

fn assistant(uuid: &str, parent: &str, text: &str) -> String {
    format!(
        r#"{{"parentUuid":"{parent}","isSidechain":false,"type":"assistant","message":{{"model":"claude-opus-5-5","role":"assistant","content":[{{"type":"text","text":"{text}"}}]}},"uuid":"{uuid}"}}"#
    )
}

fn parse(lines: &[String]) -> Vec<SessionTranscriptEntry> {
    let whole = SessionTranscript::parse(&lines.join("\n")).unwrap().entries;
    // Read line by line, as a growing log is, the same.
    let mut scanner = SessionTranscriptScanner::new();
    for line in lines {
        let bytes = format!("{line}\n").into_bytes();
        scanner.feed(&bytes);
    }
    assert_eq!(
        Some(whole.clone()),
        scanner.finish(None, false).map(|it| it.entries)
    );
    whole
}

#[test]
fn a_message_stopped_before_its_answer_leaves_for_the_one_sent_again() {
    let entries = parse(&[
        user("u1", None, "Ship it"),
        assistant("a1", "u1", "Shipped."),
        r#"{"parentUuid":"a1","type":"system","subtype":"turn_duration","durationMs":4000,"uuid":"s1"}"#.to_string(),
        user("u2", Some("s1"), "Why is the input box so fragile"),
        r#"{"type":"last-prompt","lastPrompt":"Why is the input box so fragile","sessionId":"s"}"#.to_string(),
        user("u3", Some("s1"), "Is the input box fixed? Why was it so fragile"),
        assistant("a3", "u3", "Fixed."),
    ]);
    assert_eq!(
        vec![
            entry(Kind::User, "Ship it"),
            entry(Kind::Assistant, "Shipped."),
            entry(Kind::Turn { at_millis: None }, "Sautéed for 4s"),
            entry(Kind::User, "Is the input box fixed? Why was it so fragile"),
            entry(Kind::Assistant, "Fixed."),
        ],
        entries
    );
}

#[test]
fn stopped_first_messages_all_follow_the_start() {
    let entries = parse(&[
        user("u1", None, "Write a story"),
        user("u2", None, "Write a short story"),
        user("u3", None, "Reply with OK"),
        assistant("a3", "u3", "OK"),
    ]);
    assert_eq!(
        vec![
            entry(Kind::User, "Reply with OK"),
            entry(Kind::Assistant, "OK")
        ],
        entries
    );
}

#[test]
fn a_rewind_drops_the_turns_after_the_point_it_went_back_to() {
    let entries = parse(&[
        user("u1", None, "Plan the release"),
        assistant("a1", "u1", "Here is a plan."),
        user("u2", Some("a1"), "Do step one"),
        assistant("a2", "u2", "Done with step one."),
        user("u3", Some("a2"), "Do step two"),
        assistant("a3", "u3", "Done with step two."),
        user("u4", Some("a1"), "Do step three first"),
        assistant("a4", "u4", "Done with step three."),
    ]);
    assert_eq!(
        vec![
            entry(Kind::User, "Plan the release"),
            entry(Kind::Assistant, "Here is a plan."),
            entry(Kind::User, "Do step three first"),
            entry(Kind::Assistant, "Done with step three."),
        ],
        entries
    );
}

/// Claude Code goes on from the line in front of a message that was stopped
/// before its answer: with a command, with work in the background that reports
/// back, or with a note. The next message then follows that. Seen with Claude
/// Code 2.1.358, 2026-12-25.
#[test]
fn a_stopped_message_leaves_for_what_claude_code_does_next() {
    let caveat = r#"{"parentUuid":"a1","type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>Run directly in Claude Code.</local-command-caveat>"},"uuid":"c1"}"#;
    let command = user("c2", Some("c1"), "<command-name>/effort</command-name>");
    let printed = user(
        "c3",
        Some("c2"),
        "<local-command-stdout>Set effort level to max (this session only)</local-command-stdout>",
    );
    let notice = |parent: &str| {
        user(
            "n1",
            Some(parent),
            "<task-notification><task-id>w1</task-id><status>completed</status><summary>Workflow done</summary></task-notification>",
        )
    };
    let note = r#"{"parentUuid":"a1","type":"system","subtype":"informational","content":"Workflow saved","uuid":"i1"}"#;
    let start = [
        user("u1", None, "Plant the beans"),
        assistant("a1", "u1", "Planted."),
        user("u2", Some("a1"), "Water them"),
    ];
    let after = |lines: &[String]| {
        let entries = parse(&[&start[..], lines].concat());
        let texts = entries.iter().map(|it| it.text.clone());
        texts.collect::<Vec<_>>()
    };
    let shown = ["Plant the beans", "Planted."];
    assert_eq!(
        [
            &shown[..],
            &[
                "/effort",
                "Set effort level to max (this session only)",
                "Water them well"
            ]
        ]
        .concat(),
        after(&[
            caveat.into(),
            command,
            printed,
            user("u3", Some("c3"), "Water them well")
        ])
    );
    assert_eq!(
        [&shown[..], &["Workflow done"]].concat(),
        after(&[notice("a1")])
    );
    assert_eq!(
        [&shown[..], &["Workflow saved", "Workflow done"]].concat(),
        after(&[note.into(), notice("i1")])
    );
    // One that was answered stays, and so does one in its turn.
    let answered = assistant("a2", "u2", "Watered.");
    assert_eq!(
        [&shown[..], &["Water them", "Watered.", "Workflow done"]].concat(),
        after(&[answered, notice("a1")])
    );
    assert_eq!(
        [&shown[..], &["Water them", "Workflow done"]].concat(),
        after(&[notice("u2")])
    );
}

#[test]
fn the_same_line_written_twice_is_not_a_take_back() {
    let entries = parse(&[
        user("u1", None, "Hello"),
        assistant("a1", "u1", "Hi."),
        user("u1", None, "Hello"),
    ]);
    assert_eq!(&entry(Kind::User, "Hello"), entries.first().unwrap());
    assert_eq!(3, entries.len());
}

#[test]
fn tool_results_and_logs_without_parents_are_left_alone() {
    let entries = parse(&[
        r#"{"type":"user","message":{"role":"user","content":"One"}}"#.to_string(),
        r#"{"type":"user","message":{"role":"user","content":"Two"}}"#.to_string(),
        user("u1", None, "Three"),
        r#"{"parentUuid":"u1","type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]},"uuid":"a1"}"#.to_string(),
        r#"{"parentUuid":"a1","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a.txt"}]},"uuid":"r1"}"#.to_string(),
        r#"{"parentUuid":"a1","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","content":"b.txt"}]},"uuid":"r2"}"#.to_string(),
    ]);
    assert_eq!(
        vec![
            entry(Kind::User, "One"),
            entry(Kind::User, "Two"),
            entry(Kind::User, "Three"),
            entry(
                Kind::Tool {
                    name: "Bash".to_string()
                },
                "ls"
            ),
            entry(Kind::ToolResult { failed: false }, "a.txt"),
            entry(Kind::ToolResult { failed: false }, "b.txt"),
        ],
        entries
    );
}

#[test]
fn a_compaction_break_in_front_of_a_stopped_message_stays() {
    let entries = parse(&[
        user("u1", None, "Ship it"),
        assistant("a1", "u1", "Shipped."),
        r#"{"parentUuid":null,"logicalParentUuid":"a1","type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto"},"uuid":"b1"}"#.to_string(),
        r#"{"parentUuid":"b1","type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nShipped the release."},"uuid":"c1"}"#.to_string(),
        user("u2", Some("c1"), "Next thnig"),
        user("u3", Some("c1"), "Next thing"),
        assistant("a3", "u3", "On it."),
    ]);
    assert_eq!(
        vec![
            entry(Kind::User, "Ship it"),
            entry(Kind::Assistant, "Shipped."),
            entry(Kind::Compacted { automatic: true }, "Shipped the release."),
            entry(Kind::User, "Next thing"),
            entry(Kind::Assistant, "On it."),
        ],
        entries
    );
}
