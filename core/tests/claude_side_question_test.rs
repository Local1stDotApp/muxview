//! Port of ClaudeSideQuestionTest.kt, itself a port of
//! `apple/Tests/MuxviewCoreTests/ClaudeSideQuestionTests.swift`: Claude Code
//! 2.1.329's `/btw` panel, as `herdr agent read --source visible` printed it
//! on 2026-11-20 (119 columns).

use muxview_core::*;

fn edge() -> String {
    "▔".repeat(119)
}

fn rule() -> String {
    "─".repeat(119)
}

/// Asked while a turn runs: the working line stays over the panel.
fn during_turn() -> String {
    [
        "❯ Run the shell command: sleep 25 && echo done. Then say ok.".to_string(),
        "  Ran 2 shell commands · 1 failed".to_string(),
        String::new(),
        "⏺ Waiting for background work…".to_string(),
        String::new(),
        "· Combobulating… (13s · ↓ 307 tokens)".to_string(),
        "  ⎿  Tip: Use git worktrees to run multiple Claude sessions in parallel.".to_string(),
        String::new(),
        edge(),
        "  /btw which of those is the oldest, in one sentence?".to_string(),
        "  /btw what does the sleep command do, briefly?".to_string(),
        String::new(),
        "    sleep pauses for the number of seconds you give it, so sleep 25 && echo done waits 25 seconds and then prints".to_string(),
        "    \"done\". When I tried to run it earlier, the harness blocked it because it doesn't allow plain foreground sleeps,".to_string(),
        "    so nothing was printed.".to_string(),
        String::new(),
        "  ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close".to_string(),
        String::new(),
    ]
    .join("\n")
}

fn labels(keys: &[ClaudeScreensSideQuestionKey]) -> Vec<&str> {
    keys.iter().map(|key| key.label.as_str()).collect()
}

fn key_names(keys: &[ClaudeScreensSideQuestionKey]) -> Vec<&str> {
    keys.iter().map(|key| key.key.as_str()).collect()
}

#[test]
fn reads_the_questions_the_answer_and_the_keys() {
    let side = ClaudeScreens::side_question(&during_turn()).unwrap();
    assert_eq!("what does the sleep command do, briefly?", side.question);
    // The terminal's line breaks are undone; a phone wraps it to its own width.
    assert_eq!(
        "sleep pauses for the number of seconds you give it, so sleep 25 && echo done waits 25 seconds and then prints"
            .to_string()
            + " \"done\". When I tried to run it earlier, the harness blocked it because it doesn't allow plain foreground sleeps,"
            + " so nothing was printed.",
        side.answer,
    );
    assert!(!side.scrolls);
    assert_eq!(vec!["⇧←", "⇧→", "c", "f", "x", "esc"], labels(&side.keys));
    assert_eq!(
        vec![
            "shift+left",
            "shift+right",
            ClaudeScreensSideQuestion::COPY_KEY,
            "f",
            "x",
            "esc"
        ],
        key_names(&side.keys)
    );
    assert_eq!(
        vec!["browse", "browse", "copy", "fork", "clear history", "close"],
        side.keys
            .iter()
            .map(|key| key.action.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        [
            "/btw which of those is the oldest, in one sentence?",
            "/btw what does the sleep command do, briefly?",
            "",
            &side.answer,
            "",
            "⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close",
        ]
        .join("\n"),
        side.text,
    );
}

#[test]
fn the_working_line_stays_readable_over_the_panel() {
    let activity = ClaudeScreens::activity(&during_turn()).unwrap();
    assert_eq!("· Combobulating…", activity.verb);
    assert_eq!(Some(13), activity.elapsed);
    assert_eq!(
        vec!["⎿  Tip: Use git worktrees to run multiple Claude sessions in parallel."],
        activity.notes
    );
    // An answer that numbers things is not a question waiting on a choice.
    assert_eq!(None, ClaudeScreens::question(&during_turn()));
}

#[test]
fn while_it_is_answered() {
    let screen = [
        "✻ Baked for 5s · done 9:13 AM".to_string(),
        edge(),
        "  /btw which of those is the oldest, in one sentence?".to_string(),
        String::new(),
        "    ✳ Answering…".to_string(),
        String::new(),
        "  ⇧←/→ to browse · x to clear history · Esc to close".to_string(),
    ]
    .join("\n");
    let side = ClaudeScreens::side_question(&screen).unwrap();
    assert_eq!("", side.answer);
    assert!(side.text.contains("✳ Answering…"));
    assert_eq!(
        vec!["shift+left", "shift+right", "x", "esc"],
        key_names(&side.keys)
    );
    // No working line: the turn before it ended.
    assert_eq!(None, ClaudeScreens::activity(&screen));
}

#[test]
fn a_long_answer_scrolls_in_its_box() {
    let mut lines = vec![
        edge(),
        "  (+1 earlier /btw)".to_string(),
        "  /btw what does the sleep command do, briefly?".to_string(),
        "  /btw list the numbers 1 to 60, one per line, each followed by its square".to_string(),
        String::new(),
    ];
    for number in 7..=30 {
        let mut line = format!("    {number} — {}", number * number);
        if number == 7 {
            line += &(" ".repeat(116 - line.chars().count()) + "↑");
        }
        if number == 30 {
            line += &(" ".repeat(116 - line.chars().count()) + "↓");
        }
        lines.push(line);
    }
    lines.push(String::new());
    lines.push(
        "  ↑/↓ to scroll · ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close"
            .to_string(),
    );
    let side = ClaudeScreens::side_question(&lines.join("\n")).unwrap();
    assert!(side.scrolls);
    // Its own lines stay, without the box's scroll marks.
    assert_eq!(Some("7 — 49"), kt::lines(&side.answer).first().copied());
    assert_eq!(Some("30 — 900"), kt::lines(&side.answer).last().copied());
    assert!(side.text.starts_with("(+1 earlier /btw)\n/btw what does"));
    // Part of an answer is not copied from here; ↑/↓ read on, as at the desk.
    assert_eq!(
        vec!["↑", "↓", "⇧←", "⇧→", "f", "x", "esc"],
        labels(&side.keys)
    );
}

#[test]
fn lists_and_wide_text_keep_their_lines() {
    let lines = [
        "    Steps:",
        "    1. Open the panel",
        "    2. Read the answer",
        "    灯塔在挪威南端，最早在一六五五年点亮，是挪威最",
        "    古老的灯塔。",
    ]
    .map(str::to_string);
    // A 47-column box holds 23 wide characters (46 columns); the next one did not fit.
    assert_eq!(
        "Steps:\n1. Open the panel\n2. Read the answer\n灯塔在挪威南端，最早在一六五五年点亮，是挪威最古老的灯塔。",
        ClaudeScreens::unwrapped(&lines, 52, 4),
    );
    assert_eq!(7, ClaudeScreens::display_width("灯塔 ok"));
}

#[test]
fn no_panel_on_an_idle_screen_or_under_other_panels() {
    let idle = [
        "✻ Baked for 5s".to_string(),
        rule(),
        "❯ ".to_string(),
        rule(),
        "  ⏵⏵ auto mode on".to_string(),
    ]
    .join("\n");
    assert_eq!(None, ClaudeScreens::side_question(&idle));
    let picker = [
        edge(),
        "  Select model".to_string(),
        "  ❯ 1. Default (recommended)".to_string(),
        "    2. Opus 5.5".to_string(),
    ]
    .join("\n");
    assert_eq!(None, ClaudeScreens::side_question(&picker));
}

#[test]
fn tells_a_side_question_from_other_messages() {
    assert!(ClaudeScreens::is_side_question("/btw why?"));
    assert!(ClaudeScreens::is_side_question("  /btw what next  "));
    assert!(!ClaudeScreens::is_side_question("/btwx"));
    assert!(!ClaudeScreens::is_side_question("by the way /btw"));
}
