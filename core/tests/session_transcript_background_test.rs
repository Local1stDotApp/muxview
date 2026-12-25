// Lines shaped as Claude Code 2.1.325 writes them.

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
        scanner.feed(&bytes);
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
        // A typed message after the same line the notice followed does not
        // drop the notice's line.
        r#"{"type":"user","uuid":"u2","parentUuid":"r2","timestamp":"2026-11-14T12:00:05Z","message":{"role":"user","content":"Thanks"}}"#.to_string(),
    ]);
    // The notice starts a turn: the working line is timed from it.
    assert_eq!(
        time::parse_millis("2026-11-14T12:00:00Z"),
        parse(&lines[..lines.len() - 1]).run.prompt_at_millis
    );
    let read = parse(&lines);
    assert_eq!(
        time::parse_millis("2026-11-14T12:00:05Z"),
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

/// A stopped one logs no notice: only the result of the call that stopped it.
#[test]
fn work_the_agent_stopped_is_gone() {
    let mut lines = started();
    let stopped = |id: &str, kind: &str| {
        format!(
            r#"{{"type":"user","uuid":"s-{id}","toolUseResult":{{"message":"Successfully stopped task: {id}","task_id":"{id}","task_type":"{kind}","command":"swift test"}},"message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_3","content":"{{}}"}}]}}}}"#
        )
    };
    lines.push(stopped("bk1", "local_bash"));
    let agent = task(
        "ag1",
        SessionTranscriptBackgroundTaskKind::Agent,
        "Check the docs",
    );
    assert_eq!(vec![agent], parse(&lines).background);
    lines.push(stopped("ag1", "local_agent"));
    assert_eq!(0, parse(&lines).background.len());
}

/// What a monitor saw doesn't end it, unless that is its end, and neither does
/// a command's waiting for input. A new process that finds several gone says
/// so in one notice.
#[test]
fn work_goes_on_until_a_notice_ends_it() {
    let mut lines = started();
    lines.extend([
        r#"{"type":"assistant","uuid":"a2","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_4","name":"Monitor","input":{"command":"tail -f build.log","description":"Watch the build log","timeout_ms":60000,"persistent":false}}]}}"#.to_string(),
        r#"{"type":"user","uuid":"r4","toolUseResult":{"taskId":"mo1","timeoutMs":60000,"persistent":false},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_4","content":"Monitor started (task mo1)."}]}}"#.to_string(),
    ]);
    let notice = |words: &str| {
        format!(
            r#"{{"type":"user","origin":{{"kind":"task-notification"}},"message":{{"role":"user","content":"<task-notification>{words}</task-notification>"}}}}"#
        )
    };
    let monitor = task(
        "mo1",
        SessionTranscriptBackgroundTaskKind::Shell,
        "Watch the build log",
    );
    assert_eq!(Some(&monitor), parse(&lines).background.last());
    lines.push(notice(
        "<task-id>mo1</task-id><summary>Monitor event</summary><event>2 warnings</event>",
    ));
    let read = parse(&lines);
    assert_eq!(
        (3, Some(&monitor)),
        (read.background.len(), read.background.last())
    );
    lines.push(notice(
        "<task-id>bk1</task-id><task-id>mo1</task-id><status>stopped</status><summary>2 background tasks were stopped</summary>",
    ));
    assert_eq!(
        vec!["ag1"],
        parse(&lines)
            .background
            .iter()
            .map(|it| it.id.as_str())
            .collect::<Vec<_>>()
    );
    let expired = notice(
        "<task-id>mo1</task-id><summary>Monitor event</summary><event>[Monitor expired after 1m with 1 event delivered.]</event>",
    );
    let last = lines.len() - 1;
    lines[last] = expired;
    assert_eq!(2, parse(&lines).background.len());
    // Its last words came with the end of its command.
    lines[last] = notice(
        r#"<task-id>mo1</task-id><status>completed</status><summary>Monitor \"Watch the build log\" stream ended</summary><event>BUILD OK</event>"#,
    );
    assert_eq!(2, parse(&lines).background.len());
    // What the command printed stands after the notice.
    lines[last] = r#"{"type":"user","origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification><task-id>bk1</task-id><summary>Background command \"Run the tests\" appears to be waiting for interactive input</summary></task-notification>\nLast output:\n<status>ready</status> Go on? (y/n)"}}"#.to_string();
    assert_eq!(3, parse(&lines).background.len());
}

/// A turn that left an agent and a workflow running waits for both, until
/// neither goes on; the words it says then were settled as it ended.
#[test]
fn a_turn_waits_for_agents_and_workflows() {
    let mut lines = started();
    lines.push(r#"{"type":"user","uuid":"r5","toolUseResult":{"status":"async_launched","taskId":"wf1","taskType":"local_workflow","workflowName":"check-notes","summary":"Check the notes"},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_5","content":"Workflow launched in background. Task ID: wf1"}]}}"#.to_string());
    let workflow = task(
        "wf1",
        SessionTranscriptBackgroundTaskKind::Workflow,
        "Check the notes",
    );
    assert_eq!(Some(&workflow), parse(&lines).background.last());
    lines.push(r#"{"type":"system","subtype":"turn_duration","uuid":"d1","timestamp":"2026-12-20T09:30:00.000Z","durationMs":8150,"pendingBackgroundAgentCount":1,"pendingWorkflowCount":1}"#.to_string());
    let turn = |lines: &[String]| {
        let read = parse(lines);
        let turns = read.entries.iter().filter_map(|entry| match entry.kind {
            Kind::Turn { at_millis } => Some((entry.text.clone(), at_millis)),
            _ => None,
        });
        let turns: Vec<_> = turns.collect();
        (read.waits_for_background(), turns)
    };
    let waits = "Waiting for 1 background agent and 1 dynamic workflow to finish";
    let waits = (true, vec![(waits.to_string(), None)]);
    assert_eq!(waits, turn(&lines));
    let ended = |id: &str, status: &str| {
        format!(
            r#"{{"type":"user","origin":{{"kind":"task-notification"}},"message":{{"role":"user","content":"<task-notification><task-id>{id}</task-id><status>{status}</status><summary>{id} ended</summary></task-notification>"}}}}"#
        )
    };
    lines.push(ended("ag1", "completed"));
    assert_eq!(waits, turn(&lines));
    // Stopped at the desk, or with the process before this one.
    lines.push(ended("wf1", "killed"));
    let at = Some(1_797_759_000_000);
    let over = turn(&lines);
    assert_eq!((false, at), (over.0, over.1[0].1));
    assert!(over.1[0].0.ends_with(" for 8s"), "{over:?}");
    // The shell command goes on, which no turn waits for.
    assert_eq!(1, parse(&lines).background.len());
}

/// Work that ends during a turn is logged as a notice in the queue, which
/// Claude Code reads and shows at its next step.
#[test]
fn work_ends_with_its_notice_in_the_queue() {
    let queued = |operation: &str, words: &str| {
        format!(
            r#"{{"type":"queue-operation","operation":"{operation}","content":"<task-notification>{words}</task-notification>"}}"#
        )
    };
    let mut lines = started();
    lines.push(queued(
        "enqueue",
        "<task-id>bk1</task-id><status>completed</status><summary>Done</summary>",
    ));
    let read = parse(&lines);
    let left = |read: &SessionTranscript| {
        let ids = read.background.iter().map(|task| task.id.clone());
        ids.collect::<Vec<_>>()
    };
    assert_eq!(vec!["ag1"], left(&read));
    assert!(read.entries.iter().all(|entry| entry.kind != Kind::Note));
    // A message that waits in the queue ends nothing.
    lines.push(queued(
        "enqueue",
        "<task-id>ag1</task-id><summary>So far</summary>",
    ));
    lines.push(r#"{"type":"queue-operation","operation":"enqueue","content":"Is <task-id>ag1</task-id> done?"}"#.to_string());
    assert_eq!(vec!["ag1"], left(&parse(&lines)));
}
