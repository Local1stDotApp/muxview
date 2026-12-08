// Port of SessionTranscriptBackgroundTest.kt, itself a port of
// `SessionTranscriptBackgroundTests` in
// `apple/Tests/MuxviewCoreTests/ClaudeScreensTests.swift`: lines shaped as
// Claude Code 2.1.325 writes them.

use SessionTranscriptEntryKind as Kind;
use muxview_core::prelude::*;

fn started() -> Vec<String> {
    vec![
        r#"{"type":"user","uuid":"u1","parentUuid":null,"message":{"role":"user","content":"Run the tests and check the docs"}}"#.to_string(),
        [
            r#"{"type":"assistant","uuid":"a1","message":{"role":"assistant","model":"claude-opus-5-5","content":["#,
            r#"{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"swift test","description":"Run the tests","run_in_background":true}},"#,
            r#"{"type":"tool_use","id":"toolu_2","name":"Agent","input":{"description":"Check the docs","prompt":"…","run_in_background":true}}]}}"#,
        ]
        .concat(),
        [
            r#"{"type":"user","uuid":"r1","toolUseResult":{"stdout":"","backgroundTaskId":"bk1"},"message":{"role":"user","content":["#,
            r#"{"type":"tool_result","tool_use_id":"toolu_1","content":"Command running in background with ID: bk1."}]}}"#,
        ]
        .concat(),
        [
            r#"{"type":"user","uuid":"r2","toolUseResult":{"isAsync":true,"status":"async_launched","agentId":"ag1","description":"Check the docs"},"#,
            r#""message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_2","content":"Async agent launched successfully."}]}}"#,
        ]
        .concat(),
    ]
}

fn task(
    id: &str,
    kind: SessionTranscriptBackgroundTaskKind,
    title: &str,
) -> SessionTranscriptBackgroundTask {
    SessionTranscriptBackgroundTask {
        id: id.to_string(),
        kind,
        title: title.to_string(),
    }
}

fn parse(lines: &[String]) -> SessionTranscript {
    let whole = SessionTranscript::parse(&lines.join("\n")).unwrap();
    // Read line by line, as a growing log is, the same.
    let mut scanner = SessionTranscriptScanner::new();
    for line in lines {
        let bytes = format!("{line}\n").into_bytes();
        scanner.feed(&bytes, 0, bytes.len() as i32);
        scanner.snapshot(None, false);
    }
    assert_eq!(Some(whole.clone()), scanner.finish(None, false));
    whole
}

#[test]
fn background_work_opens_and_reports_back() {
    let opened = parse(&started());
    assert_eq!(
        vec![
            task(
                "bk1",
                SessionTranscriptBackgroundTaskKind::Shell,
                "Run the tests"
            ),
            task(
                "ag1",
                SessionTranscriptBackgroundTaskKind::Agent,
                "Check the docs"
            ),
        ],
        opened.background
    );

    let notice = [
        r#"<task-notification>\n<task-id>bk1</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<status>completed</status>\n"#,
        r#"<summary>Background command \"Run the tests\" completed (exit code 0)</summary>\n</task-notification>"#,
    ]
    .concat();
    let mut reported = started();
    reported.extend([
        format!(
            r#"{{"type":"user","uuid":"n1","parentUuid":"r2","origin":{{"kind":"task-notification"}},"message":{{"role":"user","content":"{notice}"}}}}"#
        ),
        [
            r#"{"type":"attachment","attachment":{"type":"queued_command","origin":{"kind":"task-notification"},"commandMode":"task-notification","#,
            r#""prompt":"<task-notification>\n<task-id>ag1</task-id>\n<status>completed</status>\n<summary>Agent \"Check the docs\" finished</summary>\n</task-notification>"}}"#,
        ]
        .concat(),
    ]);
    let done = parse(&reported);
    assert_eq!(
        Vec::<SessionTranscriptBackgroundTask>::new(),
        done.background
    );
    let last_two = &done.entries[done.entries.len() - 2..];
    // Claude Code's own words, between the turns; not the person's message.
    assert_eq!(
        vec![Kind::Note, Kind::Note],
        last_two
            .iter()
            .map(|it| it.kind.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![
            "Background command \"Run the tests\" completed (exit code 0)",
            "Agent \"Check the docs\" finished"
        ],
        last_two
            .iter()
            .map(|it| it.text.as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        !done
            .entries
            .iter()
            .any(|it| it.kind == Kind::User && it.text.contains("task-notification"))
    );
    assert_eq!(
        1,
        done.entries
            .iter()
            .filter(|it| it.kind == Kind::User)
            .count()
    );
}

#[test]
fn a_notice_starts_a_turn_but_is_not_taken_back() {
    let notice =
        "<task-notification><task-id>bk1</task-id><status>completed</status></task-notification>";
    let mut lines = started();
    lines.extend([
        format!(
            r#"{{"type":"user","uuid":"n1","parentUuid":"r2","timestamp":"2026-11-14T12:00:00Z","message":{{"role":"user","content":"{notice}"}}}}"#
        ),
        // A typed message after the same line the notice followed does not drop the notice's line.
        r#"{"type":"user","uuid":"u2","parentUuid":"r2","timestamp":"2026-11-14T12:00:05Z","message":{"role":"user","content":"Thanks"}}"#.to_string(),
    ]);
    // The notice starts a turn: the working line is timed from it.
    assert_eq!(
        kt::instant_parse_millis("2026-11-14T12:00:00Z"),
        parse(&lines[..lines.len() - 1]).run.prompt_at_millis
    );
    let read = parse(&lines);
    assert_eq!(
        kt::instant_parse_millis("2026-11-14T12:00:05Z"),
        read.run.prompt_at_millis
    );
    assert_eq!(0, read.taken_back_messages);
    // Without a summary nothing is shown (spec/transcripts/cases.json).
    assert!(
        !read
            .entries
            .iter()
            .any(|it| it.kind == Kind::Note && it.text == "completed")
    );
    assert_eq!(
        vec![task(
            "ag1",
            SessionTranscriptBackgroundTaskKind::Agent,
            "Check the docs"
        )],
        read.background
    );
}

#[test]
fn subagent_lines_start_nothing() {
    let mut lines: Vec<String> = started().into_iter().take(2).collect();
    lines.push(
        [
            r#"{"type":"user","uuid":"s1","isSidechain":true,"toolUseResult":{"stdout":"","backgroundTaskId":"bk9"},"message":{"role":"user","content":["#,
            r#"{"type":"tool_result","tool_use_id":"toolu_1","content":"Command running in background with ID: bk9."}]}}"#,
        ]
        .concat(),
    );
    assert_eq!(
        Vec::<SessionTranscriptBackgroundTask>::new(),
        parse(&lines).background
    );
}
