//! Ported from apple/Tests/MuxviewCoreTests/SessionTranscriptTests.swift (and the take-back
//! and background suites beside it) and android/…/SessionTranscriptTest.kt,
//! Claude Code cases only; then spec/transcripts, shared with both.

use std::collections::{BTreeMap, BTreeSet};

use muxview_core::{
    ClaudeTranscriptRules, Json, JsonVal, SessionTranscriptAgent,
    SessionTranscriptBackgroundTaskKind, SessionTranscriptScanner, TranscriptFold, kt,
};
use serde_json::{Value, json};

use super::scanner::model_name;
use super::*;

const MESSAGE_LIMIT: usize = SessionTranscriptScanner::MESSAGE_LIMIT as usize;
const TOOL_INPUT_LIMIT: usize = SessionTranscriptScanner::TOOL_INPUT_LIMIT as usize;
const TOOL_RESULT_LIMIT: usize = SessionTranscriptScanner::TOOL_RESULT_LIMIT as usize;
const UNFILTERED_LINE_LIMIT: usize = SessionTranscriptScanner::UNFILTERED_LINE_LIMIT as usize;
const LINE_LIMIT: usize = SessionTranscriptScanner::LINE_LIMIT as usize;

fn clipped(text: &str, limit: usize) -> String {
    SessionTranscriptScanner::clipped(text, limit as i32)
}

/// A JSON value as the core reads it.
fn val(value: &Value) -> JsonVal {
    Json::parse(&value.to_string()).expect("JSON")
}

fn entry(kind: EntryKind, text: &str) -> Entry {
    Entry::new(kind, text.to_owned())
}

fn user(text: &str) -> Entry {
    entry(EntryKind::User, text)
}

fn assistant(text: &str) -> Entry {
    entry(EntryKind::Assistant, text)
}

/// A note with the mark the terminal sets before it.
fn marked(mark: &str, text: &str) -> Entry {
    Entry {
        mark: Some(mark.to_owned()),
        ..entry(EntryKind::Note, text)
    }
}

/// A notice or task note ("●").
fn note(text: &str) -> Entry {
    marked("●", text)
}

/// What a command printed, under it ("⎿").
fn output(text: &str) -> Entry {
    marked("⎿", text)
}

/// Entries compared with the mark before each note, which the core's
/// equality leaves out.
fn assert_shown(got: &[Entry], expected: &[Entry]) {
    let shown = |entries: &[Entry]| -> Vec<(EntryKind, String, Option<String>)> {
        entries
            .iter()
            .map(|e| (e.kind.clone(), e.text.clone(), e.mark.clone()))
            .collect()
    };
    assert_eq!(shown(got), shown(expected));
}

fn tool(name: &str, text: &str) -> Entry {
    entry(
        EntryKind::Tool {
            name: name.to_owned(),
        },
        text,
    )
}

fn result(failed: bool, text: &str) -> Entry {
    entry(EntryKind::ToolResult { failed }, text)
}

fn compacted(automatic: bool, text: &str) -> Entry {
    entry(EntryKind::Compacted { automatic }, text)
}

fn users(transcript: &Transcript) -> Vec<&str> {
    transcript
        .entries
        .iter()
        .filter(|e| e.kind == EntryKind::User)
        .map(|e| e.text.as_str())
        .collect()
}

/// Reads `lines` as a whole log (Swift's `parse`: no line end after the
/// last), then a line at a time with a snapshot after each, as a growing
/// log is read, then in 7-byte chunks. All must agree.
fn read<S: AsRef<str>>(lines: &[S]) -> Option<Transcript> {
    let lines: Vec<&str> = lines.iter().map(AsRef::as_ref).collect();
    let whole = Transcript::parse(&lines.join("\n"));

    let mut growing = Scanner::default();
    for line in &lines {
        growing.feed(format!("{line}\n").as_bytes());
        let _ = growing.snapshot();
    }
    assert_eq!(growing.snapshot(), whole, "a snapshot after the last line");
    assert_eq!(growing.finish(), whole, "read a line at a time");

    let bytes = format!("{}\n", lines.join("\n")).into_bytes();
    let mut chunked = Scanner::default();
    for chunk in bytes.chunks(7) {
        chunked.feed(chunk);
    }
    assert_eq!(chunked.finish(), whole, "read 7 bytes at a time");
    whole
}

const PROMPT: &str = r#"{"type":"user","message":{"role":"user","content":"go"}}"#;

const CLAUDE_LOG: [&str; 11] = [
    r#"{"type":"mode","mode":"default","sessionId":"s"}"#,
    r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>ignore</local-command-caveat>"}}"#,
    r#"{"type":"user","message":{"role":"user","content":"Why does the build fail?<system-reminder>hidden note</system-reminder>"}}"#,
    r#"{"type":"ai-title","aiTitle":"Fix the build","sessionId":"s"}"#,
    r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"","signature":"x"}]}}"#,
    r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"swift build\n2>&1 | tail -5","description":"Build"}}]}}"#,
    r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":[{"type":"text","text":"error: no such module"}]}]}}"#,
    r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"The module is **missing**."}]}}"#,
    r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"subagent chatter"}]}}"#,
    r#"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued"}}"#,
    r#"{"type":"user","message":{"role":"user","content":"<command-name>/compact</command-name><command-args>keep the plan</command-args>"}}"#,
];

#[test]
fn claude_code_session_keeps_only_the_conversation() {
    let transcript = read(&CLAUDE_LOG).expect("a conversation");
    assert_eq!(transcript.title.as_deref(), Some("Fix the build"));
    assert_eq!(
        transcript.entries,
        [
            user("Why does the build fail?"),
            tool("Bash", "swift build\n2>&1 | tail -5"),
            result(true, "error: no such module"),
            assistant("The module is **missing**."),
            user("/compact keep the plan"),
            compacted(false, "This session is being continued"),
        ]
    );
}

/// The lines Claude Code 2.1.325 wrote for a /compact and an automatic
/// compaction in one session, cut short; a /restart and a /fast between.
const COMPACTED_LOG: [&str; 18] = [
    r#"{"type":"user","message":{"role":"user","content":"Ship it"}}"#,
    r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Shipped."}]}}"#,
    r#"{"type":"system","subtype":"local_command","content":"<command-name>/restart</command-name>\n<command-message>restart</command-message>\n<command-args></command-args>","level":"info"}"#,
    r#"{"type":"system","subtype":"local_command","content":"<local-command-stdout>Successfully updated from 2.1.323 to version 2.1.325</local-command-stdout>","level":"info"}"#,
    r#"{"parentUuid":null,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","level":"info","compactMetadata":{"trigger":"manual","preTokens":544289,"postTokens":14580}}"#,
    r#"{"type":"user","isVisibleInTranscriptOnly":true,"isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context. The summary below covers the earlier portion of the conversation.\n\n<system-reminder>\n<tools-used-before-summary>Agent, Bash</tools-used-before-summary>\n</system-reminder>\nSummary:\n1. Primary Request and Intent:\n   Ship the release.\n\nIf you need specific details from before compaction (like exact code snippets), read the full transcript at: /home/me/.claude/projects/p/s.jsonl\nContinue the conversation from where it left off."}}"#,
    r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>The command below was run directly in Claude Code.</local-command-caveat>"}}"#,
    r#"{"type":"user","message":{"role":"user","content":"<command-name>/compact</command-name>\n            <command-message>compact</command-message>\n            <command-args></command-args>"}}"#,
    r#"{"type":"user","message":{"role":"user","content":"<local-command-stdout>\u001b[2mCompacted (ctrl+o to see full summary)\u001b[22m</local-command-stdout>"}}"#,
    r#"{"type":"user","message":{"role":"user","content":"<command-name>/fast</command-name>\n<command-args></command-args>"}}"#,
    r#"{"type":"user","message":{"role":"user","content":"<local-command-stdout>\u001b[1mFast mode OFF\u001b[22m</local-command-stdout>"}}"#,
    r#"{"type":"system","subtype":"local_command","content":"<local-command-stdout></local-command-stdout>","level":"info"}"#,
    r#"{"type":"system","subtype":"turn_duration","durationMs":474236,"messageCount":108}"#,
    r#"{"type":"user","message":{"role":"user","content":"Next question"}}"#,
    r#"{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto","preTokens":249046}}"#,
    r#"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":[{"type":"text","text":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nAuto summary"}]}}"#,
    r#"{"type":"system","subtype":"informational","content":"Compacted while idle, before the prompt cache expired","level":"notice"}"#,
    r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Continuing."}]}}"#,
];

#[test]
fn a_compaction_shows_where_it_happened_with_its_summary() {
    let transcript = read(&COMPACTED_LOG).expect("a conversation");
    assert_shown(
        &transcript.entries,
        &[
            user("Ship it"),
            assistant("Shipped."),
            user("/restart"),
            output("Successfully updated from 2.1.323 to version 2.1.325"),
            // Written after the break, the command goes above it, and the
            // break stands for "Compacted (ctrl+o to see full summary)".
            user("/compact"),
            compacted(
                false,
                "1. Primary Request and Intent:\n   Ship the release.",
            ),
            user("/fast"),
            output("Fast mode OFF"),
            entry(EntryKind::Turn { at_millis: None }, "Baked for 7m 54s"),
            user("Next question"),
            compacted(true, "Auto summary"),
            note("Compacted while idle, before the prompt cache expired"),
            assistant("Continuing."),
        ],
    );
}

#[test]
fn a_compaction_still_being_written_shows_at_the_end_and_waits() {
    let summarized = Transcript::parse(&COMPACTED_LOG[..6].join("\n")).expect("a conversation");
    assert_eq!(
        summarized.entries.last().map(|e| &e.kind),
        Some(&EntryKind::Compacted { automatic: false })
    );
    let bare = Transcript::parse(&COMPACTED_LOG[..5].join("\n")).expect("a conversation");
    assert_eq!(bare.entries.last(), Some(&compacted(false, "")));

    // A snapshot shows the break without adding it: the /compact written
    // after it still goes above it.
    let mut scanner = Scanner::default();
    for line in &COMPACTED_LOG[..5] {
        scanner.feed(format!("{line}\n").as_bytes());
    }
    assert_eq!(
        scanner.snapshot().expect("a conversation").entries,
        bare.entries
    );
    for line in &COMPACTED_LOG[5..] {
        scanner.feed(format!("{line}\n").as_bytes());
    }
    assert_eq!(
        scanner.finish(),
        Transcript::parse(&COMPACTED_LOG.join("\n"))
    );
}

/// A message sent while Claude Code works joins its queue at once, and
/// reaches the conversation when read: a user line for the next turn, or a
/// queued_command attachment when read in the middle of one. Shapes from
/// Claude Code 2.1.307's own logs.
#[test]
fn claude_code_queue_and_mid_turn_messages() {
    let start = [
        r#"{"type":"user","message":{"role":"user","content":"Fix the build"}}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"make"}}]}}"#,
        r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-22T04:28:53.334Z","sessionId":"s","content":"Also run the tests"}"#,
        r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-22T04:28:53.400Z","sessionId":"s","content":"<task-notification>\nBackground job done\n</task-notification>"}"#,
    ];
    let queued_now = read(&start).expect("a conversation");
    assert_eq!(
        queued_now.queued,
        [
            "Also run the tests",
            "<task-notification>\nBackground job done\n</task-notification>"
        ]
    );
    assert_eq!(users(&queued_now), ["Fix the build"]);

    let mut lines = start.to_vec();
    lines.extend([
        r#"{"type":"queue-operation","operation":"remove","timestamp":"2026-10-22T04:28:54.061Z","sessionId":"s","content":"Also run the tests","reason":"absorbed_mid_turn","commandUuid":"c1"}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"t1","type":"tool_result","content":"ok"}]}}"#,
        r#"{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"Also run the tests","source_uuid":"c1","commandMode":"prompt","origin":{"kind":"human"},"humanTurn":true},"type":"attachment","uuid":"u1","rendered":[{"content":"<system-reminder>\nThe user sent a new message while you were working:\nAlso run the tests\n</system-reminder>"}]}"#,
        r#"{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"<task-notification>\nBackground job done\n</task-notification>","commandMode":"task-notification","origin":{"kind":"task-notification"}},"type":"attachment","uuid":"u2"}"#,
        r#"{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"Message from a peer","commandMode":"prompt","origin":{"kind":"peer"}},"type":"attachment","uuid":"u3"}"#,
        r#"{"type":"queue-operation","operation":"remove","sessionId":"s","content":"<task-notification>\nBackground job done\n</task-notification>","reason":"absorbed_mid_turn"}"#,
        r#"{"type":"queue-operation","operation":"enqueue","sessionId":"s","content":"And push it"}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Built and tested."}]}}"#,
        r#"{"type":"queue-operation","operation":"dequeue","sessionId":"s"}"#,
        r#"{"type":"user","message":{"role":"user","content":"And push it"}}"#,
    ]);
    let transcript = read(&lines).expect("a conversation");
    assert!(transcript.queued.is_empty());
    assert_eq!(
        users(&transcript),
        ["Fix the build", "Also run the tests", "And push it"]
    );

    // Taking the queue back to edit it empties it.
    let mut popped = start.to_vec();
    popped.push(r#"{"type":"queue-operation","operation":"popAll","sessionId":"s","content":"Also run the tests"}"#);
    assert!(read(&popped).expect("a conversation").queued.is_empty());

    // A line still being written waits for its line end.
    let mut scanner = Scanner::default();
    scanner.feed(start.join("\n").as_bytes());
    assert_eq!(
        scanner.snapshot().expect("a conversation").queued,
        ["Also run the tests"]
    );
    scanner.feed(b"\n");
    assert_eq!(
        scanner.snapshot().expect("a conversation").queued,
        queued_now.queued
    );
}

#[test]
fn claude_code_run_says_model_effort_mode_and_turn_start() {
    let log = [
        r#"{"type":"permission-mode","permissionMode":"bypassPermissions","sessionId":"s"}"#,
        r#"{"type":"user","timestamp":"2026-11-13T15:49:40.000Z","message":{"role":"user","content":"First question"}}"#,
        r#"{"type":"assistant","timestamp":"2026-11-13T15:49:52.104Z","effort":"high","message":{"model":"claude-sonnet-5-5","role":"assistant","content":[{"type":"text","text":"Answer"}]}}"#,
        r#"{"type":"user","timestamp":"2026-11-13T15:50:10.250Z","message":{"role":"user","content":[{"type":"text","text":"Second question"}]}}"#,
        r#"{"type":"assistant","timestamp":"2026-11-13T15:50:11Z","effort":"xhigh","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#,
        // A tool's result, a note for the model, a subagent and a message
        // Claude Code wrote itself say nothing about the run.
        r#"{"type":"user","timestamp":"2026-11-13T15:50:12Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a"}]}}"#,
        r#"{"type":"user","isMeta":true,"timestamp":"2026-11-13T15:50:13Z","message":{"role":"user","content":"note"}}"#,
        r#"{"type":"assistant","isSidechain":true,"effort":"low","timestamp":"2026-11-13T15:50:14Z","message":{"model":"claude-haiku-5-5","role":"assistant","content":[{"type":"text","text":"sub"}]}}"#,
        r#"{"type":"assistant","timestamp":"2026-11-13T15:50:15Z","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"No response requested."}]}}"#,
        r#"{"type":"user","timestamp":"2026-11-13T15:50:16Z","message":{"role":"user","content":"<local-command-stdout>Set model</local-command-stdout>"}}"#,
    ];
    let run = read(&log).expect("a conversation").run;
    assert_eq!(run.model.as_deref(), Some("claude-opus-5-5"));
    assert_eq!(run.effort.as_deref(), Some("xhigh"));
    assert_eq!(run.permission_mode.as_deref(), Some("bypassPermissions"));
    assert_eq!(run.prompt_at_millis, Some(1_794_585_010_250));

    // Read in two pieces, the run is the same.
    let bytes = log.join("\n").into_bytes();
    let mut scanner = Scanner::default();
    scanner.feed(&bytes[..700]);
    scanner.feed(&bytes[700..]);
    assert_eq!(scanner.finish().expect("a conversation").run, run);
}

#[test]
fn log_times_read_as_iso_8601() {
    let at = |seconds: i64, millis: i64| Some(seconds * 1000 + millis);
    // The core's reading, RFC 3339 to the millisecond: an offset keeps its
    // colon, and a space may stand for the "T". Claude Code writes its
    // times with `toISOString()`, in UTC.
    for (text, expected) in [
        ("2026-11-13T15:50:10.250Z", at(1_794_585_010, 250)),
        ("2026-11-13T15:50:11Z", at(1_794_585_011, 0)),
        ("2026-11-13T23:50:11+08:00", at(1_794_585_011, 0)),
        ("2026-11-13T15:20:11.5-00:30", at(1_794_585_011, 500)),
        ("2026-11-13 15:50:11Z", at(1_794_585_011, 0)),
        ("2024-02-29T00:00:00Z", at(1_709_164_800, 0)),
        ("1970-01-01T00:00:00.000000001Z", Some(0)),
        ("t", None),
        ("", None),
        ("2026-02-30T00:00:00Z", None),
        ("2026-11-13T15:20:11.5-0030", None),
        ("2026-11-13T15:50:11", None),
        ("2026-11-13T15:50:11.Z", None),
    ] {
        assert_eq!(kt::instant_parse_millis(text), expected, "{text:?}");
    }

    // A time that doesn't read leaves the turn's start where it was.
    let log = [
        r#"{"type":"user","timestamp":"2026-11-13T15:50:11Z","message":{"role":"user","content":"One"}}"#,
        r#"{"type":"user","timestamp":"t","message":{"role":"user","content":"Two"}}"#,
    ];
    assert_eq!(
        read(&log).expect("a conversation").run.prompt_at_millis,
        at(1_794_585_011, 0)
    );
}

#[test]
fn a_folded_run_of_tools_reads_like_claude_code() {
    let summary =
        |run: &[Entry]| TranscriptFold::summary(run, SessionTranscriptAgent::ClaudeCode, false);
    let one = [tool("Bash", "git status"), result(false, "clean")];
    assert_eq!(summary(&one), "Ran 1 shell command");
    assert_eq!(summary(&[tool("Bash", "")]), "Ran 1 shell command");
    let many = [
        tool("Read", "a.swift"),
        result(false, "…"),
        tool("Bash", "make"),
        result(true, "error"),
        tool("Read", "b.swift"),
        tool("Bash", "make again"),
        tool("Edit", "a.swift"),
    ];
    assert_eq!(
        summary(&many),
        "Edited 1 file, read 2 files, ran 2 shell commands"
    );
    assert_eq!(TranscriptFold::failed_count(&many), 1);
    assert_eq!(summary(&[result(false, "x")]), "…");
}

#[test]
fn pasted_text_shows_without_its_wrapper() {
    // Claude Code 2.1.325 writes a paste, and a prompt given at start, like this.
    let log = [
        r#"{"type":"user","message":{"role":"user","content":"\n\n<pasted_content id=\"313e\">\nKeep a list of rules.\nNo hooks unless needed.\n</pasted_content id=\"313e\">\n"}}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Look at this:\n<pasted_content id=\"a1\">\nerror: no such module\n</pasted_content id=\"a1\">\nWhat broke?"}]}}"#,
        r#"{"type":"user","message":{"role":"user","content":"Older close: <pasted_content id=\"b2\">x</pasted_content> and an unclosed <pasted_content id=\"c3\"> stays"}}"#,
        r#"{"type":"user","message":{"role":"user","content":"CRLF: <pasted_content id=\"d4\">\r\nwindows\r\n</pasted_content id=\"d4\">!"}}"#,
    ];
    assert_eq!(
        read(&log).expect("a conversation").entries,
        [
            user("Keep a list of rules.\nNo hooks unless needed."),
            user("Look at this:\nerror: no such module\nWhat broke?"),
            user(r#"Older close: x and an unclosed <pasted_content id="c3"> stays"#),
            user("CRLF: windows!"),
        ]
    );
}

#[test]
fn ordinary_json_lines_are_not_a_transcript() {
    assert_eq!(
        Transcript::parse("{\"id\":1,\"type\":\"click\"}\n{\"id\":2,\"type\":\"view\"}"),
        None
    );
    assert_eq!(Transcript::parse("not json\n\n"), None);
    // Tool traffic, or a queue, alone is not a conversation.
    let tools = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#;
    assert_eq!(Transcript::parse(tools), None);
    assert_eq!(
        Transcript::parse(r#"{"type":"queue-operation","operation":"enqueue","content":"Hi"}"#),
        None
    );
    // A Codex log is the apps' other half.
    let codex = r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}}"#;
    assert_eq!(Transcript::parse(codex), None);
}

#[test]
fn long_output_is_kept_whole_for_its_row_to_open() {
    let long: Vec<String> = (1..=400).map(|n| format!("line {n}")).collect();
    let long = long.join("\n");
    let line = json!({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "content": long}]}});
    let transcript = read(&[PROMPT.to_owned(), line.to_string()]).expect("a conversation");
    assert_eq!(transcript.entries.last(), Some(&result(false, &long)));

    // Only an odd log is cut, so a bad line cannot fill the memory.
    let huge = Value::String("x".repeat(TOOL_RESULT_LIMIT + 10));
    assert_eq!(
        SessionTranscriptScanner::result_text(Some(&val(&huge)))
            .chars()
            .count(),
        TOOL_RESULT_LIMIT + 1
    );

    // A command's output between the turns is kept whole too.
    assert_eq!(SessionTranscriptScanner::note_text(&long), long);

    let essay = "word ".repeat(MESSAGE_LIMIT / 5 + 10);
    assert_eq!(
        clipped(&essay, MESSAGE_LIMIT).chars().count(),
        MESSAGE_LIMIT + 1
    );
    assert_eq!(clipped("short", 5), "short");
}

#[test]
fn a_tool_call_keeps_its_whole_input_and_folds_to_one_line() {
    let script: Vec<String> = (1..=120).map(|n| format!("echo step {n}")).collect();
    let script = script.join("\n");
    let line = json!({"type": "assistant", "message": {"role": "assistant", "content": [
        {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": format!("\n{script}\n"), "description": "Steps"}},
    ]}});
    let transcript = read(&[PROMPT.to_owned(), line.to_string()]).expect("a conversation");
    let call = transcript.entries.last().expect("the call");
    // Whole, in its own lines, without the blank lines around it.
    assert_eq!(call, &tool("Bash", &script));
    // Folded, the row shows it on one line, cut once it is past a few lines.
    let folded = SessionTranscriptScanner::one_line(&call.text);
    assert!(
        folded.starts_with("echo step 1 ⏎ echo step 2 ⏎ "),
        "{folded}"
    );
    assert!(!folded.contains("step 120"));
    assert_eq!(SessionTranscriptScanner::one_line("  a\n\n  b  "), "a ⏎ b");
    assert_eq!(
        SessionTranscriptScanner::one_line("a\r\nb\u{2028}c"),
        "a ⏎ b ⏎ c"
    );
    // Claude Code's folded line says what the call did, not what it was given.
    assert_eq!(
        TranscriptFold::summary(
            std::slice::from_ref(call),
            SessionTranscriptAgent::ClaudeCode,
            false
        ),
        "Ran 1 shell command"
    );

    // Only an odd log is cut.
    let huge = json!({"command": "x".repeat(TOOL_INPUT_LIMIT + 10)});
    assert_eq!(
        SessionTranscriptScanner::input_summary(Some(&val(&huge)))
            .chars()
            .count(),
        TOOL_INPUT_LIMIT + 1
    );
}

/// What a tool call's row says it did: the first argument worth showing, or
/// the whole input as the apps write it (`JSONSerialization`, sorted keys).
#[test]
fn a_tool_call_without_a_known_argument_shows_its_input_as_json() {
    let summary = |input: Value| SessionTranscriptScanner::input_summary(Some(&val(&input)));
    assert_eq!(
        summary(json!({"command": ["bash", "-lc", "ls -la"]})),
        "ls -la"
    );
    assert_eq!(summary(json!({"command": ["git", "status"]})), "git status");
    assert_eq!(
        summary(json!({"command": "", "file_path": "\n/src/a.rs\n"})),
        "/src/a.rs"
    );
    assert_eq!(summary(json!("  plain  ")), "plain");
    assert_eq!(summary(json!({})), "");
    assert_eq!(summary(json!(42)), "");
    assert_eq!(
        summary(json!({
            "todos": [{"status": "pending", "content": "Read a/b", "activeForm": "Reading"}],
            "B": 1, "b": 2.0, "half": 0.5, "x": null, "y": true, "z": "tab\there \u{1}",
        })),
        r#"{"b":2,"B":1,"half":0.5,"todos":[{"activeForm":"Reading","content":"Read a\/b","status":"pending"}],"x":null,"y":true,"z":"tab\there \u0001"}"#
    );
    // A list that is not all strings is not a command.
    assert_eq!(
        summary(json!({"command": ["a", 1]})),
        r#"{"command":["a",1]}"#
    );
}

#[test]
fn chunk_boundaries_and_oversized_lines() {
    // Fed a few bytes at a time, lines split across chunks still parse.
    let mut scanner = Scanner::default();
    for chunk in CLAUDE_LOG.join("\n").as_bytes().chunks(7) {
        scanner.feed(chunk);
    }
    assert_eq!(scanner.finish().expect("a conversation").entries.len(), 6);

    // A big line with no turn in it is skipped without being parsed.
    let filler = "x".repeat(UNFILTERED_LINE_LIMIT);
    let blob = format!(r#"{{"type":"api-request-blob","data":"{filler}"}}"#);
    let log = format!(
        "{blob}\n{}",
        r#"{"type":"user","message":{"role":"user","content":"after the blob"}}"#
    );
    assert_eq!(
        Transcript::parse(&log).expect("a conversation").entries,
        [user("after the blob")]
    );
}

#[test]
fn a_long_line_is_read_only_when_it_carries_a_turn() {
    let filler = "x".repeat(UNFILTERED_LINE_LIMIT);
    // Claude Code would show this command output, but a line this long
    // with no turn marker is not read.
    let output = format!(
        r#"{{"type":"system","subtype":"local_command","content":"<local-command-stdout>{filler}</local-command-stdout>"}}"#
    );
    let message = format!(r#"{{"type":"user","message":{{"role":"user","content":"{filler}"}}}}"#);
    let transcript = read(&[PROMPT.to_owned(), output, message]).expect("a conversation");
    assert_eq!(transcript.entries.len(), 2);
    assert_eq!(transcript.entries[1], user(&filler));
}

#[test]
fn a_line_past_the_limit_is_dropped_unread() {
    let mut scanner = Scanner::default();
    scanner.feed(b"{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"before\"}}\n");
    let huge = format!(
        r#"{{"type":"user","message":{{"role":"user","content":"{}"}}}}"#,
        "x".repeat(LINE_LIMIT)
    );
    for chunk in huge.as_bytes().chunks(1 << 20) {
        scanner.feed(chunk);
    }
    scanner.feed(b"\n{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"after\"}}\n");
    assert_eq!(
        scanner.finish().expect("a conversation").entries,
        [user("before"), user("after")]
    );
}

#[test]
fn subagent_log_is_its_own_conversation() {
    // Every line of a subagent's log is marked as a sidechain.
    let log = [
        r#"{"type":"user","isSidechain":true,"agentId":"a1","message":{"role":"user","content":"Find the flaky test"}}"#,
        r#"{"type":"attachment","isSidechain":true,"attachment":{}}"#,
        r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"tool_use","id":"t","name":"Grep","input":{"pattern":"flaky"}}]}}"#,
        r#"{"type":"user","isSidechain":true,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"UploadTests.swift"}]}}"#,
        r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"It is UploadTests."}]}}"#,
    ];
    assert_eq!(
        read(&log).expect("a conversation").entries,
        [
            user("Find the flaky test"),
            tool("Grep", "flaky"),
            result(false, "UploadTests.swift"),
            assistant("It is UploadTests."),
        ]
    );

    // Sidechain turns ahead of the main conversation do not join it.
    let mut mixed = vec![
        r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"early chatter"}]}}"#,
    ];
    mixed.extend(CLAUDE_LOG);
    assert_eq!(read(&mixed).expect("a conversation").entries.len(), 6);
}

// MARK: - Taken back (SessionTranscriptTakeBackTests)
//
// Claude Code takes a message back when it is stopped before it answers
// (the message goes back into its input box) and on a rewind; the log keeps
// the old line, and the next message follows the same line it did. Shapes
// from Claude Code 2.1.325 logs, 2026-11-14.

fn user_line(uuid: &str, parent: Option<&str>, text: &str) -> String {
    let parent = parent.map_or("null".to_owned(), |p| format!("\"{p}\""));
    format!(
        r#"{{"parentUuid":{parent},"isSidechain":false,"type":"user","message":{{"role":"user","content":"{text}"}},"uuid":"{uuid}"}}"#
    )
}

fn assistant_line(uuid: &str, parent: &str, text: &str) -> String {
    format!(
        r#"{{"parentUuid":"{parent}","isSidechain":false,"type":"assistant","message":{{"model":"claude-opus-5-5","role":"assistant","content":[{{"type":"text","text":"{text}"}}]}},"uuid":"{uuid}"}}"#
    )
}

#[test]
fn a_message_stopped_before_its_answer_leaves_for_the_one_sent_again() {
    let transcript = read(&[
        user_line("u1", None, "Ship it"),
        assistant_line("a1", "u1", "Shipped."),
        r#"{"parentUuid":"a1","type":"system","subtype":"turn_duration","durationMs":4000,"uuid":"s1"}"#.to_owned(),
        user_line("u2", Some("s1"), "Why is the input box so fragile"),
        r#"{"type":"last-prompt","lastPrompt":"Why is the input box so fragile","sessionId":"s"}"#.to_owned(),
        user_line("u3", Some("s1"), "Is the input box fixed? Why was it so fragile"),
        assistant_line("a3", "u3", "Fixed."),
    ])
    .expect("a conversation");
    assert_eq!(
        transcript.entries,
        [
            user("Ship it"),
            assistant("Shipped."),
            entry(EntryKind::Turn { at_millis: None }, "Sautéed for 4s"),
            user("Is the input box fixed? Why was it so fragile"),
            assistant("Fixed."),
        ]
    );
    assert_eq!(transcript.taken_back_messages, 1);
}

#[test]
fn stopped_first_messages_all_follow_the_start() {
    let transcript = read(&[
        user_line("u1", None, "Write a story"),
        user_line("u2", None, "Write a short story"),
        user_line("u3", None, "Reply with OK"),
        assistant_line("a3", "u3", "OK"),
    ])
    .expect("a conversation");
    assert_eq!(transcript.entries, [user("Reply with OK"), assistant("OK")]);
    assert_eq!(transcript.taken_back_messages, 2);
}

#[test]
fn a_rewind_drops_the_turns_after_the_point_it_went_back_to() {
    let transcript = read(&[
        user_line("u1", None, "Plan the release"),
        assistant_line("a1", "u1", "Here is a plan."),
        user_line("u2", Some("a1"), "Do step one"),
        assistant_line("a2", "u2", "Done with step one."),
        user_line("u3", Some("a2"), "Do step two"),
        assistant_line("a3", "u3", "Done with step two."),
        user_line("u4", Some("a1"), "Do step three first"),
        assistant_line("a4", "u4", "Done with step three."),
    ])
    .expect("a conversation");
    assert_eq!(
        transcript.entries,
        [
            user("Plan the release"),
            assistant("Here is a plan."),
            user("Do step three first"),
            assistant("Done with step three."),
        ]
    );
    assert_eq!(transcript.taken_back_messages, 2);
}

#[test]
fn the_same_line_written_twice_is_not_a_take_back() {
    let transcript = read(&[
        user_line("u1", None, "Hello"),
        assistant_line("a1", "u1", "Hi."),
        user_line("u1", None, "Hello"),
    ])
    .expect("a conversation");
    assert_eq!(transcript.entries.first(), Some(&user("Hello")));
    assert_eq!(transcript.entries.len(), 3);
    assert_eq!(transcript.taken_back_messages, 0);
}

#[test]
fn tool_results_and_logs_without_parents_are_left_alone() {
    let transcript = read(&[
        r#"{"type":"user","message":{"role":"user","content":"One"}}"#.to_owned(),
        r#"{"type":"user","message":{"role":"user","content":"Two"}}"#.to_owned(),
        user_line("u1", None, "Three"),
        r#"{"parentUuid":"u1","type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]},"uuid":"a1"}"#.to_owned(),
        r#"{"parentUuid":"a1","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a.txt"}]},"uuid":"r1"}"#.to_owned(),
        r#"{"parentUuid":"a1","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","content":"b.txt"}]},"uuid":"r2"}"#.to_owned(),
    ])
    .expect("a conversation");
    assert_eq!(
        transcript.entries,
        [
            user("One"),
            user("Two"),
            user("Three"),
            tool("Bash", "ls"),
            result(false, "a.txt"),
            result(false, "b.txt"),
        ]
    );
}

#[test]
fn a_compaction_break_in_front_of_a_stopped_message_stays() {
    let transcript = read(&[
        user_line("u1", None, "Ship it"),
        assistant_line("a1", "u1", "Shipped."),
        r#"{"parentUuid":null,"logicalParentUuid":"a1","type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto"},"uuid":"b1"}"#.to_owned(),
        r#"{"parentUuid":"b1","type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nShipped the release."},"uuid":"c1"}"#.to_owned(),
        user_line("u2", Some("c1"), "Next thnig"),
        user_line("u3", Some("c1"), "Next thing"),
        assistant_line("a3", "u3", "On it."),
    ])
    .expect("a conversation");
    assert_eq!(
        transcript.entries,
        [
            user("Ship it"),
            assistant("Shipped."),
            compacted(true, "Shipped the release."),
            user("Next thing"),
            assistant("On it."),
        ]
    );
}

// MARK: - Background work (SessionTranscriptBackgroundTests)

/// Lines shaped as Claude Code 2.1.325 writes them.
fn started() -> Vec<String> {
    [
        json!({"type": "user", "uuid": "u1", "parentUuid": null, "message": {"role": "user", "content": "Run the tests and check the docs"}}),
        json!({"type": "assistant", "uuid": "a1", "message": {"role": "assistant", "model": "claude-opus-5-5", "content": [
            {"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {"command": "swift test", "description": "Run the tests", "run_in_background": true}},
            {"type": "tool_use", "id": "toolu_2", "name": "Agent", "input": {"description": "Check the docs", "prompt": "…", "run_in_background": true}},
        ]}}),
        json!({"type": "user", "uuid": "r1", "toolUseResult": {"stdout": "", "backgroundTaskId": "bk1"}, "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_1", "content": "Command running in background with ID: bk1."},
        ]}}),
        json!({"type": "user", "uuid": "r2", "toolUseResult": {"isAsync": true, "status": "async_launched", "agentId": "ag1", "description": "Check the docs"},
            "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_2", "content": "Async agent launched successfully."}]}}),
    ]
    .iter()
    .map(Value::to_string)
    .collect()
}

fn task(
    id: &str,
    kind: SessionTranscriptBackgroundTaskKind,
    title: &str,
) -> SessionTranscriptBackgroundTask {
    SessionTranscriptBackgroundTask {
        id: id.to_owned(),
        kind,
        title: title.to_owned(),
    }
}

#[test]
fn background_work_opens_and_reports_back() {
    let opened = read(&started()).expect("a conversation");
    assert_eq!(
        opened.background,
        [
            task(
                "bk1",
                SessionTranscriptBackgroundTaskKind::Shell,
                "Run the tests"
            ),
            task(
                "ag1",
                SessionTranscriptBackgroundTaskKind::Agent,
                "Check the docs"
            )
        ]
    );

    let notice = "<task-notification>\n<task-id>bk1</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<status>completed</status>\n<summary>Background command \"Run the tests\" completed (exit code 0)</summary>\n</task-notification>";
    let mut lines = started();
    lines.push(json!({"type": "user", "uuid": "n1", "parentUuid": "r2", "origin": {"kind": "task-notification"}, "message": {"role": "user", "content": notice}}).to_string());
    lines.push(json!({"type": "attachment", "attachment": {"type": "queued_command", "origin": {"kind": "task-notification"}, "commandMode": "task-notification",
        "prompt": "<task-notification>\n<task-id>ag1</task-id>\n<status>completed</status>\n<summary>Agent \"Check the docs\" finished</summary>\n</task-notification>"}}).to_string());
    let done = read(&lines).expect("a conversation");
    assert!(done.background.is_empty());
    // Claude Code's own words, between the turns; not the person's message.
    assert_shown(
        &done.entries[done.entries.len() - 2..],
        &[
            note("Background command \"Run the tests\" completed (exit code 0)"),
            note("Agent \"Check the docs\" finished"),
        ],
    );
    assert_eq!(users(&done), ["Run the tests and check the docs"]);
}

#[test]
fn a_notice_starts_a_turn_but_is_not_taken_back() {
    let notice =
        "<task-notification><task-id>bk1</task-id><status>completed</status></task-notification>";
    let mut lines = started();
    lines.push(json!({"type": "user", "uuid": "n1", "parentUuid": "r2", "timestamp": "2026-11-14T12:00:00Z", "message": {"role": "user", "content": notice}}).to_string());
    // The notice starts a turn: the working line is timed from it.
    let noticed = read(&lines).expect("a conversation");
    assert_eq!(
        noticed.run.prompt_at_millis,
        kt::instant_parse_millis("2026-11-14T12:00:00Z")
    );

    // A typed message after the same line the notice followed does not drop the notice's line.
    lines.push(json!({"type": "user", "uuid": "u2", "parentUuid": "r2", "timestamp": "2026-11-14T12:00:05Z", "message": {"role": "user", "content": "Thanks"}}).to_string());
    let thanked = read(&lines).expect("a conversation");
    assert_eq!(
        thanked.run.prompt_at_millis,
        kt::instant_parse_millis("2026-11-14T12:00:05Z")
    );
    assert_eq!(thanked.taken_back_messages, 0);
    // Without a summary nothing is shown (spec/transcripts/cases.json).
    assert!(
        !thanked
            .entries
            .iter()
            .any(|e| matches!(e.kind, EntryKind::Note))
    );
    assert_eq!(
        thanked.background,
        [task(
            "ag1",
            SessionTranscriptBackgroundTaskKind::Agent,
            "Check the docs"
        )]
    );
}

#[test]
fn subagent_lines_start_nothing() {
    let mut lines = started()[..2].to_vec();
    lines.push(json!({"type": "user", "uuid": "s1", "isSidechain": true, "toolUseResult": {"stdout": "", "backgroundTaskId": "bk9"}, "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": "toolu_1", "content": "Command running in background with ID: bk9."},
    ]}}).to_string());
    assert!(read(&lines).expect("a conversation").background.is_empty());
}

// MARK: - Bytes (Android-only cases)

#[test]
fn a_chunk_may_end_inside_a_character() {
    let log = "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"修复构建 🚀\"}}\n\
               {\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"完成 ✅\"}]}}\n";
    let data = log.as_bytes();
    let expected = [user("修复构建 🚀"), assistant("完成 ✅")];
    for cut in 1..data.len() {
        let mut scanner = Scanner::default();
        scanner.feed(&data[..cut]);
        scanner.feed(&data[cut..]);
        assert_eq!(
            scanner.finish().map(|t| t.entries),
            Some(expected.to_vec()),
            "cut at byte {cut}"
        );
    }
}

#[test]
fn a_large_irrelevant_line_between_turns_is_skipped() {
    let blob = format!(
        r#"{{"type":"api-request-blob","data":"{}"}}"#,
        "x".repeat(300 * 1024)
    );
    let log = [
        r#"{"type":"user","message":{"role":"user","content":"before the blob"}}"#,
        &blob,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"after the blob"}]}}"#,
    ]
    .join("\n");
    let expected = [user("before the blob"), assistant("after the blob")];
    assert_eq!(
        Transcript::parse(&log).expect("a conversation").entries,
        expected
    );

    // The same when the blob arrives in pieces, as it does from a file.
    let mut scanner = Scanner::default();
    for chunk in log.as_bytes().chunks(4096) {
        scanner.feed(chunk);
    }
    assert_eq!(scanner.finish().expect("a conversation").entries, expected);
}

#[test]
fn a_broken_line_is_skipped_not_the_file() {
    let mut bytes = Vec::new();
    let mut line = |text: &[u8]| {
        bytes.extend_from_slice(text);
        bytes.push(b'\n');
    };
    line(br#"{"type":"user","message":{"role":"user","content":"first"}}"#);
    line(br#"{"type":"user","message":{"role":"user","content":"never closed"#);
    line(br#"{"type":"user","message":{"role":"user","content":"short escape \u12"}}"#);
    line(br#"{"type":"user","message":{"role":"user","content":"no hex \uZZZZ"}}"#);
    line(br#"{"type":"user","message":{"role":"user","content":"comma"} "x"}"#);
    line(b"not json at all");
    line(b"{");
    line(b"[]");
    line(b"null");
    // Bytes that are not UTF-8.
    line(b"{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"\xFF\xFE\xE4\xBF\"}}");
    line(br#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"last"}]}}"#);

    let mut scanner = Scanner::default();
    scanner.feed(&bytes);
    assert_eq!(
        scanner.finish().expect("a conversation").entries,
        [user("first"), assistant("last")]
    );
}

#[test]
fn escaped_and_raw_unicode_read_the_same() {
    let log = [
        // 修复 and 🚀 written as escapes, the emoji as a surrogate pair.
        r#"{"type":"user","message":{"role":"user","content":"修复 🚀 café"}}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"完成 ✅ 👨‍👩‍👧"}]}}"#,
        // A byte order mark in front of a line.
        "\u{FEFF}{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"after a BOM\"}}",
    ];
    assert_eq!(
        read(&log).expect("a conversation").entries,
        [
            user("修复 🚀 café"),
            assistant("完成 ✅ 👨‍👩‍👧"),
            user("after a BOM")
        ]
    );

    // A cut never leaves half of a character.
    assert_eq!(clipped("🚀🚀🚀", 2), "🚀🚀…");
    assert_eq!(clipped("🚀🚀🚀", 3), "🚀🚀🚀");
}

#[test]
fn a_growing_log_is_read_whole_lines_at_a_time() {
    let first = r#"{"type":"user","message":{"role":"user","content":"one"}}"#;
    let second = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"two"}]}}"#;
    let third = r#"{"type":"user","message":{"role":"user","content":"three"}}"#;
    let mut scanner = Scanner::default();
    assert_eq!(scanner.snapshot(), None);

    // Claude Code is in the middle of writing the second line.
    scanner.feed(format!("{first}\n{}", &second[..40]).as_bytes());
    assert_eq!(
        scanner.snapshot().expect("a conversation").entries,
        [user("one")]
    );

    // The line is whole but its line end has not arrived: it waits for it,
    // so it is never counted twice; a finished log's last line counts.
    scanner.feed(&second.as_bytes()[40..]);
    assert_eq!(
        scanner.snapshot().expect("a conversation").entries,
        [user("one")]
    );
    assert_eq!(
        scanner.clone().finish().expect("a conversation").entries,
        [user("one"), assistant("two")]
    );

    scanner.feed(format!("\n{third}\n").as_bytes());
    let snapshot = scanner.snapshot();
    assert_eq!(
        snapshot.as_ref().expect("a conversation").entries,
        [user("one"), assistant("two"), user("three")]
    );
    assert_eq!(snapshot, scanner.finish());
}

// MARK: - Shared with both apps (spec/transcripts)

const CASES: &str = include_str!("../../../spec/transcripts/cases.json");
const RULES: &str = include_str!("../../../spec/transcripts/rules.json");

/// The line types the apps hand to their Codex reader; a case made only of
/// them is a Codex log.
const CODEX_LINE_TYPES: [&str; 11] = [
    "session_meta",
    "response_item",
    "event_msg",
    "turn_context",
    "compacted",
    "message",
    "function_call",
    "function_call_output",
    "local_shell_call",
    "custom_tool_call",
    "custom_tool_call_output",
];

fn kind_name(kind: &EntryKind) -> String {
    match kind {
        EntryKind::User => "user".to_owned(),
        EntryKind::Assistant => "assistant".to_owned(),
        EntryKind::Note => "note".to_owned(),
        EntryKind::Thinking => "thinking".to_owned(),
        EntryKind::Tool { name } => format!("tool:{name}"),
        EntryKind::ToolResult { failed: true } => "failed result".to_owned(),
        EntryKind::ToolResult { failed: false } => "result".to_owned(),
        EntryKind::Compacted { automatic: true } => "compacted (auto)".to_owned(),
        EntryKind::Compacted { automatic: false } => "compacted".to_owned(),
        EntryKind::Turn { .. } => "turn".to_owned(),
    }
}

/// The samples in cases.json read as they say, here and in both apps.
#[test]
fn shared_samples() {
    let cases: Value = serde_json::from_str(CASES).expect("cases.json");
    let cases = cases["cases"].as_array().expect("a list of cases");
    let (mut ran, mut codex) = (0, 0);
    let mut wrong = Vec::new();
    for sample in cases {
        let name = sample["name"].as_str().expect("a name");
        let log = sample["log"].as_array().expect("log lines");
        let lines: Vec<String> = log.iter().map(Value::to_string).collect();
        if log.iter().all(|line| {
            line["type"]
                .as_str()
                .is_some_and(|kind| CODEX_LINE_TYPES.contains(&kind))
        }) {
            // The apps' Codex half; this reader finds no conversation in it.
            assert_eq!(Transcript::parse(&lines.join("\n")), None, "{name}");
            codex += 1;
            continue;
        }
        // [kind, text], and a note's mark third.
        let expected: Vec<(String, String, Option<String>)> = sample["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .map(|pair| {
                let pair = pair.as_array().expect("[kind, text, mark?]");
                (
                    pair[0].as_str().expect("kind").to_owned(),
                    pair[1].as_str().expect("text").to_owned(),
                    pair.get(2).and_then(Value::as_str).map(str::to_owned),
                )
            })
            .collect();
        let entries = read(&lines).map(|t| t.entries).unwrap_or_default();
        let got: Vec<(String, String, Option<String>)> = entries
            .iter()
            .map(|e| {
                let mark = match e.kind {
                    EntryKind::Note => e.mark.clone(),
                    _ => None,
                };
                (kind_name(&e.kind), e.text.clone(), mark)
            })
            .collect();
        if got != expected {
            wrong.push(format!(
                "{name}\n  got:      {got:?}\n  expected: {expected:?}"
            ));
        }
        ran += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    assert!(
        ran > codex,
        "{ran} Claude Code cases ran, {codex} Codex cases skipped"
    );
}

/// The compiled lists are rules.json's (run spec/transcripts/generate.py).
#[test]
fn compiled_rules_match_the_json() {
    fn list(value: &Value) -> Vec<&str> {
        value
            .as_array()
            .expect("a list")
            .iter()
            .map(|v| v.as_str().expect("a string"))
            .collect()
    }
    fn set(value: &Value) -> BTreeSet<&str> {
        list(value).into_iter().collect()
    }
    fn map(value: &Value) -> BTreeMap<&str, &str> {
        value
            .as_object()
            .expect("an object")
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str().expect("a string")))
            .collect()
    }
    fn compiled_map<'a>(pairs: &[(&'a str, &'a str)]) -> BTreeMap<&'a str, &'a str> {
        let map: BTreeMap<_, _> = pairs.iter().copied().collect();
        assert_eq!(map.len(), pairs.len(), "a key twice in {pairs:?}");
        map
    }
    let compiled_set = |values: &[&'static str]| values.iter().copied().collect::<BTreeSet<_>>();

    let json: Value = serde_json::from_str(RULES).expect("rules.json");
    let claude = &json["claudeCode"];
    let without = &claude["withoutOrigin"];
    assert_eq!(
        set(&claude["personOrigins"]),
        compiled_set(ClaudeTranscriptRules::PERSON_ORIGINS)
    );
    assert_eq!(
        map(&claude["noteOrigins"]),
        compiled_map(ClaudeTranscriptRules::NOTE_ORIGINS)
    );
    assert_eq!(
        set(&claude["otherOrigins"]),
        compiled_set(ClaudeTranscriptRules::OTHER_ORIGINS)
    );
    assert_eq!(
        list(&claude["removedTags"]),
        ClaudeTranscriptRules::REMOVED_TAGS
    );
    assert_eq!(
        list(&claude["unwrappedTags"]),
        ClaudeTranscriptRules::UNWRAPPED_TAGS
    );
    assert_eq!(
        map(&claude["inputTags"]),
        compiled_map(ClaudeTranscriptRules::INPUT_TAGS)
    );
    assert_eq!(
        list(&claude["outputTags"]),
        ClaudeTranscriptRules::OUTPUT_TAGS
    );
    assert_eq!(
        map(&without["noteTags"]),
        compiled_map(ClaudeTranscriptRules::NOTE_TAGS_WITHOUT_ORIGIN)
    );
    assert_eq!(
        set(&without["noteTexts"]),
        compiled_set(ClaudeTranscriptRules::NOTE_TEXTS_WITHOUT_ORIGIN)
    );
    assert_eq!(
        list(&without["hiddenPrefixes"]),
        ClaudeTranscriptRules::HIDDEN_PREFIXES_WITHOUT_ORIGIN
    );
}

// ---- Nothing readable is dropped -----------------------------------------

fn read_json(lines: &[Value]) -> Option<Transcript> {
    read(&lines.iter().map(Value::to_string).collect::<Vec<_>>())
}

#[test]
fn thinking_shows_where_it_happened_and_unreadable_thinking_does_not() {
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Why?"}}),
        json!({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "thinking", "thinking": "  The cache expired.  ", "signature": "c2ln"},
            {"type": "thinking", "thinking": "   ", "signature": "c2ln"},
            {"type": "redacted_thinking", "data": "ZW5jcnlwdGVk"},
            {"type": "text", "text": "Because the cache expired."}
        ]}}),
    ])
    .unwrap();
    assert_eq!(
        t.entries,
        [
            user("Why?"),
            entry(EntryKind::Thinking, "The cache expired."),
            assistant("Because the cache expired.")
        ]
    );
}

#[test]
fn server_tools_show_as_tool_calls_and_their_encrypted_results_as_claude_code_words_them() {
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Plan it"}}),
        json!({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "server_tool_use", "id": "srvtoolu_1", "name": "advisor", "input": {}},
            {"type": "advisor_tool_result", "tool_use_id": "srvtoolu_1", "content": {"encrypted": "eA=="}},
            {"type": "server_tool_use", "id": "srvtoolu_2", "name": "advisor", "input": {}},
            {"type": "advisor_tool_result", "tool_use_id": "srvtoolu_2",
             "content": {"type": "advisor_tool_result_error", "error_code": "overloaded"}},
            {"type": "text", "text": "Planned."}
        ]}}),
    ])
    .unwrap();
    let advisor = entry(
        EntryKind::Tool {
            name: "advisor".into(),
        },
        "",
    );
    assert_eq!(
        t.entries,
        [
            user("Plan it"),
            advisor.clone(),
            result(
                false,
                "Advisor has reviewed the conversation and will apply the feedback"
            ),
            advisor,
            result(true, "Advisor unavailable (overloaded)"),
            assistant("Planned."),
        ]
    );
}

#[test]
fn an_advisor_call_keeps_the_model_claude_code_names_beside_it() {
    let advising = |model: &str| {
        json!({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "server_tool_use", "id": format!("srvtoolu_{model}"), "name": "advisor", "input": {}}
        ]}})
    };
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Plan it"}}),
        json!({"type": "attachment", "attachment":
            {"type": "advisor_tool", "available": true, "model": "claude-fable-5-2", "toolChange": "add"}}),
        advising("a"),
        // A subagent's word on the tool is its own.
        json!({"type": "attachment", "isSidechain": true, "attachment":
            {"type": "advisor_tool", "available": true, "model": "claude-opus-5-5"}}),
        advising("b"),
        json!({"type": "attachment", "attachment":
            {"type": "advisor_tool", "available": false, "toolChange": "remove"}}),
        advising("c"),
    ])
    .unwrap();
    let advisor = |model: &str| {
        entry(
            EntryKind::Tool {
                name: "advisor".into(),
            },
            model,
        )
    };
    assert_eq!(
        t.entries,
        [
            user("Plan it"),
            advisor("Fable 5.2"),
            advisor("Fable 5.2"),
            advisor("")
        ]
    );
}

#[test]
fn the_latest_call_keeps_when_it_started_and_what_it_is_doing() {
    let call = |id: &str, input: Value, at: &str| {
        json!({"type": "assistant", "timestamp": at, "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": id, "name": "Bash", "input": input}
        ]}})
    };
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Boot it"}}),
        call(
            "toolu_1",
            json!({"command": "adb wait-for-device", "description": "Wait for emulator boot and check installed app"}),
            "2026-11-23T09:09:51.000Z",
        ),
    ])
    .unwrap();
    assert_eq!(
        t.call.doing.as_deref(),
        Some("Waiting for emulator boot and checking installed app")
    );
    assert_eq!(
        t.call.at,
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_795_424_991))
    );
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "List"}}),
        call("toolu_2", json!({"command": "ls"}), "2026-11-23T09:10:00.000Z"),
    ])
    .unwrap();
    assert_eq!(t.call.doing, None);
}

/// Calls made together end in any order; each call and its result keep
/// the call's id, which pairs them.
#[test]
fn calls_and_their_results_keep_the_call_id() {
    let call = |id: &str, command: &str| {
        json!({"type": "assistant", "message": {"id": "m1", "role": "assistant", "content": [
            {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}
        ]}})
    };
    let came = |id: &str, text: &str| {
        json!({"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": id, "content": text}
        ]}})
    };
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Look"}}),
        call("toolu_1", "sleep 5; ls"),
        call("toolu_2", "pwd"),
        came("toolu_2", "/w"),
        came("toolu_1", "a.txt"),
    ])
    .unwrap();
    assert_eq!(
        t.entries,
        [
            user("Look"),
            tool("Bash", "sleep 5; ls"),
            tool("Bash", "pwd"),
            result(false, "/w"),
            result(false, "a.txt"),
        ]
    );
    let ids: Vec<Option<&str>> = t.entries.iter().map(|e| e.call.as_deref()).collect();
    assert_eq!(
        ids,
        [
            None,
            Some("toolu_1"),
            Some("toolu_2"),
            Some("toolu_2"),
            Some("toolu_1")
        ]
    );
}

/// A result with nothing to show is left out, and the others keep their
/// calls; a message taken back takes its results' ids with it.
#[test]
fn results_keep_their_calls_past_empty_results_and_taken_back_messages() {
    let call = |uuid: &str, parent: &str, id: &str, command: &str| {
        json!({"type": "assistant", "uuid": uuid, "parentUuid": parent, "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}
        ]}})
    };
    let t = read_json(&[
        json!({"type": "user", "uuid": "u1", "parentUuid": null, "message": {"role": "user", "content": "Look"}}),
        call("a1", "u1", "toolu_1", "true"),
        call("a2", "a1", "toolu_2", "ls"),
        json!({"type": "user", "uuid": "r1", "parentUuid": "a2", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_1", "content": ""},
            {"type": "tool_result", "tool_use_id": "toolu_2", "content": "a.txt"}
        ]}}),
    ])
    .unwrap();
    assert_eq!(
        t.entries,
        [
            user("Look"),
            tool("Bash", "true"),
            tool("Bash", "ls"),
            result(false, "a.txt")
        ]
    );
    let ids: Vec<Option<&str>> = t.entries.iter().map(|e| e.call.as_deref()).collect();
    assert_eq!(
        ids,
        [None, Some("toolu_1"), Some("toolu_2"), Some("toolu_2")]
    );

    let t = read_json(&[
        json!({"type": "user", "uuid": "u1", "parentUuid": null, "message": {"role": "user", "content": "First"}}),
        call("a1", "u1", "toolu_1", "ls"),
        json!({"type": "user", "uuid": "r1", "parentUuid": "a1", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_1", "content": "a.txt"}
        ]}}),
        json!({"type": "user", "uuid": "u2", "parentUuid": null, "message": {"role": "user", "content": "Second"}}),
        call("a2", "u2", "toolu_2", "pwd"),
        json!({"type": "user", "uuid": "r2", "parentUuid": "a2", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_2", "content": "/w"}
        ]}}),
    ])
    .unwrap();
    assert_eq!(t.taken_back_messages, 1);
    assert_eq!(
        t.entries,
        [user("Second"), tool("Bash", "pwd"), result(false, "/w")]
    );
    let ids: Vec<Option<&str>> = t.entries.iter().map(|e| e.call.as_deref()).collect();
    assert_eq!(ids, [None, Some("toolu_2"), Some("toolu_2")]);
}

/// A fetch runs on a line of its own, named by its address: the call under
/// way stays the last other one, as the screen draws that one as its step.
#[test]
fn a_fetch_leaves_the_call_under_way_as_it_was() {
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Read the guide"}}),
        json!({"type": "assistant", "timestamp": "2026-11-23T09:09:51.000Z", "message": {"id": "m1", "role": "assistant", "content": [
            {"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {"command": "ls guide", "description": "List the guide's pages"}}
        ]}}),
        json!({"type": "assistant", "timestamp": "2026-11-23T09:09:53.000Z", "message": {"id": "m1", "role": "assistant", "content": [
            {"type": "tool_use", "id": "toolu_2", "name": "Agent", "input": {"description": "Read the heading guide", "subagent_type": "web-fetch", "prompt": "Read https://example.com/guide/headings."}}
        ]}}),
    ])
    .unwrap();
    assert_eq!(t.call.doing.as_deref(), Some("Listing the guide's pages"));
    assert_eq!(
        t.call.at,
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_795_424_991))
    );
    assert_eq!(
        t.entries.last(),
        Some(&tool(
            "Fetch",
            "https://example.com/guide/headings\nRead the heading guide\n\nPrompt:\nRead https://example.com/guide/headings."
        ))
    );
}

/// A fetch sent to the background says so on its line, as Claude Code's does.
#[test]
fn a_fetch_sent_to_the_background_says_so() {
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Read the guide"}}),
        json!({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "toolu_1", "name": "Agent", "input": {"description": "Read the heading guide", "subagent_type": "web-fetch", "prompt": "Read https://example.com/guide/headings.", "run_in_background": true}}
        ]}}),
        json!({"type": "user", "toolUseResult": {"isAsync": true, "status": "async_launched", "agentId": "ag1", "description": "Read the heading guide"},
            "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_1", "content": "Async agent launched."}]}}),
    ])
    .unwrap();
    assert_eq!(
        t.entries.last(),
        Some(&result(
            false,
            "Fetching in background\n\nAsync agent launched."
        ))
    );
}

/// The address a fetch is named by, as Claude Code picks it out of what it
/// was asked: up to a space, a quote, an angle bracket, a backslash or "…",
/// less the punctuation that ends a sentence and a bracket closed but not
/// opened in it.
#[test]
fn a_fetch_is_named_by_the_first_address_claude_code_finds() {
    let url = |text: &str| SessionTranscriptScanner::first_url(text);
    assert_eq!(
        url("See https://example.com/a."),
        Some("https://example.com/a".into())
    );
    assert_eq!(
        url("(https://example.com/a)"),
        Some("https://example.com/a".into())
    );
    assert_eq!(
        url("https://example.com/wiki/Guide_(style)."),
        Some("https://example.com/wiki/Guide_(style)".into())
    );
    assert_eq!(
        url("https://example.com/a?."),
        Some("https://example.com/a".into())
    );
    assert_eq!(
        url("'https://example.com/q?x=1'"),
        Some("https://example.com/q?x=1".into())
    );
    assert_eq!(
        url("https://example.com/a…b"),
        Some("https://example.com/a".into())
    );
    assert_eq!(
        url("<http://example.com/b>"),
        Some("http://example.com/b".into())
    );
    assert_eq!(
        url("httpx://a and https://example.com/c"),
        Some("https://example.com/c".into())
    );
    assert_eq!(url("https://\u{a0}example.com"), None);
    assert_eq!(url("no address here"), None);
}

#[test]
fn models_are_named_as_the_screen_names_them() {
    assert_eq!(model_name("claude-fable-5-2"), "Fable 5.2");
    assert_eq!(model_name("claude-opus-5-5[1m]"), "Opus 5.5");
    assert_eq!(model_name("claude-sonnet-4-5-20250929"), "Sonnet 4.5");
    assert_eq!(model_name("claude-3-5-haiku-20241022"), "Haiku 3.5");
    assert_eq!(model_name("gpt-5"), "gpt-5");
    assert_eq!(model_name("claude-x1-2"), "claude-x1-2");
}

#[test]
fn claude_codes_notices_and_recaps_are_notes_on_the_main_chain_only() {
    let t = read_json(&[
        json!({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Go"}}),
        json!({"type": "system", "subtype": "informational", "content": "Goal still active · retrying in 1 min"}),
        json!({"type": "system", "subtype": "away_summary", "content": "While you were away: tests pass."}),
        json!({"type": "system", "subtype": "informational", "isSidechain": true, "content": "subagent noise"}),
        json!({"type": "system", "subtype": "informational", "content": "   "}),
    ])
    .unwrap();
    assert_shown(
        &t.entries,
        &[
            user("Go"),
            note("Goal still active · retrying in 1 min"),
            marked("※", "recap: While you were away: tests pass."),
        ],
    );
}

/// Reads the real logs named in `XF_LOGS` (one path a line) and prints
/// what they hold, kind by kind, for a look at real sessions after the
/// reading changes: `XF_LOGS=… cargo test real_logs -- --ignored --nocapture`.
#[test]
#[ignore = "reads the real logs named in XF_LOGS"]
fn real_logs() {
    let paths = std::env::var("XF_LOGS").unwrap_or_default();
    for path in paths.lines().filter(|p| !p.is_empty()) {
        let bytes = std::fs::read(path).expect("a readable log");
        let mut scanner = Scanner::default();
        let started = std::time::Instant::now();
        scanner.feed(&bytes);
        let fed = started.elapsed();
        let started = std::time::Instant::now();
        let _ = scanner.snapshot();
        println!(
            "{path}: read in {fed:?}, a snapshot in {:?}",
            started.elapsed()
        );
        let Some(transcript) = scanner.finish() else {
            println!("{path}: no conversation");
            continue;
        };
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for entry in &transcript.entries {
            *kinds.entry(kind_name(&entry.kind)).or_default() += 1;
        }
        println!("{path}: {} entries {kinds:?}", transcript.entries.len());
        for entry in transcript.entries.iter().rev().take(4).rev() {
            println!(
                "  {} {:?}",
                kind_name(&entry.kind),
                clipped(&entry.text, 120)
            );
        }
    }
}
