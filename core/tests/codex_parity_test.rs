//! What Claude Code had fixed, checked on Codex CLI 0.169 (its input box
//! before a message, its pickers Herdr reads as idle, its background
//! terminals, `/new`, idle tabs, and compactions and plans in the log).
//! Screens as `herdr agent read` printed them on 2026-11-15 (a lab session,
//! not anyone's own).

use indexmap::{IndexMap, IndexSet};
use muxview_core::*;

const ESC: &str = "\u{1B}";

fn band() -> String {
    format!("{ESC}[0m{ESC}[48;2;30;30;30m")
}

fn footer() -> String {
    format!(
        "  {ESC}[0m{ESC}[38;2;246;226;183mGPT-6-Luna max{ESC}[0m{ESC}[38;2;117;117;117m · {ESC}[0m{ESC}[38;2;171;223;167m~"
    ) + &format!("{ESC}[0m{ESC}[38;2;117;117;117m · {ESC}[0m{ESC}[38;2;235;160;172mStart{ESC}[0m\r")
}

fn shortcuts() -> String {
    format!(
        "  {ESC}[0m{ESC}[1m{ESC}[38;2;138;138;138m←{ESC}[0m{ESC}[38;2;117;117;117m for agents · "
    ) + &format!(
        "{ESC}[0m{ESC}[1m{ESC}[38;2;138;138;138m?{ESC}[0m{ESC}[38;2;117;117;117m for shortcuts{ESC}[0m"
    )
}

fn hint() -> String {
    format!("{ESC}[0m{ESC}[2m{ESC}[48;2;30;30;30mAsk Codex to do anything")
}

/// Codex's screen with `input` as its input box lines, read with
/// `--format ansi`.
fn screen(input: &[&str], above: &[&str]) -> String {
    let prompt = format!(
        "{ESC}[0m{ESC}[1m{ESC}[38;2;238;172;76m{ESC}[48;2;30;30;30m›{ESC}[0m{} ",
        band()
    );
    let mut lines: Vec<String> = vec![
        "• resumed\r".to_string(),
        "\r".to_string(),
        "  Worked for 2s • 10:49 AM\r".to_string(),
        "\r".to_string(),
    ];
    lines.extend(above.iter().map(|line| line.to_string()));
    lines.push(band() + &" ".repeat(40) + &format!("{ESC}[0m\r"));
    lines.push(prompt + input[0] + &format!("{ESC}[0m\r"));
    lines.extend(
        input[1..]
            .iter()
            .map(|it| format!("{}  {it}{ESC}[0m\r", band())),
    );
    lines.extend([
        band() + &" ".repeat(40) + &format!("{ESC}[0m\r"),
        footer(),
        shortcuts(),
    ]);
    lines.join("\n")
}

fn trim_indent(text: &str) -> String {
    let lines = text::lines(text);
    let indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.chars().take_while(|&c| c.is_whitespace()).count())
        .min()
        .unwrap_or(0);
    let last = lines.len() - 1;
    lines
        .iter()
        .enumerate()
        .filter(|&(index, line)| !((index == 0 || index == last) && line.trim().is_empty()))
        .map(|(_, line)| line.get(indent..).unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn set(items: &[&str]) -> IndexSet<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[test]
fn empty_box_shows_its_hint() {
    let hint = hint();
    assert!(
        CodexScreens::input_box(&screen(&[&hint], &[]))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        Some(true),
        CodexScreens::input_is_empty(&screen(&[&hint], &[]))
    );
}

/// Codex 0.173 wraps a long thread name onto a line under the footer; the
/// footer is no part of the box above it.
#[test]
fn a_wrapped_thread_name_stays_out_of_the_box() {
    let hint = hint();
    let rest = format!("\n  {ESC}[0m{ESC}[38;2;235;160;172mstatus line{ESC}[0m\r");
    let empty = screen(&[&hint], &[]).replace(&footer(), &(footer() + &rest));
    assert_eq!(Some(true), CodexScreens::input_is_empty(&empty));
    let typed = screen(&["words typed at the desk"], &[]).replace(&footer(), &(footer() + &rest));
    assert_eq!(
        "words typed at the desk",
        CodexScreens::input_box(&typed).unwrap().text
    );
}

#[test]
fn text_left_in_the_box_over_several_lines() {
    let screen = screen(
        &[
            "leftover words here",
            "second line",
            "third line that wraps",
            "around the edge",
        ],
        &[],
    );
    let input = CodexScreens::input_box(&screen).unwrap();
    assert_eq!(
        "leftover words here\nsecond line\nthird line that wraps\naround the edge",
        input.text
    );
    assert_eq!(4, input.lines);
    let mut keys = strings(&["ctrl+e"]);
    for _ in 0..4 {
        keys.extend(strings(&["ctrl+u", "backspace"]));
    }
    keys.push("ctrl+u".to_string());
    assert_eq!(keys, input.clearing_keys());
    assert_eq!(Some(false), CodexScreens::input_is_empty(&screen));
    assert_eq!(
        Some("GPT-6-Luna".to_string()),
        CodexScreens::footer(&ClaudeInputBox::plain_text(&screen)).map(|footer| footer.model)
    );
}

#[test]
fn a_paste_shows_as_a_stand_in() {
    let input =
        CodexScreens::input_box(&screen(&["Fix this: [Pasted Content 1520 chars]"], &[])).unwrap();
    assert!(input.has_stand_ins());
    assert!(input.shows(&("Fix this: ".to_string() + &"x".repeat(1520))));
}

#[test]
fn a_message_above_is_not_the_box() {
    let hint = hint();
    let screen = screen(&[&hint], &["› Reply with only the word started.\r", "\r"]);
    assert_eq!(
        Some(true),
        CodexScreens::input_box(&screen).map(|input| input.is_empty())
    );
}

#[test]
fn background_terminals_over_the_box() {
    let hint = hint();
    let screen = ClaudeInputBox::plain_text(&screen(
        &[&hint],
        &[
            "  1 background terminal running · /ps to view · /stop to close\r",
            "\r",
            "\r",
        ],
    ));
    assert_eq!(Some(1), CodexScreens::background_terminals(&screen));
    assert_eq!(
        Some(3),
        CodexScreens::background_terminals(&screen.replace(
            "1 background terminal running",
            "3 background terminals running"
        ))
    );
    assert_eq!(
        Some(0),
        CodexScreens::background_terminals(&ClaudeInputBox::plain_text(&self::screen(
            &[&hint],
            &[]
        )))
    );
    assert_eq!(
        None,
        CodexScreens::background_terminals(&plan_picker()),
        "no box under a picker"
    );
}

/// After a plan Codex asks this with Herdr calling it idle; a digit answers it.
fn plan_picker() -> String {
    trim_indent(
        r#"
          ## Assumptions

          • Use the filename hello.sh.


          Worked for 26s • 11:02 AM


          Implement this plan?


        › 1. Yes, implement this plan          Switch to Default and start coding
          2. Yes, clear context and implement  Start a fresh thread (current context: 2% used)
          3. No, stay in Plan mode             Continue planning with the model

          enter select · esc back
    "#,
    )
}

/// Its question tool; Herdr reads this one as blocked.
fn question() -> String {
    trim_indent(
        r#"
        › I want a tiny plan for a hello-world script. Before planning, ask me exactly one multiple-choice question with your
          question tool: should it be Python or Bash?



          Question 1/1 (1 unanswered)
          Should the hello-world script be Python or Bash?

          › 1. Python             Use a Python script that prints Hello, world!.
            2. Bash               Use a Bash script that prints Hello, world!.
            3. None of the above  Optionally, add details in notes (tab)

          tab to add notes | enter to submit answer | esc to interrupt
    "#,
    )
}

#[test]
fn a_picker_after_a_plan_is_a_question() {
    let plan_picker = plan_picker();
    let dialog = CodexScreens::dialog(&plan_picker).unwrap();
    assert!(dialog.starts_with("  Implement this plan?"));
    assert!(dialog.ends_with("enter select · esc back"));
    assert!(
        !dialog.contains("hello.sh"),
        "the plan stays in the conversation"
    );
    assert_eq!(
        strings(&["1", "2", "3"]),
        AgentScreenText::choice_keys(&dialog)
    );
    assert!(CodexNewSession::starts_fresh(&dialog, "2"));
    assert!(!CodexNewSession::starts_fresh(&dialog, "1"));
    assert!(!CodexNewSession::starts_fresh(&dialog, "3"));
    let look = CodexScreens::look(&plan_picker);
    assert!(look.dialog.is_some());
    assert_eq!(None, look.footer);
    assert_eq!(None, look.background);
}

/// Codex 0.173's folder trust question, as `herdr agent read` printed it.
fn trust_folder() -> String {
    "\n".to_string()
        + &trim_indent(
            r#"
          Folder access
          /home/dev/code/probe

          Trust this folder? Codex can read, edit, and run files here, subject to your permission settings. Folder settings
          can run code automatically, even without a model request. Continue only if you trust these files. Your trust
          decision will be saved.

        › 1. Trust and continue
          2. Back to Agent Command Center

          enter continue · esc back
    "#,
        )
}

/// Codex 0.173 asks this after `/new` in a Git folder, before the new
/// conversation starts; its digits work.
fn new_worktree() -> String {
    trim_indent(
        r#"
        › Reply with only the word switched.

        • switched

          Worked for 4s • 4:49 PM


          Where should the new conversation run?


        › 1. Use current Git worktree  Keep using the current working directory
          2. Create new Git worktree   Create a separate checkout of this repository in another directory

          enter select · esc back
    "#,
    )
}

#[test]
fn the_worktree_question_after_new_takes_digits() {
    let new_worktree = new_worktree();
    let dialog = CodexScreens::dialog(&new_worktree).unwrap();
    assert!(
        dialog.starts_with("  Where should the new conversation run?"),
        "{dialog}"
    );
    assert!(
        !dialog.contains("switched"),
        "the conversation stays out of the card"
    );
    assert_eq!(strings(&["1", "2"]), AgentScreenText::choice_keys(&dialog));
    assert!(!CodexScreens::picks_with_arrows(&dialog));
    assert_eq!(
        strings(&["1"]),
        AgentScreens::keys_pressed("1", AgentKind::Codex, &dialog)
    );
    assert_eq!(
        None,
        CodexScreens::footer(&new_worktree),
        "no box while it asks"
    );
}

#[test]
fn the_folder_trust_question_is_answered_with_the_arrows() {
    let dialog = AgentScreens::dialog(AgentKind::Codex, &trust_folder());
    assert!(dialog.contains("Trust this folder?"), "{dialog}");
    assert_eq!(
        strings(&["1", "2", "esc", "enter"]),
        AgentScreens::dialog_keys(AgentKind::Codex, &dialog)
            .into_iter()
            .map(|key| key.1)
            .collect::<Vec<_>>()
    );
    // A digit does nothing there: the arrows move to the choice, Enter picks
    // it.
    assert!(CodexScreens::picks_with_arrows(&dialog));
    assert_eq!(
        strings(&["enter"]),
        AgentScreens::keys_pressed("1", AgentKind::Codex, &dialog)
    );
    assert_eq!(
        strings(&["down", "enter"]),
        AgentScreens::keys_pressed("2", AgentKind::Codex, &dialog)
    );
    let moved = dialog
        .replace("› 1. Trust", "  1. Trust")
        .replace("  2. Back", "› 2. Back");
    assert_eq!(Some(2), AgentScreenText::marked_choice(&moved));
    assert_eq!(
        strings(&["up", "enter"]),
        AgentScreens::keys_pressed("1", AgentKind::Codex, &moved)
    );
    assert_eq!(
        strings(&["esc"]),
        AgentScreens::keys_pressed("esc", AgentKind::Codex, &dialog)
    );
    assert_eq!(
        strings(&["1"]),
        AgentScreens::keys_pressed("1", AgentKind::Claude, &dialog)
    );
    // The plan picker, approvals and questions take their digits as before.
    let plan = CodexScreens::dialog(&plan_picker()).unwrap();
    assert!(!CodexScreens::picks_with_arrows(&plan));
    assert_eq!(
        strings(&["2"]),
        AgentScreens::keys_pressed("2", AgentKind::Codex, &plan)
    );
    assert_eq!(
        strings(&["1"]),
        AgentScreens::keys_pressed(
            "1",
            AgentKind::Codex,
            &CodexScreens::dialog(&question()).unwrap()
        )
    );
}

#[test]
fn the_question_tool_starts_at_its_question() {
    let dialog = CodexScreens::dialog(&question()).unwrap();
    assert!(dialog.starts_with(
        "  Question 1/1 (1 unanswered)\n  Should the hello-world script be Python or Bash?"
    ));
    assert!(
        !dialog.contains("I want a tiny plan"),
        "the person's own message is not part of it"
    );
    assert_eq!(
        strings(&["1", "2", "3"]),
        AgentScreenText::choice_keys(&dialog)
    );
}

#[test]
fn the_box_is_no_question() {
    let hint = hint();
    let screen = ClaudeInputBox::plain_text(&screen(&[&hint], &["› 1. not a picker\r"]));
    assert_eq!(None, CodexScreens::dialog(&screen));
    let look = CodexScreens::look(&screen);
    assert_eq!(None, look.dialog);
    assert_eq!(Some(0), look.background);
    assert_eq!(
        Some("max".to_string()),
        look.footer.and_then(|footer| footer.effort)
    );
}

fn agent(pane_id: &str, name: &str, kind: &str, session_id: &str) -> HerdrAgent {
    let mut agent = HerdrAgent::new(pane_id);
    agent.name = Some(name.to_string());
    agent.agent = Some(kind.to_string());
    agent.status = HerdrAgentStatus::Idle;
    agent.session_id = Some(session_id.to_string());
    agent.session = Some("default".to_string());
    agent
}

#[test]
fn a_waiting_codex_shows_as_waiting() {
    let agent = agent("w1:p1", "xf-1", "codex", "s");
    assert_eq!(
        HerdrAgentStatus::Blocked,
        agent.with_status(HerdrAgentStatus::Blocked).status
    );
    assert_eq!(
        Some("s".to_string()),
        agent.with_status(HerdrAgentStatus::Blocked).session_id
    );
    assert_eq!(None, agent.without_session().session_id);
    assert_eq!(agent.id(), agent.without_session().id());
}

#[test]
fn commands_that_start_a_new_conversation() {
    assert!(CodexNewSession::starts("/new"));
    assert!(CodexNewSession::starts("  /clear "));
    assert!(CodexNewSession::starts("/fork"));
    assert!(!CodexNewSession::starts("/newer"));
    assert!(!CodexNewSession::starts("please /new"));
    assert!(!CodexNewSession::starts("/compact"));
}

#[test]
fn a_thread_id_carries_its_start_time() {
    // session_meta said 2026-11-15T02:59:06.155Z for this thread.
    let start = CodexNewSession::start_time("01a1dd24-e91e-7f12-ae40-37f91de268ee").unwrap();
    assert!((start - 1_794_711_546.142).abs() <= 0.5, "{start}");
    assert_eq!(
        None,
        CodexNewSession::start_time("7a1c2e90-3b4d-4c5e-8f90-0123456789ab"),
        "a v4 id has no time"
    );
}

#[test]
fn the_new_log_is_a_thread_begun_since_the_new() {
    let output = trim_indent(
        r#"
            xf-now 1794711600
            ==> sessions/2026/11/15/rollout-2026-11-15T10-44-15-01a1dd17-52ad-7150-b511-81d6287dc57f.jsonl <==
            "cwd":"/Users/Shared/codexlab"
            ==> sessions/2026/11/15/rollout-2026-11-15T10-59-06-01a1dd24-e91e-7f12-ae40-37f91de268ee.jsonl <==
            "cwd":"/Users/Shared/codexlab"
            ==> sessions/2026/11/15/rollout-2026-11-15T09-34-16-01a1dcd7-3e33-7e01-885c-0d685d605302.jsonl <==
            "cwd":"/Users/Shared/codexlab"
            xf-done
        "#,
    );
    let index = AgentSessionScan::parse_codex_index(&output).unwrap();
    assert_eq!(Some(1_794_711_600.0), AgentSessionScan::server_now(&output));
    let new = "01a1dd24-e91e-7f12-ae40-37f91de268ee";
    let old = "01a1dd17-52ad-7150-b511-81d6287dc57f";
    assert_eq!(
        Some(new.to_string()),
        AgentSessionScan::new_codex_session(
            &index,
            "/Users/Shared/codexlab",
            &set(&[old]),
            Some(1_794_711_540.0)
        )
    );
    assert_eq!(
        None,
        AgentSessionScan::new_codex_session(
            &index,
            "/Users/Shared/codexlab",
            &set(&[old, new]),
            Some(1_794_711_540.0)
        ),
        "the 09:34 thread began before the /new"
    );
    assert_eq!(
        Some("01a1dcd7-3e33-7e01-885c-0d685d605302".to_string()),
        AgentSessionScan::new_codex_session(
            &index,
            "/Users/Shared/codexlab",
            &set(&[old, new]),
            None
        )
    );
    let home = AgentHome {
        kind: AgentKind::Codex,
        path: "/h/.codex".to_string(),
        binary_installed: true,
    };
    assert!(AgentSessionScan::codex_recent_command(&home, 3).contains("xf-now"));
}

#[test]
fn a_message_is_looked_for_in_the_other_logs() {
    assert_eq!(
        Some("Reply with only the word phone.".to_string()),
        CodexNewSession::needle("Reply with only the word phone.\nsecond line")
    );
    assert_eq!(
        None,
        CodexNewSession::needle("Rename \"a\" to b and more words"),
        "cut at a quote, too short"
    );
    assert_eq!(
        Some("Fix the build in apps/web".to_string()),
        CodexNewSession::needle("Fix the build in apps/web \"now\"")
    );
    assert_eq!(
        None,
        CodexNewSession::needle("ok"),
        "too short to tell apart"
    );
    let home = AgentHome {
        kind: AgentKind::Codex,
        path: "/h/.codex".to_string(),
        binary_installed: true,
    };
    let command = CodexNewSession::holding_command(&home, "it's here", 10);
    assert!(
        command.contains("grep -F -- ") && command.contains("s here"),
        "{command}"
    );
    assert!(command.contains("-mmin -10"));
    assert!(command.contains("xf-now"));
}

#[test]
fn the_log_that_took_the_message_now() {
    let output = trim_indent(
        r#"
            xf-now 1794715740
            ==> sessions/2026/11/15/rollout-2026-11-15T11-52-16-01a1dd55-960c-7792-aec6-391cb99f3bc3.jsonl <==
            "timestamp":"2026-11-15T04:03:31.000Z"
            "cwd":"/Users/Shared/codexlab"
            ==> sessions/2026/11/15/rollout-2026-11-15T12-08-17-01a1dd64-42d8-78b0-81bb-aeaf69d5c667.jsonl <==
            "timestamp":"2026-11-15T04:08:47.000Z"
            "cwd":"/Users/Shared/codexlab"
            ==> sessions/2026/11/15/rollout-2026-11-15T12-08-30-01a1dd64-5555-7555-8555-555555555555.jsonl <==
            "timestamp":"2026-11-15T04:08:50.000Z"
            "cwd":"/Users/Shared/elsewhere"
            xf-done
        "#,
    );
    assert_eq!(
        Some("01a1dd64-42d8-78b0-81bb-aeaf69d5c667".to_string()),
        CodexNewSession::parse_holding(&output, "/Users/Shared/codexlab", &IndexSet::new(), 15.0)
    );
    assert_eq!(
        None,
        CodexNewSession::parse_holding(
            &output,
            "/Users/Shared/codexlab",
            &set(&["01a1dd64-42d8-78b0-81bb-aeaf69d5c667"]),
            15.0
        ),
        "the 04:03 match is older than the message"
    );
    assert_eq!(
        None,
        CodexNewSession::parse_holding("xf-done\n", "/x", &IndexSet::new(), 5.0),
        "no server time"
    );
}

fn codex_home() -> AgentHome {
    AgentHome {
        kind: AgentKind::Codex,
        path: "/home/me/.codex".to_string(),
        binary_installed: true,
    }
}

const NOW: i64 = 1_800_000_000;

#[test]
fn codex_tabs_are_looked_at_from_the_codex_home() {
    let codex = agent("w1:p1", "xf-1", "codex", "c");
    let claude = agent("w1:p2", "xf-2", "claude", "d");
    let both = [codex.clone(), claude.clone()];
    assert_eq!(
        vec![codex.clone()],
        AgentIdleTabs::candidates(&both, &IndexSet::new(), AgentKind::Codex)
    );
    assert_eq!(
        vec![claude],
        AgentIdleTabs::candidates(&both, &IndexSet::new(), AgentKind::Claude)
    );
    assert!(AgentIdleTabs::moved(&[codex], &IndexMap::new(), &IndexSet::new()).is_empty());
}

#[test]
fn codex_logs_and_the_conversations_after_them() {
    let command = AgentIdleTabs::log_command(
        &codex_home(),
        &strings(&["01A1DD17-52ad-7150-b511-81d6287dc57f", "../x"]),
        true,
    );
    assert!(
        command.contains("sessions/*/*/*/rollout-*-01a1dd17-52ad-7150-b511-81d6287dc57f.jsonl")
    );
    assert!(!command.contains("../x"));
    assert!(
        !command.contains("input_tokens"),
        "no token counts for Codex"
    );

    let output = trim_indent(
        r#"
            xf-log 01a1dd17-52ad-7150-b511-81d6287dc57f 1794710655 1794711502
            xf-sib rollout-2026-11-15T10-59-06-01a1dd24-e91e-7f12-ae40-37f91de268ee.jsonl 1794711557 1794711654
            xf-done
        "#,
    );
    let logs = AgentIdleTabs::parse_logs(&output, AgentKind::Codex).unwrap();
    let log = &logs["01a1dd17-52ad-7150-b511-81d6287dc57f"];
    assert_eq!(AgentKind::Codex, log.kind);
    assert_eq!(
        strings(&["01a1dd24-e91e-7f12-ae40-37f91de268ee"]),
        log.cleared
            .iter()
            .map(|file| file.id.clone())
            .collect::<Vec<_>>()
    );
    // A /new at the desk: the pane goes on in the new log, which keeps the tab.
    assert_eq!(
        "01a1dd24-e91e-7f12-ae40-37f91de268ee",
        AgentIdleTabs::current(log, &IndexSet::new(), false).id
    );
    assert!(!AgentIdleTabs::is_idle(
        log,
        &IndexSet::new(),
        1_794_711_654 + 1_800
    ));
    assert!(AgentIdleTabs::is_idle(
        log,
        &IndexSet::new(),
        1_794_711_654 + 3_700
    ));
    assert_eq!(
        "01a1dd17-52ad-7150-b511-81d6287dc57f",
        AgentIdleTabs::current(log, &set(&["01a1dd24-e91e-7f12-ae40-37f91de268ee"]), false).id,
        "another agent runs it"
    );
    let before = AgentIdleTabsLog {
        file: log.file.clone(),
        cleared: vec![AgentIdleTabsLogFile {
            id: "e".to_string(),
            born: Some(log.file.modified - 600),
            modified: NOW,
            context_tokens: None,
            parent: None,
            left: false,
        }],
        kind: AgentKind::Codex,
    };
    assert_eq!(
        log.file.id,
        AgentIdleTabs::current(&before, &IndexSet::new(), false).id
    );
}

#[test]
fn an_idle_codex_tab_closes_only_with_an_empty_box_and_nothing_running() {
    let hint = hint();
    let agent = agent("w1:p1", "xf-1", "codex", "c");
    let log_from = |modified: i64| AgentIdleTabsLog {
        kind: AgentKind::Codex,
        ..AgentIdleTabsLog::new(AgentIdleTabsLogFile::new("c", modified, None))
    };
    let hour_ago = log_from(NOW - 3_700);
    let closes = |screen: &str, log: &AgentIdleTabsLog| {
        let logs: IndexMap<String, AgentIdleTabsLog> =
            [("c".to_string(), log.clone())].into_iter().collect();
        let screens: IndexMap<String, String> =
            [(agent.id(), screen.to_string())].into_iter().collect();
        !AgentIdleTabs::closable(
            std::slice::from_ref(&agent),
            &logs,
            &screens,
            &IndexSet::new(),
            NOW,
        )
        .is_empty()
    };
    assert!(closes(&screen(&[&hint], &[]), &hour_ago));
    assert!(
        !closes(&screen(&["half a message"], &[]), &hour_ago),
        "a draft keeps it"
    );
    assert!(!closes(
        &screen(
            &[&hint],
            &["  1 background terminal running · /ps to view · /stop to close\r"]
        ),
        &hour_ago
    ));
    assert!(!closes(&plan_picker(), &hour_ago), "a picker keeps it");
    assert!(!closes(&screen(&[&hint], &[]), &log_from(NOW - 1_800)));
}

#[test]
fn compactions_in_the_log() {
    let log = [
        r#"{"timestamp":"2026-11-15T02:59:52.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t1"}}"#,
        r#"{"timestamp":"2026-11-15T02:59:52.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Start sleep 150"}]}}"#,
        r#"{"timestamp":"2026-11-15T02:59:55.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"started"}]}}"#,
        r#"{"timestamp":"2026-11-15T03:00:48.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t2"}}"#,
        r#"{"timestamp":"2026-11-15T03:00:54.000Z","type":"compacted","payload":{"message":"","replacement_history":[{"type":"message","role":"user","content":[{"type":"input_text","text":"Start sleep 150"}]},{"type":"compaction"}]}}"#,
        r#"{"timestamp":"2026-11-15T03:01:00.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t3"}}"#,
        r#"{"timestamp":"2026-11-15T03:01:00.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Go on"}]}}"#,
        r#"{"timestamp":"2026-11-15T03:05:00.000Z","type":"compacted","payload":{"message":"Summary of the work so far."}}"#,
        r#"{"timestamp":"2026-11-15T03:05:09.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"<proposed_plan>\n# Tiny Bash Hello World Script\n\n## Summary\nCreate `hello.sh`.\n</proposed_plan>"}]}}"#,
    ]
    .join("\n");
    let kind = SessionTranscriptEntryKind::Compacted { automatic: false };
    assert_eq!(
        vec![
            SessionTranscriptEntry::new(SessionTranscriptEntryKind::User, "Start sleep 150"),
            SessionTranscriptEntry::new(SessionTranscriptEntryKind::Assistant, "started"),
            SessionTranscriptEntry::new(kind, ""),
            SessionTranscriptEntry::new(SessionTranscriptEntryKind::User, "Go on"),
            SessionTranscriptEntry::new(
                SessionTranscriptEntryKind::Compacted { automatic: true },
                "Summary of the work so far."
            ),
            SessionTranscriptEntry::new(
                SessionTranscriptEntryKind::Assistant,
                "# Tiny Bash Hello World Script\n\n## Summary\nCreate `hello.sh`."
            ),
        ],
        SessionTranscript::parse(&log).unwrap().entries
    );
}

/// Codex 0.179 draws its box between two rules in place of the shaded band.
#[test]
fn the_box_between_two_rules() {
    let rule = format!("{ESC}[0m{ESC}[38;2;128;128;128m{}{ESC}[0m", "─".repeat(60));
    let screen = |input: &str| {
        [
            "• Planted.",
            "",
            "  Worked for 2s • 10:49 AM",
            "",
            &rule,
            &format!("{ESC}[0m{ESC}[1m›{ESC}[0m {input}"),
            &rule,
            &footer(),
            &shortcuts(),
        ]
        .join("\n")
    };
    let empty = screen(&format!("{ESC}[0m{ESC}[2mAsk Codex to do anything{ESC}[0m"));
    assert_eq!(Some(true), CodexScreens::input_is_empty(&empty));
    let typed = CodexScreens::input_box(&screen("Water the peas")).expect("a box");
    assert_eq!("Water the peas", typed.text);
    let plain = ClaudeInputBox::plain_text(&empty);
    let footer = CodexScreens::footer(&plain).expect("a footer");
    assert_eq!("GPT-6-Luna", footer.model);
    assert_eq!(Some("max".to_string()), footer.effort);
    assert_eq!(
        Some("  Worked for 2s • 10:49 AM".to_string()),
        CodexScreens::conversation(&plain).and_then(|lines| lines.last().cloned())
    );
}
