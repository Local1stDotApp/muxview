//! Claude Code 2.1.325's screens, as `herdr agent read --source visible`
//! printed them on 2026-11-14.

use muxview_core::*;

fn rule() -> String {
    "─".repeat(80)
}

fn edge() -> String {
    "▔".repeat(80)
}

fn idle(footer: &str) -> String {
    [
        " ▐▛███▛█   Claude Code v2.1.325".to_string(),
        String::new(),
        " ".repeat(70) + "◉ xhigh · /effort",
        rule(),
        "❯\u{A0}Try \"fix lint errors\"".to_string(),
        rule(),
        "  Opus 5.5 xhigh │ ~/code/harbor │  main".to_string(),
        "  ░░░░░░░░░░░░ --% │ $0.00 │ 0m │ +0 -0".to_string(),
        format!("  {footer}"),
    ]
    .join("\n")
}

#[test]
fn the_footer_names_each_mode() {
    assert_eq!(
        Some("auto".to_string()),
        ClaudeScreens::permission_mode(&idle("⏵⏵ auto mode on (shift+tab to cycle) · ← 1 agent"))
    );
    assert_eq!(
        Some("default".to_string()),
        ClaudeScreens::permission_mode(&idle("⏸ manual mode on · ← 1 agent"))
    );
    assert_eq!(
        Some("acceptEdits".to_string()),
        ClaudeScreens::permission_mode(&idle("⏵⏵ accept edits on (shift+tab to cycle)"))
    );
    assert_eq!(
        Some("plan".to_string()),
        ClaudeScreens::permission_mode(&idle("⏸ plan mode on (shift+tab to cycle)"))
    );
    assert_eq!(
        Some("bypassPermissions".to_string()),
        ClaudeScreens::permission_mode(&idle(
            "⏵⏵ bypass permissions on (shift+tab to cycle) · ← 1 agent"
        )),
    );
    assert_eq!(
        None,
        ClaudeScreens::permission_mode(&idle("? for shortcuts"))
    );
}

#[test]
fn the_effort_over_the_box() {
    assert_eq!(
        Some("xhigh".to_string()),
        ClaudeScreens::effort_indicator(&idle("⏵⏵ auto mode on"))
    );
    let low = idle("⏵⏵ auto mode on").replace("◉ xhigh · /effort", "○ low · /effort");
    assert_eq!(
        Some("low".to_string()),
        ClaudeScreens::effort_indicator(&low)
    );
    let none = idle("⏵⏵ auto mode on").replace("◉ xhigh · /effort", "");
    assert_eq!(None, ClaudeScreens::effort_indicator(&none));
}

#[test]
fn the_footer_is_read_below_the_box_only() {
    // The words in the conversation above the box are not the footer.
    let screen = "⏺ Turn plan mode on (shift+tab to cycle) when you are ready.\n".to_string()
        + &idle("⏸ manual mode on");
    assert_eq!(
        Some("default".to_string()),
        ClaudeScreens::permission_mode(&screen)
    );
}

#[test]
fn a_screen_read_with_carriage_returns_reads_the_same() {
    let screen = idle("⏸ plan mode on (shift+tab to cycle)").replace('\n', "\r\n");
    assert_eq!(
        Some("plan".to_string()),
        ClaudeScreens::permission_mode(&screen)
    );
    assert_eq!(
        Some("xhigh".to_string()),
        ClaudeScreens::effort_indicator(&screen)
    );
}

fn model_picker() -> String {
    [
        "     ▐▛███▛█   Claude Code v2.1.325".to_string(),
        String::new(),
        "▔".repeat(80),
        "   Select model".to_string(),
        "   Switch between Claude models. Your pick becomes the default for new sessions. For other/previous model names,".to_string(),
        "   specify with --model.".to_string(),
        String::new(),
        "     1.  Default (recommended)  Sonnet 5.5 · Efficient for routine tasks".to_string(),
        "   ❯ 2.  Opus 5.5 ✔             For complex work and everyday tasks".to_string(),
        "     3.  Fable 5.2              For your toughest challenges".to_string(),
        "     4.  Sonnet 5.5             Most efficient for simpler tasks".to_string(),
        "     5.  Haiku 5.5              Fastest for quick answers".to_string(),
        "     ▸   More models".to_string(),
        String::new(),
        "   ◉ xHigh effort ←/→ to adjust".to_string(),
        String::new(),
        "   Enter to set as default · s to use this session only · Esc to cancel".to_string(),
    ]
    .join("\n")
}

#[test]
fn the_model_picker_rows() {
    let picker = ClaudeScreens::model_picker(&model_picker()).unwrap();
    assert_eq!(
        vec![
            "Default (recommended)",
            "Opus 5.5",
            "Fable 5.2",
            "Sonnet 5.5",
            "Haiku 5.5"
        ],
        picker
            .rows
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![false, true, false, false, false],
        picker
            .rows
            .iter()
            .map(|row| row.is_current)
            .collect::<Vec<_>>()
    );
    assert_eq!(Some(1), picker.cursor);
    assert!(picker.offers_session_only);
    assert_eq!(Some("xhigh".to_string()), picker.effort);
    let medium = ClaudeScreens::model_picker(&model_picker().replace(
        "◉ xHigh effort ←/→ to adjust",
        "◐ Medium effort (default) ←/→ to adjust",
    ))
    .unwrap();
    assert_eq!(Some("medium".to_string()), medium.effort);
    assert_eq!(
        Some(3),
        picker.index_of_model("sonnet"),
        "the named row, not Default, which mentions Sonnet"
    );
    assert_eq!(Some(2), picker.index_of_model("fable"));
    assert_eq!(None, picker.index_of_model("opusplan"));
    assert_eq!(
        vec!["down", "down"],
        ClaudeScreens::moves(1, 3, "up", "down")
    );
    assert_eq!(vec!["up", "up"], ClaudeScreens::moves(3, 1, "up", "down"));
    assert_eq!(
        Vec::<String>::new(),
        ClaudeScreens::moves(2, 2, "up", "down")
    );
}

#[test]
fn no_picker_on_an_idle_screen() {
    assert_eq!(None, ClaudeScreens::model_picker(&idle("⏵⏵ auto mode on")));
    assert_eq!(None, ClaudeScreens::effort_slider(&idle("⏵⏵ auto mode on")));
    assert_eq!(None, ClaudeScreens::question(&idle("⏵⏵ auto mode on")));
}

fn slider(mark_at: Option<usize>) -> String {
    let track = match mark_at {
        Some(at) => " ".repeat(29) + &"─".repeat(at - 29) + "▲" + &"─".repeat(70 - at),
        None => " ".repeat(29) + &"─".repeat(42),
    };
    [
        "▔".repeat(60) + " ○ low · /effort ▔",
        "   Effort".to_string(),
        String::new(),
        " ".repeat(29) + "Faster                             Smarter",
        format!("{track}      Ultracode  off"),
        " ".repeat(29) + "low     medium     high     xhigh      max      Tab to toggle",
        String::new(),
        " ".repeat(36) + "~0.9x the estimated cost of medium (the default)",
        String::new(),
        String::new(),
        "   ←/→ to adjust · Enter to confirm · s for this session only · Esc to cancel".to_string(),
    ]
    .join("\n")
}

#[test]
fn the_effort_slider_reads_the_mark() {
    let low = ClaudeScreens::effort_slider(&slider(Some(30))).unwrap();
    assert_eq!(vec!["low", "medium", "high", "xhigh", "max"], low.levels);
    assert_eq!(Some(0), low.selected);
    assert!(low.offers_session_only);
    assert_eq!(
        Some(2),
        ClaudeScreens::effort_slider(&slider(Some(49))).and_then(|it| it.selected)
    );
    assert_eq!(
        Some(4),
        ClaudeScreens::effort_slider(&slider(Some(69))).and_then(|it| it.selected)
    );
    let automatic = ClaudeScreens::effort_slider(&slider(None));
    assert!(automatic.is_some());
    assert_eq!(
        None,
        automatic.and_then(|it| it.selected),
        "automatic effort has no mark"
    );
}

#[test]
fn the_switch_question() {
    let screen = [
        "✻ Cogitated for 1s · done 6:16 PM".to_string(),
        String::new(),
        edge(),
        "   Switch model?".to_string(),
        "   Your next response will be slower and use more tokens".to_string(),
        String::new(),
        "   This conversation is cached for the current model. Switching to Opus 5.5 means the full history gets re-read.".to_string(),
        String::new(),
        "   ❯ 1. Yes, switch to Opus 5.5".to_string(),
        "     2. No, go back".to_string(),
    ]
    .join("\n");
    let question = ClaudeScreens::question(&screen).unwrap();
    assert_eq!("Switch model?", question.title);
    assert!(
        question
            .message
            .starts_with("Your next response will be slower")
    );
    assert!(question.message.ends_with("gets re-read."));
    assert!(
        question.message.contains("tokens\n\nThis conversation"),
        "one blank line between the paragraphs"
    );
    assert_eq!(
        vec!["1", "2"],
        question
            .choices
            .iter()
            .map(|it| it.key.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["Yes, switch to Opus 5.5", "No, go back"],
        question
            .choices
            .iter()
            .map(|it| it.label.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        None,
        ClaudeScreens::question(&model_picker()),
        "the picker asks nothing"
    );
}

#[test]
fn background_work_under_the_footer() {
    let screen = [
        "✻ Crunched for 11s · done 8:10 PM · 2 shells still running".to_string(),
        String::new(),
        rule(),
        "❯ is the sleep 150 finished yet".to_string(),
        rule(),
        "  Sonnet 5.5 low │ /private/tmp/claude-501/xf9proj".to_string(),
        "  ░░░░░░░░░░░░ 6% │ 7d 7% ↻6d0h │ $0.79 │ 91m │ +0 -0".to_string(),
        "  ⏵⏵ bypass permissions on · 2 shells · ← 1 agent".to_string(),
        String::new(),
        "  ⏺ main".to_string(),
        "  ◯ general-purpose  Run sleep 120".to_string() + &" ".repeat(64) + "6s · ↓ 31.2k tokens",
    ]
    .join("\n");
    let work = ClaudeScreens::background(&screen).unwrap();
    assert_eq!(2, work.shells);
    assert_eq!(
        vec![ClaudeScreensBackgroundAgent {
            name: "general-purpose".to_string(),
            activity: "Run sleep 120".to_string(),
            elapsed: Some("6s".to_string()),
        }],
        work.agents
    );
    assert_eq!(3, work.count());
    assert_eq!(
        Some(ClaudeScreensBackground::NONE),
        ClaudeScreens::background(&idle("⏵⏵ auto mode on (shift+tab to cycle) · ← 1 agent"))
    );
    assert_eq!(
        Some(1),
        ClaudeScreens::background(&idle("⏸ plan mode on · 1 active shell")).map(|it| it.shells)
    );
    assert_eq!(
        None,
        ClaudeScreens::background(&model_picker()),
        "no input box: a menu is up"
    );
    // An agent row with only its stats, and one with only its activity.
    let short = screen.replace(
        &("Run sleep 120".to_string() + &" ".repeat(64)),
        &" ".repeat(10),
    ) + "\n  ◯ Explore  Read the docs";
    assert_eq!(
        Some(vec![
            ClaudeScreensBackgroundAgent {
                name: "general-purpose".to_string(),
                activity: String::new(),
                elapsed: Some("6s".to_string()),
            },
            ClaudeScreensBackgroundAgent {
                name: "Explore".to_string(),
                activity: "Read the docs".to_string(),
                elapsed: None,
            },
        ]),
        ClaudeScreens::background(&short).map(|it| it.agents),
    );
    let bottoms = HerdrReply::screen_bottoms(&format!(
        "banner\nxf-screen default/w1:p1\n{screen}\nxf-screen default/w1:p2\n{{\"error\":{{\"code\":\"agent_not_found\"}}}}\nxf-done\n"
    ));
    let mut keys: Vec<&String> = bottoms.keys().collect();
    keys.sort();
    assert_eq!(vec!["default/w1:p1"], keys, "a failed read is left out");
    assert_eq!(Some(&screen), bottoms.get("default/w1:p1"));
}

#[test]
fn one_command_reads_the_bottom_of_every_screen() {
    let mut first = HerdrAgent::new("w1:p1");
    first.name = Some("xf-63c7b81c19ce".to_string());
    first.session = Some("default".to_string());
    let mut second = HerdrAgent::new("w2:p1");
    second.session = Some("work".to_string());
    let command = HerdrCLI::screen_bottoms(&[first, second], 24, false);
    // The script runs inside the login shell's own quotes.
    let in_script = |text: &str| text.replace('\'', "'\\''");
    assert!(command.contains(&in_script(
        "echo 'xf-screen default/w1:p1'; 'herdr' 'agent' 'read' 'xf-63c7b81c19ce' '--source' 'visible' '--lines' '24' </dev/null 2>&1"
    )));
    assert!(command.contains(&in_script(
        "echo 'xf-screen work/w2:p1'; 'herdr' '--session' 'work' 'agent' 'read' 'w2:p1'"
    )));
    assert!(command.ends_with("; echo xf-done'"));
}

#[test]
fn the_cycle_has_every_mode_the_menu_offers() {
    let modes: std::collections::HashSet<&str> = AgentStartOptions::MODES.iter().copied().collect();
    let cycle: std::collections::HashSet<&str> =
        ClaudeScreens::MODE_CYCLE.iter().copied().collect();
    assert_eq!(modes, cycle);
}

/// The working line is on the screen only (2.1.327, read off a live pane).
#[test]
fn the_working_line_over_the_box_is_read_as_the_terminal_shows_it() {
    let rule = "─".repeat(60);
    let screen = [
        "● Reading the log.",
        "",
        "✽ Processing… (25m 7s · ↓ 105.6k tokens · thinking with xhigh effort)",
        "  ⎿  Tip: Use /rewind to go back to an earlier point",
        "                                   Update available · run mise upgrade claude",
        &rule,
        "❯ ",
        &rule,
        "  ⏵⏵ bypass permissions on · 1 shell · esc to interrupt · ↓ to manage",
    ]
    .join("\n");
    let activity = ClaudeScreens::activity(&screen);
    assert!(activity.is_some());
    let activity = activity.unwrap();
    assert_eq!("✽ Processing…", activity.verb);
    assert_eq!(Some(25 * 60 + 7), activity.elapsed);
    assert_eq!(
        vec!["↓ 105.6k tokens", "thinking with xhigh effort"],
        activity.details
    );
    assert_eq!(
        vec![
            "⎿  Tip: Use /rewind to go back to an earlier point",
            "Update available · run mise upgrade claude"
        ],
        activity.notes
    );
    assert_eq!(
        "✽ Processing… (25m 7s · ↓ 105.6k tokens · thinking with xhigh effort)",
        activity.line(0)
    );
    // It ticks on between reads, as the terminal's does.
    assert_eq!(
        "✽ Processing… (26m 2s · ↓ 105.6k tokens · thinking with xhigh effort)",
        activity.line(55)
    );

    // A turn's end line is not a working line, nor is an answer further up.
    let idle = ["✻ Worked for 5s · done 6:06 PM", &rule, "❯ ", &rule].join("\n");
    assert_eq!(None, ClaudeScreens::activity(&idle));
    assert_eq!(Some(3725), ClaudeScreens::seconds("1h 2m 5s"));
    assert_eq!(None, ClaudeScreens::seconds("↓ 9.2k tokens"));

    // What the terminal draws under the call in progress shows with it;
    // what is around the box shows when the title is tapped.
    let running = [
        "● Agent(Check the docs)",
        "  ⎿  Bash(ls docs)",
        "     Read(docs/api.md)",
        "     +12 more tool uses (ctrl+o to expand)",
        "",
        "✻ Cooking… (1m 2s · ↓ 3.1k tokens)",
        "                                   Update available · run mise upgrade claude",
        &rule,
        "❯ ",
        &rule,
        "  Opus 5.5 xhigh │ ~/Work/app │  main",
        "  ⏵⏵ bypass permissions on · 1 shell · ↓ to manage",
        "",
        "  ◯ general-purpose  Reading the docs      16m 41s · ↓ 229.7k tokens",
    ]
    .join("\n");
    let in_flight = ClaudeScreens::activity(&running);
    assert!(in_flight.is_some());
    assert_eq!(
        vec![
            "⎿  Bash(ls docs)",
            "Read(docs/api.md)",
            "+12 more tool uses (ctrl+o to expand)"
        ],
        in_flight.unwrap().progress
    );
    assert_eq!(
        Vec::<String>::new(),
        activity.progress,
        "an answer over the working line is not a call in progress"
    );
    assert_eq!(
        Some(vec![
            "Update available · run mise upgrade claude".to_string(),
            "  Opus 5.5 xhigh │ ~/Work/app │  main".to_string(),
            "  ⏵⏵ bypass permissions on · 1 shell · ↓ to manage".to_string(),
            "  ◯ general-purpose  Reading the docs      16m 41s · ↓ 229.7k tokens".to_string(),
        ]),
        ClaudeScreens::status_lines(&running),
    );
    assert_eq!(
        None,
        ClaudeScreens::status_lines("Do you want to proceed?\n ❯ 1. Yes")
    );

    // Codex's status line, with what it thinks about in place of "Working".
    let codex = [
        "• Reading the change log (1m 05s • esc to interrupt) · 2 background terminals",
        "",
        "› Ask Codex",
        "  gpt-5.6 high · 80% context left",
    ]
    .join("\n");
    let working = CodexScreens::activity(&codex);
    assert!(working.is_some());
    let working = working.unwrap();
    assert_eq!("• Reading the change log", working.verb);
    assert_eq!(
        "• Reading the change log (1m 05s • esc to interrupt) · 2 background terminals",
        working.line(0)
    );
    assert_eq!(
        "• Reading the change log (1h 01m 05s • esc to interrupt) · 2 background terminals",
        working.line(3600)
    );
    assert_eq!(
        None,
        CodexScreens::activity("› Ask Codex\n  gpt-5.6 high · 80% context left")
    );
    assert_eq!(
        Some(vec![
            "gpt-5.6 high · 80% context left · ~/app".to_string(),
            "Pursuing goal (12m)".to_string()
        ]),
        CodexScreens::status_lines(
            "• Done.\n\n› Ask Codex\n\n  gpt-5.6 high · 80% context left · ~/app\n  Pursuing goal (12m)"
        ),
    );
}

#[test]
fn what_claude_code_asks_before_its_box() {
    let screen = include_str!("fixtures/claude/claude-auto-mode-default.txt");
    let asked = ClaudeScreens::start_question(screen).unwrap();
    assert!(asked.contains("❯ Yes, set auto mode as my default permission mode"));
    assert!(!asked.contains("Claude Code v2.1.355"));
    // The keys wrapped in a narrow terminal.
    let narrow = screen.replace("confirm · esc", "confirm ·\n  esc");
    assert!(ClaudeScreens::start_question(&narrow).is_some());
    // The same words in an answer, over the box.
    let rule = "─".repeat(57);
    let said = format!("{screen}\n{rule}\n❯ \n{rule}\n  ? for shortcuts\n");
    assert_eq!(None, ClaudeScreens::start_question(&said));
    // A list with its own keys is not this one.
    let model =
        "  Select model\n\n  ❯ 1. Opus\n    2. Sonnet\n\n  Enter to set as default · Esc to exit\n";
    assert_eq!(None, ClaudeScreens::start_question(model));
}
