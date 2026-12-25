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

/// What Claude Code says by its box is set into the edge of a panel that opens
/// meanwhile; cut to the terminal's width, it leaves one mark of it.
#[test]
fn a_panel_with_a_notice_in_its_edge_is_still_one() {
    let edges = [
        "▔".repeat(54) + " Kept model as Opus 5.6 ▔",
        "▔ Set effort level to high (this session only): Comprehensive implementation ▔"
            .to_string(),
        " Set effort level to medium (this session only): Balanced approach with stand… ▔"
            .to_string(),
        " Set effort level to medium (this session… ▔".to_string(),
    ];
    for edge in edges {
        let screen = [
            "✽ Weeding… (8s · ↓ 40 tokens)".to_string(),
            edge.clone(),
            "  Switch model?".to_string(),
            "  Your next response will be slower and use more tokens".to_string(),
            String::new(),
            "  ❯ 1. Yes, switch to Sonnet 5.6".to_string(),
            "    2. No, go back".to_string(),
        ]
        .join("\n");
        let question = ClaudeScreens::question(&screen);
        assert_eq!(
            Some(("Switch model?".to_string(), 2)),
            question.map(|it| (it.title, it.choices.len())),
            "{edge}"
        );
        assert_eq!(
            Some(Some(8)),
            ClaudeScreens::activity(&screen).map(|it| it.elapsed),
            "{edge}"
        );
        assert_eq!(
            "  Switch model?\n  Your next response will be slower and use more tokens\n\n  ❯ 1. Yes, switch to Sonnet 5.6\n    2. No, go back",
            AgentScreenText::dialog(&screen, 40),
            "{edge}"
        );
    }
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
            stats: "6s · ↓ 31.2k tokens".to_string(),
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
                stats: "6s · ↓ 31.2k tokens".to_string(),
            },
            ClaudeScreensBackgroundAgent {
                name: "Explore".to_string(),
                activity: "Read the docs".to_string(),
                stats: String::new(),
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
    for words in [
        "echo 'xf-screen default/w1:p1'; xf_p=$('herdr' 'pane' 'get' 'w1:p1' </dev/null",
        "'herdr' 'agent' 'read' 'xf-63c7b81c19ce' '--source' 'visible' --lines 24;; esac </dev/null 2>&1",
        "echo 'xf-screen work/w2:p1'; xf_p=$('herdr' '--session' 'work' 'pane' 'get' 'w2:p1'",
        "'herdr' '--session' 'work' 'agent' 'read' 'w2:p1' '--source' 'visible' --lines 24",
    ] {
        assert!(command.contains(&in_script(words)), "{words}");
    }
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
    let quoted = screen.replace('\n', "\n  ");
    let said = format!("⏺ {quoted}\n\n{rule}\n❯ \n{rule}\n  ? for shortcuts\n");
    assert_eq!(None, ClaudeScreens::start_question(&said));
    assert_eq!(None, ClaudeScreens::front(&said));
    // A list with its own keys is not this one.
    let model =
        "  Select model\n\n  ❯ 1. Opus\n    2. Sonnet\n\n  Enter to set as default · Esc to exit\n";
    assert_eq!(None, ClaudeScreens::start_question(model));
}

// ---- Claude Code 2.1.358 ----

/// The box's top edge with `label` in it, where Claude Code writes that
/// Ultracode is on, the session's name, or the agent whose view is open.
fn labelled(label: &str) -> String {
    let dashes = 80 - 3 - ClaudeScreens::display_width(label) as usize;
    format!("{} {label} ─", "─".repeat(dashes))
}

/// An idle screen with `hint` over its box, and `label` in the box's edge.
fn labelled_idle(hint: &str, label: &str) -> String {
    idle("⏵⏵ auto mode on (shift+tab to cycle)")
        .replacen("◉ xhigh · /effort", hint, 1)
        .replacen(&rule(), &labelled(label), 1)
}

#[test]
fn words_in_the_boxs_edge_hide_nothing_around_it() {
    for label in ["ultracode", "red-kite", "@code-review", "Notes 笔记 2"] {
        let screen = labelled_idle("◐ medium · /effort", label);
        assert_eq!(
            Some("auto"),
            ClaudeScreens::permission_mode(&screen).as_deref(),
            "{label}"
        );
        assert_eq!(
            Some("medium"),
            ClaudeScreens::effort_indicator(&screen).as_deref()
        );
        assert_eq!(
            Some(ClaudeScreensBackground::NONE),
            ClaudeScreens::background(&screen)
        );
        assert_eq!(
            Some(vec![
                "◐ medium · /effort".to_string(),
                label.to_string(),
                "  Opus 5.5 xhigh │ ~/code/harbor │  main".to_string(),
                "  ░░░░░░░░░░░░ --% │ $0.00 │ 0m │ +0 -0".to_string(),
                "  ⏵⏵ auto mode on (shift+tab to cycle)".to_string(),
            ]),
            ClaudeScreens::status_lines(&screen)
        );
        let working = screen.replacen(
            &labelled(label),
            &format!("\n✽ Weeding… (12s · ↓ 1.2k tokens)\n{}", labelled(label)),
            1,
        );
        assert_eq!(
            Some(Some(12)),
            ClaudeScreens::activity(&working).map(|it| it.elapsed)
        );
    }
}

/// Where Claude Code draws without the terminal's alternate screen, what is
/// opened during a turn stands over the box, which takes no keys then.
fn over_the_box(panel: &str) -> String {
    [
        "⏺ Weeding the beds.",
        "",
        "✽ Weeding… (4s · ↓ 40 tokens)",
        "",
        &rule(),
        panel,
        "",
        &labelled("ultracode"),
        "❯\u{A0}",
        &rule(),
        "  ⏵⏵ bypass permissions on",
    ]
    .join("\n")
}

const SWITCH: &str = "  Switch model?\n  Your next response will be slower and use more tokens\n\n  ❯ 1. Yes, switch to Sonnet 5.6\n    2. No, go back\n\n  enter to confirm · esc to cancel";

#[test]
fn a_panel_over_the_box_has_the_keys() {
    let asked = over_the_box(SWITCH);
    let question = ClaudeScreens::question(&asked).unwrap();
    assert_eq!("Switch model?", question.title);
    let labels: Vec<&str> = question
        .choices
        .iter()
        .map(|it| it.label.as_str())
        .collect();
    assert_eq!(vec!["Yes, switch to Sonnet 5.6", "No, go back"], labels);
    assert_eq!(Some(ClaudeScreensFront::Asks), ClaudeScreens::front(&asked));
    assert_eq!(SWITCH, AgentScreenText::dialog(&asked, 40));
    assert_eq!(None, ClaudeInputBox::parse(&asked), "it takes no keys");
    assert_eq!(None, ClaudeScreens::background(&asked));
    assert_eq!(
        Some(Some(4)),
        ClaudeScreens::activity(&asked).map(|it| it.elapsed)
    );

    let picker = "  Select model\n\n    1. Default (recommended)\n  ❯ 2. Opus ✔\n    3. Sonnet\n\n  ◐ Medium effort (default) ←/→ to adjust\n  s to use this session only · enter to save · esc to cancel";
    let picking = over_the_box(picker);
    let read = ClaudeScreens::model_picker(&picking).unwrap();
    assert_eq!((3, Some(1)), (read.rows.len(), read.cursor));
    assert_eq!(Some("medium"), read.effort.as_deref());
    assert_eq!(
        Some(ClaudeScreensFront::Closes),
        ClaudeScreens::front(&picking)
    );
    // The box under it, once it is closed.
    let closed = picking.replace(picker, "⏺ Done.");
    assert_eq!(None, ClaudeScreens::front(&closed));
    assert!(ClaudeInputBox::parse(&closed).is_some());
    assert_eq!(Some(true), ClaudeScreens::ultracode(&closed));
}

/// A session that talks about Claude Code's pickers has them on its screen.
#[test]
fn a_picker_in_the_conversation_is_not_one_to_press_keys_in() {
    let quoted = model_picker().replace('\n', "\n  ") + "\n" + &idle("⏵⏵ auto mode on");
    assert!(ClaudeScreens::model_picker(&model_picker()).is_some());
    assert_eq!(None, ClaudeScreens::model_picker(&quoted));
    let quoted = slider(Some(49)).replace('\n', "\n  ") + "\n" + &idle("⏵⏵ auto mode on");
    assert!(ClaudeScreens::effort_slider(&slider(Some(49))).is_some());
    assert_eq!(None, ClaudeScreens::effort_slider(&quoted));
    assert!(!ClaudeScreens::switch_menu(&quoted));
    assert_eq!(None, ClaudeScreens::front(&quoted));
}

/// By the words Claude Code puts at its end, Esc closes a panel, or turns
/// something down.
#[test]
fn what_has_the_keys_says_whether_esc_only_closes_it() {
    use ClaudeScreensFront::{Asks, Closes};
    let under = |edge: String, lines: &[&str]| format!("⏺ Done.\n\n{edge}\n{}\n", lines.join("\n"));
    for (lines, front) in [
        (
            vec![
                "  Dynamic workflows",
                "  ❯ ⏺ release-notes   16s · 4 agents",
                "",
                "  ↑/↓ to navigate · s to save · enter to view · esc to close",
            ],
            Closes,
        ),
        (
            vec![
                "  Settings  Status   Config   Usage   Stats",
                "",
                "  ⌕ status",
                "",
                "  ↓ to navigate · ↑ to switch tabs · esc to go back",
            ],
            Closes,
        ),
        // Cut to the screen's height, and with the keys on two lines.
        (
            vec![
                "  Settings  Status   Config   Usage",
                "    Auto-scroll",
                "      on",
            ],
            Closes,
        ),
        (
            vec![
                "  Resume session",
                "  ❯ Beans",
                "",
                "  ctrl+r to rename · esc",
                "  to close",
            ],
            Closes,
        ),
        (
            vec![
                "  Search prompts · everywhere",
                "  ⌕ beans",
                "",
                "  enter to use · esc to cancel",
            ],
            Closes,
        ),
        // Older versions.
        (
            vec!["  /btw why?", "", "    ✳ Answering…", "", "  Esc to close"],
            Closes,
        ),
        (
            vec![
                "  Ready to code?",
                "",
                "  1. Dig",
                "",
                "  ❯ 1. Yes",
                "    2. No",
                "",
                "  esc to cancel",
            ],
            Asks,
        ),
        (
            vec!["   Exit plan mode?", "   ❯ 1. Yes", "     2. No"],
            Asks,
        ),
    ] {
        let screen = under(edge(), &lines);
        assert_eq!(Some(front), ClaudeScreens::front(&screen), "{screen}");
        // A rule is over what Claude Code asks for a turn, and over a panel
        // drawn without the terminal's alternate screen.
        let ruled = ClaudeScreens::front(&under(rule(), &lines));
        assert!(ruled.is_none_or(|it| it == front), "{screen}");
    }
    let permission = under(
        rule(),
        &[
            " Bash command",
            "",
            " touch a.txt",
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. No",
            "",
            " tab to amend · esc to cancel",
            // What a named session's box leaves.
            &labelled("red-kite"),
        ],
    );
    assert_eq!(Some(Asks), ClaudeScreens::front(&permission));
    let transcript = under(
        rule(),
        &["  working · Showing detailed transcript · ctrl+o to toggle · ? for shortcuts"],
    );
    assert_eq!(Some(Closes), ClaudeScreens::front(&transcript));
    assert_eq!(None, ClaudeScreens::front(&idle("⏵⏵ auto mode on")));
    assert_eq!(None, ClaudeScreens::front("$ ls\nbeds.txt\n$ "));
}

/// The conversation may talk about pickers and panels, and so may the panel
/// itself: that is none of them.
#[test]
fn words_over_a_panel_are_not_its_own() {
    let slider = slider(Some(49));
    let btw = "/btw is the shed red?\n\n    Yes, since spring.\n\n  esc to close";
    let quoted = [
        "● The levels are:\n\n     low     medium     high     xhigh      max",
        "● Then:\n\n  Select model\n  ❯ 1. Opus ✔\n    2. Sonnet\n\n  esc to cancel",
        "● It drew this:\n\n  Effort\n\n  ─────▲─────\n  low medium high",
        "● Press\n  esc to close",
        &slider,
        btw,
    ];
    let permission = "  Bash command\n\n  sh hint.sh \"esc to close\"\n\n  Do you want to proceed?\n  ❯ 1. Yes\n    2. No\n\n  tab to amend · esc to cancel";
    let question = "  What should the hint say?\n  ❯ 1. Esc to cancel\n    2. Esc to close\n\n  enter to select · esc to cancel";
    let settings = "  Settings  Status   Config\n\n  ⌕ low\n\n  esc to go back";
    let panels = [
        model_picker(),
        slider.clone(),
        format!("{}\n{permission}", rule()),
        format!("{}\n{question}", rule()),
        format!("{}\n{settings}", edge()),
        format!("{}\n  {btw}", edge()),
        idle("⏵⏵ auto mode on"),
    ];
    let read = |screen: &str| {
        (
            ClaudeScreens::front(screen),
            ClaudeScreens::side_question(screen).map(|side| side.question),
            ClaudeScreens::model_picker(screen),
            ClaudeScreens::effort_slider(screen),
            ClaudeScreens::question(screen).is_some(),
            ClaudeScreens::permission_mode(screen),
        )
    };
    for panel in &panels {
        let alone = read(panel);
        for words in quoted {
            assert_eq!(
                alone,
                read(&format!("{words}\n\n{panel}")),
                "{words}\n\n{panel}"
            );
        }
    }
    let fronts = panels.map(|panel| ClaudeScreens::front(&panel));
    use ClaudeScreensFront::{Asks, Closes};
    let [picker, slider, permission, question, settings, btw, idle] = fronts;
    assert_eq!([Some(Closes); 4], [picker, slider, settings, btw]);
    assert_eq!([Some(Asks), Some(Asks), None], [permission, question, idle]);
}

/// What Claude Code says of a pick made during a turn, on the line over its box
/// for some seconds; the log says nothing of it.
#[test]
fn a_pick_made_during_a_turn_is_said_over_the_box() {
    // (the line, the model, the effort, Ultracode)
    let said = [
        (
            "Set model to Sonnet 5.6 for this session only",
            Some("Sonnet 5.6"),
            None,
            Some(true),
        ),
        (
            "Set model to Fable 5.2 for this session only with high effort",
            Some("Fable 5.2"),
            Some("high"),
            Some(true),
        ),
        (
            "Set model to Opus 5.6 (default) and saved as your default for new sessions",
            Some("Opus 5.6"),
            None,
            Some(true),
        ),
        (
            "Set model to Haiku 4.5 for this session only · Ultracode off for this model",
            Some("Haiku 4.5"),
            None,
            Some(false),
        ),
        // As wide as the terminal, or cut to it.
        (
            "Set effort level to xhigh (this session only): Deeper reasoning than high, …",
            None,
            Some("xhigh"),
            Some(true),
        ),
        (
            "Set model to Opus 5.6 for this session …",
            Some("Opus 5.6"),
            None,
            Some(true),
        ),
        ("Set model to gemini-4-neon-hi…", None, None, Some(true)),
        // The effort is the model's own default.
        ("Effort level set to auto", None, None, Some(true)),
        (
            "Ultracode off (this session only). Effort stays xhigh.",
            None,
            None,
            Some(false),
        ),
        // Said of nothing Claude Code runs.
        ("Set model to opus", Some("opus"), None, Some(true)),
        ("Cancelled", None, None, Some(true)),
    ];
    for (line, model, effort, ultracode) in said {
        let over = labelled_idle("", "ultracode").replacen(
            &(" ".repeat(70) + "\n"),
            &format!("{line:>78}\n"),
            1,
        );
        assert!(over.contains(line), "{over}");
        assert_eq!(
            model,
            ClaudeScreens::switched_model(&over).as_deref(),
            "{line}"
        );
        assert_eq!(
            effort,
            ClaudeScreens::effort_indicator(&over).as_deref(),
            "{line}"
        );
        assert_eq!(ultracode, ClaudeScreens::ultracode(&over), "{line}");
        assert_eq!(
            Some(line.to_string()),
            ClaudeScreens::status_lines(&over).map(|lines| lines[0].clone())
        );
        // Without the terminal's alternate screen it is under the footer.
        let under = labelled_idle("", "red-kite") + "\n" + &format!("{line:>78}");
        assert_eq!(
            model,
            ClaudeScreens::switched_model(&under).as_deref(),
            "{line}"
        );
        assert_eq!(
            effort,
            ClaudeScreens::effort_indicator(&under).as_deref(),
            "{line}"
        );
        // Or, in a wider one, at the footer's right end.
        let footer = "⏵⏵ bypass permissions on (shift+tab to cycle) · 2 shells";
        let beside = labelled_idle("", "red-kite").replace(
            "⏵⏵ auto mode on (shift+tab to cycle)",
            &format!("{footer}        {line}"),
        );
        assert_eq!(
            model,
            ClaudeScreens::switched_model(&beside).as_deref(),
            "{line}"
        );
        assert_eq!(
            effort,
            ClaudeScreens::effort_indicator(&beside).as_deref(),
            "{line}"
        );
        assert_eq!(
            Some(2),
            ClaudeScreens::background(&beside).map(|work| work.shells),
            "{line}"
        );
    }
    // It covers nothing of what Claude Code said last.
    let waits = labelled_idle("", "ultracode").replacen(
        &(" ".repeat(70) + "\n"),
        "✻ Waiting for 1 dynamic workflow to finish\n\n  Set effort level to xhigh (this session only): Deeper reasoning than high, …\n",
        1,
    );
    assert!(ClaudeScreens::waits_for_background(&waits));
    // The same words in the conversation are none of it.
    let quoted = idle("⏵⏵ auto mode on").replace(
        &(" ".repeat(70) + "◉ xhigh · /effort"),
        "⏺ Set model to Sonnet 5.6 for this session only",
    );
    assert_eq!(None, ClaudeScreens::switched_model(&quoted));
    let answer = quoted.replacen("⏺ Set", "Set", 1);
    assert_eq!(None, ClaudeScreens::switched_model(&answer));
}

/// The hint that follows, while the turn still runs at the effort before.
#[test]
fn an_effort_that_waits_for_the_next_message_is_the_one_picked() {
    for (hint, effort, ultracode) in [
        ("◉ xhigh · may wait for your next message", "xhigh", false),
        (
            "◉ xhigh · ultracode · may wait for your next message",
            "xhigh",
            true,
        ),
        ("● high · ultracode · may wait for your …", "high", true),
        ("◐ medium · /model, /effort", "medium", false),
    ] {
        let screen = labelled_idle(hint, "red-kite");
        assert_eq!(
            Some(effort),
            ClaudeScreens::effort_indicator(&screen).as_deref(),
            "{hint}"
        );
        assert_eq!(Some(ultracode), ClaudeScreens::ultracode(&screen), "{hint}");
    }
}

#[test]
fn ultracode_shows_in_the_edge_or_by_the_effort() {
    let shown = |hint: &str, label: &str| ClaudeScreens::ultracode(&labelled_idle(hint, label));
    assert_eq!(Some(true), shown("", "ultracode"));
    // The session's name takes the edge, and the effort's hint goes with the
    // next answer: then the screen doesn't say.
    assert_eq!(
        Some(true),
        shown("◐ medium · ultracode · /effort", "red-kite")
    );
    assert_eq!(Some(false), shown("◐ medium · /effort", "red-kite"));
    assert_eq!(None, shown("", "red-kite"));
    assert_eq!(None, shown("", "try ultracode"));

    let bare = idle("⏵⏵ auto mode on").replace("◉ xhigh · /effort", "");
    assert_eq!(Some(false), ClaudeScreens::ultracode(&bare));
    // A session with a colour of its own (`/color`) has a bare edge either way.
    let coloured = |colour: &str| {
        let edge = format!("\u{1B}[38;2;{colour}m{}\u{1B}[39m", rule());
        ClaudeScreens::ultracode(&bare.replacen(&rule(), &edge, 1))
    };
    assert_eq!(Some(false), coloured("136;136;136"));
    assert_eq!(None, coloured("87;105;247"));
    assert_eq!(None, ClaudeScreens::ultracode(&model_picker()), "no box");

    // Without the terminal's alternate screen the hint is at the footer's end.
    let inline = idle("⏵⏵ auto mode on                    ◐ medium · ultracode · /effort")
        .replace("◉ xhigh · /effort", "");
    assert_eq!(Some(true), ClaudeScreens::ultracode(&inline));
    assert_eq!(
        Some("medium"),
        ClaudeScreens::effort_indicator(&inline).as_deref()
    );
}

#[test]
fn the_effort_sliders_switch_for_ultracode() {
    let off = ClaudeScreens::effort_slider(&slider(Some(49))).unwrap();
    assert_eq!((Some("high"), Some(false)), (off.level(), off.ultracode));
    let on = slider(Some(49)).replace("Ultracode  off", "Ultracode  on");
    let on = on.replace(
        "~0.9x the estimated cost of medium (the default)",
        "Ultracode: dynamic workflows on every task",
    );
    let on = ClaudeScreens::effort_slider(&on).unwrap();
    assert_eq!((Some("high"), Some(true)), (on.level(), on.ultracode));
    // A model that can't, or workflows turned off.
    let without = slider(Some(49)).replace("Ultracode  off", "");
    let without = ClaudeScreens::effort_slider(&without).unwrap();
    assert_eq!((Some("high"), None), (without.level(), without.ultracode));
}

/// Under some 45 columns.
#[test]
fn a_narrow_terminals_slider_names_only_the_chosen_level() {
    let compact = |level: &str, ultracode: &str| {
        [
            "▔".repeat(44),
            "  Effort".to_string(),
            String::new(),
            format!("                  {level}"),
            String::new(),
            "  Ultracode: dynamic workflows on every t…".to_string(),
            String::new(),
            format!("               Ultracode  {ultracode}"),
            "               tab to toggle".to_string(),
            String::new(),
            "  ←/→ to adjust · s to use this session".to_string(),
            "  only · enter to save · esc to cancel".to_string(),
        ]
        .join("\n")
    };
    for (shown, level, at) in [
        ("low ›", "low", 0),
        ("‹ xhigh ›", "xhigh", 3),
        ("‹ max", "max", 4),
    ] {
        let slider = ClaudeScreens::effort_slider(&compact(shown, "on")).unwrap();
        assert_eq!(vec!["low", "medium", "high", "xhigh", "max"], slider.levels);
        assert_eq!((Some(at), Some(level)), (slider.selected, slider.level()));
        assert_eq!(Some(true), slider.ultracode);
        assert!(slider.offers_session_only, "the wrapped keys");
    }
    let off = ClaudeScreens::effort_slider(&compact("‹ high ›", "off"));
    assert_eq!(Some(Some(false)), off.map(|it| it.ultracode));
}

const GREY: &str = "\u{1B}[38;2;168;168;168m";
const GREEN: &str = "\u{1B}[38;2;78;186;101m";
const RED: &str = "\u{1B}[38;2;255;107;128m";
const PLAIN: &str = "\u{1B}[39m";

/// A workflow's row, its mark in `mark` and `cells` of its bar filled.
fn workflow_row(mark: &str, name: &str, cells: usize, stats: &str) -> String {
    let (done, left) = ("▰".repeat(cells), "▱".repeat(20 - cells));
    format!("  {mark}◯ {GREY}{name}{PLAIN}  {done}{GREY}{left}{PLAIN}  {GREY}{stats}{PLAIN}")
}

#[test]
fn workflows_under_the_footer_show_how_far_they_are() {
    use ClaudeScreensWorkflowState::{Completed, Failed, Running};
    let rows = [
        String::new(),
        "  \u{1B}[1m● main\u{1B}[0m".to_string(),
        format!(
            "  {GREY}◯ {PLAIN}general-purpose  {GREY}Check the docs{PLAIN}     {GREY}6s · ↑ 1.0k tokens{PLAIN}"
        ),
        format!(
            "  {RED}◯ {GREY}code-review{PLAIN}      {GREY}Read the notes{PLAIN}            {GREY}failed · 0s{PLAIN}"
        ),
        "  ↓ 4 more".to_string(),
        workflow_row(GREY, "release-notes", 7, "3/8 · 19s · ↓ 3.0k tokens"),
        workflow_row(GREEN, "tidy-seeds", 20, "4/4 · 12s · ↓ 4.0k tokens"),
        workflow_row(
            RED,
            "paint-the-shed",
            5,
            "1/30 · 40s · ↓ 9.1k tokens · ⚠ Large workflow · /workflows to stop",
        ),
    ];
    let screen = labelled_idle("", "ultracode").replace(
        "⏵⏵ auto mode on (shift+tab to cycle)",
        "⏵⏵ bypass permissions on · 9 background tasks · ↓ to manage",
    );
    let screen = format!("{screen}\n{}", rows.join("\n"));
    let work = ClaudeScreens::background(&screen).unwrap();
    let agents: Vec<_> = work
        .agents
        .iter()
        .map(|it| (it.name.as_str(), it.has_ended()))
        .collect();
    assert_eq!(
        vec![("general-purpose", false), ("code-review", true)],
        agents
    );
    assert_eq!(4, work.more_agents);
    let workflows: Vec<_> = work
        .workflows
        .iter()
        .map(|it| (it.name.as_str(), it.state, it.percent, it.stats.as_str()))
        .collect();
    assert_eq!(
        vec![
            ("release-notes", Running, 37, "3/8 · 19s · ↓ 3.0k tokens"),
            ("tidy-seeds", Completed, 100, "4/4 · 12s · ↓ 4.0k tokens"),
            (
                "paint-the-shed",
                Failed,
                3,
                "1/30 · 40s · ↓ 9.1k tokens · ⚠ Large workflow · /workflows to stop"
            ),
        ],
        workflows
    );
    // The footer counts what is under way of every kind, and the commands
    // have no row.
    assert_eq!((9, 2), (work.count(), work.shells));

    // The desk's cursor on a row: its colour says nothing then.
    let chosen = screen.replace(
        &format!("  {RED}◯ {GREY}paint-the-shed"),
        "  \u{1B}[38;2;87;105;247m❯ ◯ paint-the-shed",
    );
    let work = ClaudeScreens::background(&chosen).unwrap();
    assert_eq!(Running, work.workflows[2].state);

    // Work that ended a moment ago is still shown, but doesn't count.
    let ended = [
        &rows[..2],
        &[workflow_row(GREEN, "tidy-seeds", 20, "4/4 · 12s")],
    ]
    .concat();
    let ended = format!("{}\n{}", idle("⏵⏵ auto mode on"), ended.join("\n"));
    let work = ClaudeScreens::background(&ended).unwrap();
    assert_eq!((0, false), (work.count(), work.is_empty()));
}

/// 44 columns: what doesn't fit is cut, down to a single space between.
#[test]
fn background_work_on_a_narrow_terminal() {
    let edge = "─".repeat(44);
    let screen = [
        "✻ Waiting for 1 background agent and 1",
        "  dynamic workflow to finish",
        "",
        &edge,
        "❯ ",
        &edge,
        "  ⏵⏵ bypass permissions on · ↓ to manage",
        "",
        "  ● main                          ↑ 2 more",
        "  ◯ general-purpose  F…        failed · 0s",
        "  ◯ general-purpose stopped · 5s · ↑ 1.0k t…",
        "  ◯ code-review      R… 9s · ↑ 1.0k tokens",
        "  ◯ release-notes    ▰▰▰▰▰▰▰▰▰▱▱▱  ↓ 7.0k",
    ]
    .join("\n");
    let work = ClaudeScreens::background(&screen).unwrap();
    let agents: Vec<_> = work
        .agents
        .iter()
        .map(|it| (it.activity.as_str(), it.stats.as_str(), it.has_ended()))
        .collect();
    assert_eq!(
        vec![
            ("F…", "failed · 0s", true),
            ("", "stopped · 5s · ↑ 1.0k t…", true),
            ("R…", "9s · ↑ 1.0k tokens", false),
        ],
        agents
    );
    assert_eq!(2, work.more_agents);
    assert_eq!(
        vec![(75, "↓ 7.0k")],
        work.workflows
            .iter()
            .map(|it| (it.percent, it.stats.as_str()))
            .collect::<Vec<_>>(),
        "without a count, as far as the bar"
    );
    // The bar on a terminal that says it is Ghostty.
    let blocks = screen.replace('▰', "█").replace('▱', "░");
    assert_eq!(Some(&work), ClaudeScreens::background(&blocks).as_ref());
    assert_eq!((4, 0), (work.count(), work.shells));
    assert!(ClaudeScreens::waits_for_background(&screen));
}

/// A turn that started workflows or agents ends before they do: Claude Code is
/// at its prompt then, whatever its terminal's title says.
#[test]
fn a_turn_that_waits_for_its_work_in_the_background() {
    const WAITS: &str = "✻ Waiting for 1 background agent and 2 dynamic workflows to finish";
    let at_prompt = format!(
        "{}\n❯\u{A0}\n{}\n  ⏵⏵ auto mode on",
        labelled("ultracode"),
        rule()
    );
    let waits = |said: &str, input: &str| {
        ClaudeScreens::waits_for_background(&format!("❯ Check the notes\n\n{said}\n\n{input}"))
    };
    assert!(waits(&format!("● On it.\n\n{WAITS}"), &at_prompt));
    let hint = format!("{}◐ max · ultracode · /effort\n{at_prompt}", " ".repeat(50));
    assert!(waits(WAITS, &hint));
    // Something switched at the desk or from a client meanwhile.
    let switched = [
        WAITS,
        "",
        "❯ /effort",
        "  ⎿  Set effort level to max (this session only): Maximum capability. May take",
        "     long.",
        "",
        "❯ /effort",
        "  ⎿  Ultracode on (this session only): dynamic workflows on every task.",
    ]
    .join("\n");
    assert!(waits(&switched, &at_prompt));
    assert!(waits(&switched, &slider(Some(49))), "a picker is up");

    for next in [
        "✽ Weeding… (2s)",
        "● Dynamic workflow \"Check the notes\" completed · 12s",
        "❯ And the docs",
    ] {
        assert!(
            !waits(&format!("{switched}\n\n{next}"), &at_prompt),
            "{next}"
        );
    }
    assert!(!waits("✻ Brewed for 5s · done 8:10 PM", &at_prompt));
    assert!(!waits("● Waiting for your word.", &at_prompt));
    assert!(!waits(
        WAITS,
        "Do you want to proceed?\n ❯ 1. Yes\n   2. No"
    ));
}

/// Claude Code says that it waits once, and not again while the same work goes
/// on; the rows under its box tell that it still does.
#[test]
fn a_session_at_its_prompt_beside_its_work_waits_whatever_it_said_last() {
    let footer = "  ⏵⏵ auto mode on (shift+tab to cycle)";
    let row = "  ◯ release-notes  ▰▰▰▰▰▱▱▱  3/8 · 19s · ↓ 3.0k tokens";
    let screen = |said: &str, footer: &str, rows: &str| {
        let top = labelled("ultracode");
        let rule = rule();
        format!("❯ Check the notes\n\n{said}\n\n{top}\n❯\u{A0}\n{rule}\n{footer}\n\n{rows}\n")
    };
    let first = "✻ Waiting for 1 dynamic workflow to finish\n\n";
    for said in [
        // A command in the background ended.
        "● Background command \"Wait\" completed (exit code 0)\n\n● Noted.",
        // A turn stopped at its words, or at a call.
        "● Water the\n\n∷ Interrupted · What should Claude do instead?",
        "● Bash(sleep 30)\n  ⎿  Interrupted · What should Claude do instead?",
        // Notes, and what a compaction leaves.
        "∷ Workflow \"beans\" saved its finished agents' results · Claude can resume it",
        "※ recap: The notes are checked; next is your review.",
        "❯ /compact\n  ⎿  Compacted (ctrl+o to see full summary)\n\n● Task \"Water\" still running in background\n  ⎿  Skills restored",
    ] {
        let said = format!("{first}{said}");
        assert!(
            ClaudeScreens::waits_for_background(&screen(&said, footer, row)),
            "{said}"
        );
        // Nothing runs any more, or nothing of it shows.
        assert!(
            !ClaudeScreens::waits_for_background(&screen(&said, footer, "")),
            "{said}"
        );
        // A turn runs beside the work, by its working line or the footer.
        let works = format!("{said}\n\n✽ Weeding… (4s)");
        assert!(!ClaudeScreens::waits_for_background(&screen(
            &works, footer, row
        )));
        for hint in ["esc to interrupt", "esc to inter…"] {
            let hint = format!("{footer} · {hint}");
            assert!(!ClaudeScreens::waits_for_background(&screen(
                &said, &hint, row
            )));
        }
    }
    // The desk looks at an agent of it, which has a box of its own.
    let agents = |main: &str, agent: &str| {
        let rows =
            format!("  {main} main\n❯ {agent} code-review  Review the notes  9s · ↑ 1.0k tokens");
        screen("● Reviewed.", "  ↑/↓ to select", &rows)
    };
    assert!(ClaudeScreens::waits_for_background(&agents("●", "◯")));
    assert!(!ClaudeScreens::waits_for_background(&agents("◯", "●")));
    // Work may be called what the main conversation's row is.
    let main = "  ◯ main  ▰▰▱▱▱▱▱▱  1/4 · 9s · ↓ 1.0k tokens\n";
    for rows in [main.to_string(), format!("  ● main\n{main}")] {
        let shown = screen("● Noted.", footer, &rows);
        let work = ClaudeScreens::background(&shown).expect("a box");
        let names: Vec<&str> = work.workflows.iter().map(|it| it.name.as_str()).collect();
        assert_eq!((vec!["main"], 0), (names, work.agents.len()));
        assert!(ClaudeScreens::waits_for_background(&shown));
    }
}

/// The list Claude Code draws under its working line may be long.
#[test]
fn a_long_list_under_the_working_line_does_not_hide_it() {
    let tasks: Vec<String> = (1..=12).map(|n| format!("     ◻ Water row {n}")).collect();
    let list = format!("  ⎿  ✔ Dig\n{}", tasks.join("\n"));
    let turn = |said: &str| {
        format!(
            "● On it.\n\n{said}\n{list}\n\n{}",
            labelled_idle("", "ultracode")
        )
    };
    let shown = turn("✽ Weeding… (12s)");
    assert_eq!(
        Some(Some(12)),
        ClaudeScreens::activity(&shown).map(|it| it.elapsed)
    );
    assert!(!ClaudeScreens::at_prompt(&shown));
    // One further up is a line of the answer, and so is one set in.
    for quoted in [
        turn("✽ Weeding… (12s)\n\n● Beans, then peas."),
        turn("● Beans:\n  · Dig…\n  * Water…"),
    ] {
        assert_eq!(None, ClaudeScreens::activity(&quoted));
        assert!(ClaudeScreens::at_prompt(&quoted));
    }
}

/// While a request goes out again, or the API doesn't answer, the working line
/// says that instead of a verb. A task's own words may start as Claude Code's do
/// once a turn has ended.
#[test]
fn a_turn_that_waits_for_an_answer_works() {
    let turn = |said: &str| {
        let over = "❯ Dig\n\n✻ Baked for 2s · done 8:10 PM\n\n❯ Water the beds";
        let input = format!("{}\n❯ \n{}", labelled("ultracode"), rule());
        format!("{over}\n\n{said}\n\n{input}\n  ⏵⏵ auto mode on")
    };
    let works = |said: &str| {
        let shown = turn(said);
        assert!(!ClaudeScreens::at_prompt(&shown), "{said}");
        assert!(!ClaudeScreens::waits_for_background(&shown), "{said}");
        let line = ClaudeScreens::activity(&shown).unwrap_or_else(|| panic!("{said}"));
        (line.verb, line.elapsed, line.notes)
    };
    for said in [
        "✻ 500 Server error · retrying in 13s · attempt 6/10",
        "✽ Server error · retrying once",
        "✻ Waiting for API response · will retry in 4m 15s · check your network",
        "· Rate limited · next try in 9s",
    ] {
        assert_eq!((said.to_string(), None, vec![]), works(said));
    }
    let (said, more) = (
        "✻ Waiting for API response · will retry in 9s",
        "· check your network",
    );
    let wrapped = works(&format!("{said}\n  {more}"));
    assert_eq!((said.to_string(), None, vec![more.to_string()]), wrapped);
    let (task, list) = ("✢ Waiting for the beans to sprout…", "⎿  ◼ Watch the beans");
    let named = works(&format!("{task}\n  {list}"));
    assert_eq!((task.to_string(), None, vec![list.to_string()]), named);
    // What is left of a working line over the words the turn ended with, where
    // Claude Code draws without the terminal's alternate screen.
    let ended = turn("✽ Weeding… (12s)\n\n✻ Baked for 14s · done 8:11 PM");
    assert_eq!(None, ClaudeScreens::activity(&ended));
    assert!(ClaudeScreens::at_prompt(&ended));
}

/// What the desk does may put the signs of a turn out of sight.
#[test]
fn a_screen_may_hide_a_turn() {
    let shown = |over: &str, typed: &str, under: &str| {
        format!(
            "● On it.\n\n{over}\n\n{}\n❯ {typed}\n{}\n{under}",
            rule(),
            rule()
        )
    };
    let footer = "  ⏵⏵ auto mode on (shift+tab to cycle)";
    for typed in ["", "Water the beans", "Half a cup, 1/2"] {
        assert!(
            !ClaudeScreens::hides_turn(&shown("", typed, footer)),
            "{typed}"
        );
    }
    for typed in ["/", "/eff", "@", "Look at @docs/be"] {
        assert!(
            ClaudeScreens::hides_turn(&shown("", typed, footer)),
            "{typed}"
        );
    }
    let menu = shown(
        "  ❯ /effort   Set the effort level\n    /exit     Exit",
        "/e",
        footer,
    );
    assert!(ClaudeScreens::hides_turn(&menu) && ClaudeScreens::at_prompt(&menu));
    for over in ["Jump to bottom (ctrl+end) ↓", "3 new messages (ctrl+end) ↓"] {
        let over = format!("{over:>70}");
        assert!(
            ClaudeScreens::hides_turn(&shown(&over, "", footer)),
            "{over}"
        );
    }

    // One of the session's agents in view, which works on its own.
    let line = "✽ Weeding… (12s)";
    let agent = |rows: &str| shown(line, "Message @seed-check…", rows);
    let rows = "  ◯ main\n  ● seed-check  Check the seeds  12s · ↑ 1.0k tokens";
    for low in [
        agent(&format!("{footer} · esc to stop\n\n{rows}")),
        agent(""),
    ] {
        assert!(ClaudeScreens::hides_turn(&low));
        assert_eq!(None, ClaudeScreens::activity(&low));
    }
    let own = shown(
        line,
        "",
        &format!("{footer}\n\n{}", rows.replace("◯ main", "● main")),
    );
    assert!(!ClaudeScreens::hides_turn(&own));
    assert_eq!(
        Some(12),
        ClaudeScreens::activity(&own).and_then(|it| it.elapsed)
    );
}

/// The desk still looks at an agent that has ended: its row stays as it was, and
/// counts for nothing. Its working line or its footer tells of one that runs.
#[test]
fn an_agent_that_ended_in_view_is_not_background_work() {
    let view = |over: &str, footer: &str| {
        format!(
            "{over}\n\n{}\n❯ Message @seed-check…\n{}\n  {footer}\n\n  ◯ main\n❯ ● seed-check  Check the seeds  12s · ↑ 1.0k tokens\n  ◯ guide  Read the notes  9s · ↑ 1.0k tokens",
            rule(),
            rule()
        )
    };
    let running = |shown: String| {
        let work = ClaudeScreens::background(&shown).expect("a box");
        work.agents
            .iter()
            .map(|it| it.name.clone())
            .collect::<Vec<_>>()
    };
    let working = "✽ Weeding… (12s · ↓ 1.0k tokens)";
    assert_eq!(vec!["guide"], running(view("● Sown.", "↑/↓ to select")));
    let both = vec!["seed-check", "guide"];
    assert_eq!(both, running(view(working, "↑/↓ to select")));
    let stops = "⏵⏵ auto mode on · esc to stop · ↓ to manage";
    assert_eq!(both, running(view("● Sown.", stops)));
}

/// The detailed transcript (Ctrl+O) takes the box's place, and its footer tells
/// what goes on under it.
#[test]
fn the_detailed_transcript_tells_what_goes_on_under_it() {
    let open = |says: &str| {
        let keys = "ctrl+o to toggle · ↑/↓ to scroll · ? for shortcuts";
        format!(
            "● On it.\n\n{}\n  {says}Showing detailed transcript · {keys}",
            rule()
        )
    };
    for (says, under) in [
        ("", HerdrAgentStatus::Idle),
        ("working · ", HerdrAgentStatus::Working),
        ("dialog waiting · ", HerdrAgentStatus::Blocked),
    ] {
        let shown = open(says);
        assert_eq!(
            Some(under),
            ClaudeScreens::under_transcript(&shown),
            "{says}"
        );
        assert_eq!(
            Some(ClaudeScreensFront::Closes),
            ClaudeScreens::front(&shown)
        );
    }
    // Cut on a narrow terminal.
    let cut = "● On it.\n\n────────────────────────────────────────────\n  dialog waiting · Showing detailed transcr…";
    assert_eq!(
        Some(HerdrAgentStatus::Blocked),
        ClaudeScreens::under_transcript(cut)
    );
    assert_eq!(
        Some("esc"),
        ClaudeScreens::way_back(cut)
            .map(|way| way.keys[0].clone())
            .as_deref()
    );
    let quoted = format!("{}\n\n{}", open("working · "), idle("⏵⏵ auto mode on"));
    for shown in [idle("⏵⏵ auto mode on"), quoted] {
        assert_eq!(None, ClaudeScreens::under_transcript(&shown));
    }
}

/// A workflow's own view (Enter on its row) stands under a plain edge, as a
/// dialog does, but only shows something.
#[test]
fn a_workflows_own_view_covers_neither_a_turn_nor_that_it_waits() {
    let view = |said: &str| {
        let keys = "↑/↓ to navigate · x to stop workflow · p to pause · esc to close";
        let shown = "  release-notes\n  Draft the notes      1/2 agents · 7s\n\n  ✔ item-1  2s";
        format!("● On it.\n\n{said}\n\n{}\n{shown}\n\n  {keys}", rule())
    };
    let waits = view("✻ Waiting for 1 dynamic workflow to finish");
    assert!(ClaudeScreens::waits_for_background(&waits));
    assert_eq!(None, ClaudeScreens::activity(&waits));
    let works = view("✽ Weeding… (12s)");
    assert!(!ClaudeScreens::waits_for_background(&works));
    assert_eq!(
        Some(12),
        ClaudeScreens::activity(&works).and_then(|it| it.elapsed)
    );
}

/// The commands Claude Code offers while one is typed stand under the box where
/// it draws without the terminal's alternate screen, and their list ends as that
/// of the agents does.
#[test]
fn the_list_of_commands_counts_no_agents() {
    let list = "  /effort     Set the effort level\n  /exit       Exit\n  ↓ 50 more";
    let shown = |under: &str| format!("● On it.\n\n{}\n❯ /e\n{}\n{under}\n", rule(), rule());
    let work = ClaudeScreens::background(&shown(list)).expect("a box");
    assert!(work.is_empty(), "{work:?}");
    let agents = "  ⏵⏵ auto mode on\n\n  ● main\n  ◯ seed-check  Check  4s\n  ↓ 2 more";
    let work = ClaudeScreens::background(&shown(agents)).expect("a box");
    assert_eq!((1, 2), (work.agents.len(), work.more_agents));
}

/// The pickers open while a turn runs too, and take the box's place.
#[test]
fn the_working_line_stays_over_a_picker() {
    let working = "✽ Weeding… (12s · ↓ 1.2k tokens)\n  ⎿  Tip: Use /rewind to go back";
    for picker in [slider(Some(49)), model_picker()] {
        let screen = format!("● On it.\n\n{working}\n{picker}");
        let activity = ClaudeScreens::activity(&screen);
        assert_eq!(
            Some("✽ Weeding…"),
            activity.as_ref().map(|it| it.verb.as_str())
        );
        assert!(ClaudeScreens::switch_menu(&screen));
    }
    assert!(!ClaudeScreens::switch_menu(&idle("⏵⏵ auto mode on")));
}

#[test]
fn only_a_switch_asks_the_switchs_question() {
    let ask = |edge: String, title: &str, yes: &str| {
        ClaudeScreens::question(&format!(
            "● On it.\n{edge}\n {title}\n\n  Draft the release notes\n\n  ❯ 1. {yes}\n    2. No\n\n  esc to cancel"
        ))
    };
    // A plain rule is over it where Claude Code draws without the alternate
    // screen.
    let switch = ("Change effort level?", "Yes, switch to low");
    assert!(ask(edge(), switch.0, switch.1).is_some());
    assert!(ask(rule(), switch.0, switch.1).is_some());
    // What a turn asks is the person's to answer in its own dialog.
    let workflow = ask(rule(), "Run a dynamic workflow?", "Yes, run it");
    assert_eq!(None, workflow);
}

/// A client that asks for the lines around the box always gets something to
/// show, unless the terminal is blank.
#[test]
fn without_a_box_the_status_is_the_terminals_last_lines() {
    let lines = |screen: &str| AgentScreens::status_lines(AgentKind::Claude, screen);
    assert_eq!(
        ClaudeScreens::status_lines(&idle("⏵⏵ auto mode on")),
        Some(lines(&idle("⏵⏵ auto mode on")))
    );
    let dialog = format!(
        "● Update(notes.md)\n{}\n Edit file\n\n Do you want to make this edit?\n ❯ 1. Yes\n   2. No\n\n esc to cancel\n{}\n\n",
        rule(),
        labelled("red-kite")
    );
    let asked = lines(&dialog);
    assert_eq!(Some(" Edit file"), asked.first().map(String::as_str));
    assert_eq!(Some(" esc to cancel"), asked.last().map(String::as_str));
    assert_eq!(
        vec!["$ claude", "Loading…"],
        lines("$ claude\nLoading…\n\n\n")
    );
    // A low window has the box, with the session's name, and nothing under it.
    let low = format!("● Sown.\n\n{}\n❯\n{}", labelled("red-kite"), rule());
    let shown = lines(&low);
    assert_eq!(Some("● Sown."), shown.first().map(String::as_str));
    assert_eq!(Vec::<String>::new(), lines("\n\n   \n"));
}
