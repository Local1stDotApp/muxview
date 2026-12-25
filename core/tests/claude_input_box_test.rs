//! Screens as `herdr agent read --source visible --format ansi` printed them
//! for Claude Code 2.1.325 on 2026-11-14, cut to the box and its footer.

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
    // With a client attached, the cursor sits on its first letter in reverse
    // video.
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
    // The desk left the cursor on the first line.
    let again = ClaudeInputBox::new("a\nb\nc", 3).clearing_keys_again();
    assert_eq!(
        ClaudeInputBox::new("a\nb\nc", 3).clearing_keys(),
        again[..8]
    );
    assert_eq!(vec!["ctrl+k"; 6], again[8..]);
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
    // A question with a rule between its choices: the lines between the rules
    // are not a box.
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
    // A mention with words after it, a mail address inside a word, or plain
    // text: as typed.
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

/// Claude Code 2.1.358 writes into the box's edges: `edge` as it draws one,
/// in the edge's grey.
fn edge(words: &str) -> String {
    format!("{ESC}[0m{ESC}[38;2;136;136;136m{words}{ESC}[0m\r")
}

fn labelled(label: &str) -> String {
    format!("{} {label} ─", "─".repeat(77 - label.chars().count()))
}

#[test]
fn a_box_with_words_in_its_edges_is_a_box() {
    let tops = [
        labelled("ultracode"),
        labelled("red-kite"),
        labelled("@code-review"),
        // The history opened with Up, and a name as long as the screen.
        format!("─── History 10/10 {}", "─".repeat(62)),
        format!(" {}… ─", &"a-long-name-for-the-session".repeat(3)[..76]),
    ];
    for top in &tops {
        let mut lines = vec!["● Done.\r".to_string(), "\r".to_string(), edge(top)];
        lines.push("❯\u{A0}Water the beans\r".to_string());
        lines.push("  and the peas\r".to_string());
        lines.push(rule());
        lines.extend(footer());
        let parsed = ClaudeInputBox::parse(&lines.join("\n"));
        assert_eq!(
            Some("Water the beans\nand the peas"),
            parsed.as_ref().map(|it| it.text.as_str()),
            "{top}"
        );
    }
}

/// The box shows a few lines of a long message, and its edges count the rest.
/// Read as no box, the next message was typed behind it, and both went.
#[test]
fn a_long_message_is_in_the_box_with_its_lines_out_of_sight() {
    let scrolled = |top: &str, first: &str, bottom: &str| {
        let shown = [
            "● Done.\r".to_string(),
            edge(top),
            format!("{first}Water the beans\r"),
            "  and the peas\r".to_string(),
            edge(bottom),
            footer().join("\n"),
        ];
        ClaudeInputBox::parse(&shown.join("\n")).unwrap()
    };
    let bare = "─".repeat(80);
    let named = format!("─── ↑ 12 more {} red-kite ─", "─".repeat(55));
    let more = format!("─── ↓ 10 more {}", "─".repeat(66));
    let end = scrolled(&named, "  ", &bare);
    assert_eq!("↑ 12 more\nWater the beans\nand the peas", end.text);
    assert_eq!(14, end.lines);
    assert_eq!(vec!["ctrl+e", "ctrl+u"], end.clearing_keys()[..2]);
    assert_eq!(1 + 14 * 2 + 1, end.clearing_keys().len());
    // What was sent and came back with a stop is known by the part in sight.
    let sent = "Sand the shed door first. Then water the beans and the peas";
    assert!(end.shows(&sent.replace("water", "Water")));
    assert!(!end.shows("Water the beans and the tulips"));
    assert!(end.has_stand_ins());

    let start = scrolled(&bare, "❯\u{A0}", &more);
    assert_eq!("Water the beans\nand the peas\n↓ 10 more", start.text);
    assert_eq!(12, start.lines);
    assert!(start.shows("Water the beans and the peas, then sand the door"));
    assert!(!start.shows("Sand the door"));

    let middle = scrolled(&named, "  ", &more);
    assert_eq!(24, middle.lines);
    assert!(!middle.is_empty());
}

/// `!` at the start of the box makes what follows a shell command, which runs
/// without a question.
#[test]
fn a_box_left_for_a_shell_command_is_not_empty() {
    let left = ClaudeInputBox::parse(&screen(&["!\u{A0}\r"])).unwrap();
    assert_eq!(("!", 1), (left.text.as_str(), left.lines));
    // The key that joins a line to the one above leaves the shell mode.
    assert!(left.clearing_keys().contains(&"backspace".to_string()));
    let typed = ClaudeInputBox::parse(&screen(&["!\u{A0}ls -la\r"])).unwrap();
    assert_eq!("!ls -la", typed.text);
}

#[test]
fn a_named_box_with_only_a_suggestion_is_empty() {
    let lines = [
        edge(&labelled("red-kite")),
        format!("❯\u{A0}{ESC}[7mn{ESC}[0m{ESC}[2mow water the beans{ESC}[0m\r"),
        rule(),
        footer().join("\n"),
    ];
    let parsed = ClaudeInputBox::parse(&lines.join("\n"));
    assert_eq!(Some(true), parsed.map(|it| it.is_empty()));
}

/// A status line may draw rules of its own under the box, and an answer a
/// table over it.
#[test]
fn the_box_is_the_lowest_pair_of_edges_with_a_prompt_between() {
    let lines = [
        "  ─────────────────────────────────── ─".to_string(),
        edge(&"─".repeat(80)),
        "  the answer's own rules\r".to_string(),
        edge(&"─".repeat(80)),
        edge(&labelled("ultracode")),
        "❯\u{A0}Water the beans\r".to_string(),
        rule(),
        "  Opus 5.6\r".to_string(),
        edge(&"─".repeat(80)),
        "  ~/garden\r".to_string(),
        edge(&"─".repeat(80)),
        "  ⏵⏵ auto mode on".to_string(),
    ];
    let plain: Vec<String> = lines
        .iter()
        .map(|line| ClaudeInputBox::plain_text(line).trim_end().to_string())
        .collect();
    let edges = ClaudeBoxEdges::find(&plain);
    assert_eq!(Some(ClaudeBoxEdges { top: 4, bottom: 6 }), edges);
    assert_eq!(Some("ultracode"), ClaudeBoxEdges::label(&plain[4]));
    assert_eq!(None, ClaudeBoxEdges::label(&plain[6]));
    assert_eq!(
        Some("Water the beans"),
        ClaudeInputBox::parse(&lines.join("\n"))
            .as_ref()
            .map(|it| it.text.as_str())
    );
    // The label beside what is out of sight, and one that fills the edge.
    let scrolled = format!("─── ↑ 5 more {} red-kite ─", "─".repeat(56));
    assert_eq!(Some("red-kite"), ClaudeBoxEdges::label(&scrolled));
    assert_eq!(None, ClaudeBoxEdges::label("─── ↑ 5 more ─────────────"));
    assert_eq!(
        Some("a-name-as-long-as-the-scr…"),
        ClaudeBoxEdges::label(" a-name-as-long-as-the-scr… ─")
    );
}

/// The box of a session with a name leaves its top edge under a dialog.
#[test]
fn a_dialog_over_a_named_box_is_not_a_box() {
    let dialog = [
        rule(),
        " Bash command\r".to_string(),
        "\r".to_string(),
        "   rm -rf build\r".to_string(),
        "\r".to_string(),
        " Do you want to proceed?\r".to_string(),
        " ❯ 1. Yes\r".to_string(),
        "   2. No\r".to_string(),
        "\r".to_string(),
        " Esc to cancel\r".to_string(),
        edge(&labelled("red-kite")),
    ]
    .join("\n");
    assert_eq!(None, ClaudeInputBox::parse(&dialog));
    let shown = AgentScreenText::dialog(&ClaudeInputBox::plain_text(&dialog), 40);
    assert!(shown.ends_with(" Esc to cancel"), "{shown}");
    let layout = AgentDialogLayout::claude(&ClaudeInputBox::plain_text(&dialog)).unwrap();
    assert_eq!(2, layout.choices.len());
    assert_eq!(Some("Esc to cancel"), layout.footer.as_deref());
}
