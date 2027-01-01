//! Grok Build (1.0.92) and the Antigravity CLI
//! (1.5.22) as agent apps: where their sessions are, how their logs read,
//! what their screens show (read through Herdr 0.9.5 on 2026-12-02, with the
//! paths replaced), how XFiles starts them, and how a running one is tied to
//! its log.

mod temp_dir;

use muxview_core::prelude::*;
use std::process::Command;
use temp_dir::TempDir;

/// A screen from `tests/fixtures`, read as text (bytes that are not UTF-8
/// read as U+FFFD).
fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    String::from_utf8_lossy(&bytes).into_owned()
}

fn grok() -> AgentHome {
    AgentHome {
        kind: AgentKind::Grok,
        path: "/home/dev/.grok".to_string(),
        binary_installed: true,
    }
}

fn agy() -> AgentHome {
    AgentHome {
        kind: AgentKind::Agy,
        path: "/home/dev/.gemini/antigravity-cli".to_string(),
        binary_installed: true,
    }
}

const AGY_ID: &str = "8abc0004-ef56-4a01-ab23-456789abcdef";

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

/// `AgentStartOptions` with the three picks.
fn start_options(
    mode: Option<&str>,
    effort: Option<&str>,
    model: Option<&str>,
) -> AgentStartOptions {
    AgentStartOptions {
        mode: mode.map(str::to_string),
        effort: effort.map(str::to_string),
        model: model.map(str::to_string),
        ultracode: false,
    }
}

/// An entry with no mark.
fn entry(kind: SessionTranscriptEntryKind, text: &str) -> SessionTranscriptEntry {
    SessionTranscriptEntry::new(kind, text)
}

/// An entry with a mark.
fn marked(kind: SessionTranscriptEntryKind, text: &str, mark: &str) -> SessionTranscriptEntry {
    SessionTranscriptEntry {
        mark: Some(mark.to_string()),
        ..SessionTranscriptEntry::new(kind, text)
    }
}

fn tool(name: &str) -> SessionTranscriptEntryKind {
    SessionTranscriptEntryKind::Tool {
        name: name.to_string(),
    }
}

fn tool_result(failed: bool) -> SessionTranscriptEntryKind {
    SessionTranscriptEntryKind::ToolResult { failed }
}

/// A `GrokTurnEnds` end from its three fields.
fn end(text: &str, at_millis: Option<i64>, failed: bool) -> GrokTurnEndsEnd {
    GrokTurnEndsEnd {
        text: text.to_string(),
        at_millis,
        failed,
    }
}

/// An `AgentLiveLook` from its three fields.
fn look(mode: &str, model: &str, effort: Option<&str>) -> AgentLiveLook {
    AgentLiveLook {
        mode: mode.to_string(),
        model: model.to_string(),
        effort: effort.map(str::to_string),
    }
}

// Folders

#[test]
fn probe_finds_both_folders() {
    let output = [
        "xf-agent grok /home/dev/.grok",
        "xf-bin grok",
        "xf-agent agy /home/dev/.gemini/antigravity-cli",
        "xf-done",
    ]
    .join("\n");
    assert_eq!(
        Some(vec![
            AgentHome {
                kind: AgentKind::Grok,
                path: "/home/dev/.grok".to_string(),
                binary_installed: true,
            },
            AgentHome {
                kind: AgentKind::Agy,
                path: "/home/dev/.gemini/antigravity-cli".to_string(),
                binary_installed: false,
            },
        ]),
        AgentProbe::parse(&output)
    );
    assert!(AgentProbe::command().contains("agy:.gemini/antigravity-cli"));
}

#[test]
fn instructions_and_settings_files() {
    assert_eq!(
        "/home/dev/.grok/AGENTS.md",
        AgentKind::Grok.instructions_path(&grok().path)
    );
    // The Antigravity CLI reads ~/.gemini/GEMINI.md, beside its folder.
    assert_eq!(
        "/home/dev/.gemini/GEMINI.md",
        AgentKind::Agy.instructions_path(&agy().path)
    );
    assert_eq!("config.toml", AgentKind::Grok.settings_file_name());
    assert_eq!("settings.json", AgentKind::Agy.settings_file_name());
    assert!(AgentDocumentKind::Subagent.available(AgentKind::Grok));
    assert!(AgentDocumentKind::Rule.available(AgentKind::Grok));
    assert!(!AgentDocumentKind::Memory.available(AgentKind::Grok));
    assert!(!AgentDocumentKind::Subagent.available(AgentKind::Agy));
}

// Sessions

#[test]
fn grok_sessions_are_folders_named_by_their_id() {
    let output = [
        "xf-s 1796223927 5120 sessions/%2Fhome%2Fdev%2Fmy%20project/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl",
        "xf-s 1796224000 900 sessions/%2Fhome%2Fdev%2F.grok%2Fworktrees%2Fproject%2Fsubagent-3f2a/01a2aaab-bbbb-7ccc-8ddd-eeeeffff0002/chat_history.jsonl",
        "xf-done",
    ]
    .join("\n");
    let sessions = AgentSessionScan::parse_list(&output, &grok()).unwrap();
    // A subagent's worktree session is the subagent's, not one to open.
    assert_eq!(
        vec!["01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001"],
        sessions
            .iter()
            .map(|session| session.id.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(Some("/home/dev/my project"), sessions[0].cwd.as_deref());
    assert_eq!(
        "/home/dev/.grok/sessions/%2Fhome%2Fdev%2Fmy%20project/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl",
        sessions[0].path
    );
    assert!(
        AgentSessionScan::list_script(&grok())
            .join("")
            .contains("sessions/*/*/")
    );
    assert_eq!(
        Some("/home/dev"),
        AgentSessionScan::grok_folder("%2Fhome%2Fdev").as_deref()
    );
    assert_eq!(None, AgentSessionScan::grok_folder("relative"));
}

#[test]
fn grok_details_come_from_its_summary() {
    let path = "/home/dev/.grok/sessions/%2Fhome%2Fdev/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl";
    let output = [
        format!("xf-f {path}").as_str(),
        r#""aiTitle":"Run ls -la directory listing command""#,
        r#""cwd": "/home/dev/project""#,
        r#""firstPrompt":"Run the shell command 'ls -la' here.\n</user_query>""#,
        "xf-done",
    ]
    .join("\n");
    let details = AgentSessionScan::parse_details(&output);
    let detail = details.get(path);
    assert_eq!(
        Some("Run ls -la directory listing command"),
        detail.and_then(|detail| detail.title.as_deref())
    );
    assert_eq!(
        Some("/home/dev/project"),
        detail.and_then(|detail| detail.cwd.as_deref())
    );
    assert_eq!(
        Some("Run the shell command 'ls -la' here."),
        detail.and_then(|detail| detail.first_prompt.as_deref())
    );
}

#[test]
fn agy_sessions_and_their_folder_from_the_conversation_record() {
    let output = [
        format!("xf-s 1796223927 4096 brain/{AGY_ID}/.system_generated/logs/transcript_full.jsonl"),
        "xf-done".to_string(),
    ]
    .join("\n");
    let sessions = AgentSessionScan::parse_list(&output, &agy()).unwrap();
    assert_eq!(
        vec![AGY_ID],
        sessions
            .iter()
            .map(|session| session.id.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        None, sessions[0].cwd,
        "The folder is in the conversation's record, read with the details"
    );

    // `<id>:` then the URI's length, as the record keeps it.
    let uri = "file:///home/dev/my%20project/".as_bytes();
    let mut bytes = format!("{AGY_ID}:").into_bytes();
    bytes.push(u8::try_from(uri.len()).expect("a short URI"));
    bytes.extend_from_slice(uri);
    bytes.extend_from_slice(&[0x12, 0x04]);
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let path = sessions[0].path.clone();
    let details = AgentSessionScan::parse_details(
        &[
            format!("xf-f {path}"),
            r#"xf-title "List the folder\'s files \"now\"""#.to_string(),
            r#""firstPrompt":"Run ls -la here.\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is""#.to_string(),
            format!("xf-ws {hex}"),
            "xf-done".to_string(),
        ]
        .join("\n"),
    );
    let detail = details.get(&path);
    assert_eq!(
        Some(r#"List the folder's files "now""#),
        detail.and_then(|detail| detail.title.as_deref())
    );
    assert_eq!(
        Some("Run ls -la here."),
        detail.and_then(|detail| detail.first_prompt.as_deref())
    );
    assert_eq!(
        Some("/home/dev/my project"),
        detail.and_then(|detail| detail.cwd.as_deref())
    );
}

#[test]
fn agy_titles_are_text_format_strings() {
    assert_eq!(
        Some("a\nb\t\"c\" \\ é".to_string()),
        AgyRecords::text_format_string(r#""a\nb\t\"c\" \\ \303\251""#)
    );
    assert_eq!(
        Some("cut sh…".to_string()),
        AgyRecords::text_format_string("\"cut sh")
    );
    assert_eq!(None, AgyRecords::text_format_string("no quote"));
    // A record of another conversation is not this one's.
    assert_eq!(
        None,
        AgyRecords::workspace(
            "00",
            &format!("/x/brain/{AGY_ID}/.system_generated/logs/transcript_full.jsonl")
        )
    );
}

// Logs

/// Lines of a Grok Build session, as its `chat_history.jsonl` keeps them.
fn grok_log() -> String {
    [
        r#"{"type":"system","content":"You are Grok 4.7 released by xAI."}"#,
        r#"{"type":"user","content":[{"type":"text","text":"<user_info>\nWorkspace Path: /home/dev/project\n</user_info>"}]}"#,
        r#"{"type":"user","content":[{"type":"text","text":"<system-reminder>\nThe following skills are available\n</system-reminder>"}],"synthetic_reason":"system_reminder"}"#,
        r#"{"type":"user","content":[{"type":"text","text":"<user_query>\nRun ls -la here.\n</user_query>"}],"prompt_index":0}"#,
        r#"{"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"x","status":"completed"}"#,
        r#"{"type":"assistant","content":"I'll list the files.","tool_calls":[{"id":"c1","name":"run_terminal_command","arguments":"{\"command\":\"ls -la\",\"description\":\"List files\"}"}],"model_id":"grok-4.7-build","reasoning_effort":"high"}"#,
        r#"{"type":"tool_result","tool_call_id":"c1","content":"exit: 0\ntotal 0\n"}"#,
        r#"{"type":"tool_result","tool_call_id":"c2","content":"exit: 1\nls: missing: No such file or directory\n"}"#,
        r#"{"type":"reasoning","id":"rs_2","summary":[{"type":"summary_text","text":"The directory is empty."}],"status":"completed"}"#,
        r#"{"type":"assistant","content":"This directory is empty.","model_id":"grok-4.7-build","reasoning_effort":"high"}"#,
        r#"{"type":"user","content":[{"type":"text","text":"<system-reminder>\nBackground command finished: npm test\n</system-reminder>"}],"synthetic_reason":"task_completed"}"#,
    ]
    .join("\n")
}

/// Steps of an Antigravity CLI conversation, as `transcript_full.jsonl` keeps
/// them.
fn agy_log() -> String {
    [
        r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-02T15:05:27Z","content":"<USER_REQUEST>\nRun ls -la here.\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: 2026-12-02T23:05:27+08:00.\n</ADDITIONAL_METADATA>"}"#,
        r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T15:05:27Z","model":"gemini-4-neon-high","tool_calls":[{"name":"run_command","args":{"CommandLine":"ls -la","WaitMsBeforeAsync":5000,"toolSummary":"List directory contents"}}]}"#,
        r#"{"step_index":2,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-02T15:05:31Z","content":"Created At: 2026-12-02T23:05:31+08:00\nCompleted At: 2026-12-02T23:05:32+08:00\nCommand exited with code 0.\n\nCommand output:\ntotal 0\r\n"}"#,
        r#"{"step_index":3,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-02T15:08:50Z","content":"Command exited with code 6.\n\nCommand output:\ncurl: (6) Could not resolve host"}"#,
        r#"{"step_index":4,"source":"SYSTEM","type":"SYSTEM_MESSAGE","status":"DONE","content":"A note for the model"}"#,
        r#"{"step_index":5,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T15:05:32Z","model":"gemini-4-neon-high","content":"The directory is empty."}"#,
    ]
    .join("\n")
}

#[test]
fn grok_log_keeps_the_conversation() {
    let transcript = SessionTranscript::parse(&grok_log()).unwrap();
    assert_eq!(SessionTranscriptAgent::Grok, transcript.agent);
    assert_eq!(
        vec![
            entry(SessionTranscriptEntryKind::User, "Run ls -la here."),
            entry(
                SessionTranscriptEntryKind::Assistant,
                "I'll list the files."
            ),
            entry(tool("Ran"), "ls -la"),
            entry(tool_result(false), "total 0"),
            entry(tool_result(true), "ls: missing: No such file or directory"),
            entry(
                SessionTranscriptEntryKind::Thinking,
                "The directory is empty."
            ),
            entry(
                SessionTranscriptEntryKind::Assistant,
                "This directory is empty."
            ),
            marked(
                SessionTranscriptEntryKind::Note,
                "Background command finished: npm test",
                "•"
            ),
        ],
        transcript.entries
    );
    assert_eq!(
        Some("•"),
        transcript
            .entries
            .last()
            .and_then(|entry| entry.mark.as_deref())
    );
}

/// The headings half of what each call of the step agents shows.
#[test]
fn step_agents_head_each_call_in_their_headings() {
    let run = [
        entry(tool("Ran"), "ls -la"),
        entry(tool_result(false), "total 0"),
        entry(tool("Read"), "notes/todo.md"),
    ];
    assert_eq!(
        strings(&["Ran  ls -la", "Read  notes/todo.md"]),
        SessionTranscript::step_headings(&run)
    );
}

#[test]
fn grok_user_text_keeps_images_and_drops_its_own_context() {
    assert_eq!(
        Some("[Image: /tmp/a.png]\nWhat is this?".to_string()),
        GrokUserText::typed(
            "<image_files>\n1. /tmp/a.png\n</image_files>\n<user_query>\nWhat is this?\n</user_query>",
            None,
            true
        )
    );
    assert_eq!(
        None,
        GrokUserText::typed("<user_info>\nOS Version: linux\n</user_info>", None, false)
    );
    assert_eq!(
        None,
        GrokUserText::typed("plain words", Some("system_reminder"), true)
    );
}

#[test]
fn agy_log_keeps_the_conversation() {
    let transcript = SessionTranscript::parse(&agy_log()).unwrap();
    assert_eq!(SessionTranscriptAgent::Antigravity, transcript.agent);
    assert_eq!(
        vec![
            entry(SessionTranscriptEntryKind::User, "Run ls -la here."),
            entry(tool("Ran"), "ls -la"),
            entry(
                tool_result(false),
                "Command exited with code 0.\n\nCommand output:\ntotal 0"
            ),
            entry(
                tool_result(true),
                "Command exited with code 6.\n\nCommand output:\ncurl: (6) Could not resolve host"
            ),
            entry(
                SessionTranscriptEntryKind::Assistant,
                "The directory is empty."
            ),
        ],
        transcript.entries
    );
    assert_eq!(
        None,
        AgyUserText::typed("<ADDITIONAL_METADATA>\nonly notes\n</ADDITIONAL_METADATA>")
    );
    assert_eq!(
        Some("plain words".to_string()),
        AgyUserText::typed("plain words")
    );
}

// Grok's screens

#[test]
fn grok_box_empty_and_typed() {
    assert_eq!(
        Some(true),
        GrokScreens::input_box(&fixture("grok/grok-ready.ansi")).map(|input| input.is_empty())
    );
    assert_eq!(
        Some("first line draft".to_string()),
        GrokScreens::input_box(&fixture("grok/grok-typed.ansi")).map(|input| input.text)
    );
    assert_eq!(
        Some("first line draft".to_string()),
        AgentScreens::input_box(AgentKind::Grok, &fixture("grok/grok-typed.ansi"), false)
            .map(|input| input.text)
    );
}

/// Grok Build 2 suggests the next message in its empty box (2.0.25). Taken for
/// typed text, it kept every message from being sent.
#[test]
fn groks_suggestion_is_not_typed_text() {
    let styled = fixture("grok/grok-suggestion.ansi");
    for screen in [styled.clone(), ClaudeInputBox::plain_text(&styled)] {
        let input = GrokScreens::input_box(&screen).unwrap();
        assert!(input.is_empty());
        assert_eq!(input.suggestion.as_deref(), Some("Water the squash too"));
    }
    let typed = GrokScreens::input_box(&fixture("grok/grok-typed.ansi")).unwrap();
    assert_eq!(typed.suggestion, None);
}

#[test]
fn grok_status_lines_are_the_box_edge_and_the_keys() {
    // Just started, Grok shows no keys under its box.
    assert_eq!(
        Some(strings(&["Grok 4.7 (high) · always-approve"])),
        GrokScreens::status_lines(&fixture("grok/grok-ready.ansi"))
    );
    assert_eq!(
        Some(strings(&[
            "Grok 4.7 (high) · always-approve",
            "Shift+Tab:mode  │  Ctrl+c:cancel  │  Ctrl+x:shortcuts"
        ])),
        GrokScreens::status_lines(&fixture("grok/grok-working.txt"))
    );
}

#[test]
fn grok_working_line() {
    let activity = GrokScreens::activity(&fixture("grok/grok-working.txt")).unwrap();
    assert_eq!("Waiting for response… 2.5s", activity.verb);
    assert_eq!(Some("2.5s ⇣1.33k"), activity.trailing.as_deref());
    assert_eq!(
        None,
        GrokScreens::activity(&fixture("grok/grok-ready.ansi"))
    );
}

#[test]
fn grok_trust_question_is_a_dialog_though_herdr_says_idle() {
    let screen = fixture("grok/grok-trust.txt");
    let dialog = AgentScreens::idle_dialog(AgentKind::Grok, &screen).unwrap();
    assert!(dialog.starts_with(GrokScreens::TRUST_QUESTION), "{dialog}");
    assert!(
        dialog.ends_with(r#"No, quit                     n"#),
        "{dialog}"
    );
    assert_eq!(
        strings(&["y", "n"]),
        AgentScreens::choice_keys(AgentKind::Grok, &dialog)
    );
    // No box: a message typed now would answer the question.
    assert_eq!(None, GrokScreens::input_box(&screen));
    assert_eq!(
        None,
        AgentScreens::idle_dialog(AgentKind::Grok, &fixture("grok/grok-ready.ansi"))
    );
}

#[test]
fn grok_permission_choices_in_their_gutter() {
    let screen = fixture("grok/grok-permission.txt");
    let dialog = AgentScreens::dialog(AgentKind::Grok, &screen);
    assert!(
        dialog.starts_with("›  Create hello.txt containing the word hi"),
        "{dialog}"
    );
    assert!(dialog.contains("2 (●) Yes, proceed"), "{dialog}");
    assert!(
        dialog.contains("  (○) Yes, and don't ask again"),
        "{dialog}"
    );
    assert!(dialog.ends_with("Esc:scrollback"), "{dialog}");
    assert_eq!(
        strings(&["2", "3", "4"]),
        AgentScreens::choice_keys(AgentKind::Grok, &dialog)
    );
    assert_eq!(None, GrokScreens::input_box(&screen));
    let asking = GrokScreens::activity(&screen).unwrap();
    assert_eq!("Create hello.txt containing the word hi… 1.2s", asking.verb);
}

// The Antigravity CLI's screens

#[test]
fn agy_box_empty_with_its_grey_hint_and_typed() {
    let ready = fixture("agy/agy-ready.ansi");
    assert_eq!(
        Some(true),
        AgyScreens::input_box(&ready).map(|input| input.is_empty()),
        "The grey hint is not typed text"
    );
    assert_eq!(
        Some("first line draft".to_string()),
        AgyScreens::input_box(&fixture("agy/agy-typed.ansi")).map(|input| input.text)
    );
    assert_eq!(
        Some(1),
        AgyScreens::status_lines(&ready).map(|lines| lines.len())
    );
    assert!(
        AgyScreens::status_lines(&ready).and_then(|lines| lines
            .first()
            .map(|line| line.ends_with("auto · Gemini 4 Neon · high")))
            == Some(true)
    );
}

#[test]
fn agy_working_line_and_its_tip() {
    let activity = AgyScreens::activity(&fixture("agy/agy-working.txt")).unwrap();
    assert_eq!("Running command...", activity.verb);
    assert_eq!(
        strings(&["Tip: When rejecting an edit, press tab to amend with feedback explaining why."]),
        activity.notes
    );
    assert_eq!(None, AgyScreens::activity(&fixture("agy/agy-ready.ansi")));
}

#[test]
fn agy_permission_is_numbered_as_claude_codes() {
    let screen = fixture("agy/agy-permission.txt");
    let dialog = AgentScreens::dialog(AgentKind::Agy, &screen);
    assert!(dialog.contains("Run this command?"), "{dialog}");
    assert_eq!(
        strings(&["1", "2", "3", "4"]),
        AgentScreens::choice_keys(AgentKind::Agy, &dialog)
    );
    assert_eq!(None, AgyScreens::input_box(&screen));
}

#[test]
fn agy_trust_dialog_has_no_numbers() {
    let dialog = AgentScreens::dialog(AgentKind::Agy, &fixture("agy/agy-trust.txt"));
    assert!(dialog.contains("Yes, I trust this folder"), "{dialog}");
    // The screen picks it with ↑ ↓ and Enter.
    assert_eq!(
        Vec::<String>::new(),
        AgentScreens::choice_keys(AgentKind::Agy, &dialog)
    );
}

// Idle tabs

#[test]
fn idle_tabs_read_both_screens() {
    assert!(AgentIdleTabs::rests_empty(
        &fixture("grok/grok-ready.ansi"),
        AgentKind::Grok,
        false
    ));
    assert!(!AgentIdleTabs::rests_empty(
        &fixture("grok/grok-typed.ansi"),
        AgentKind::Grok,
        false
    ));
    assert!(!AgentIdleTabs::rests_empty(
        &fixture("grok/grok-trust.txt"),
        AgentKind::Grok,
        false
    ));
    assert!(AgentIdleTabs::rests_empty(
        &fixture("agy/agy-ready.ansi"),
        AgentKind::Agy,
        false
    ));
    assert!(!AgentIdleTabs::rests_empty(
        &fixture("agy/agy-working.txt"),
        AgentKind::Agy,
        false
    ));
    let command = AgentIdleTabs::log_command(
        &grok(),
        &strings(&["01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001"]),
        true,
    );
    assert!(
        command.contains("sessions/*/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl"),
        "{command}"
    );
    let agy_command = AgentIdleTabs::log_command(&agy(), &strings(&[AGY_ID]), true);
    assert!(
        agy_command.contains(&format!(
            "brain/{AGY_ID}/.system_generated/logs/transcript_full.jsonl"
        )),
        "{agy_command}"
    );
    let logs = AgentIdleTabs::parse_logs(
        &format!("xf-log {AGY_ID} 0 1796223927\nxf-done"),
        AgentKind::Agy,
    )
    .unwrap();
    assert_eq!(
        Some(1_796_223_927),
        logs.get(AGY_ID).map(|log| log.file.modified)
    );
}

// How Grok's turns ended

/// What `GrokTurnEnds::words` gives, without whether it failed.
fn words(
    stop: Option<&str>,
    ms: Option<f64>,
    category: Option<&str>,
    trigger: Option<&str>,
    result: Option<&str>,
) -> String {
    GrokTurnEnds::words(stop, ms, category, trigger, result).0
}

/// Grok Build 1.0.92's words for each kind of end, as its screen showed them
/// for a made-up session resumed in a scratch terminal (2026-12-03).
#[test]
fn grok_turn_ends_in_its_words() {
    let finished = [
        (7340.0, "7.3s"),
        (9940.0, "9.9s"),
        (9960.0, "10.0s"),
        (40.0, "0.0s"),
        (12600.0, "12s"),
        (59999.0, "59s"),
        (60000.0, "1m0s"),
        (65000.0, "1m5s"),
        (707_000.0, "11m47s"),
        (3_659_000.0, "1h0m"),
        (90_061_000.0, "25h1m"),
    ];
    for (ms, shown) in finished {
        assert_eq!(
            format!("Worked for {shown}"),
            words(Some("end_turn"), Some(ms), None, None, None),
            "{ms}"
        );
    }
    assert_eq!(
        "Turn completed.",
        words(Some("end_turn"), None, None, None, None)
    );
    assert_eq!(
        "Worked for 1.5s",
        words(Some("max_tokens"), Some(1500.0), None, None, None),
        "a stop Grok does not name reads as finished"
    );

    assert_eq!(
        "Turn cancelled by user in 3.2s.",
        words(
            Some("cancelled"),
            Some(3200.0),
            Some("MidTurnAbort"),
            Some("ctrl_c"),
            None
        )
    );
    assert_eq!(
        "Turn cancelled by user in 1.5s.",
        words(Some("cancelled"), Some(1500.0), None, Some("ctrl_c"), None)
    );
    assert_eq!(
        "Turn cancelled in 4.1s.",
        words(
            Some("cancelled"),
            Some(4100.0),
            Some("MidTurnAbort"),
            None,
            None
        )
    );
    assert_eq!(
        "Turn cancelled because a permission prompt was dismissed in 5.8s.",
        words(
            Some("cancelled"),
            Some(5757.0),
            Some("PermissionCancelled"),
            None,
            None
        )
    );
    assert_eq!(
        "Turn cancelled because a permission prompt was dismissed.",
        words(
            Some("cancelled"),
            None,
            Some("PermissionCancelled"),
            None,
            None
        )
    );
    assert_eq!(
        "Turn cancelled because a permission was denied in 6.2s.",
        words(
            Some("cancelled"),
            Some(6200.0),
            Some("PermissionRejected"),
            None,
            None
        )
    );
    assert_eq!(
        "Turn cancelled by a hook in 1.5s.",
        words(
            Some("cancelled"),
            Some(1500.0),
            Some("HookStopped"),
            Some("session_close"),
            None
        ),
        "the kind before the gesture"
    );
    assert_eq!(
        "Turn blocked by a hook in 8.1s.",
        words(
            Some("cancelled"),
            Some(8100.0),
            Some("HookDenied"),
            None,
            None
        )
    );
    assert_eq!(
        "Turn cancelled after reaching the turn limit in 9.1s.",
        words(
            Some("cancelled"),
            Some(9100.0),
            Some("max_turns_reached"),
            None,
            None
        )
    );
    assert_eq!(
        "Turn cancelled by user in 1.5s.",
        words(
            Some("cancelled"),
            Some(1500.0),
            Some("action_stationarity"),
            Some("ctrl_c"),
            None
        )
    );
    assert_eq!(
        "Turn cancelled because the session closed in 1.5s.",
        words(
            Some("cancelled"),
            Some(1500.0),
            Some("MidTurnAbort"),
            Some("session_delete"),
            None
        )
    );
    assert_eq!(
        "Turn cancelled because the session shut down in 1.5s.",
        words(
            Some("cancelled"),
            Some(1500.0),
            Some("MidTurnAbort"),
            Some("shutdown"),
            None
        )
    );
    assert_eq!(
        "Turn cancelled in 1.5s.",
        words(
            Some("cancelled"),
            Some(1500.0),
            Some("MidTurnAbort"),
            Some("daemon"),
            None
        )
    );
    assert_eq!(
        "Turn cancelled in 1.5s.",
        words(Some("cancelled"), Some(1500.0), None, Some("Esc"), None)
    );

    let failed = GrokTurnEnds::words(
        Some("error"),
        Some(90000.0),
        None,
        None,
        Some("reqwest error stream: error sending request"),
    );
    assert_eq!(
        "Turn failed in 1m30s: reqwest error stream: error sending request. Try sending again.",
        failed.0
    );
    assert!(failed.1);
    assert_eq!(
        "Turn failed in 1.5s: Stream ended. Try sending again.",
        words(
            Some("error"),
            Some(1500.0),
            None,
            None,
            Some("Stream ended.")
        )
    );
    assert_eq!(
        "Turn failed in 1.5s: Something went wrong. Try sending again.",
        words(
            Some("error"),
            Some(1500.0),
            None,
            None,
            Some("Request failed.")
        )
    );
    assert_eq!(
        "Turn failed in 1.5s: Something went wrong. Try sending again.",
        words(Some("error"), Some(1500.0), None, None, Some("   "))
    );
    assert_eq!(
        "Turn failed: Stream ended. Try sending again.",
        words(Some("error"), None, None, None, Some("Stream ended"))
    );
    assert_eq!(
        "Turn failed in 1.5s: Grok stopped.",
        words(
            Some("interrupted"),
            Some(1500.0),
            None,
            None,
            Some("Grok stopped.")
        )
    );
    assert_eq!(
        "Turn failed: Grok stopped before this turn finished (the agent process exited or was restarted). Committed tool results were kept.",
        words(Some("interrupted"), None, None, None, None)
    );
    assert!(!GrokTurnEnds::words(Some("cancelled"), Some(1.0), None, None, None).1);
}

/// A `turn_completed` update as Grok writes it.
fn turn_completed(stop: &str, ms: Option<i32>, at: i64, meta: &str) -> String {
    let elapsed = ms
        .map(|ms| format!(",\"elapsed_ms\":{ms}"))
        .unwrap_or_default();
    format!(
        r#"{{"timestamp":{},"method":"_x.ai/session/update","params":{{"sessionId":"s","update":{{"sessionUpdate":"turn_completed","prompt_id":"p","stop_reason":"{stop}","usage":{{"modelUsage":{{"grok-4.7-build":{{"inputTokens":1}}}}}}{elapsed}}},"_meta":{{"eventId":"e","agentTimestampMs":{at}{meta}}}}}}}"#,
        at / 1000
    )
}

/// The texts of the ends under one prompt.
fn texts(ends: &GrokTurnEnds, prompt: i32) -> Option<Vec<String>> {
    ends.by_prompt
        .get(&prompt)
        .map(|ends| ends.iter().map(|end| end.text.clone()).collect())
}

/// The updates file is read as it grows: what the command printed is carried
/// on from where the last reading stopped.
#[test]
fn grok_turn_ends_read_from_its_updates() {
    let first = [
        "xf-ends 0 5000".to_string(),
        "u 0".to_string(),
        turn_completed("end_turn", Some(7340), 1_796_278_723_085, ""),
        "u 1".to_string(),
        "u 1".to_string(),
        turn_completed(
            "cancelled",
            Some(3200),
            1_796_278_800_000,
            r#","cancelTrigger":"ctrl_c","cancellationCategory":"MidTurnAbort""#,
        ),
        "xf-upto 4800".to_string(),
    ]
    .join("\n");
    let read = GrokTurnEnds::read(first.as_bytes(), &GrokTurnEndsReading::default()).unwrap();
    assert_eq!(4800, read.offset, "up to the last whole line");
    assert_eq!(Some(1), read.prompt);
    assert_eq!(
        Some(&vec![end(
            "Worked for 7.3s",
            Some(1_796_278_723_085),
            false
        )]),
        read.ends.by_prompt.get(&0)
    );
    assert_eq!(
        Some(strings(&["Turn cancelled by user in 3.2s."])),
        texts(&read.ends, 1)
    );

    // A reply to a finished background task is a turn of its own, under the
    // same prompt.
    let more = format!(
        "xf-ends 4800 5200\n{}\nxf-upto 400\n",
        turn_completed("end_turn", Some(2000), 1_796_278_900_000, "")
    );
    let later = GrokTurnEnds::read(more.as_bytes(), &read).unwrap();
    assert_eq!(5200, later.offset);
    assert_eq!(
        Some(strings(&[
            "Turn cancelled by user in 3.2s.",
            "Worked for 2.0s"
        ])),
        texts(&later.ends, 1)
    );

    assert_eq!(
        None,
        GrokTurnEnds::read(b"xf-ends 4800 5200\nu 2\n", &read),
        "cut short on the way: asked again"
    );
    assert_eq!(
        None,
        GrokTurnEnds::read(b"xf-ends 100 5200\nxf-upto 0", &read),
        "not where the reading stood"
    );
    let anew = GrokTurnEnds::read(b"xf-ends 0 90\nxf-upto 90", &later).unwrap();
    assert_eq!(
        GrokTurnEnds::default(),
        anew.ends,
        "a file written anew is read anew"
    );
    assert_eq!(
        Some(GrokTurnEndsReading::default()),
        GrokTurnEnds::read(b"xf-no-ends\n", &later)
    );
    assert_eq!(None, GrokTurnEnds::read(b"grok: not found", &later));

    let command = GrokTurnEnds::command(
        "/home/dev/.grok/sessions/%2Fhome%2Fdev/0199/chat_history.jsonl",
        4800,
    )
    .join("\n");
    assert!(
        command.contains("'/home/dev/.grok/sessions/%2Fhome%2Fdev/0199/updates.jsonl'"),
        "{command}"
    );
    assert!(command.contains("o=4800"), "{command}");
}

/// The command itself, run by this machine's shell on an updates file as
/// Grok writes it: a last line still being written waits for the next
/// reading, and a message that only quotes Grok's words is not a turn's end.
#[test]
fn grok_turn_ends_command_reads_the_file_as_it_grows() {
    let dir = TempDir::new("xf grok's ends");
    let updates = dir.path().join("updates.jsonl");
    let log = dir.path().join("chat_history.jsonl");
    let log = log.to_str().expect("a UTF-8 path");
    fn user(index: i32, text: &str) -> String {
        format!(
            r#"{{"timestamp":1,"method":"_x.ai/session/update","params":{{"sessionId":"s","update":{{"sessionUpdate":"user_message_chunk","content":{{"type":"text","text":"{text}"}}}},"_meta":{{"promptIndex":{index}}}}}}}"#
        )
    }
    let quoting = r#"{"timestamp":1,"method":"_x.ai/session/update","params":{"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"It wrote \"sessionUpdate\":\"turn_completed\" and \"promptIndex\":7."}}}}"#;
    let run = |offset: i64| -> Vec<u8> {
        let script = GrokTurnEnds::command(log, offset).join("\n");
        Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .output()
            .expect("a shell")
            .stdout
    };
    let length = |path: &std::path::Path| -> i64 {
        i64::try_from(std::fs::metadata(path).expect("the updates file").len())
            .expect("a small file")
    };
    let first = format!(
        "{}\n{quoting}\n{}\n",
        user(0, "Hello"),
        turn_completed("end_turn", Some(3600), 1_796_278_723_085, "")
    );
    let half = user(1, "Build it");
    std::fs::write(&updates, format!("{first}{}", &half[..40])).unwrap();
    let read = GrokTurnEnds::read(&run(0), &GrokTurnEndsReading::default()).unwrap();
    assert_eq!(
        i64::try_from(first.len()).unwrap(),
        read.offset,
        "whole lines only"
    );
    assert_eq!(
        IndexMap::from([(
            0,
            vec![end("Worked for 3.6s", Some(1_796_278_723_085), false)]
        )]),
        read.ends.by_prompt
    );

    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&updates)
        .unwrap();
    std::io::Write::write_all(
        &mut file,
        format!(
            "{}\n{}\n",
            &half[40..],
            turn_completed(
                "cancelled",
                Some(1500),
                1_796_278_800_000,
                r#","cancelTrigger":"esc""#
            )
        )
        .as_bytes(),
    )
    .unwrap();
    drop(file);
    let later = GrokTurnEnds::read(&run(read.offset), &read).unwrap();
    assert_eq!(length(&updates), later.offset);
    assert_eq!(Some(1), later.prompt);
    assert_eq!(
        Some(strings(&["Turn cancelled by user in 1.5s."])),
        texts(&later.ends, 1)
    );
    assert_eq!(
        Some(later.clone()),
        GrokTurnEnds::read(&run(later.offset), &later),
        "nothing new"
    );

    std::fs::write(&updates, format!("{}\n", user(0, "Again"))).unwrap();
    let anew = GrokTurnEnds::read(&run(later.offset), &later).unwrap();
    assert_eq!(
        GrokTurnEnds::default(),
        anew.ends,
        "written anew: read from its start"
    );
    assert_eq!(length(&updates), anew.offset);

    std::fs::remove_file(&updates).unwrap();
    assert_eq!(
        Some(GrokTurnEndsReading::default()),
        GrokTurnEnds::read(&run(anew.offset), &anew)
    );
}

/// Feeds the scanner the whole chunk.
fn feed(scanner: &mut SessionTranscriptScanner, text: &str) {
    let bytes = text.as_bytes();
    scanner.feed(bytes);
}

/// Each end stands under its turn, in front of the next prompt, as Grok's
/// screen sets it; a turn still running has none yet.
#[test]
fn grok_turn_ends_stand_under_their_turns() {
    fn user(text: &str, index: i32) -> String {
        format!(
            r#"{{"type":"user","content":[{{"type":"text","text":"<user_query>\n{text}\n</user_query>"}}],"prompt_index":{index}}}"#
        )
    }
    fn answer(text: &str) -> String {
        format!(r#"{{"type":"assistant","content":"{text}","model_id":"grok-4.7-build"}}"#)
    }
    let call = r#"{"type":"assistant","content":"","tool_calls":[{"id":"c1","name":"run_terminal_command","arguments":"{\"command\":\"make\"}"}],"model_id":"grok-4.7-build"}"#;
    let lines = [
        r#"{"type":"system","content":"You are Grok 4.7 released by xAI."}"#.to_string(),
        user("Hello", 0),
        answer("Hi."),
        user("Build it", 1),
        answer("Building."),
        user("Build it", 1),
        user("Again", 2),
        call.to_string(),
    ];
    let ends = GrokTurnEnds {
        by_prompt: IndexMap::from([
            (0, vec![end("Worked for 3.6s", None, false)]),
            (
                1,
                vec![end(
                    "Turn failed in 1.5s: Stream ended. Try sending again.",
                    None,
                    true,
                )],
            ),
        ]),
    };
    let mut scanner = SessionTranscriptScanner::new();
    feed(&mut scanner, &format!("{}\n", lines.join("\n")));
    let transcript = scanner.snapshot(Some(&ends), false).unwrap();
    assert_eq!(
        vec![
            entry(SessionTranscriptEntryKind::User, "Hello"),
            entry(SessionTranscriptEntryKind::Assistant, "Hi."),
            entry(
                SessionTranscriptEntryKind::Turn { at_millis: None },
                "Worked for 3.6s"
            ),
            entry(SessionTranscriptEntryKind::User, "Build it"),
            entry(SessionTranscriptEntryKind::Assistant, "Building."),
            entry(SessionTranscriptEntryKind::User, "Build it"),
            entry(
                SessionTranscriptEntryKind::Note,
                "Turn failed in 1.5s: Stream ended. Try sending again."
            ),
            entry(SessionTranscriptEntryKind::User, "Again"),
            entry(tool("Ran"), "make"),
        ],
        transcript.entries
    );
    assert_eq!(
        Some("┃"),
        transcript.entries[6].mark.as_deref(),
        "a failure carries Grok's bar"
    );
    assert_eq!(
        Some(7),
        scanner
            .snapshot(None, false)
            .map(|transcript| transcript.entries.len()),
        "without the updates, the log as it is"
    );

    // Read from inside the first turn: its end still stands in front of the
    // next prompt.
    let mut tail = SessionTranscriptScanner::new();
    feed(&mut tail, &format!("{}\n", lines[2..].join("\n")));
    assert_eq!(
        vec!["Hi.", "Worked for 3.6s", "Build it"],
        tail.snapshot(Some(&ends), false)
            .unwrap()
            .entries
            .iter()
            .take(3)
            .map(|entry| entry.text.as_str())
            .collect::<Vec<_>>()
    );

    // A stopped turn is not an answered one.
    let ending = |entries: Vec<SessionTranscriptEntry>| {
        AgentTurnWatch::ending(
            Some(&SessionTranscript::new(
                SessionTranscriptAgent::Grok,
                None,
                entries,
            )),
            "Again",
        )
    };
    assert_eq!(
        AgentTurnWatchEnding::Stopped,
        ending(vec![
            entry(SessionTranscriptEntryKind::User, "Again"),
            entry(SessionTranscriptEntryKind::Assistant, "Working on it."),
            entry(
                SessionTranscriptEntryKind::Turn { at_millis: None },
                "Turn cancelled by user in 3.2s."
            ),
        ])
    );
    assert_eq!(
        AgentTurnWatchEnding::Answered,
        ending(vec![
            entry(SessionTranscriptEntryKind::User, "Again"),
            entry(SessionTranscriptEntryKind::Assistant, "Done."),
            entry(
                SessionTranscriptEntryKind::Turn { at_millis: None },
                "Worked for 3.2s"
            ),
        ])
    );
    assert_eq!(
        AgentTurnWatchEnding::Stopped,
        ending(vec![
            entry(SessionTranscriptEntryKind::User, "Again"),
            entry(SessionTranscriptEntryKind::Assistant, "Working on it."),
            marked(
                SessionTranscriptEntryKind::Note,
                "Turn failed in 1.5s: Stream ended. Try sending again.",
                "┃"
            ),
        ])
    );
}

// Starting them

/// Grok Build's own model list (`~/.grok/models_cache.json`, its shape in
/// 1.0.92): New Session offers its models in its order with the efforts each
/// takes, and puts the pick on the command line.
#[test]
fn grok_model_list_gives_the_start_options() {
    let file = [
        r#"{"fetched_at":"2026-12-03T06:10:13Z","grok_version":"1.0.92","models":{"#,
        r#" "grok-4.7":{"info":{"id":"grok-4.7","name":"Grok 4.7","description":"The latest model","hidden":false,"#,
        r#"  "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":["#,
        r#"   {"id":"xhigh","value":"xhigh","label":"Extra High","default":false},{"id":"high","value":"high","label":"High","default":true},"#,
        r#"   {"id":"medium","value":"medium","label":"Medium","default":false},{"id":"low","value":"low","label":"Low","default":false}]}},"#,
        r#" "grok-4.7-build-fast":{"info":{"id":"grok-4.7-build-fast","name":"Grok 4.7 Fast","description":"Fast variant.","hidden":false,"#,
        r#"  "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":["#,
        r#"   {"id":"high","value":"high","default":true},{"id":"low","value":"low","default":false}]}},"#,
        r#" "grok-4.5":{"info":{"id":"grok-4.5","name":"Grok 4.5","description":null,"hidden":false,"#,
        r#"  "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":["#,
        r#"   {"id":"high","value":"high","default":true},{"id":"medium","value":"medium","default":false},{"id":"low","value":"low","default":false}]}},"#,
        r#" "grok-internal":{"info":{"id":"grok-internal","name":"Internal","hidden":true,"reasoning_efforts":[]}}"#,
        r#"}}"#,
    ]
    .join("\n");
    let catalog = CodexModelCatalog::parse(&file).unwrap();
    assert_eq!(
        vec!["grok-4.7", "grok-4.7-build-fast", "grok-4.5"],
        catalog
            .listed()
            .iter()
            .map(|model| model.slug.as_str())
            .collect::<Vec<_>>(),
        "in the file's order, the hidden one left out"
    );
    assert_eq!(
        Some(strings(&["low", "medium", "high", "xhigh"])),
        catalog.model("grok-4.7").map(|model| model.efforts.clone())
    );
    assert_eq!(
        Some("high".to_string()),
        catalog
            .model("grok-4.7")
            .and_then(|model| model.default_effort.clone())
    );
    assert_eq!(
        Some("The latest model".to_string()),
        catalog
            .model("grok-4.7")
            .and_then(|model| model.summary.clone())
    );
    assert_eq!(
        None,
        catalog
            .model("grok-4.5")
            .and_then(|model| model.summary.clone())
    );
    assert_eq!(
        "Grok 4.7 Fast",
        CodexModelCatalog::display_name("grok-4.7-build-fast", Some(&catalog))
    );

    assert_eq!(
        strings(&["grok-4.7", "grok-4.7-build-fast", "grok-4.5"]),
        AgentStartOptions::models(AgentKind::Grok, Some(&catalog))
    );
    assert_eq!(
        Vec::<String>::new(),
        AgentStartOptions::models(AgentKind::Grok, None),
        "no list read: its settings decide"
    );
    assert_eq!(
        strings(&["low", "medium", "high"]),
        AgentStartOptions::efforts_for(AgentKind::Grok, Some("grok-4.5"), Some(&catalog))
    );
    assert_eq!(
        strings(&["low", "medium", "high", "xhigh"]),
        AgentStartOptions::efforts_for(AgentKind::Grok, None, Some(&catalog))
    );
    assert_eq!(
        AgentStartOptions::GROK_EFFORTS,
        AgentStartOptions::efforts_for(AgentKind::Grok, None, None)
    );

    let picked = start_options(Some("default"), Some("high"), Some("grok-4.7-build-fast"));
    assert_eq!(
        strings(&[
            "--permission-mode",
            "default",
            "--model",
            "grok-4.7-build-fast",
            "--reasoning-effort",
            "high"
        ]),
        picked.arguments(AgentKind::Grok, Some(&catalog))
    );
    // An effort the model does not take, and a model the list lacks, are
    // dropped.
    assert_eq!(
        start_options(None, None, Some("grok-4.5")),
        start_options(None, Some("xhigh"), Some("grok-4.5")).known(AgentKind::Grok, Some(&catalog))
    );
    assert_eq!(
        None,
        start_options(None, None, Some("grok-9"))
            .known(AgentKind::Grok, Some(&catalog))
            .model
    );
    // Before the list is read, a model picked from it stays.
    assert_eq!(
        Some("grok-4.5"),
        start_options(None, None, Some("grok-4.5"))
            .known(AgentKind::Grok, None)
            .model
            .as_deref()
    );
}

#[test]
fn start_and_resume_arguments() {
    let options = start_options(Some("plan"), Some("high"), Some("grok-4.6"));
    assert_eq!(
        strings(&[
            "--permission-mode",
            "plan",
            "--model",
            "grok-4.6",
            "--reasoning-effort",
            "high",
            "--session-id",
            "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b"
        ]),
        HerdrCLI::agent_arguments(
            AgentKind::Grok,
            None,
            &options,
            Some("0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b")
        ),
        "a model picked from Grok's own list goes on its command line"
    );
    assert_eq!(
        strings(&["--permission-mode", "bypassPermissions", "--resume", "abc"]),
        HerdrCLI::agent_arguments(
            AgentKind::Grok,
            Some("abc"),
            &start_options(Some(AgentStartOptions::BYPASS_MODE), None, None),
            None
        )
    );
    assert_eq!(
        strings(&[
            "--mode",
            "accept-edits",
            "--effort",
            "max",
            "--conversation",
            AGY_ID
        ]),
        HerdrCLI::agent_arguments(
            AgentKind::Agy,
            Some(AGY_ID),
            &start_options(Some("acceptEdits"), Some("max"), None),
            None
        )
    );
    assert_eq!(
        strings(&["--dangerously-skip-permissions"]),
        HerdrCLI::agent_arguments(
            AgentKind::Agy,
            None,
            &start_options(Some(AgentStartOptions::BYPASS_MODE), None, None),
            Some("ignored")
        ),
        "The Antigravity CLI takes no id for a new conversation"
    );
    assert_eq!(
        None,
        start_options(None, Some("max"), None)
            .known(AgentKind::Grok, None)
            .effort
    );
    assert_eq!(
        None,
        start_options(Some("default"), None, None)
            .known(AgentKind::Agy, None)
            .mode
    );
}

/// The part of the start and resume arguments that needs no start
/// options: which agents take an id, and the source Herdr knows each by.
#[test]
fn start_and_resume_arguments_ids_and_sources() {
    assert!(AgentKind::Grok.takes_session_id());
    assert!(!AgentKind::Agy.takes_session_id());
    assert_eq!("herdr:antigravity_cli", AgentKind::Agy.herdr_source());
    assert_eq!("herdr:grok", AgentKind::Grok.herdr_source());
    assert!(
        HerdrCLI::default()
            .report_session("w1:p2", AgentKind::Agy, AGY_ID, None)
            .contains("herdr:antigravity_cli")
    );
}

// The session a process runs

#[test]
fn process_sessions_by_agent() {
    let output = [
        "xf-ps default/w1:p2 8ABC0004-EF56-4A01-AB23-456789ABCDEF",
        "xf-ps default/w1:p3 not-a-session",
        "xf-ps w2:p1 01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001",
        "xf-done",
    ]
    .join("\n");
    assert_eq!(
        IndexMap::from([
            ("default/w1:p2".to_string(), AGY_ID.to_string()),
            (
                "w2:p1".to_string(),
                "01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001".to_string()
            ),
        ]),
        AgentProcessSession::parse(&output)
    );
    let agent = |pane_id: &str, agent: &str, session: &str| HerdrAgent {
        agent: Some(agent.to_string()),
        session: Some(session.to_string()),
        ..HerdrAgent::new(pane_id)
    };
    let agents = [
        agent("w1:p2", "agy", "default"),
        agent("w1:p3", "codex", "default"),
        agent("w1:p4", "grok", "flow"),
    ];
    let command = AgentProcessSession::herdr_command(&agents);
    assert!(command.contains("xf_sid agy"), "{command}");
    assert!(command.contains("xf_sid grok"), "{command}");
    assert!(
        !command.contains("xf_sid codex"),
        "Codex keeps no record of its processes"
    );
    assert!(
        command.contains(r"'\''--session'\'' '\''flow'\''"),
        "{command}"
    );
    let pids = AgentProcessSession::pid_command(&[
        AgentProcessSessionProcess {
            id: "t1".to_string(),
            kind: AgentKind::Claude,
            pid: 4242,
        },
        AgentProcessSessionProcess {
            id: "t2".to_string(),
            kind: AgentKind::Codex,
            pid: 7,
        },
    ]);
    assert!(pids.contains("xf_rec 4242"), "{pids}");
    assert!(!pids.contains("xf_sid codex"), "{pids}");
}

/// Claude Code merges each change into the record it reads back, so one
/// short write over a longer record leaves bytes after the JSON, and the
/// record names the same session from then on, through every `/clear` and
/// `/resume`. Such a record is not read.
#[test]
fn a_claude_code_record_is_read_only_when_it_is_whole_json() {
    let old = "5a1b2c3d-0000-4000-8000-000000000000";
    let now = "c0ffee01-0000-4000-8000-000000000000";
    let old_upper = old.to_uppercase();
    let output = [
        format!(r#"xf-rec default/w1:p1 {{"pid":101,"sessionId":"{old}","cwd":"/work/demo","kind":"interactive"}}87,"waitingFor":"input needed"}}"#),
        format!(r#"xf-rec default/w1:p1 {{"pid":102,"sessionId":"{now}","procStart":"Sat Dec  5 10:00:00 2026","kind":"interactive","name":"a \"quoted\" name"}}"#),
        format!(r#"xf-rec default/w1:p2 {{"pid":201,"sessionId":"{old}","kind":"print"}}"#),
        format!(r#"xf-rec default/w1:p3 {{"pid":301,"sessionId":"{old_upper}"}}"#),
        format!(r#"xf-rec default/w1:p3 {{"pid":302,"sessionId":"{now}","kind":"interactive"}}"#),
        r#"xf-rec default/w1:p4 {"pid":401,"sessionId":"not-a-session","kind":"interactive"}"#.to_string(),
        r#"xf-done"#.to_string(),
    ]
    .join("\n");
    assert_eq!(
        IndexMap::from([
            ("default/w1:p1".to_string(), now.to_string()),
            ("default/w1:p3".to_string(), old.to_string()),
        ]),
        AgentProcessSession::parse(&output),
        "the record with bytes after it, another Claude Code's task and a broken id are passed over; the first whole one counts"
    );
    let pane = HerdrAgent {
        agent: Some("claude".to_string()),
        session_id: Some(old.to_string()),
        session: Some("default".to_string()),
        ..HerdrAgent::new("w1:p1")
    };
    let command = AgentProcessSession::herdr_command(std::slice::from_ref(&pane));
    assert!(command.contains(r#"r=$(xf_rec "$p")"#), "{command}");
    assert!(
        !command.contains("break"),
        "every process's record is printed: the first whole one counts"
    );
    assert!(
        AgentProcessSession::LOOKUP.contains(r#"tr -d '\n\r'"#),
        "{}",
        AgentProcessSession::LOOKUP
    );
}

// Following /new and switching a running one

#[test]
fn new_sessions_in_the_same_process() {
    assert!(AgentProcessSession::moves_on(AgentKind::Grok));
    assert!(AgentProcessSession::moves_on(AgentKind::Agy));
    assert!(
        !AgentProcessSession::moves_on(AgentKind::Claude),
        "Herdr's hook follows Claude Code's /clear"
    );
    assert!(
        AgentProcessSession::asks_again(AgentKind::Claude),
        "without the hook, its record tells of a /clear or a /resume"
    );
    assert!(AgentProcessSession::asks_again(AgentKind::Grok));
    assert!(!AgentProcessSession::asks_again(AgentKind::Codex));
    assert!(AgentProcessSession::starts_new("/new", AgentKind::Grok));
    assert!(AgentProcessSession::starts_new(
        "  /new  \n",
        AgentKind::Grok
    ));
    assert!(!AgentProcessSession::starts_new("/newer", AgentKind::Grok));
    assert!(
        !AgentProcessSession::starts_new("/clear", AgentKind::Grok),
        "Grok's /clear empties the screen only"
    );
    assert!(!AgentProcessSession::starts_new(
        "please run /new",
        AgentKind::Grok
    ));
    assert!(AgentProcessSession::starts_new("/clear", AgentKind::Agy));
    assert!(AgentProcessSession::starts_new("/new", AgentKind::Agy));
    assert!(!AgentProcessSession::starts_new("/new", AgentKind::Claude));
    // Grok Build keeps the old session beside the new one: the newest is
    // read.
    assert!(
        AgentProcessSession::LOOKUP.contains("opened_at"),
        "{}",
        AgentProcessSession::LOOKUP
    );
    assert!(
        AgentProcessSession::LOOKUP.contains("sort | tail -n 1"),
        "{}",
        AgentProcessSession::LOOKUP
    );
}

#[test]
fn grok_lookup_picks_the_newest_session_of_its_process() {
    // The lookup itself, run by a POSIX shell over Grok's list as 1.0.92
    // writes it (`/new` adds an entry for the same process and keeps the old
    // one).
    let home = TempDir::new("xf-grok");
    std::fs::create_dir_all(home.path().join(".grok")).unwrap();
    std::fs::write(
        home.path().join(".grok/active_sessions.json"),
        [
            r#"["#,
            r#"  {"#,
            r#"    "session_id": "11111111-1111-4111-8111-111111111111","#,
            r#"    "pid": 4242,"#,
            r#"    "pid_start": 1796224058765911,"#,
            r#"    "cwd": "/home/dev/project","#,
            r#"    "opened_at": "2026-12-03T00:34:08.000683Z""#,
            r#"  },"#,
            r#"  {"#,
            r#"    "session_id": "33333333-3333-4333-8333-333333333333","#,
            r#"    "pid": 42420,"#,
            r#"    "pid_start": 1796224058765900,"#,
            r#"    "cwd": "/home/dev/project","#,
            r#"    "opened_at": "2026-12-03T00:40:07.964139Z""#,
            r#"  },"#,
            r#"  {"#,
            r#"    "session_id": "22222222-2222-4222-8222-222222222222","#,
            r#"    "pid": 4242,"#,
            r#"    "pid_start": 1796224058765911,"#,
            r#"    "cwd": "/home/dev/project","#,
            r#"    "opened_at": "2026-12-03T00:36:04.387055Z""#,
            r#"  }"#,
            r#"]"#,
        ]
        .join("\n"),
    )
    .unwrap();
    let runs = || {
        let script = format!("{}; xf_sid grok 4242", AgentProcessSession::LOOKUP);
        let output = Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .env("HOME", home.text())
            .output()
            .expect("a shell");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    assert_eq!("22222222-2222-4222-8222-222222222222", runs());
    // `/resume` back to the first keeps its `opened_at`; what is typed there
    // next says so (2.0.25). Another process's messages say nothing.
    let folder = home.path().join(".grok/sessions/%2Fhome%2Fdev%2Fproject");
    std::fs::create_dir_all(&folder).unwrap();
    let typed = |minute: u32, id: &str| {
        format!(
            r#"{{"timestamp":"2026-12-03T00:{minute}:00.951104Z","session_id":"{id}","prompt":"Plant","is_bash":false}}"#
        ) + "\n"
    };
    let first = "11111111-1111-4111-8111-111111111111";
    let other = "33333333-3333-4333-8333-333333333333";
    let history = folder.join("prompt_history.jsonl");
    std::fs::write(&history, typed(35, first) + &typed(50, other)).unwrap();
    assert_eq!("22222222-2222-4222-8222-222222222222", runs());
    std::fs::write(&history, typed(35, first) + &typed(44, first)).unwrap();
    assert_eq!(first, runs());
}

#[test]
fn pane_session_memory_holds_until_herdr_names_another() {
    let memory = PaneSessionMemory::new();
    let old = "11111111-1111-4111-8111-111111111111";
    let new = "22222222-2222-4222-8222-222222222222";
    let pane = HerdrAgent {
        agent: Some("grok".to_string()),
        session_id: Some(old.to_string()),
        session: Some("default".to_string()),
        ..HerdrAgent::new("w1:p1")
    };
    memory.remember("c", &pane, Some(old), new);
    assert_eq!(
        Some(new.to_string()),
        memory.session("c", &pane),
        "Herdr still names the old one"
    );
    assert_eq!(None, memory.session("other", &pane));
    // A new process in the pane: Herdr names its session, and is right again.
    let restarted = HerdrAgent {
        session_id: Some("33333333-3333-4333-8333-333333333333".to_string()),
        ..pane.clone()
    };
    assert_eq!(None, memory.session("c", &restarted));
    assert_eq!(
        None,
        memory.session("c", &pane),
        "forgotten once Herdr moved on"
    );
    // Found from the session screen: the next list says what Herdr names.
    memory.remember("c", &pane, None, new);
    assert_eq!(Some(new.to_string()), memory.session("c", &pane));
    assert_eq!(Some(new.to_string()), memory.session("c", &pane));
    memory.forget("c", &[]);
    assert_eq!(None, memory.session("c", &pane));
    // Herdr caught up with the move.
    memory.remember("c", &pane, None, old);
    assert_eq!(None, memory.session("c", &pane));
}

#[test]
fn a_pane_that_left_its_session_runs_no_known_one_until_herdr_names_another() {
    let memory = PaneSessionMemory::new();
    let left = "11111111-1111-4111-8111-111111111111";
    let pane = HerdrAgent {
        agent: Some("claude".to_string()),
        session_id: Some(left.to_string()),
        session: Some("default".to_string()),
        ..HerdrAgent::new("w1:p1")
    };
    memory.remember_unknown("c", &pane, left);
    assert_eq!(PaneSessionMemoryLook::Unknown, memory.look("c", &pane));
    assert_eq!(None, memory.session("c", &pane), "no session to show");
    assert_eq!(
        Some(left.to_string()),
        memory.unknown_basis("c", &pane.id()),
        "its logs are read from there"
    );
    assert_eq!(None, memory.unknown_basis("other", &pane.id()));
    // Herdr was told the session the pane took up.
    let told = HerdrAgent {
        session_id: Some("22222222-2222-4222-8222-222222222222".to_string()),
        ..pane.clone()
    };
    assert_eq!(PaneSessionMemoryLook::Herdr, memory.look("c", &told));
    assert_eq!(None, memory.unknown_basis("c", &pane.id()), "forgotten");
    // A move found later replaces it.
    memory.remember_unknown("c", &pane, left);
    memory.remember("c", &pane, None, "33333333-3333-4333-8333-333333333333");
    assert_eq!(
        PaneSessionMemoryLook::Session {
            id: "33333333-3333-4333-8333-333333333333".to_string()
        },
        memory.look("c", &pane)
    );
    assert_eq!(None, memory.unknown_basis("c", &pane.id()));
}

#[test]
fn grok_permission_keys_move_with_tab_and_cancel_with_ctrl_c() {
    fn keys(kind: AgentKind, dialog: &str) -> Vec<String> {
        AgentScreens::dialog_keys(kind, dialog)
            .into_iter()
            .map(|(_, key)| key)
            .collect()
    }
    let dialog = AgentScreens::dialog(AgentKind::Grok, &fixture("grok/grok-permission.txt"));
    let found = keys(AgentKind::Grok, &dialog);
    // The always-approve row has no number: Tab reaches it, Enter picks it.
    assert_eq!(vec!["2", "3", "4", "tab", "enter", "ctrl+c"], found);
    assert!(
        !found.iter().any(|key| key == "esc"),
        "Esc only moves the focus to the scrollback"
    );
    // With the focus on the scrollback, Tab brings it back.
    let away = AgentScreens::dialog(
        AgentKind::Grok,
        &fixture("grok/grok-permission-scrollback.txt"),
    );
    let away_keys = keys(AgentKind::Grok, &away);
    assert!(away_keys.iter().any(|key| key == "tab"), "{away_keys:?}");
    assert!(away_keys.iter().any(|key| key == "ctrl+c"), "{away_keys:?}");
    // The trust question takes its letters and Enter.
    let trust =
        AgentScreens::idle_dialog(AgentKind::Grok, &fixture("grok/grok-trust.txt")).unwrap();
    assert_eq!(vec!["y", "n", "enter"], keys(AgentKind::Grok, &trust));
    // The Antigravity CLI's keep Esc.
    let agy_dialog = AgentScreens::dialog(AgentKind::Agy, &fixture("agy/agy-permission.txt"));
    let agy_keys = keys(AgentKind::Agy, &agy_dialog);
    assert_eq!(
        vec!["esc", "enter"],
        agy_keys[agy_keys.len().saturating_sub(2)..].to_vec()
    );
}

#[test]
fn grok_look_is_the_box_edge() {
    let cases = [
        ("grok/grok-mode-normal.ansi", "default"),
        ("grok/grok-mode-plan.ansi", "plan"),
        ("grok/grok-mode-auto-review.ansi", "auto"),
        (
            "grok/grok-mode-always-approve.ansi",
            AgentStartOptions::BYPASS_MODE,
        ),
    ];
    for (name, mode) in cases {
        assert_eq!(
            Some(look(mode, "Grok 4.7", Some("high"))),
            AgentLive::look(AgentKind::Grok, &fixture(name)),
            "{name}"
        );
    }
    assert_eq!(
        Some("Grok 4.6".to_string()),
        AgentLive::look(AgentKind::Grok, &fixture("grok/grok-model-switched.ansi"))
            .map(|look| look.model)
    );
    assert_eq!(
        None,
        AgentLive::look(AgentKind::Grok, &fixture("grok/grok-permission.txt")),
        "a dialog is up"
    );
}

#[test]
fn grok_picker_steps_in_its_words() {
    assert_eq!(
        Some(AgentLiveStep::new(
            AgentLiveChoice::Model,
            &strings(&["Grok 4.7", "Grok 4.7 Fast", "Grok 4.6", "Grok 4.5"]),
            Some(0)
        )),
        AgentLive::step(AgentKind::Grok, &fixture("grok/grok-model.txt"))
    );
    assert_eq!(
        Some(0),
        GrokScreens::picker(&fixture("grok/grok-model.txt")).and_then(|picker| picker.cursor)
    );
    assert_eq!(
        Some(2),
        GrokScreens::picker(&fixture("grok/grok-model-cursor.ansi"))
            .and_then(|picker| picker.cursor)
    );
    let windows = AgentLive::step(AgentKind::Grok, &fixture("grok/grok-model-window.txt")).unwrap();
    assert_eq!(AgentLiveChoice::Window, windows.choice);
    assert_eq!(
        strings(&["256k Default · 256000 tokens", "500k 500000 tokens"]),
        windows.rows
    );
    let efforts = GrokScreens::picker(&fixture("grok/grok-model-effort.ansi")).unwrap();
    assert_eq!(AgentLiveChoice::Effort, efforts.choice());
    assert_eq!(
        vec!["Extra High", "High", "Medium", "Low"],
        efforts
            .rows
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(Some(1), efforts.cursor);
    // `/effort` marks the level it runs "(active)".
    assert_eq!(
        Some(AgentLiveStep {
            mark: "(active)".to_string(),
            ..AgentLiveStep::new(
                AgentLiveChoice::Effort,
                &strings(&["Extra High", "High", "Medium", "Low"]),
                Some(1)
            )
        }),
        AgentLive::step(AgentKind::Grok, &fixture("grok/grok-effort.ansi"))
    );
    // The list of commands while one is typed is not a picker.
    assert_eq!(
        None,
        AgentLive::step(AgentKind::Grok, &fixture("grok/grok-slash.txt"))
    );
    assert_eq!(
        None,
        AgentLive::step(AgentKind::Grok, &fixture("grok/grok-mode-normal.ansi"))
    );
}

#[test]
fn agy_footer_names_mode_model_and_effort() {
    let cases = [
        ("agy/agy-mode-plan.ansi", "plan"),
        ("agy/agy-mode-default.ansi", "default"),
        ("agy/agy-mode-accept-edits.ansi", "acceptEdits"),
        ("agy/agy-mode-auto.ansi", "auto"),
    ];
    for (name, mode) in cases {
        assert_eq!(
            Some(look(mode, "Gemini 4 Neon", Some("high"))),
            AgentLive::look(AgentKind::Agy, &fixture(name)),
            "{name}"
        );
    }
    // A picker over the box: not back yet.
    assert_eq!(None, AgyScreens::footer(&fixture("agy/agy-model.txt")));
    assert_eq!(None, AgyScreens::footer(&fixture("agy/agy-effort.txt")));
}

#[test]
fn agy_pickers_and_their_effort_slider() {
    let picker = AgyScreens::model_picker(&fixture("agy/agy-model.txt")).unwrap();
    assert_eq!(
        vec![
            "Gemini 4 Neon",
            "Gemini 4 Carbon",
            "Gemini 4 Hydrogen",
            "Orchestrator",
            "Claude Opus 5.5",
            "Claude Sonnet 5.5"
        ],
        picker
            .rows
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(Some(0), picker.rows.iter().position(|row| row.is_current()));
    assert_eq!(Some(0), picker.cursor);
    assert_eq!(
        Some(AgyScreensEffortSlider {
            levels: strings(&["low", "medium", "high", "xhigh"]),
            selected: Some(2),
        }),
        picker.slider
    );
    let carbon = AgyScreens::model_picker(&fixture("agy/agy-model-carbon.ansi")).unwrap();
    assert_eq!(Some(1), carbon.cursor);
    assert_eq!(
        Some(strings(&["low", "medium", "high"])),
        carbon.slider.map(|slider| slider.levels)
    );
    assert_eq!(
        Some(AgentLiveChoice::Model),
        AgentLive::step(AgentKind::Agy, &fixture("agy/agy-model.txt")).map(|step| step.choice)
    );
    assert_eq!(
        Some(AgentLiveStep::new(
            AgentLiveChoice::Effort,
            &strings(&["low", "medium", "high"]),
            Some(0)
        )),
        AgentLive::step(AgentKind::Agy, &fixture("agy/agy-effort.txt"))
    );
    assert_eq!(
        None,
        AgentLive::step(AgentKind::Agy, &fixture("agy/agy-mode-auto.ansi"))
    );
}

#[test]
fn which_switches_the_agent_saves() {
    let grok_file = "~/.grok/config.toml";
    assert_eq!(
        Some(grok_file),
        AgentKind::Grok.live_switch_saves(AgentLiveSwitch::Model)
    );
    assert_eq!(
        Some("~/.gemini/antigravity-cli/settings.json"),
        AgentKind::Agy.live_switch_saves(AgentLiveSwitch::Model)
    );
    assert_eq!(
        None,
        AgentKind::Agy.live_switch_saves(AgentLiveSwitch::Mode),
        "its modes stay with the session"
    );
    assert_eq!(
        None,
        AgentKind::Claude.live_switch_saves(AgentLiveSwitch::Model)
    );
    assert_eq!(
        vec![AgentStartOptions::BYPASS_MODE, "default", "plan", "auto"],
        AgentKind::Grok.live_modes()
    );
    assert_eq!(
        vec!["auto", "plan", "default", "acceptEdits"],
        AgentKind::Agy.live_modes()
    );
}

/// The part of which switches the agent saves that needs
/// `AgentKind::live_mode_saves`.
#[test]
fn which_mode_switches_the_agent_saves() {
    let grok_file = "~/.grok/config.toml";
    // Grok Build saves every mode Shift+Tab stops at, but Plan.
    assert_eq!(
        None,
        AgentKind::Grok.live_mode_saves(Some("default"), "plan")
    );
    assert_eq!(
        Some(grok_file),
        AgentKind::Grok.live_mode_saves(Some(AgentStartOptions::BYPASS_MODE), "plan"),
        "passes Normal"
    );
    assert_eq!(
        Some(grok_file),
        AgentKind::Grok.live_mode_saves(Some("plan"), "auto")
    );
    assert_eq!(None, AgentKind::Grok.live_mode_saves(Some("plan"), "plan"));
    assert_eq!(
        Some(grok_file),
        AgentKind::Grok.live_mode_saves(None, "plan"),
        "not known: named to be safe"
    );
    assert_eq!(None, AgentKind::Agy.live_mode_saves(Some("auto"), "plan"));
}
