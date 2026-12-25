//! List rows, the conversation's rows, what a session runs, which rows go
//! again, and where Codex's command outputs show.

use muxview_core::json::Json;
use muxview_core::{
    AgentCommandOutput, AgentConversation, AgentConversationBackground, AgentDialogLayout,
    AgentDialogLayoutChoice, AgentDialogLayoutCodeLine, AgentDialogLayoutPart, AgentKind,
    AgentRestingScreen, AgentRuns, ClaudeScreensBackgroundAgent, ClaudeScreensBackgroundWorkflow,
    ClaudeScreensWorkflowState, HerdrAgent, HerdrAgentStatus, SessionTranscriptAgent,
    SessionTranscriptEntry, SessionTranscriptEntryKind as Kind, SessionTranscriptEntryReply,
};
use muxview_web::streams::{background_payload, first_change};
use muxview_web::views::{
    dialog_layout, items, live_row, other_agent, runs, session_runs, unseen_dialog,
};

fn json(value: &Json) -> String {
    value.to_string()
}

fn agent(pane: &str, label: &str, status: HerdrAgentStatus) -> HerdrAgent {
    let mut agent = HerdrAgent::new(pane);
    agent.agent = Some(label.into());
    agent.status = status;
    agent
}

fn resting(background: i32, asking: bool) -> AgentRestingScreen {
    AgentRestingScreen { background, asking }
}

#[test]
fn list_rows_say_what_the_screen_says() {
    let codex = agent("w1:p2", "codex", HerdrAgentStatus::Idle);
    // A Codex at its plan picker, which Herdr reads as idle, waits for you.
    assert_eq!(
        r#"{"live":"blocked","background":null}"#,
        json(&live_row(Some(&codex), Some(&resting(1, true))))
    );
    let claude = agent("w1:p3", "claude", HerdrAgentStatus::Done);
    assert_eq!(
        r#"{"live":"done","background":2}"#,
        json(&live_row(Some(&claude), Some(&resting(2, false))))
    );
    assert_eq!(
        r#"{"live":"done","background":null}"#,
        json(&live_row(Some(&claude), Some(&resting(0, false))))
    );
    // A screen read while it rested says nothing of it at work.
    let mut working = claude.clone();
    working.status = HerdrAgentStatus::Working;
    assert_eq!(
        r#"{"live":"working","background":null}"#,
        json(&live_row(Some(&working), Some(&resting(2, true))))
    );
    assert_eq!(r#"{"live":null}"#, json(&live_row(None, None)));
    let mut other = agent("w1:p4", "codex", HerdrAgentStatus::Idle);
    other.cwd = Some("/home/dev/harbor-api".into());
    other.title = Some("codex".into());
    assert_eq!(
        r#"{"id":"agent:default/w1:p4","title":null,"folder":"harbor-api","live":"idle","background":null}"#,
        json(&other_agent("agent:default/w1:p4", &other, None))
    );
}

fn entries() -> Vec<SessionTranscriptEntry> {
    let mut answer = SessionTranscriptEntry::new(
        Kind::Assistant,
        "**Found it.** See [the docs](https://example.com) and `loadTiles`.",
    );
    answer.reply = Some(SessionTranscriptEntryReply {
        at_millis: Some(1_000),
        model: Some("claude-opus-5-5".into()),
    });
    vec![
        SessionTranscriptEntry::new(Kind::User, "Why does the map stutter?"),
        SessionTranscriptEntry::new(Kind::Thinking, "The tiles load on the main thread."),
        SessionTranscriptEntry::new(
            Kind::Tool {
                name: "Bash".into(),
            },
            "git status",
        ),
        SessionTranscriptEntry::new(Kind::ToolResult { failed: false }, "nothing to commit"),
        SessionTranscriptEntry::new(
            Kind::Tool {
                name: "Read".into(),
            },
            "MapView.kt",
        ),
        SessionTranscriptEntry::new(Kind::ToolResult { failed: true }, "File does not exist."),
        answer,
        SessionTranscriptEntry::new(
            Kind::Turn {
                at_millis: Some(2_000),
            },
            "Cogitated for 12s",
        ),
    ]
}

fn field(value: &Json, key: &str) -> Json {
    value.get(key).cloned().unwrap_or(Json::Null)
}

fn kinds(rows: &[Json]) -> Vec<String> {
    rows.iter().map(|row| field(row, "t").text()).collect()
}

/// The rows of a Claude Code conversation, with nothing under way.
fn claude_items(entries: &[SessionTranscriptEntry]) -> Vec<Json> {
    items(entries, SessionTranscriptAgent::ClaudeCode, None)
}

#[test]
fn a_run_of_tool_calls_is_one_row_with_claude_codes_summary() {
    let items = claude_items(&entries());
    assert_eq!(
        ["user", "thinking", "tools", "assistant", "turn"],
        kinds(&items).as_slice()
    );
    let tools = &items[2];
    assert_eq!(
        "Read 1 file, ran 1 shell command",
        field(tools, "summary").text()
    );
    assert_eq!(1, field(tools, "failed").to_i64().unwrap_or_default());
    let steps = field(tools, "steps");
    let steps = steps.as_array().unwrap_or_default();
    assert_eq!(
        ["call", "result", "call", "result"],
        kinds(steps).as_slice()
    );
    // Every step keeps its whole text: nothing is cut on the way.
    assert_eq!("File does not exist.", field(&steps[3], "text").text());
    assert_eq!(Json::Bool(true), field(&steps[3], "failed"));
    assert!(field(&steps[1], "failed").is_null());
}

#[test]
fn one_call_reads_in_its_agents_words() {
    let call = |name: &str, text: &str| {
        vec![
            SessionTranscriptEntry::new(Kind::Tool { name: name.into() }, text),
            SessionTranscriptEntry::new(Kind::ToolResult { failed: false }, "clean"),
        ]
    };
    let claude = claude_items(&call("Bash", "git status"));
    assert_eq!(1, claude.len());
    assert_eq!("Ran 1 shell command", field(&claude[0], "summary").text());
    // Grok Build heads each call with what it ran; it folds nothing.
    let grok = items(
        &call("Ran", "git status"),
        SessionTranscriptAgent::Grok,
        None,
    );
    assert_eq!("Ran  git status", field(&grok[0], "summary").text());
}

/// The run the agent is still in reads as Claude Code words it meanwhile.
#[test]
fn the_run_under_way_reads_as_running() {
    let rows = items(&entries(), SessionTranscriptAgent::ClaudeCode, Some(2));
    assert_eq!(
        "Reading 1 file, running 1 shell command…",
        field(&rows[2], "summary").text()
    );
    let elsewhere = items(&entries(), SessionTranscriptAgent::ClaudeCode, Some(0));
    assert_eq!(
        "Read 1 file, ran 1 shell command",
        field(&elsewhere[2], "summary").text()
    );
}

#[test]
fn an_answer_is_sent_as_markdown_blocks_with_its_time_and_model() {
    let answer = claude_items(&entries()).swap_remove(3);
    assert_eq!(1_000, field(&answer, "at").to_i64().unwrap_or_default());
    // Named as the header names it.
    assert_eq!("Opus 5.5", field(&answer, "model").text());
    let blocks = field(&answer, "blocks");
    assert_eq!(1, blocks.as_array().unwrap_or_default().len());
    let runs = field(&blocks.as_array().unwrap_or_default()[0], "runs");
    let runs = runs.as_array().unwrap_or_default();
    assert_eq!(r#"{"text":"Found it.","s":true}"#, json(&runs[0]));
    assert_eq!(
        r#"{"text":"the docs","href":"https://example.com"}"#,
        json(&runs[2])
    );
    assert_eq!(r#"{"text":"loadTiles","c":true}"#, json(&runs[4]));
}

#[test]
fn only_web_and_mail_links_can_be_opened() {
    let runs = runs("[run me](javascript:alert(1)) and [mail](mailto:sam@example.com)");
    assert!(
        !runs
            .iter()
            .any(|run| field(run, "href").as_str() == Some("javascript:alert(1)"))
    );
    assert_eq!(
        "mailto:sam@example.com",
        field(runs.last().unwrap(), "href").text()
    );
}

#[test]
fn the_turn_line_keeps_when_the_turn_ended() {
    assert_eq!(
        r#"{"t":"turn","at":2000,"text":"Cogitated for 12s"}"#,
        json(claude_items(&entries()).last().unwrap())
    );
}

#[test]
fn what_a_session_runs_reaches_the_page_ready_to_show() {
    let claude = AgentRuns {
        mode: Some("plan".into()),
        model: Some("Opus 5.5".into()),
        alias: Some("opus".into()),
        effort: None,
        plan: false,
        ultracode: true,
    };
    assert_eq!(
        concat!(
            r#"{"mode":"plan","model":"Opus 5.5","alias":"opus","effort":null,"#,
            r#""plan":false,"ultracode":true}"#,
        ),
        session_runs(AgentKind::Claude, &claude).to_string()
    );
}

/// The block under the conversation: what a row doesn't say is null, and a
/// workflow says how it stands and how far it has got.
#[test]
fn background_work_reaches_the_page_row_by_row() {
    let agent = |name: &str, activity: &str, stats: &str| ClaudeScreensBackgroundAgent {
        name: name.into(),
        activity: activity.into(),
        stats: stats.into(),
    };
    let workflow = |name: &str, state: ClaudeScreensWorkflowState, percent: i32, stats: &str| {
        ClaudeScreensBackgroundWorkflow {
            name: name.into(),
            state,
            percent,
            stats: stats.into(),
        }
    };
    let claude = AgentConversationBackground::Claude {
        agents: vec![
            agent("general-purpose", "Count the beans", "6s · ↓ 31.2k tokens"),
            agent("Explore", "", ""),
        ],
        more_agents: 5,
        workflows: vec![
            workflow(
                "plant-the-garden",
                ClaudeScreensWorkflowState::Running,
                85,
                "8/9 · 49m06s · ↓ 2.2m tokens",
            ),
            workflow(
                "water-it",
                ClaudeScreensWorkflowState::Completed,
                100,
                "4/4",
            ),
            workflow("weed-it", ClaudeScreensWorkflowState::Failed, 40, ""),
        ],
        shells: 1,
        titles: vec!["Sleep a while".into()],
    };
    let sent = background_payload(&claude);
    assert_eq!(
        concat!(
            r#"[{"name":"general-purpose","activity":"Count the beans","stats":"6s · ↓ 31.2k tokens"},"#,
            r#"{"name":"Explore","activity":null,"stats":null}]"#,
        ),
        json(&field(&sent, "agents"))
    );
    assert_eq!("5", json(&field(&sent, "moreAgents")));
    assert_eq!(
        concat!(
            r#"[{"name":"plant-the-garden","state":"running","percent":85,"#,
            r#""stats":"8/9 · 49m06s · ↓ 2.2m tokens"},"#,
            r#"{"name":"water-it","state":"completed","percent":100,"stats":"4/4"},"#,
            r#"{"name":"weed-it","state":"failed","percent":40,"stats":null}]"#,
        ),
        json(&field(&sent, "workflows"))
    );
    assert_eq!("1", json(&field(&sent, "shells")));
    assert_eq!(r#"["Sleep a while"]"#, json(&field(&sent, "titles")));

    let codex = AgentConversationBackground::Codex {
        shells: 2,
        commands: None,
    };
    assert_eq!(
        r#"{"shells":2,"commands":null}"#,
        json(&background_payload(&codex))
    );
}

#[test]
fn grok_and_the_antigravity_cli_say_which_switches_they_save() {
    let saves = |kind: AgentKind, mode: Option<&str>| {
        let runs = AgentRuns {
            mode: mode.map(str::to_string),
            ..AgentRuns::default()
        };
        session_runs(kind, &runs).get("saves").cloned().unwrap()
    };
    let grok = Some("~/.grok/config.toml");
    let at_bypass = saves(AgentKind::Grok, Some("bypassPermissions"));
    let modes = field(&at_bypass, "modes");
    // Where it is now saves nothing; on the way to Plan it stops at Manual,
    // which it saves.
    assert!(field(&modes, "bypassPermissions").is_null());
    assert_eq!(grok, field(&modes, "plan").as_str());
    assert_eq!(grok, field(&at_bypass, "picker").as_str());
    // Before its screen was read, any switch may save.
    let unknown = saves(AgentKind::Grok, None);
    assert_eq!(grok, field(&field(&unknown, "modes"), "plan").as_str());

    // The Antigravity CLI saves its model, never its mode.
    let agy = saves(AgentKind::Agy, Some("auto"));
    let modes = field(&agy, "modes");
    assert!(modes.as_object().unwrap().values().all(Json::is_null));
    assert_eq!(
        Some("~/.gemini/antigravity-cli/settings.json"),
        field(&agy, "picker").as_str()
    );
}

#[test]
fn rows_after_the_first_change_are_sent_again() {
    let rows = |rows: &[&str]| rows.iter().map(|row| row.to_string()).collect::<Vec<_>>();
    assert_eq!(
        2,
        first_change(&rows(&["a", "b", "c"]), &rows(&["a", "b", "c2", "d"]))
    );
    assert_eq!(
        3,
        first_change(&rows(&["a", "b", "c"]), &rows(&["a", "b", "c", "d"]))
    );
    assert_eq!(0, first_change(&rows(&[]), &rows(&["a"])));
    assert_eq!(1, first_change(&rows(&["a", "b"]), &rows(&["a"])));
}

/// Codex's commands show where they were sent, in order, even two in a row.
#[test]
fn command_outputs_go_where_they_were_sent() {
    let log = vec![
        SessionTranscriptEntry::new(Kind::User, "Plant the beans"),
        SessionTranscriptEntry::new(Kind::Assistant, "Planted."),
        SessionTranscriptEntry::new(Kind::User, "Water them"),
    ];
    let output = |after: i32, command: &str, text: &str| AgentCommandOutput {
        after,
        command: command.into(),
        text: text.into(),
    };
    let outputs = [
        output(2, "/status", "Model: lantern-2"),
        output(2, "/ps", "Background terminals"),
        output(9, "/pwd", "~/garden"),
    ];
    let shown = AgentConversation::with_command_outputs(&log, &outputs);
    let texts: Vec<&str> = shown.iter().map(|entry| entry.text.as_str()).collect();
    assert_eq!(
        [
            "Plant the beans",
            "Planted.",
            "/status",
            "Model: lantern-2",
            "/ps",
            "Background terminals",
            "Water them",
            "/pwd",
            "~/garden"
        ],
        texts.as_slice()
    );
    assert_eq!(Kind::User, shown[2].kind);
    assert_eq!(Kind::Note, shown[3].kind);
    assert_eq!(
        [
            "user",
            "assistant",
            "user",
            "note",
            "user",
            "note",
            "user",
            "user",
            "note"
        ],
        kinds(&claude_items(&shown)).as_slice()
    );
    assert_eq!(log, AgentConversation::with_command_outputs(&log, &[]));
}

/// Claude Code's dialog goes to the page sorted, as the apps draw it: each
/// part with its type, a diff's lines with their change, and each choice by
/// the place the keys call picks it with.
#[test]
fn a_dialog_goes_to_the_page_sorted_for_its_native_card() {
    let mut marked = AgentDialogLayoutChoice::new(Some("1"), "Yes", 0);
    marked.marked = true;
    let mut accept = AgentDialogLayoutChoice::new(Some("2"), "Yes, allow all edits", 1);
    accept.hint = Some("shift+tab".into());
    let mut chat = AgentDialogLayoutChoice::new(None, "Chat about this", 2);
    chat.set_apart = true;
    chat.checked = Some(false);
    let layout = AgentDialogLayout {
        parts: vec![
            AgentDialogLayoutPart::Title {
                text: "Edit file".into(),
                note: Some("notes.md".into()),
            },
            AgentDialogLayoutPart::Code {
                lines: vec![
                    AgentDialogLayoutCodeLine::Plain {
                        text: "1 # Notes".into(),
                    },
                    AgentDialogLayoutCodeLine::Removed {
                        text: "2 - old".into(),
                    },
                    AgentDialogLayoutCodeLine::Added {
                        text: "2 + new".into(),
                    },
                ],
            },
            AgentDialogLayoutPart::Question {
                text: "Do you want to make this edit?".into(),
            },
        ],
        choices: vec![marked, accept, chat],
        footer: Some("Esc to cancel".into()),
    };
    assert_eq!(
        concat!(
            r#"{"parts":[{"type":"title","text":"Edit file","note":"notes.md"},"#,
            r#"{"type":"code","lines":[{"change":"plain","text":"1 # Notes"},"#,
            r#"{"change":"removed","text":"2 - old"},{"change":"added","text":"2 + new"}]},"#,
            r#"{"type":"question","text":"Do you want to make this edit?"}],"#,
            r#""choices":[{"key":"1","label":"Yes","note":null,"hint":null,"detail":null,"marked":true,"checked":null,"setApart":false,"position":0},"#,
            r#"{"key":"2","label":"Yes, allow all edits","note":null,"hint":"shift+tab","detail":null,"marked":false,"checked":null,"setApart":false,"position":1},"#,
            r#"{"key":null,"label":"Chat about this","note":null,"hint":null,"detail":null,"marked":false,"checked":false,"setApart":true,"position":2}],"#,
            r#""footer":"Esc to cancel"}"#,
        ),
        json(&dialog_layout(&layout))
    );
}

#[test]
fn a_question_before_a_switch_during_a_turn_has_rows_to_pick() {
    let edge = "▔".repeat(60);
    let rule = "─".repeat(60);
    let over = |under: &str| format!("❯ Water the garden\n\n✻ Watering… (12s)\n{under}\n");
    let asked = over(&format!(
        "{edge}\n  Switch model?\n  Your next response will be slower and use more tokens\n\n  \
         ❯ 1. Yes, switch to Sonnet 5.6\n    2. No, go back\n\n  enter to confirm · esc to cancel"
    ));
    // Herdr says it works, so its screen alone tells.
    let layout = unseen_dialog(AgentKind::Claude, &asked).unwrap();
    let keys: Vec<Vec<String>> = layout.choices.iter().map(|it| layout.keys(it)).collect();
    assert_eq!(vec![vec!["1"], vec!["2"]], keys);
    // Its box, and another agent's screen.
    let box_alone = over(&format!("{rule}\n❯ \n{rule}\n  ⏵⏵ auto mode on"));
    assert_eq!(None, unseen_dialog(AgentKind::Claude, &box_alone));
    assert_eq!(None, unseen_dialog(AgentKind::Codex, &asked));
}
