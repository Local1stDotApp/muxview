//! Port of ClaudeInputBoxTest.kt, itself a port of
//! `apple/Tests/MuxviewCoreTests/ClaudeInputBoxTests.swift`: screens as
//! `herdr agent read --source visible --format ansi` printed them for Claude
//! Code 2.1.325 on 2026-11-14, cut to the box and its footer.

use muxview_core::*;

const ESC: &str = "\u{1B}";

fn rule() -> String {
    format!(
        "{ESC}[0m{ESC}[38;2;136;136;136m{}{ESC}[0m\r",
        "─".repeat(80)
    )
}

fn footer() -> Vec<String> {
    vec![
        format!(
            "  {ESC}[0m{ESC}[38;5;6mOpus 5.5{ESC}[0m{ESC}[38;2;153;153;153m {ESC}[0m{ESC}[2m{ESC}[38;2;153;153;153mxhigh │ {ESC}[0m{ESC}[38;5;4m~/code/app{ESC}[0m\r"
        ),
        format!(
            "  {ESC}[0m{ESC}[38;2;255;193;7m⏵⏵ auto mode on{ESC}[0m{ESC}[38;2;153;153;153m (shift+tab to cycle){ESC}[0m"
        ),
    ]
}

fn screen_above(box_lines: &[&str], above: &[&str]) -> String {
    let mut lines: Vec<String> = above.iter().map(|line| line.to_string()).collect();
    lines.push(rule());
    lines.extend(box_lines.iter().map(|line| line.to_string()));
    lines.push(rule());
    lines.extend(footer());
    lines.join("\n")
}

fn screen(box_lines: &[&str]) -> String {
    screen_above(box_lines, &["⏺ Done.\r", "\r"])
}

#[test]
fn an_empty_box_is_empty() {
    let parsed = ClaudeInputBox::parse(&screen(&["❯\u{A0}\r"])).unwrap();
    assert!(parsed.is_empty());
    assert_eq!(1, parsed.lines);
}

#[test]
fn the_suggestion_a_fresh_session_shows_is_not_text() {
    let fresh = screen(&[&format!(
        "❯\u{A0}{ESC}[0m{ESC}[2mTry \"how does <filepath> work?\"{ESC}[0m\r"
    )]);
    assert_eq!(
        Some(true),
        ClaudeInputBox::parse(&fresh).map(|parsed| parsed.is_empty())
    );
    // With a client attached, the cursor sits on its first letter in reverse video.
    let focused = screen(&[&format!(
        "❯\u{A0}{ESC}[7mT{ESC}[0m{ESC}[2mry \"fix lint errors\"{ESC}[0m\r"
    )]);
    assert_eq!(
        Some(true),
        ClaudeInputBox::parse(&focused).map(|parsed| parsed.is_empty())
    );
}

#[test]
fn a_stopped_message_is_back_in_the_box() {
    let parsed = ClaudeInputBox::parse(&screen(&[
        "❯\u{A0}Tell me a 400 word story\r",
        "    indented second line ❯ with a chevron\r",
    ]))
    .unwrap();
    assert_eq!(
        "Tell me a 400 word story\n  indented second line ❯ with a chevron",
        parsed.text
    );
    assert_eq!(2, parsed.lines);
    assert!(parsed.shows("Tell me a 400 word story\n  indented second line ❯ with a chevron"));
    assert!(!parsed.shows("Tell me a 400 word story"));
}

#[test]
fn a_wrapped_line_still_shows_what_was_typed() {
    let parsed = ClaudeInputBox::parse(&screen(&[
        "❯\u{A0}This first line is long enough that the box wraps it, This first line\r",
        "  is long enough that the box wraps it,\r",
        "  Second short line\r",
        "  页面已经加载完了。为什么\r",
        "  列表滚动还是这么卡顿\r",
    ]))
    .unwrap();
    assert_eq!(5, parsed.lines);
    assert!(parsed.shows(
        "This first line is long enough that the box wraps it, This first line is long enough that the box wraps it, \nSecond short line\n页面已经加载完了。为什么列表滚动还是这么卡顿",
    ));
}

#[test]
fn a_long_paste_shows_as_a_stand_in() {
    let parsed = ClaudeInputBox::parse(&screen(&["❯\u{A0}[Pasted text #2 +40 lines]\r"])).unwrap();
    assert!(!parsed.is_empty());
    assert!(parsed.has_stand_ins());
    let typed = (1..=40)
        .map(|it| format!("Line {it} of a long note"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\nNow write a story.";
    assert!(parsed.shows(&typed));
    assert_eq!(
        vec!["ctrl+e", "ctrl+u", "backspace", "ctrl+u"],
        parsed.clearing_keys()
    );

    let mixed = ClaudeInputBox::parse(&screen(&[
        "❯\u{A0}Look at this: [Pasted text #1 +12 lines] and fix it\r",
    ]))
    .unwrap();
    assert!(mixed.shows("Look at this: a\nb\nc and fix it"));
    assert!(!mixed.shows("Something else entirely"));
}

#[test]
fn while_working_the_box_is_still_there() {
    let working = screen_above(
        &[&format!("{ESC}[0m{ESC}[38;2;153;153;153m❯\u{A0}{ESC}[0m\r")],
        &[&format!(
            "{ESC}[0m{ESC}[38;2;215;119;87m✢ {ESC}[0m{ESC}[38;2;235;159;127mNuc{ESC}[0m{ESC}[38;2;215;119;87mleating… {ESC}[0m\r"
        )],
    );
    assert_eq!(
        Some(true),
        ClaudeInputBox::parse(&working).map(|parsed| parsed.is_empty())
    );
}

#[test]
fn clearing_keys_cover_every_line() {
    assert_eq!(
        vec![
            "ctrl+e",
            "ctrl+u",
            "backspace",
            "ctrl+u",
            "backspace",
            "ctrl+u",
            "backspace",
            "ctrl+u"
        ],
        ClaudeInputBox::new("a\nb\nc", 3).clearing_keys()
    );
}

#[test]
fn no_box_on_a_dialog_or_another_screen() {
    let dialog = [
        rule(),
        " Do you want to create hello.txt?\r".to_string(),
        " ❯ 1. Yes\r".to_string(),
        "   2. No\r".to_string(),
        "\r".to_string(),
        " Enter to confirm · Esc to cancel".to_string(),
    ]
    .join("\n");
    assert_eq!(None, ClaudeInputBox::parse(&dialog));
    // A question with a rule between its choices: the lines between the rules are not a box.
    let question = [
        rule(),
        " ☐ Logo source\r".to_string(),
        "❯ 1. Server first\r".to_string(),
        "  5. Type something.\r".to_string(),
        rule(),
        "  6. Chat about this".to_string(),
    ]
    .join("\n");
    assert_eq!(None, ClaudeInputBox::parse(&question));
    assert_eq!(None, ClaudeInputBox::parse("user@host:~$ \r\n"));
    assert_eq!(None, ClaudeInputBox::parse(""));
}

/// Claude Code 2.1.325 kept "… @/tmp/xfiles-….png" in its box after Herdr's
/// Enter (the completion took it); with a space after it the message went.
#[test]
fn a_message_ending_on_a_mention_gets_a_space() {
    let image = "Which color fills this image? @/tmp/xfiles-f2a7-IMG_1.png";
    assert_eq!(format!("{image} "), ClaudeInputBox::submittable(image));
    assert_eq!("@/tmp/a.png ", ClaudeInputBox::submittable("@/tmp/a.png"));
    assert_eq!(
        "Look at\n@/tmp/a.png ",
        ClaudeInputBox::submittable("Look at\n@/tmp/a.png")
    );
    // A mention with words after it, a mail address inside a word, or plain text: as typed.
    assert_eq!(
        "@/tmp/a.png what color is it?",
        ClaudeInputBox::submittable("@/tmp/a.png what color is it?")
    );
    assert_eq!(
        "write to me@example.com",
        ClaudeInputBox::submittable("write to me@example.com")
    );
    assert_eq!(
        "Reply with exactly: pong 7351",
        ClaudeInputBox::submittable("Reply with exactly: pong 7351")
    );
    assert_eq!("@/tmp/a.png ", ClaudeInputBox::submittable("@/tmp/a.png "));
    assert_eq!("", ClaudeInputBox::submittable(""));
}
