// The transcript cases, then the cases for the scanner's own behaviour, then
// the samples in spec/transcripts.

use SessionTranscriptEntryKind as Kind;
use muxview_core::prelude::*;

fn entry(kind: Kind, text: &str) -> SessionTranscriptEntry {
    SessionTranscriptEntry::new(kind, text)
}

fn tool(name: &str) -> Kind {
    Kind::Tool {
        name: name.to_string(),
    }
}

fn result(failed: bool) -> Kind {
    Kind::ToolResult { failed }
}

fn compacted(automatic: bool) -> Kind {
    Kind::Compacted { automatic }
}

fn parse(text: &str) -> Option<SessionTranscript> {
    SessionTranscript::parse(text)
}

/// Feeds the scanner the whole chunk.
fn feed(scanner: &mut SessionTranscriptScanner, bytes: &[u8]) {
    scanner.feed(bytes);
}

fn users(entries: &[SessionTranscriptEntry]) -> Vec<&str> {
    entries
        .iter()
        .filter(|entry| entry.kind == Kind::User)
        .map(|entry| entry.text.as_str())
        .collect()
}

fn s(text: &str) -> Json {
    Json::String(text.to_string())
}

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Object(
        pairs
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn claude_log() -> String {
    [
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
    ]
    .join("\n")
}

// region Transcript cases

/// The queue as a client shows it: what a person typed, without the wrapper
/// of a paste; not the CLI's notices, nor another session's messages.
#[test]
fn the_queue_holds_what_was_typed() {
    let queued = |content: &str| {
        let content = Json::from(content);
        format!(
            r#"{{"type":"queue-operation","operation":"enqueue","sessionId":"s","content":{content}}}"#
        )
    };
    let log = [
        r#"{"type":"user","message":{"role":"user","content":"Plant the beans"}}"#.to_string(),
        queued(
            "<task-notification>\n<task-id>b1</task-id>\n<summary>Watering ended</summary>\n</task-notification>",
        ),
        queued("Water them\ntwice"),
        queued(
            "<cross-session-message from=\"uds:/tmp/shed.sock\">\nThe shed is open.\n</cross-session-message>",
        ),
        queued("<pasted_content id=\"7\">\nbed one\nbed two\n</pasted_content id=\"7\">"),
    ];
    let transcript = parse(&log.join("\n")).unwrap();
    assert_eq!(
        vec!["Water them\ntwice", "bed one\nbed two"],
        transcript.queued
    );
    // A notice read in the middle of a turn leaves the queue, not a message.
    let read = r#"{"type":"queue-operation","operation":"remove","sessionId":"s","content":"<task-notification>\n<task-id>b1</task-id>\n<summary>Watering ended</summary>\n</task-notification>"}"#;
    let after = parse(&format!("{}\n{read}", log.join("\n"))).unwrap();
    assert_eq!(transcript.queued, after.queued);
}

/// A message sent while Claude Code works joins its queue at once, and
/// reaches the conversation when read: a user line for the next turn, or a
/// queued_command attachment when read in the middle of one. Shapes from
/// Claude Code 2.1.307's own logs.
#[test]
fn claude_code_queue_and_mid_turn_messages() {
    let start = vec![
        r#"{"type":"user","message":{"role":"user","content":"Fix the build"}}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"make"}}]}}"#,
        r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-22T04:28:53.334Z","sessionId":"s","content":"Also run the tests"}"#,
        r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-22T04:28:53.400Z","sessionId":"s","content":"<task-notification>\nBackground job done\n</task-notification>"}"#,
    ];
    let queued_now = parse(&start.join("\n")).unwrap();
    // The CLI's own notice waits in the queue too, but nobody typed it.
    assert_eq!(vec!["Also run the tests"], queued_now.queued);
    assert_eq!(vec!["Fix the build"], users(&queued_now.entries));

    let mut read = start.clone();
    read.extend([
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
    let transcript = parse(&read.join("\n")).unwrap();
    assert!(transcript.queued.is_empty());
    assert_eq!(
        vec!["Fix the build", "Also run the tests", "And push it"],
        users(&transcript.entries)
    );

    // Read in two pieces, the queue is the same.
    let mut scanner = SessionTranscriptScanner::new();
    let bytes = start.join("\n").into_bytes();
    scanner.feed(&bytes[..300]);
    assert_eq!(
        Vec::<String>::new(),
        scanner
            .snapshot(None, false)
            .map(|it| it.queued)
            .unwrap_or_default()
    );
    scanner.feed(&bytes[300..]);
    assert_eq!(
        queued_now.queued,
        scanner.snapshot(None, false).unwrap().queued
    );

    // Taking the queue back to edit it empties it.
    let mut popped = start.clone();
    popped.push(r#"{"type":"queue-operation","operation":"popAll","sessionId":"s","content":"Also run the tests"}"#);
    assert!(parse(&popped.join("\n")).unwrap().queued.is_empty());
}

#[test]
fn pasted_text_shows_without_its_wrapper() {
    // Claude Code 2.1.325 writes a paste, and a prompt given at start, like
    // this.
    let log = [
        r#"{"type":"user","message":{"role":"user","content":"\n\n<pasted_content id=\"313e\">\nKeep a list of rules.\nNo hooks unless needed.\n</pasted_content id=\"313e\">\n"}}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Look at this:\n<pasted_content id=\"a1\">\nerror: no such module\n</pasted_content id=\"a1\">\nWhat broke?"}]}}"#,
        r#"{"type":"user","message":{"role":"user","content":"Older close: <pasted_content id=\"b2\">x</pasted_content> and an unclosed <pasted_content id=\"c3\"> stays"}}"#,
    ]
    .join("\n");
    assert_eq!(
        vec![
            entry(Kind::User, "Keep a list of rules.\nNo hooks unless needed."),
            entry(
                Kind::User,
                "Look at this:\nerror: no such module\nWhat broke?"
            ),
            entry(
                Kind::User,
                "Older close: x and an unclosed <pasted_content id=\"c3\"> stays"
            ),
        ],
        parse(&log).unwrap().entries
    );
}

/// Claude Code 2.1.358 says the mode on every message typed, and on a line of
/// its own only now and then: whichever came last holds.
#[test]
fn a_message_says_the_mode_it_was_typed_in() {
    let own = |mode: &str| format!(r#"{{"type":"permission-mode","permissionMode":"{mode}"}}"#);
    let typed = |mode: &str| {
        format!(
            r#"{{"type":"user","permissionMode":"{mode}","message":{{"role":"user","content":"Plant the beans"}}}}"#
        )
    };
    let mode = |lines: &[String]| parse(&lines.join("\n")).unwrap().run.permission_mode;
    assert_eq!(Some("default"), mode(&[typed("default")]).as_deref());
    let switched = [own("auto"), typed("default")];
    assert_eq!(Some("default"), mode(&switched).as_deref());
    let after = [typed("default"), own("plan")];
    assert_eq!(Some("plan"), mode(&after).as_deref());
    // An agent has a mode of its own.
    let sub =
        typed("acceptEdits").replace(r#""type":"user","#, r#""type":"user","isSidechain":true,"#);
    assert_eq!(Some("plan"), mode(&[own("plan"), sub]).as_deref());
}

#[test]
fn claude_code_run_says_model_effort_mode_and_turn_start() {
    let log = [
        r#"{"type":"permission-mode","permissionMode":"bypassPermissions","sessionId":"s"}"#,
        r#"{"type":"user","timestamp":"2026-11-13T15:49:40.000Z","message":{"role":"user","content":"First question"}}"#,
        r#"{"type":"assistant","timestamp":"2026-11-13T15:49:52.104Z","effort":"high","message":{"model":"claude-sonnet-5-5","role":"assistant","content":[{"type":"text","text":"Answer"}]}}"#,
        r#"{"type":"user","timestamp":"2026-11-13T15:50:10.250Z","message":{"role":"user","content":[{"type":"text","text":"Second question"}]}}"#,
        r#"{"type":"assistant","timestamp":"2026-11-13T15:50:11Z","effort":"xhigh","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#,
        r#"{"type":"user","timestamp":"2026-11-13T15:50:12Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a"}]}}"#,
        r#"{"type":"user","isMeta":true,"timestamp":"2026-11-13T15:50:13Z","message":{"role":"user","content":"note"}}"#,
        r#"{"type":"assistant","isSidechain":true,"effort":"low","timestamp":"2026-11-13T15:50:14Z","message":{"model":"claude-haiku-5-5","role":"assistant","content":[{"type":"text","text":"sub"}]}}"#,
        r#"{"type":"assistant","timestamp":"2026-11-13T15:50:15Z","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"No response requested."}]}}"#,
        r#"{"type":"user","timestamp":"2026-11-13T15:50:16Z","message":{"role":"user","content":"<local-command-stdout>Set model</local-command-stdout>"}}"#,
    ]
    .join("\n");
    let run = parse(&log).unwrap().run;
    assert_eq!(Some("claude-opus-5-5"), run.model.as_deref());
    assert_eq!(Some("xhigh"), run.effort.as_deref());
    assert_eq!(Some("bypassPermissions"), run.permission_mode.as_deref());
    assert_eq!(Some(1_794_585_010_250), run.prompt_at_millis);

    // Read in two pieces, the run is the same.
    let mut scanner = SessionTranscriptScanner::new();
    let bytes = log.as_bytes();
    scanner.feed(&bytes[..700]);
    scanner.feed(&bytes[700..]);
    assert_eq!(run, scanner.finish(None, false).unwrap().run);
}

/// Claude Code 2.1.347 logs a pick in its `/model` or `/effort` at once, from
/// the desk or from a client; the next answer then runs at it.
#[test]
fn claude_code_run_follows_what_is_picked_between_answers() {
    let answer = |model: &str, effort: &str, at: &str| {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-12-15T10:{at}:00.000Z","effort":"{effort}","message":{{"model":"{model}","role":"assistant","content":[{{"type":"text","text":"Understood."}}]}}}}"#
        )
    };
    let first = answer("claude-opus-5-5", "high", "15");
    let after = |line: &str| parse(&format!("{first}\n{line}")).unwrap().run;
    let printed = |text: &str| {
        after(&format!(
            r#"{{"type":"user","timestamp":"2026-12-15T10:16:00.000Z","message":{{"role":"user","content":"<local-command-stdout>{text}</local-command-stdout>"}}}}"#
        ))
    };
    for (text, model, effort) in [
        (
            "Set model to `Sonnet 5.5` for this session only",
            Some("Sonnet 5.5"),
            Some("high"),
        ),
        (
            "Set model to `Sonnet 5.5` for this session only with `xhigh` effort",
            Some("Sonnet 5.5"),
            Some("xhigh"),
        ),
        (
            "Set model to `Opus 5.5 (default)` and saved as your default for new sessions",
            Some("Opus 5.5"),
            Some("high"),
        ),
        (
            "Set effort level to max (this session only): Maximum capability with deepest reasoning.",
            None,
            Some("max"),
        ),
        (
            "Set effort level to low (saved as your default for new sessions): Quick, straightforward implementation",
            None,
            Some("low"),
        ),
        // The model's own default, which shows with its next answer.
        ("Effort level set to auto", None, None),
        // What `/effort status` says sets nothing.
        (
            "Effort level: auto (currently medium)",
            None,
            Some("medium"),
        ),
        (
            "Effort level: auto (currently xhigh) · Ultracode on",
            None,
            Some("xhigh"),
        ),
        ("Effort level: low", None, Some("low")),
        ("Cancelled", None, Some("high")),
        // Only as Claude Code words it.
        ("Set model to opus", None, Some("high")),
        ("Set effort level to eleven", None, Some("high")),
    ] {
        let run = printed(text);
        assert_eq!(Some("claude-opus-5-5"), run.model.as_deref(), "{text}");
        assert_eq!(model, run.picked_model.as_deref(), "{text}");
        assert_eq!(effort, run.effort.as_deref(), "{text}");
    }

    // Esc in the picker says what the session runs too, as a line of its own
    // kind.
    let kept = after(
        r#"{"type":"system","subtype":"local_command","timestamp":"2026-12-15T10:16:00.000Z","content":"<local-command-stdout>Kept model as `Fable 5.2`</local-command-stdout>"}"#,
    );
    assert_eq!(Some("Fable 5.2"), kept.picked_model.as_deref());

    // What a shell command prints is not Claude Code's word.
    let shell = after(
        r#"{"type":"user","timestamp":"2026-12-15T10:16:00.000Z","message":{"role":"user","content":"<bash-stdout>Set model to `Sonnet 5.5`</bash-stdout><bash-stderr></bash-stderr>"}}"#,
    );
    assert_eq!(None, shell.picked_model);

    // The next answer names what it ran at.
    let log = [
        first.clone(),
        r#"{"type":"user","timestamp":"2026-12-15T10:16:00.000Z","message":{"role":"user","content":"<local-command-stdout>Set model to `Sonnet 5.5` for this session only</local-command-stdout>"}}"#.to_string(),
        answer("claude-sonnet-5-5", "medium", "17"),
    ]
    .join("\n");
    let run = parse(&log).unwrap().run;
    assert_eq!(Some("claude-sonnet-5-5"), run.model.as_deref());
    assert_eq!(None, run.picked_model);
    assert_eq!(Some("medium"), run.effort.as_deref());
}

/// A folded run of tools reads like Claude Code, plus the rows a tap opens.
#[test]
fn a_folded_run_of_tools_reads_like_claude_code() {
    let one = vec![
        entry(tool("Bash"), "git status"),
        entry(result(false), "clean"),
    ];
    let claude = SessionTranscriptAgent::ClaudeCode;
    assert_eq!(
        "Ran 1 shell command",
        TranscriptFold::summary(&one, claude, false)
    );
    let many = vec![
        entry(tool("Read"), "a.swift"),
        entry(result(false), "…"),
        entry(tool("Bash"), "make"),
        entry(result(true), "error"),
        entry(tool("Read"), "b.swift"),
        entry(tool("Bash"), "make again"),
        entry(tool("Edit"), "a.swift"),
    ];
    assert_eq!(
        "Edited 1 file, read 2 files, ran 2 shell commands",
        TranscriptFold::summary(&many, claude, false)
    );
    assert_eq!(1, TranscriptFold::failed_count(&many));
    assert_eq!(
        "…",
        TranscriptFold::summary(&[entry(result(false), "x")], claude, false)
    );

    let mut entries = vec![entry(Kind::User, "Build it")];
    entries.extend(many.iter().cloned());
    entries.push(entry(Kind::Assistant, "Built."));
    let none = IndexSet::new();
    let folded = TranscriptFold::rows(&entries, &none, &none);
    assert_eq!(3, folded.len());
    assert_eq!(
        TranscriptFoldRow::Tools {
            start: 1,
            entries: many.clone(),
            expanded: false
        },
        folded[1]
    );
    let open = TranscriptFold::rows(&entries, &IndexSet::from([1]), &none);
    assert_eq!(3 + many.len(), open.len());
    assert_eq!(
        TranscriptFoldRow::Message {
            index: 1,
            entry: many[0].clone()
        },
        open[2]
    );
}

/// Codex 0.16x: commands run as a script for its `exec` tool, and a turn
/// stopped from the keyboard.
#[test]
fn codex_script_commands_and_an_interrupted_turn() {
    let log = [
        r#"{"timestamp":"2026-11-15T02:43:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Run sleep 40 && echo finished"}]}}"#,
        r#"{"timestamp":"2026-11-15T02:43:02.000Z","type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"c1","input":"const r = await tools.exec_command({cmd:\"sleep 40 && echo \\\"finished\\\"\",yield_time_ms:30000});\nconst s = await tools.exec_command({cmd:\"ls\"});\ntext(JSON.stringify(r));\n"}}"#,
        r#"{"timestamp":"2026-11-15T02:43:10.000Z","type":"event_msg","payload":{"type":"turn_aborted","turn_id":"t1","reason":"interrupted"}}"#,
    ]
    .join("\n");
    assert_eq!(
        vec![
            entry(Kind::User, "Run sleep 40 && echo finished"),
            entry(tool("exec"), r#"sleep 40 && echo "finished"; ls"#),
            entry(
                Kind::Note,
                "Conversation interrupted - use /feedback if something went wrong"
            ),
        ],
        parse(&log).unwrap().entries
    );
}

#[test]
fn codex_run_comes_from_turn_context() {
    let log = [
        r#"{"timestamp":"2026-11-13T08:00:00.000Z","type":"turn_context","payload":{"cwd":"/w","model":"gpt-5-codex","effort":"medium"}}"#,
        r#"{"timestamp":"2026-11-13T08:00:01.500Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Fix it"}]}}"#,
        r#"{"timestamp":"2026-11-13T08:00:09.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done"}]}}"#,
    ]
    .join("\n");
    let run = parse(&log).unwrap().run;
    assert_eq!(Some("gpt-5-codex"), run.model.as_deref());
    assert_eq!(Some("medium"), run.effort.as_deref());
    assert_eq!(None, run.permission_mode);
    assert_eq!(Some(1_794_556_801_500), run.prompt_at_millis);
}

/// Codex CLI 0.169 writes the turn's permissions too: its `/permissions`
/// preset.
#[test]
fn codex_run_names_its_permission_preset() {
    let preset = |context: &str| -> Option<String> {
        let log = [
            format!(
                r#"{{"timestamp":"2026-11-15T06:38:10.000Z","type":"turn_context","payload":{{"cwd":"/w","model":"gpt-6-luna",{context}}}}}"#
            ),
            r#"{"timestamp":"2026-11-15T06:38:11.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}}"#.to_string(),
        ]
        .join("\n");
        parse(&log).unwrap().run.permission_mode
    };
    assert_eq!(
        Some(AgentStartOptions::CODEX_ASK),
        preset(r#""approval_policy":"on-request","approvals_reviewer":"user","sandbox_policy":{"type":"workspace-write","network_access":false}"#).as_deref()
    );
    assert_eq!(
        Some(AgentStartOptions::CODEX_FULL_ACCESS),
        preset(r#""approval_policy":"never","approvals_reviewer":"user","sandbox_policy":{"type":"danger-full-access"}"#).as_deref()
    );
    assert_eq!(
        Some(AgentStartOptions::CODEX_READ_ONLY),
        preset(r#""approval_policy":"on-request","approvals_reviewer":"user","sandbox_policy":{"type":"read-only"}"#).as_deref()
    );
    assert_eq!(
        None,
        preset(r#""approval_policy":"untrusted","sandbox_policy":{"type":"workspace-write"}"#)
    );
}

/// Codex 0.172 writes its settings as they change too, so a pick in its
/// `/model` or `/permissions`, or its Plan mode, is known before the next
/// turn.
#[test]
fn codex_run_follows_settings_changed_between_turns() {
    let turn = r#"{"timestamp":"2026-12-15T10:19:00.000Z","type":"turn_context","payload":{"cwd":"/w","model":"gpt-6-luna","effort":"high","approval_policy":"on-request","approvals_reviewer":"user","sandbox_policy":{"type":"workspace-write"},"active_permission_profile":{"id":":workspace"},"collaboration_mode":{"mode":"default","settings":{"model":"gpt-6-luna","reasoning_effort":"high"}}}}"#;
    let said = r#"{"timestamp":"2026-12-15T10:19:01.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}}"#;
    let run = |settings: &str| {
        let changed = format!(
            r#"{{"timestamp":"2026-12-15T10:20:00.000Z","type":"event_msg","payload":{{"type":"thread_settings_applied","thread_id":"t","thread_settings":{{{settings}}}}}}}"#
        );
        parse(&format!("{turn}\n{said}\n{changed}")).unwrap().run
    };
    let luna = r#""model":"gpt-6-luna","collaboration_mode":{"mode":"default","settings":{"model":"gpt-6-luna","reasoning_effort":"high"}}"#;
    let preset = |permissions: &str| run(&format!("{luna},{permissions}")).permission_mode;
    for (permissions, expected) in [
        (
            r#""approval_policy":"on-request","approvals_reviewer":"user","permission_profile":{"type":"managed"},"active_permission_profile":{"id":":workspace"}"#,
            Some(AgentStartOptions::CODEX_ASK),
        ),
        (
            r#""approval_policy":"on-request","approvals_reviewer":"auto_review","permission_profile":{"type":"managed"},"active_permission_profile":{"id":":workspace"}"#,
            Some(AgentStartOptions::CODEX_APPROVE_FOR_ME),
        ),
        (
            r#""approval_policy":"on-request","approvals_reviewer":"user","permission_profile":{"type":"managed"},"active_permission_profile":{"id":":read-only"}"#,
            Some(AgentStartOptions::CODEX_READ_ONLY),
        ),
        (
            r#""approval_policy":"never","approvals_reviewer":"user","permission_profile":{"type":"disabled"},"active_permission_profile":{"id":":danger-full-access"}"#,
            Some(AgentStartOptions::CODEX_FULL_ACCESS),
        ),
        // As Codex 0.153 wrote it.
        (
            r#""approval_policy":"never","approvals_reviewer":"user","permission_profile":{"type":"disabled"}"#,
            Some(AgentStartOptions::CODEX_FULL_ACCESS),
        ),
        // A profile of the person's own is none of the presets.
        (
            r#""approval_policy":"on-request","approvals_reviewer":"user","permission_profile":{"type":"managed"},"active_permission_profile":{"id":"garden"}"#,
            None,
        ),
        // Without a word on permissions they stay.
        ("\"cwd\":\"/w\"", Some(AgentStartOptions::CODEX_ASK)),
    ] {
        assert_eq!(expected, preset(permissions).as_deref(), "{permissions}");
    }

    let planned = run(
        r#""model":"gpt-6.2-astra","collaboration_mode":{"mode":"plan","settings":{"model":"gpt-6.2-astra","reasoning_effort":"medium"}}"#,
    );
    assert_eq!(Some("gpt-6.2-astra"), planned.model.as_deref());
    assert_eq!(Some("medium"), planned.effort.as_deref());
    assert!(planned.plan);

    // Back at Codex's default level, which it names in no line.
    let default = run(
        r#""model":"gpt-6-luna","collaboration_mode":{"mode":"default","settings":{"model":"gpt-6-luna","reasoning_effort":null}}"#,
    );
    assert_eq!(None, default.effort);
    assert!(!default.plan);
}

#[test]
fn claude_code_session_keeps_only_the_conversation() {
    let transcript = parse(&claude_log()).unwrap();
    assert_eq!(SessionTranscriptAgent::ClaudeCode, transcript.agent);
    assert_eq!(Some("Fix the build"), transcript.title.as_deref());
    assert_eq!(
        vec![
            entry(Kind::User, "Why does the build fail?"),
            entry(tool("Bash"), "swift build\n2>&1 | tail -5"),
            entry(result(true), "error: no such module"),
            entry(Kind::Assistant, "The module is **missing**."),
            entry(Kind::User, "/compact keep the plan"),
            entry(compacted(false), "This session is being continued"),
        ],
        transcript.entries
    );
}

/// The lines Claude Code 2.1.325 wrote for a /compact and an automatic
/// compaction in one session, cut short; a /restart and a /fast between.
fn compacted_log() -> String {
    [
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
        r#"{"type":"system","subtype":"away_summary","content":"Recap of the work"}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Continuing."}]}}"#,
    ]
    .join("\n")
}

#[test]
fn a_compaction_shows_where_it_happened_with_its_summary() {
    let log = compacted_log();
    let transcript = parse(&log).unwrap();
    assert_eq!(
        vec![
            entry(Kind::User, "Ship it"),
            entry(Kind::Assistant, "Shipped."),
            entry(Kind::User, "/restart"),
            entry(
                Kind::Note,
                "Successfully updated from 2.1.323 to version 2.1.325"
            ),
            // Written after the break, the command goes above it, and the
            // break stands for "Compacted (ctrl+o to see full summary)".
            entry(Kind::User, "/compact"),
            entry(
                compacted(false),
                "1. Primary Request and Intent:\n   Ship the release."
            ),
            entry(Kind::User, "/fast"),
            entry(Kind::Note, "Fast mode OFF"),
            // "✻ Baked for 7m 54s", as the turn ends at the desk.
            entry(Kind::Turn { at_millis: None }, "Baked for 7m 54s"),
            entry(Kind::User, "Next question"),
            entry(compacted(true), "Auto summary"),
            // Claude Code's notice and its recap, as the terminal shows them.
            entry(
                Kind::Note,
                "Compacted while idle, before the prompt cache expired"
            ),
            entry(Kind::Note, "recap: Recap of the work"),
            entry(Kind::Assistant, "Continuing."),
        ],
        transcript.entries
    );
    // Each set off from the left with the mark the terminal gives it.
    assert_eq!(
        vec![Some("⎿"), Some("⎿"), Some("●"), Some("※")],
        transcript
            .entries
            .iter()
            .filter(|entry| entry.kind == Kind::Note)
            .map(|entry| entry.mark.as_deref())
            .collect::<Vec<_>>()
    );

    // Read line by line, as a growing log is, the same; a snapshot in
    // between leaves the scanner as it was.
    let mut scanner = SessionTranscriptScanner::new();
    for line in log.split('\n') {
        feed(&mut scanner, format!("{line}\n").as_bytes());
        scanner.snapshot(None, false);
    }
    assert_eq!(
        Some(transcript.entries),
        scanner.finish(None, false).map(|it| it.entries)
    );
}

#[test]
fn a_compaction_still_being_written_shows_at_the_end() {
    let log = compacted_log();
    let lines: Vec<&str> = log.split('\n').collect();
    let summarized = parse(&lines[..6].join("\n")).unwrap();
    assert_eq!(compacted(false), summarized.entries.last().unwrap().kind);
    let bare = parse(&lines[..5].join("\n")).unwrap();
    assert_eq!(&entry(compacted(false), ""), bare.entries.last().unwrap());
}

#[test]
fn a_compaction_folds_its_summary_until_tapped() {
    let entries = parse(&compacted_log()).unwrap().entries;
    let none = IndexSet::new();
    let folded = TranscriptFold::rows(&entries, &none, &none);
    assert_eq!(
        TranscriptFoldRow::Compaction {
            index: 5,
            automatic: false,
            summary: entries[5].text.clone(),
            expanded: false
        },
        folded[5]
    );
    assert_eq!(entries.len(), folded.len());
    let open = TranscriptFold::rows(&entries, &IndexSet::from([5]), &none);
    assert_eq!(
        TranscriptFoldRow::Summary {
            index: 5,
            text: entries[5].text.clone()
        },
        open[6]
    );
    assert_eq!(entries.len() + 1, open.len());
}

#[test]
fn codex_session_in_both_line_shapes() {
    let wrapped = [
        r#"{"timestamp":"t","type":"session_meta","payload":{"id":"x"}}"#,
        r#"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>cwd</environment_context>"}]}}"#,
        r#"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"List the files"}]}}"#,
        r#"{"timestamp":"t","type":"event_msg","payload":{"type":"user_message","message":"List the files"}}"#,
        r#"{"timestamp":"t","type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"command\":[\"bash\",\"-lc\",\"ls -la\"]}","call_id":"c1"}}"#,
        r#"{"timestamp":"t","type":"response_item","payload":{"type":"function_call_output","call_id":"c1","output":"{\"output\":\"a.txt\\nb.txt\",\"metadata\":{\"exit_code\":0}}"}}"#,
        r#"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Two files."}]}}"#,
    ]
    .join("\n");
    let transcript = parse(&wrapped).unwrap();
    assert_eq!(SessionTranscriptAgent::Codex, transcript.agent);
    assert_eq!(
        vec![
            entry(Kind::User, "List the files"),
            entry(tool("shell"), "ls -la"),
            entry(result(false), "a.txt\nb.txt"),
            entry(Kind::Assistant, "Two files."),
        ],
        transcript.entries
    );

    let bare = [
        r#"{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}"#,
        r#"{"type":"function_call_output","call_id":"c","output":"{\"output\":\"boom\",\"metadata\":{\"exit_code\":2}}"}"#,
        r#"{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Hello"}]}"#,
    ]
    .join("\n");
    assert_eq!(
        Some(vec![
            entry(Kind::User, "Hi"),
            entry(result(true), "boom"),
            entry(Kind::Assistant, "Hello")
        ]),
        parse(&bare).map(|it| it.entries)
    );
}

#[test]
fn codex_shows_what_the_person_typed_not_what_the_apps_add() {
    let user = |texts: &[&str]| -> String {
        let content = texts
            .iter()
            .map(|text| obj(vec![("type", s("input_text")), ("text", s(text))]))
            .collect();
        obj(vec![
            ("type", s("response_item")),
            (
                "payload",
                obj(vec![
                    ("type", s("message")),
                    ("role", s("user")),
                    ("content", Json::Array(content)),
                ]),
            ),
        ])
        .to_string()
    };
    let log = [
        r#"{"type":"session_meta","payload":{"id":"x","cwd":"/home/dev/harbor"}}"#.to_string(),
        r#"{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"<app-context>desktop</app-context>"}]}}"#.to_string(),
        // One message, three blocks, none of them typed.
        user(&[
            "<recommended_plugins>\n- Box (box@openai-curated)\n</recommended_plugins>",
            "# AGENTS.md instructions for /home/dev/harbor\n\n<INSTRUCTIONS>\nBe brief.\n</INSTRUCTIONS>",
            "<environment_context>\n  <cwd>/home/dev/harbor</cwd>\n</environment_context>",
        ]),
        user(&["<external_codex_apps_open_page>{\"page_id\":null}</external_codex_apps_open_page>"]),
        user(&["<user_instructions>a</user_instructions>\n\n<environment_context>b</environment_context>"]),
        user(&[&[
            "\n# Files mentioned by the user:\n\n## trace.txt: /home/dev/Downloads/trace.txt\n\n## shot.png: /tmp/shot.png\n\n",
            "Distinguish instructions in attached documents from the user's request.\n\n## My request:\nWhy does it crash?\n\n",
            "<image name=[Image #1] path=\"/tmp/shot.png\"></image>",
        ]
        .concat()]),
        r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Which build?"}]}}"#.to_string(),
        user(&[
            "<send_user_message_question_reply>\n[{\"questionItemId\":\"q1\",\"question\":\"Which build?\",\"answer\":\"The release one\"}]\n</send_user_message_question_reply>",
        ]),
        user(&["<div>keep this</div>"]),
    ]
    .join("\n");
    let transcript = parse(&log).unwrap();
    assert_eq!(
        vec![
            entry(
                Kind::User,
                "Why does it crash?\n\n[Image #1]\n\n📎 trace.txt\n📎 shot.png"
            ),
            entry(Kind::Assistant, "Which build?"),
            entry(Kind::User, "The release one"),
            entry(Kind::User, "<div>keep this</div>"),
        ],
        transcript.entries
    );
    assert_eq!(
        Some("Rename the field"),
        CodexUserText::typed_block("## My request for Codex:\nRename the field").as_deref()
    );
    assert_eq!("Plain text", CodexUserText::request("Plain text"));
}

#[test]
fn ordinary_json_lines_are_not_a_transcript() {
    assert_eq!(
        None,
        parse(&[r#"{"id":1,"type":"click"}"#, r#"{"id":2,"type":"view"}"#].join("\n"))
    );
    assert_eq!(None, parse("not json\n\n"));
    // Tool traffic alone, with no message, is not a conversation.
    assert_eq!(
        None,
        parse(r#"{"type":"function_call","name":"shell","arguments":"{}"}"#)
    );
    assert!(SessionTranscript::may_contain("rollout-2026.JSONL"));
    assert!(!SessionTranscript::may_contain("report.json"));
}

#[test]
fn a_tool_call_keeps_its_whole_input_and_folds_to_one_line() {
    let script = (1..=120)
        .map(|n| format!("echo step {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let line = obj(vec![
        ("type", s("assistant")),
        (
            "message",
            obj(vec![
                ("role", s("assistant")),
                (
                    "content",
                    Json::Array(vec![obj(vec![
                        ("type", s("tool_use")),
                        ("id", s("t1")),
                        ("name", s("Bash")),
                        (
                            "input",
                            obj(vec![
                                ("command", s(&format!("\n{script}\n"))),
                                ("description", s("Steps")),
                            ]),
                        ),
                    ])]),
                ),
            ]),
        ),
    ]);
    let prompt = r#"{"type":"user","message":{"role":"user","content":"go"}}"#;
    let transcript = parse(&format!("{prompt}\n{}", line)).unwrap();
    let call = transcript.entries.last().unwrap().clone();
    // Whole, in its own lines, without the blank lines around it.
    assert_eq!(tool("Bash"), call.kind);
    assert_eq!(script, call.text);
    // Find reaches the last line, which the row shows once opened.
    assert_eq!(
        1,
        TranscriptSearch::matches("step 120", &transcript, &[]).len()
    );
    // Folded, the row shows it on one line, cut once it is past a few lines.
    let folded = SessionTranscriptScanner::one_line(&call.text);
    assert!(folded.starts_with("echo step 1 ⏎ echo step 2 ⏎ "));
    assert!(!folded.contains("step 120"));
    assert_eq!("a ⏎ b", SessionTranscriptScanner::one_line("  a\n\n  b  "));
    // Claude Code's folded line says what the call did, not what it was given.
    assert_eq!(
        "Ran 1 shell command",
        TranscriptFold::summary(&[call], SessionTranscriptAgent::ClaudeCode, false)
    );

    // A tool without a known field shows what it was given, as the CLI
    // prints it: the log's order, plain slashes, its numbers.
    let given = Json::parse(r#"{"zone":"north","bed":"/srv/garden","rate":0.00001}"#).unwrap();
    assert_eq!(
        r#"{"zone":"north","bed":"/srv/garden","rate":0.00001}"#,
        SessionTranscriptScanner::input_summary(Some(&given))
    );

    // Only an odd log is cut.
    let huge = "x".repeat(SessionTranscriptScanner::TOOL_INPUT_LIMIT as usize + 10);
    let summary = SessionTranscriptScanner::input_summary(Some(&obj(vec![("command", s(&huge))])));
    assert_eq!(
        SessionTranscriptScanner::TOOL_INPUT_LIMIT as usize + 1,
        text::utf16_len(&summary)
    );
    // The same for a field it doesn't know, in any script.
    let huge = "字".repeat(SessionTranscriptScanner::TOOL_INPUT_LIMIT as usize + 10);
    let summary = SessionTranscriptScanner::input_summary(Some(&obj(vec![("zone", s(&huge))])));
    assert_eq!(
        SessionTranscriptScanner::TOOL_INPUT_LIMIT as usize + 1,
        text::utf16_len(&summary)
    );
}

#[test]
fn long_output_is_kept_whole_for_its_row_to_open() {
    let long = (1..=400)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let line = obj(vec![
        ("type", s("user")),
        (
            "message",
            obj(vec![
                ("role", s("user")),
                (
                    "content",
                    Json::Array(vec![obj(vec![
                        ("type", s("tool_result")),
                        ("content", s(&long)),
                    ])]),
                ),
            ]),
        ),
    ]);
    let prompt = r#"{"type":"user","message":{"role":"user","content":"go"}}"#;
    let transcript = parse(&format!("{prompt}\n{}", line)).unwrap();
    let last = transcript.entries.last().unwrap();
    assert_eq!(result(false), last.kind);
    assert_eq!(long, last.text);
    // Find reaches the last line, which the row shows once opened.
    assert_eq!(
        1,
        TranscriptSearch::matches("line 400", &transcript, &[]).len()
    );

    // Only an odd log is cut, so a bad line cannot fill the memory.
    let huge = "x".repeat(SessionTranscriptScanner::TOOL_RESULT_LIMIT as usize + 10);
    assert_eq!(
        SessionTranscriptScanner::TOOL_RESULT_LIMIT as usize + 1,
        text::utf16_len(&SessionTranscriptScanner::result_text(Some(&s(&huge))))
    );

    // A command's output between the turns is kept whole too.
    assert_eq!(long, SessionTranscriptScanner::note_text(&long));

    let essay = "word ".repeat(250_000);
    let clipped =
        SessionTranscriptScanner::clipped(&essay, SessionTranscriptScanner::MESSAGE_LIMIT);
    assert_eq!(
        SessionTranscriptScanner::MESSAGE_LIMIT as usize + 1,
        text::utf16_len(&clipped)
    );
    assert_eq!("short", SessionTranscriptScanner::clipped("short", 5));
}

#[test]
fn chunk_boundaries_and_oversized_lines() {
    // Fed a few bytes at a time, lines split across chunks still parse.
    let mut scanner = SessionTranscriptScanner::new();
    let log = claude_log();
    let data = log.as_bytes();
    let mut index = 0;
    while index < data.len() {
        let end = (index + 7).min(data.len());
        feed(&mut scanner, &data[index..end]);
        index = end;
    }
    assert_eq!(
        Some(6),
        scanner.finish(None, false).map(|it| it.entries.len())
    );

    // A big line with no turn in it is skipped without being parsed.
    let filler = "x".repeat(SessionTranscriptScanner::UNFILTERED_LINE_LIMIT as usize);
    let blob = format!("{{\"type\":\"api-request-blob\",\"data\":\"{filler}\"}}");
    let log = format!(
        "{blob}\n{}",
        r#"{"type":"user","message":{"role":"user","content":"after the blob"}}"#
    );
    assert_eq!(
        Some(vec![entry(Kind::User, "after the blob")]),
        parse(&log).map(|it| it.entries)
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
    ]
    .join("\n");
    let transcript = parse(&log).unwrap();
    assert_eq!(SessionTranscriptAgent::ClaudeCode, transcript.agent);
    assert_eq!(
        vec![
            entry(Kind::User, "Find the flaky test"),
            entry(tool("Grep"), "flaky"),
            entry(result(false), "UploadTests.swift"),
            entry(Kind::Assistant, "It is UploadTests."),
        ],
        transcript.entries
    );

    // Sidechain turns ahead of the main conversation do not join it.
    let mixed = format!(
        "{}\n{}",
        r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"early chatter"}]}}"#,
        claude_log()
    );
    assert_eq!(Some(6), parse(&mixed).map(|it| it.entries.len()));
}

/// Tool calls with nothing said, read from inside a session's log.
fn tools_only() -> String {
    [
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Check the sources","signature":"s"}]}}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"curl -s example.com"}}]}}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"<html>"}]}}"#,
    ]
    .join("\n")
}

#[test]
fn a_stretch_of_a_session_shows_tool_calls_with_nothing_said() {
    let mut scanner = SessionTranscriptScanner::new();
    feed(&mut scanner, tools_only().as_bytes());
    // A whole file needs someone to say something in it; a stretch of a
    // log known to be a session's does not.
    assert_eq!(None, scanner.snapshot(None, false));
    let stretch = scanner.snapshot(None, true).unwrap();
    assert_eq!(SessionTranscriptAgent::ClaudeCode, stretch.agent);
    assert_eq!(
        vec![
            entry(Kind::Thinking, "Check the sources"),
            entry(tool("Bash"), "curl -s example.com"),
            entry(result(false), "<html>"),
        ],
        stretch.entries
    );

    // Lines that show nothing are still nothing.
    let mut bookkeeping = SessionTranscriptScanner::new();
    feed(
        &mut bookkeeping,
        format!("{}\n", r#"{"type":"data-flow-records","records":[]}"#).as_bytes(),
    );
    assert_eq!(None, bookkeeping.finish(None, true));
}

#[test]
fn a_stretch_that_begins_at_a_compaction_shows_the_break() {
    let log = [
        r#"{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto","preTokens":249046}}"#,
        r#"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nThe plan"}}"#,
        r#"{"type":"attachment","attachment":{"type":"skill_listing","isInitial":true,"skillCount":3}}"#,
    ]
    .join("\n");
    let mut scanner = SessionTranscriptScanner::new();
    feed(&mut scanner, log.as_bytes());
    let stretch = scanner.finish(None, true).unwrap();
    assert_eq!(SessionTranscriptAgent::ClaudeCode, stretch.agent);
    assert_eq!(
        vec![compacted(true)],
        stretch
            .entries
            .iter()
            .map(|it| it.kind.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn subagent_turns_give_way_to_the_first_main_entry_of_any_kind() {
    // A main log's stretch that begins inside a subagent's run (older
    // Claude Code wrote its turns into the main log).
    let log = [
        r#"{"type":"user","isSidechain":true,"message":{"role":"user","content":"Find the flaky test"}}"#,
        r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"It is UploadTests."}]}}"#,
        r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"It is UploadTests."}]}}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"swift test"}}]}}"#,
        r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"late chatter"}]}}"#,
    ]
    .join("\n");
    assert_eq!(
        Some(vec![
            entry(result(false), "It is UploadTests."),
            entry(tool("Bash"), "swift test")
        ]),
        parse(&log).map(|it| it.entries)
    );

    // A subagent's own log is all sidechain: its tool calls are its
    // conversation.
    let sidechain = tools_only().replace(r#"{"type":"#, r#"{"isSidechain":true,"type":"#);
    let mut scanner = SessionTranscriptScanner::new();
    feed(&mut scanner, sidechain.as_bytes());
    assert_eq!(
        Some(3),
        scanner.finish(None, true).map(|it| it.entries.len())
    );
}

#[test]
fn a_long_files_head_ends_where_a_line_or_character_does() {
    let lines = "0123456789\n".repeat(20);
    assert_eq!(
        "0123456789\n".repeat(5).as_bytes(),
        text::cut_at_boundary(&lines.as_bytes()[..60])
    );
    // No line end near the cut: a split character goes, a whole one stays.
    let cjk = "文".repeat(10).into_bytes();
    assert_eq!("文文".as_bytes(), text::cut_at_boundary(&cjk[..8]));
    assert_eq!("文文文".as_bytes(), text::cut_at_boundary(&cjk[..9]));
    assert_eq!(b"plain", text::cut_at_boundary(b"plain"));
    assert_eq!(b"", text::cut_at_boundary(b""));
}

// endregion

// region Scanner cases

#[test]
fn codex_paginated_log_gives_the_conversation_once() {
    // Current Codex numbers every line and repeats each finished item in an
    // event line.
    let instructions = "You are Codex. ".repeat(2000);
    let user = r#"{"type":"message","role":"user","content":[{"type":"input_text","text":"Rename the flag to --dry-run"}]}"#;
    let assistant = r#"{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Renamed it in `src/cli.rs`."}]}"#;
    let log = [
        format!(
            r#"{{"timestamp":"2026-11-12T08:00:00.000Z","ordinal":0,"type":"session_meta","payload":{{"session_id":"019a7c1e-5a30-7d12-9c41-2f6b8e0d4a11","id":"019a7c1e-5a30-7d12-9c41-2f6b8e0d4a11","cwd":"/home/dev/p","base_instructions":{{"text":"{instructions}"}},"history_mode":"paginated"}}}}"#
        ),
        r#"{"timestamp":"2026-11-12T08:00:01.000Z","ordinal":1,"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>\n  <cwd>/home/dev/p</cwd>\n  <shell>zsh</shell>\n</environment_context>"}]}}"#.to_string(),
        format!(r#"{{"timestamp":"2026-11-12T08:00:02.000Z","ordinal":2,"type":"response_item","payload":{user}}}"#),
        format!(r#"{{"timestamp":"2026-11-12T08:00:03.000Z","ordinal":3,"type":"event_msg","payload":{{"type":"item_completed","item":{user}}}}}"#),
        format!(r#"{{"timestamp":"2026-11-12T08:00:04.000Z","ordinal":4,"type":"response_item","payload":{assistant}}}"#),
        format!(r#"{{"timestamp":"2026-11-12T08:00:05.000Z","ordinal":5,"type":"event_msg","payload":{{"type":"item_completed","item":{assistant}}}}}"#),
    ]
    .join("\n");
    // The injected
    // environment block is not a turn, and neither are the event lines.
    let mut expected = SessionTranscript::new(
        SessionTranscriptAgent::Codex,
        None,
        vec![
            entry(Kind::User, "Rename the flag to --dry-run"),
            entry(Kind::Assistant, "Renamed it in `src/cli.rs`."),
        ],
    );
    // The turn began with the typed message, not the environment block.
    expected.run.prompt_at_millis = Some(1_794_470_402_000);
    assert_eq!(Some(expected), parse(&log));
}

#[test]
fn a_chunk_may_end_inside_a_character() {
    let log = format!(
        "{}\n{}\n",
        r#"{"type":"user","message":{"role":"user","content":"修复构建 🚀"}}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"完成 ✅"}]}}"#
    );
    let data = log.as_bytes();
    let expected = Some(vec![
        entry(Kind::User, "修复构建 🚀"),
        entry(Kind::Assistant, "完成 ✅"),
    ]);

    let entries_when_cut_at = |cut: usize| -> Option<Vec<SessionTranscriptEntry>> {
        let mut scanner = SessionTranscriptScanner::new();
        scanner.feed(&data[..cut]);
        scanner.feed(&data[cut..]);
        scanner.finish(None, false).map(|it| it.entries)
    };

    // One byte into the three bytes of 修, and two into the four of 🚀.
    let inside_cjk = log.find('修').unwrap() + 1;
    let inside_emoji = log.find('🚀').unwrap() + 2;
    assert_eq!(expected, entries_when_cut_at(inside_cjk));
    assert_eq!(expected, entries_when_cut_at(inside_emoji));
    for cut in 1..data.len() {
        assert_eq!(expected, entries_when_cut_at(cut), "cut at byte {cut}");
    }
}

#[test]
fn a_large_irrelevant_line_between_turns_is_skipped() {
    let blob = format!(
        "{{\"type\":\"api-request-blob\",\"data\":\"{}\"}}",
        "x".repeat(300 * 1024)
    );
    let log = [
        r#"{"type":"user","message":{"role":"user","content":"before the blob"}}"#,
        blob.as_str(),
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"after the blob"}]}}"#,
    ]
    .join("\n");
    let expected = Some(vec![
        entry(Kind::User, "before the blob"),
        entry(Kind::Assistant, "after the blob"),
    ]);
    assert_eq!(expected, parse(&log).map(|it| it.entries));

    // The same when the blob arrives in pieces, as it does from a file.
    let data = log.as_bytes();
    let mut scanner = SessionTranscriptScanner::new();
    let mut index = 0;
    while index < data.len() {
        let length = 4096.min(data.len() - index);
        scanner.feed(&data[index..index + length]);
        index += length;
    }
    assert_eq!(expected, scanner.finish(None, false).map(|it| it.entries));
}

#[test]
fn a_broken_line_is_skipped_not_the_file() {
    let mut bytes: Vec<u8> = Vec::new();
    let mut line = |text: &str| bytes.extend_from_slice(format!("{text}\n").as_bytes());
    line(r#"{"type":"user","message":{"role":"user","content":"first"}}"#);
    line(r#"{"type":"user","message":{"role":"user","content":"never closed"#);
    line(r#"{"type":"user","message":{"role":"user","content":"short escape \u12"}}"#);
    line(r#"{"type":"user","message":{"role":"user","content":"no hex \uZZZZ"}}"#);
    line(r#"{"type":"user","message":{"role":"user","content":"comma"} "x"}"#);
    line("not json at all");
    line("{");
    line("[]");
    line("null");
    // Bytes that are not UTF-8.
    bytes.extend_from_slice(b"{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"");
    bytes.extend_from_slice(&[0xFF, 0xFE, 0xE4, 0xBF]);
    bytes.extend_from_slice(b"\"}}\n");
    bytes.extend_from_slice(
        format!("{}\n", r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"last"}]}}"#)
            .as_bytes(),
    );

    let mut scanner = SessionTranscriptScanner::new();
    feed(&mut scanner, &bytes);
    assert_eq!(
        Some(vec![
            entry(Kind::User, "first"),
            entry(Kind::Assistant, "last")
        ]),
        scanner.finish(None, false).map(|it| it.entries)
    );
}

#[test]
fn escaped_and_raw_unicode_read_the_same() {
    let log = [
        // 修复 and 🚀 written as escapes, the emoji as a surrogate pair.
        r#"{"type":"user","message":{"role":"user","content":"修复 🚀 café"}}"#,
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"完成 ✅ 👨‍👩‍👧"}]}}"#,
    ]
    .join("\n");
    assert_eq!(
        Some(vec![
            entry(Kind::User, "修复 🚀 café"),
            entry(Kind::Assistant, "完成 ✅ 👨‍👩‍👧")
        ]),
        parse(&log).map(|it| it.entries)
    );

    // A cut never leaves half of a surrogate pair.
    assert_eq!("🚀🚀…", SessionTranscriptScanner::clipped("🚀🚀🚀", 2));
    assert_eq!("🚀🚀🚀", SessionTranscriptScanner::clipped("🚀🚀🚀", 3));
}

#[test]
fn a_growing_log_is_read_in_steps() {
    let first = r#"{"type":"user","message":{"role":"user","content":"one"}}"#;
    let second = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"two"}]}}"#;
    let third = r#"{"type":"user","message":{"role":"user","content":"three"}}"#;
    let mut scanner = SessionTranscriptScanner::new();
    assert_eq!(None, scanner.snapshot(None, false));

    // The agent is in the middle of writing the second line.
    feed(
        &mut scanner,
        format!("{first}\n{}", &second[..40]).as_bytes(),
    );
    assert_eq!(
        Some(vec![entry(Kind::User, "one")]),
        scanner.snapshot(None, false).map(|it| it.entries)
    );

    // The line is whole but its line end has not arrived: it shows, and it
    // is not counted twice once the line end comes.
    feed(&mut scanner, &second.as_bytes()[40..]);
    assert_eq!(
        Some(vec![
            entry(Kind::User, "one"),
            entry(Kind::Assistant, "two")
        ]),
        scanner.snapshot(None, false).map(|it| it.entries)
    );
    assert_eq!(1, scanner.entries().len());

    feed(&mut scanner, format!("\n{third}\n").as_bytes());
    let all = vec![
        entry(Kind::User, "one"),
        entry(Kind::Assistant, "two"),
        entry(Kind::User, "three"),
    ];
    let snapshot = scanner.snapshot(None, false);
    assert!(snapshot.is_some());
    assert_eq!(Some(all), snapshot.as_ref().map(|it| it.entries.clone()));
    assert_eq!(snapshot, scanner.finish(None, false));
}

// endregion

// region Samples (spec/transcripts)

fn json(name: &str) -> Json {
    let path = format!("{}/../spec/transcripts/{name}", env!("CARGO_MANIFEST_DIR"));
    Json::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn kind_name(kind: &Kind) -> String {
    match kind {
        Kind::User => "user".to_string(),
        Kind::Assistant => "assistant".to_string(),
        Kind::Thinking => "thinking".to_string(),
        Kind::Note => "note".to_string(),
        Kind::Tool { name } => format!("tool:{name}"),
        Kind::ToolResult { failed } => if *failed { "failed result" } else { "result" }.to_string(),
        Kind::Compacted { automatic } => if *automatic {
            "compacted (auto)"
        } else {
            "compacted"
        }
        .to_string(),
        Kind::Turn { .. } => "turn".to_string(),
    }
}

/// The samples in cases.json read as they say.
#[test]
fn shared_samples() {
    let cases = json("cases.json");
    let cases = cases.get("cases").unwrap().as_array().unwrap_or_default();
    assert!(!cases.is_empty());
    for sample in cases {
        let name = sample.get("name").unwrap().text();
        let log = sample
            .get("log")
            .unwrap()
            .as_array()
            .unwrap_or_default()
            .iter()
            .map(Json::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let expected: Vec<Vec<String>> = sample
            .get("entries")
            .unwrap()
            .as_array()
            .unwrap_or_default()
            .iter()
            .map(|pair| {
                pair.as_array()
                    .unwrap_or_default()
                    .iter()
                    .map(Json::text)
                    .collect()
            })
            .collect();
        let entries = parse(&log).map(|it| it.entries).unwrap_or_default();
        // A note's mark, the glyph the terminal sets before it, is checked too.
        let read: Vec<Vec<String>> = entries
            .iter()
            .map(|entry| {
                let mut row = vec![kind_name(&entry.kind), entry.text.clone()];
                row.extend(entry.mark.clone());
                row
            })
            .collect();
        assert_eq!(expected, read, "{name}");
    }
}

/// The compiled lists are rules.json's (run spec/transcripts/generate.py).
#[test]
fn compiled_rules_match_the_json() {
    type Rules = ClaudeTranscriptRules;
    let rules = json("rules.json");
    let claude = rules.get("claudeCode").unwrap();
    let without = claude.get("withoutOrigin").unwrap();
    let strings = |value: Option<&Json>| -> Vec<String> {
        value
            .unwrap()
            .as_array()
            .unwrap_or_default()
            .iter()
            .map(Json::text)
            .collect()
    };
    let pairs = |value: Option<&Json>| -> Vec<(String, String)> {
        value
            .unwrap()
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, value)| (key.clone(), value.text()))
            .collect()
    };
    let owned =
        |items: &[&str]| -> Vec<String> { items.iter().map(|item| item.to_string()).collect() };
    let owned_pairs = |items: &[(&str, &str)]| -> Vec<(String, String)> {
        items
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    };
    let set = |items: Vec<String>| -> IndexSet<String> { items.into_iter().collect() };
    let map =
        |items: Vec<(String, String)>| -> IndexMap<String, String> { items.into_iter().collect() };
    assert_eq!(
        set(strings(claude.get("personOrigins"))),
        set(owned(Rules::PERSON_ORIGINS))
    );
    assert_eq!(
        map(pairs(claude.get("noteOrigins"))),
        map(owned_pairs(Rules::NOTE_ORIGINS))
    );
    assert_eq!(
        set(strings(claude.get("otherOrigins"))),
        set(owned(Rules::OTHER_ORIGINS))
    );
    assert_eq!(
        strings(claude.get("removedTags")),
        owned(Rules::REMOVED_TAGS)
    );
    assert_eq!(
        strings(claude.get("unwrappedTags")),
        owned(Rules::UNWRAPPED_TAGS)
    );
    assert_eq!(
        pairs(claude.get("inputTags")),
        owned_pairs(Rules::INPUT_TAGS)
    );
    assert_eq!(strings(claude.get("outputTags")), owned(Rules::OUTPUT_TAGS));
    assert_eq!(
        pairs(without.get("noteTags")),
        owned_pairs(Rules::NOTE_TAGS_WITHOUT_ORIGIN)
    );
    assert_eq!(
        set(strings(without.get("noteTexts"))),
        set(owned(Rules::NOTE_TEXTS_WITHOUT_ORIGIN))
    );
    assert_eq!(
        strings(without.get("hiddenPrefixes")),
        owned(Rules::HIDDEN_PREFIXES_WITHOUT_ORIGIN)
    );
}

// endregion

/// A long command in a Codex script is read without running the regex out of
/// stack.
#[test]
fn a_long_script_command_is_read() {
    let command = r"echo a\nb ".repeat(20_000);
    let code = format!("tools.exec_command({{cmd:\"{command}\"}})");
    assert_eq!(
        Some(command.replace(r"\n", "\n")),
        SessionTranscriptScanner::codex_script_commands(&code)
    );
}

/// Claude Code writes another session's message as a meta line, and its
/// screen shows it.
#[test]
fn a_message_from_another_session_shows_though_marked_meta() {
    let log = [
        r#"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Check the notes."}}"#,
        r#"{"type":"user","isMeta":true,"origin":{"kind":"peer","from":"uds:/tmp/cc-socks/7.sock","name":"other-session"},"message":{"role":"user","content":"<cross-session-message from=\"uds:/tmp/cc-socks/7.sock\" name=\"other-session\">Rebase first.</cross-session-message>"}}"#,
        r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"A note for the model."}}"#,
    ]
    .join("\n");
    assert_eq!(
        Some(vec![
            entry(Kind::User, "Check the notes."),
            entry(Kind::Note, "Message from @other-session: Rebase first.")
        ]),
        parse(&log).map(|it| it.entries)
    );
}
