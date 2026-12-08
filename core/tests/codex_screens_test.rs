//! Port of CodexScreensTest.kt, itself a port of
//! `apple/Tests/MuxviewCoreTests/CodexScreensTests.swift`: Codex CLI 0.169's
//! screens, as `herdr agent read --source visible` printed them on
//! 2026-11-15 (a lab session, not anyone's own).

use indexmap::IndexMap;
use muxview_core::*;

/// Kotlin's `trimIndent()`: the common indent of the lines that are not
/// blank comes off every line, and a blank first or last line goes.
fn trim_indent(text: &str) -> String {
    let lines = kt::lines(text);
    let indent = lines
        .iter()
        .filter(|line| kt::is_not_blank(line))
        .map(|line| line.chars().take_while(|&c| kt::is_whitespace(c)).count())
        .min()
        .unwrap_or(0);
    let last = lines.len() - 1;
    lines
        .iter()
        .enumerate()
        .filter(|&(index, line)| !((index == 0 || index == last) && kt::is_blank(line)))
        .map(|(_, line)| kt::drop(line, indent))
        .collect::<Vec<_>>()
        .join("\n")
}

fn idle() -> String {
    trim_indent(
        r#"
        › Ask Codex to do anything

          GPT-6-Luna default · ~ · Check example.com status
          ← for agents · ? for shortcuts
    "#,
    )
}

fn plan() -> String {
    trim_indent(
        r#"
        › Ask Codex to do anything

          GPT-6-Luna medium · ~ · Check example.com status
          ← for agents · ? for shortcuts                                                             Plan mode (⇧tab to cycle)
    "#,
    )
}

fn model_list() -> String {
    trim_indent(
        r#"
          Select Model and Effort


        › 1. GPT-6-Luna (current)  Fast and affordable model for easier tasks.
          2. GPT-5.6-Terra         Older balanced model for straightforward work.
          3. GPT-5.6-Luna          Older fast and efficient model.

          enter select · esc back
    "#,
    )
}

fn reasoning() -> String {
    trim_indent(
        r#"
          Select Reasoning Level for GPT-6-Luna


          1. Low                   Fast responses with lighter reasoning
          2. Medium (default)      Balances speed and reasoning depth for everyday tasks
          3. High                  Greater reasoning depth for complex problems
        › 4. Extra high (current)  Extra high reasoning depth for complex problems
          5. More reasoning…       Max consumes usage limits faster

          enter default · s session · esc back
    "#,
    )
}

fn reasoning_on_more() -> String {
    trim_indent(
        r#"
          Select Reasoning Level for GPT-6-Luna


          1. Low                   Fast responses with lighter reasoning
          2. Medium (default)      Balances speed and reasoning depth for everyday tasks
          3. High                  Greater reasoning depth for complex problems
          4. Extra high (current)  Extra high reasoning depth for complex problems
        › 5. More reasoning…       Max consumes usage limits faster

          enter select · esc back
    "#,
    )
}

fn advanced() -> String {
    trim_indent(
        r#"
          Advanced Reasoning
          ⚠ Consumes usage limits faster


        › 1. Max  For difficult problems when quality matters more than speed · higher usage

          enter default · s session · esc back
    "#,
    )
}

fn permissions() -> String {
    trim_indent(
        r#"
          Update Model Permissions


        › 1. Ask for approval (current)  Read and edit workspace files and run commands, with approval required for internet
                                         access or edits outside the workspace
          2. Approve for me              Only ask for actions detected as potentially unsafe
          3. Full Access                 Use with caution: Codex can edit files outside this workspace and access the internet
                                         without approval
          4. Read Only                   Read workspace files, with approval required for edits or internet access

          enter select · esc back
    "#,
    )
}

fn full_access_question() -> String {
    trim_indent(
        r#"
          Worked for 4s • 6:38   Exercise caution when enabling full access. This significantly
                                 increases the risk of data loss, leaks, or unexpected behavior.
        • Model changed to gpt-

        • Model changed to gpt-› 1. Yes, continue anyway  Apply full access for this session
                                 2. Cancel                Go back without enabling full access
        • Model changed to gpt-
                                 enter select · esc back











        › Ask Codex to do anything

          GPT-6-Luna xhigh · ~ · Check example.com status
    "#,
    )
}

fn other_model() -> String {
    trim_indent(
        r#"
          Select Reasoning Level for GPT-5.6-Terra


          1. Low               Fast responses with lighter reasoning
        › 2. Medium (default)  Balances speed and reasoning depth for everyday tasks
          3. High              Greater reasoning depth for complex problems
          4. Extra high        Extra high reasoning depth for complex problems
          5. More reasoning…   Max and Ultra consume usage limits faster

          enter default · s session · esc back
    "#,
    )
}

fn footer(model: &str, effort: Option<&str>, plan: bool) -> CodexScreensFooter {
    CodexScreensFooter {
        model: model.to_string(),
        effort: effort.map(str::to_string),
        plan,
    }
}

fn labels(picker: &CodexScreensPicker) -> Vec<&str> {
    picker.rows.iter().map(|row| row.label.as_str()).collect()
}

#[test]
fn footer_names_model_effort_and_plan() {
    assert_eq!(
        Some(footer("GPT-6-Luna", None, false)),
        CodexScreens::footer(&idle()),
        "\"default\" is Codex's own effort",
    );
    assert_eq!(
        Some(footer("GPT-6-Luna", Some("medium"), true)),
        CodexScreens::footer(&plan())
    );
    let high = idle().replace("GPT-6-Luna default", "GPT-6-Luna xhigh");
    assert_eq!(
        Some("xhigh".to_string()),
        CodexScreens::footer(&high).and_then(|it| it.effort)
    );
    // No box while a picker is up.
    assert_eq!(None, CodexScreens::footer(&model_list()));
    assert_eq!(None, CodexScreens::footer(&permissions()));
}

// Codex 0.173, as `herdr agent read` printed it on 2026-12-03 (a lab
// session): a long thread name wraps onto a line under the footer, and Plan
// mode sits at the end of the shortcuts line.
fn wrapped() -> String {
    trim_indent(
        r#"
        › Ask Codex to do anything

          GPT-6-Luna max · ~/code/probe · Request curl
          status line
          ← for agents · ? for shortcuts
    "#,
    )
}

fn wrapped_plan() -> String {
    trim_indent(
        r#"
        › Ask Codex to do anything

          GPT-6-Luna medium · ~/code/probe · Request curl
          status line
          ← for agents         Plan mode (⇧tab to cycle)
    "#,
    )
}

/// For about 2.5 s after a switch Codex 0.173 shows the new effort big where
/// the footer was.
fn effort_banner() -> String {
    "\n".to_string()
        + &trim_indent(
            r#"
        › Ask Codex to do anything

                               M A X
          ← for agents · ? for shortcuts
    "#,
        )
}

#[test]
fn footer_over_a_wrapped_thread_name() {
    assert_eq!(
        Some(footer("GPT-6-Luna", Some("max"), false)),
        CodexScreens::footer(&wrapped())
    );
    assert_eq!(
        Some(footer("GPT-6-Luna", Some("medium"), true)),
        CodexScreens::footer(&wrapped_plan())
    );
    // The shortcuts line is never the footer: no footer while the banner stands.
    assert_eq!(None, CodexScreens::footer(&effort_banner()));
    // A wrapped line with a dot of its own is not the footer either.
    let dotted = wrapped().replace("  status line", "  status · line");
    assert_eq!(
        Some("max".to_string()),
        CodexScreens::footer(&dotted).and_then(|it| it.effort)
    );
    // A thread name that says "Plan mode" is not Plan mode.
    let named = wrapped().replace("  status line", "  Plan mode copy");
    assert_eq!(Some(false), CodexScreens::footer(&named).map(|it| it.plan));
}

#[test]
fn a_message_in_the_conversation_is_not_the_box() {
    // Codex shows the person's messages with the same mark as its box.
    let screen = "› What does this project do?\n\n• A shipments API.\n".to_string() + &idle();
    assert_eq!(
        Some("GPT-6-Luna".to_string()),
        CodexScreens::footer(&screen).map(|it| it.model)
    );
    // Only the bottom of the screen holds the box: a message higher up
    // with a dotted line under it is not it (a picker is up below).
    assert_eq!(
        None,
        CodexScreens::footer(
            &("› What does this project do?\n\n  Lists · books · ships\n\n".to_string()
                + &model_list())
        )
    );
}

#[test]
fn empty_box_shows_its_hint_in_dim_text() {
    let footer = "\u{1B}[0m\u{1B}[48;2;30;30;30m \u{1B}[0m\r\n  \u{1B}[0m\u{1B}[38;2;246;226;183mGPT-6-Luna xhigh\u{1B}[0m\u{1B}[38;2;117;117;117m · \u{1B}[0m~\u{1B}[38;2;117;117;117m · \u{1B}[0mCheck example.com status\u{1B}[0m\r\n";
    let hint = "\u{1B}[0m\u{1B}[1m\u{1B}[48;2;30;30;30m›\u{1B}[0m\u{1B}[48;2;30;30;30m \u{1B}[0m\u{1B}[2m\u{1B}[48;2;30;30;30mAsk Codex to do anything\u{1B}[0m\u{1B}[48;2;30;30;30m      \u{1B}[0m\r\n";
    let typed = "\u{1B}[0m\u{1B}[1m\u{1B}[48;2;30;30;30m›\u{1B}[0m\u{1B}[48;2;30;30;30m hi      \u{1B}[0m\r\n";
    assert_eq!(
        Some(true),
        CodexScreens::input_is_empty(&(hint.to_string() + footer))
    );
    assert_eq!(
        Some(false),
        CodexScreens::input_is_empty(&(typed.to_string() + footer))
    );
    assert_eq!(None, CodexScreens::input_is_empty(&model_list()));
}

#[test]
fn model_list_then_reasoning_levels() {
    let models = CodexScreens::picker(&model_list()).unwrap();
    assert!(models.is_model_list());
    assert_eq!(
        vec!["GPT-6-Luna", "GPT-5.6-Terra", "GPT-5.6-Luna"],
        labels(&models)
    );
    assert_eq!(Some(0), models.current());
    assert_eq!(Some(0), models.cursor);
    assert!(!models.offers_session_only);
    assert!(!models.enter_saves_default, "Enter goes on to the levels");

    let levels = CodexScreens::picker(&reasoning()).unwrap();
    assert!(levels.is_reasoning());
    assert_eq!(Some("GPT-6-Luna".to_string()), levels.reasoning_model());
    assert_eq!(
        vec!["Low", "Medium", "High", "Extra high", "More reasoning…"],
        labels(&levels)
    );
    assert_eq!(Some(3), levels.current());
    assert_eq!(Some(3), levels.cursor);
    assert!(levels.rows[1].is_default);
    assert_eq!(
        "Greater reasoning depth for complex problems",
        levels.rows[2].detail
    );
    assert_eq!(
        IndexMap::from([
            (0, "low".to_string()),
            (1, "medium".to_string()),
            (2, "high".to_string()),
            (3, "xhigh".to_string()),
        ]),
        levels.levels()
    );
    assert_eq!(Some(4), levels.more_row());
    assert!(levels.offers_session_only);
    assert!(
        levels.enter_saves_default,
        "Enter would save it in config.toml"
    );

    // On "More reasoning…" Enter opens the next step and saves nothing.
    let on_more = CodexScreens::picker(&reasoning_on_more()).unwrap();
    assert_eq!(Some(4), on_more.cursor);
    assert!(!on_more.enter_saves_default);

    let more = CodexScreens::picker(&advanced()).unwrap();
    assert!(more.is_reasoning());
    assert_eq!(vec!["Max"], labels(&more));
    assert_eq!(IndexMap::from([(0, "max".to_string())]), more.levels());
    assert!(more.offers_session_only);

    let other = CodexScreens::picker(&other_model()).unwrap();
    assert_eq!(Some("GPT-5.6-Terra".to_string()), other.reasoning_model());
    assert_eq!(None, other.current());
    assert_eq!(Some(1), other.cursor, "the cursor starts on the default");
}

#[test]
fn permission_presets_with_wrapped_details() {
    let picker = CodexScreens::picker(&permissions()).unwrap();
    assert!(picker.is_permissions());
    assert_eq!(
        vec![
            "Ask for approval",
            "Approve for me",
            "Full Access",
            "Read Only"
        ],
        labels(&picker)
    );
    assert_eq!(Some(0), picker.current());
    assert_eq!(
        "Use with caution: Codex can edit files outside this workspace and access the internet without approval",
        picker.rows[2].detail,
    );
    assert!(!picker.offers_session_only);
    assert!(!picker.enter_saves_default);
    // The presets XFiles knows are the rows Codex lists, by name.
    for preset in AgentStartOptions::CODEX_MODES {
        let label = AgentStartOptions::codex_preset_label(preset).unwrap();
        assert!(picker.index_of(&label).is_some(), "{preset}");
    }
}

#[test]
fn full_access_question_drawn_over_the_conversation() {
    let question = CodexScreens::picker(&full_access_question()).unwrap();
    assert_eq!(vec!["Yes, continue anyway", "Cancel"], labels(&question));
    assert_eq!(
        "Apply full access for this session",
        question.rows[0].detail
    );
    assert_eq!(Some(0), question.cursor);
    assert!(
        question
            .title
            .starts_with("Exercise caution when enabling full access."),
        "{}",
        question.title
    );
    assert!(
        question.title.ends_with("unexpected behavior."),
        "{}",
        question.title
    );
    assert!(!question.is_permissions());
    assert_eq!(
        None,
        CodexScreens::footer(&full_access_question()),
        "the box under it is not free"
    );
}

#[test]
fn footer_shows_what_was_picked() {
    let max = footer("GPT-6-Luna", Some("max"), false);
    assert!(CodexLiveSwitch::footer_shows(
        &max,
        Some("max"),
        Some("GPT-6-Luna"),
        false
    ));
    assert!(
        CodexLiveSwitch::footer_shows(&max, Some("max"), None, false),
        "More reasoning names no model"
    );
    assert!(
        !CodexLiveSwitch::footer_shows(&max, Some("high"), None, false),
        "the footer has not caught up"
    );
    assert!(!CodexLiveSwitch::footer_shows(
        &max,
        Some("max"),
        Some("GPT-5.6-Terra"),
        false
    ));
    let plain = footer("GPT-6-Luna", None, false);
    assert!(
        CodexLiveSwitch::footer_shows(&plain, Some("medium"), None, true),
        "the default reads as default"
    );
    assert!(!CodexLiveSwitch::footer_shows(
        &plain,
        Some("low"),
        None,
        false
    ));
}

#[test]
fn moves_between_rows() {
    assert_eq!(vec!["up", "up"], CodexScreens::moves(3, 1));
    assert_eq!(vec!["down", "down"], CodexScreens::moves(0, 2));
    assert_eq!(Vec::<String>::new(), CodexScreens::moves(2, 2));
}
