//! Claude Code's own input box, read off its screen. Port of
//! `ClaudeInputBox.swift` (and `ClaudeInputBox.kt`).
//!
//! Herdr types a message after whatever the box already holds, and Claude
//! Code puts a message back in the box when it is stopped before it answers.
//! A message sent after a stop would go out with the stopped one in front of
//! it, so the box is read, and emptied, before each message.
//!
//! Claude Code 2.1.3xx draws the box as a `❯` line between two full-width
//! rules above its footer, with the lines after the first indented by two
//! spaces. An empty box may show a suggestion in dim text
//! (`❯ Try "how does <filepath> work?"`), which the ANSI read tells apart.

use std::ops::Range;

use super::{is_space_or_newline, screen_lines};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeInputBox {
    /// What the box holds, a line break between its screen lines. A line the
    /// box wrapped reads as two, so this is close to what was typed, not it.
    pub text: String,
    /// Screen lines the text takes.
    pub lines: usize,
}

impl ClaudeInputBox {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The box shows a paste or an image by a stand-in
    /// (`[Pasted text #2 +40 lines]`, `[Image #1]`), not by its text.
    pub fn has_stand_ins(&self) -> bool {
        !stand_ins(&self.text).is_empty()
    }

    /// Whether the box shows `typed`, as far as a screen can: wrapping moves
    /// line breaks and spaces, and a stand-in may hide any part.
    pub fn shows(&self, typed: &str) -> bool {
        let wanted = squeezed(typed);
        if wanted.is_empty() {
            return self.is_empty();
        }
        let stand_ins = stand_ins(&self.text);
        let (Some(first), Some(last)) = (stand_ins.first(), stand_ins.last()) else {
            return squeezed(&self.text) == wanted;
        };
        let head = squeezed(&self.text[..first.start]);
        let tail = squeezed(&self.text[last.end..]);
        wanted.len() >= head.len() + tail.len()
            && wanted.starts_with(&head)
            && wanted.ends_with(&tail)
    }

    /// Keys that empty the box: to the end of the line, then each line cut
    /// back to its start and joined to the one above. Spare presses do
    /// nothing on an empty box. (Ctrl+C would empty it at once, but it also
    /// arms "Press Ctrl-C again to exit".)
    pub fn clearing_keys(&self) -> Vec<&'static str> {
        let mut keys = vec!["ctrl+e"];
        for _ in 0..self.lines.max(1) {
            keys.extend(["ctrl+u", "backspace"]);
        }
        keys.push("ctrl+u");
        keys
    }

    /// What to type so the Enter after it sends `text`. While the cursor sits
    /// on an `@` path to a file that exists, Claude Code offers to complete it,
    /// and Enter takes the completion, so a message that ends on a mention
    /// (an attached image's `@/tmp/…`) stayed in the box. A space after it
    /// closes the offer; the log keeps the message without the space.
    pub fn submittable(text: &str) -> String {
        let ends_on_mention = text.chars().next_back().is_some_and(|c| !c.is_whitespace())
            && text
                .split_whitespace()
                .next_back()
                .is_some_and(|word| word.starts_with('@'));
        if ends_on_mention {
            format!("{text} ")
        } else {
            text.to_owned()
        }
    }

    /// A screen read with `--format ansi`, without its styling.
    pub fn plain_text(screen: &str) -> String {
        screen_lines(screen)
            .map(|raw| StyledLine::new(raw).plain.into_iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The box on a screen read with `--format ansi`; `None` when the screen
    /// shows no box (a dialog, a menu over it, another program).
    pub fn parse(screen: &str) -> Option<Self> {
        let rows: Vec<StyledLine> = screen_lines(screen).map(StyledLine::new).collect();
        let bottom = rows.iter().rposition(StyledLine::is_rule)?;
        let top = rows[..bottom].iter().rposition(StyledLine::is_rule)?;
        if bottom - top <= 1 {
            return None;
        }
        let inside = &rows[top + 1..bottom];
        let first = &inside[0];
        if first.plain.first() != Some(&'❯') {
            return None;
        }

        // The prompt mark and the space after it (Claude Code draws a no-break space).
        let start = if matches!(first.plain.get(1), Some(' ' | '\u{a0}')) {
            2
        } else {
            1
        };
        let mut texts = vec![first.text(start)];
        for row in &inside[1..] {
            // Every line after the first sits under the text, two columns in.
            if !row.plain.iter().take(2).all(|&c| c == ' ' || c == '\u{a0}') {
                return None;
            }
            texts.push(row.text(2));
        }
        if inside.len() == 1 && first.is_dim_only(start) {
            // The suggestion an empty box shows.
            return Some(Self {
                text: String::new(),
                lines: 1,
            });
        }
        while texts.last().is_some_and(String::is_empty) {
            texts.pop();
        }
        Some(Self {
            text: texts.join("\n"),
            lines: inside.len(),
        })
    }
}

fn squeezed(text: &str) -> String {
    text.chars().filter(|&c| !is_space_or_newline(c)).collect()
}

/// Where the text shows a stand-in: what Swift matches with
/// `\[(?:Pasted text #\d+(?: \+\d+ lines)?|Pasted text|Pasted Content \d+ chars|Image #\d+)\]`.
/// Codex shows a long paste as `[Pasted Content 1520 chars]`.
fn stand_ins(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(offset) = text[at..].find('[') {
        let start = at + offset;
        let inner = &text[start + 1..];
        match after_stand_in(inner) {
            Some(rest) => {
                let end = text.len() - rest.len();
                found.push(start..end);
                at = end;
            }
            None => at = start + 1,
        }
    }
    found
}

/// What follows a stand-in that `rest` (the text after its `[`) opens with.
fn after_stand_in(rest: &str) -> Option<&str> {
    if let Some(number) = rest.strip_prefix("Pasted text #").and_then(after_digits) {
        let with_lines = number
            .strip_prefix(" +")
            .and_then(after_digits)
            .and_then(|lines| lines.strip_prefix(" lines]"));
        return with_lines.or_else(|| number.strip_prefix(']'));
    }
    rest.strip_prefix("Pasted text]")
        .or_else(|| {
            rest.strip_prefix("Pasted Content ")
                .and_then(after_digits)
                .and_then(|chars| chars.strip_prefix(" chars]"))
        })
        .or_else(|| {
            rest.strip_prefix("Image #")
                .and_then(after_digits)
                .and_then(|number| number.strip_prefix(']'))
        })
}

/// The text after the digits it starts with; `None` when it starts with none.
fn after_digits(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    (rest.len() < text.len()).then_some(rest)
}

/// One screen line with its colours taken out, keeping which characters were
/// dim and which were in reverse video (Claude Code's cursor).
struct StyledLine {
    plain: Vec<char>,
    dim: Vec<bool>,
    inverse: Vec<bool>,
}

impl StyledLine {
    fn new(raw: &str) -> Self {
        let mut plain = Vec::new();
        let mut dim = Vec::new();
        let mut inverse = Vec::new();
        let mut is_dim = false;
        let mut is_inverse = false;
        let mut chars = raw.chars();
        while let Some(c) = chars.next() {
            if c != '\u{1b}' {
                if c != '\r' {
                    plain.push(c);
                    dim.push(is_dim);
                    inverse.push(is_inverse);
                }
                continue;
            }
            let Some(kind) = chars.next() else { break };
            match kind {
                '[' => {
                    let mut parameters = String::new();
                    let mut final_byte = None;
                    for next in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&next) {
                            final_byte = Some(next);
                            break;
                        }
                        parameters.push(next);
                    }
                    if final_byte != Some('m') {
                        continue;
                    }
                    let codes: Vec<i64> = parameters
                        .split(';')
                        .map(|code| code.parse().unwrap_or(0))
                        .collect();
                    let mut index = 0;
                    while index < codes.len() {
                        match codes[index] {
                            0 => {
                                is_dim = false;
                                is_inverse = false;
                            }
                            2 => is_dim = true,
                            22 => is_dim = false,
                            7 => is_inverse = true,
                            27 => is_inverse = false,
                            // A colour; 5;n or 2;r;g;b follows.
                            38 | 48 | 58 => {
                                if let Some(&mode) = codes.get(index + 1) {
                                    index += match mode {
                                        5 => 2,
                                        2 => 4,
                                        _ => 0,
                                    };
                                }
                            }
                            _ => {}
                        }
                        index += 1;
                    }
                }
                ']' => {
                    // A title or a link, up to BEL or ESC \.
                    while let Some(next) = chars.next() {
                        if next == '\u{7}' {
                            break;
                        }
                        if next == '\u{1b}' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        // The screen pads its lines; the padding is not text.
        while matches!(plain.last(), Some(' ' | '\u{a0}')) {
            plain.pop();
            dim.pop();
            inverse.pop();
        }
        Self {
            plain,
            dim,
            inverse,
        }
    }

    fn is_rule(&self) -> bool {
        let mut marks = 0;
        for &c in self.plain.iter().filter(|&&c| c != ' ') {
            if c != '─' {
                return false;
            }
            marks += 1;
        }
        marks >= 20
    }

    fn text(&self, start: usize) -> String {
        self.plain
            .get(start..)
            .unwrap_or_default()
            .iter()
            .map(|&c| if c == '\u{a0}' { ' ' } else { c })
            .collect()
    }

    /// The text from `start` on is dim, but for the cursor on its first character.
    fn is_dim_only(&self, start: usize) -> bool {
        let mut saw_dim = false;
        for index in start..self.plain.len() {
            if self.plain[index].is_whitespace() {
                continue;
            }
            if self.dim[index] {
                saw_dim = true;
            } else if !(index == start && self.inverse[index]) {
                return false;
            }
        }
        saw_dim
    }
}

#[cfg(test)]
mod tests {
    //! Screens as `herdr agent read --source visible --format ansi` printed
    //! them for Claude Code 2.1.325 on 2026-11-14, cut to the box and its
    //! footer. Port of `ClaudeInputBoxTests.swift`.

    use super::super::claude_screens;
    use super::*;

    fn rule() -> String {
        format!("\x1b[0m\x1b[38;2;136;136;136m{}\x1b[0m\r", "─".repeat(80))
    }

    const FOOTER: [&str; 2] = [
        "  \x1b[0m\x1b[38;5;6mOpus 5.5\x1b[0m\x1b[38;2;153;153;153m \x1b[0m\x1b[2m\x1b[38;2;153;153;153mxhigh │ \x1b[0m\x1b[38;5;4m~/code/app\x1b[0m\r",
        "  \x1b[0m\x1b[38;2;255;193;7m⏵⏵ auto mode on\x1b[0m\x1b[38;2;153;153;153m (shift+tab to cycle)\x1b[0m",
    ];

    fn screen_with(input: &[&str], above: &[&str]) -> String {
        let mut rows: Vec<String> = above.iter().map(|row| row.to_string()).collect();
        rows.push(rule());
        rows.extend(input.iter().map(|row| row.to_string()));
        rows.push(rule());
        rows.extend(FOOTER.iter().map(|row| row.to_string()));
        rows.join("\n")
    }

    fn screen(input: &[&str]) -> String {
        screen_with(input, &["⏺ Done.\r", "\r"])
    }

    #[test]
    fn an_empty_box_is_empty() {
        let input = ClaudeInputBox::parse(&screen(&["❯\u{a0}\r"])).unwrap();
        assert!(input.is_empty());
        assert_eq!(input.lines, 1);
    }

    #[test]
    fn the_suggestion_a_fresh_session_shows_is_not_text() {
        let fresh = screen(&["❯\u{a0}\x1b[0m\x1b[2mTry \"how does <filepath> work?\"\x1b[0m\r"]);
        assert_eq!(
            ClaudeInputBox::parse(&fresh).map(|b| b.is_empty()),
            Some(true)
        );
        // With a client attached, the cursor sits on its first letter in reverse video.
        let focused = screen(&["❯\u{a0}\x1b[7mT\x1b[0m\x1b[2mry \"fix lint errors\"\x1b[0m\r"]);
        assert_eq!(
            ClaudeInputBox::parse(&focused).map(|b| b.is_empty()),
            Some(true)
        );
    }

    #[test]
    fn a_stopped_message_is_back_in_the_box() {
        let screen = screen(&[
            "❯\u{a0}Tell me a 400 word story\r",
            "    indented second line ❯ with a chevron\r",
        ]);
        let input = ClaudeInputBox::parse(&screen).unwrap();
        assert_eq!(
            input.text,
            "Tell me a 400 word story\n  indented second line ❯ with a chevron"
        );
        assert_eq!(input.lines, 2);
        assert!(input.shows("Tell me a 400 word story\n  indented second line ❯ with a chevron"));
        assert!(!input.shows("Tell me a 400 word story"));
    }

    #[test]
    fn a_wrapped_line_still_shows_what_was_typed() {
        let screen = screen(&[
            "❯\u{a0}This first line is long enough that the box wraps it, This first line\r",
            "  is long enough that the box wraps it,\r",
            "  Second short line\r",
            "  页面已经加载完了。为什么\r",
            "  列表滚动还是这么卡顿\r",
        ]);
        let input = ClaudeInputBox::parse(&screen).unwrap();
        assert_eq!(input.lines, 5);
        assert!(input.shows(
            "This first line is long enough that the box wraps it, This first line is long enough that the box wraps it, \nSecond short line\n页面已经加载完了。为什么列表滚动还是这么卡顿"
        ));
    }

    #[test]
    fn a_long_paste_shows_as_a_stand_in() {
        let input =
            ClaudeInputBox::parse(&screen(&["❯\u{a0}[Pasted text #2 +40 lines]\r"])).unwrap();
        assert!(!input.is_empty());
        assert!(input.has_stand_ins());
        let typed = (1..=40)
            .map(|n| format!("Line {n} of a long note"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\nNow write a story.";
        assert!(input.shows(&typed));
        assert_eq!(
            input.clearing_keys(),
            ["ctrl+e", "ctrl+u", "backspace", "ctrl+u"]
        );

        let mixed = ClaudeInputBox::parse(&screen(&[
            "❯\u{a0}Look at this: [Pasted text #1 +12 lines] and fix it\r",
        ]))
        .unwrap();
        assert!(mixed.shows("Look at this: a\nb\nc and fix it"));
        assert!(!mixed.shows("Something else entirely"));
    }

    /// Not in the Swift tests: the stand-in pattern, matched by hand here.
    #[test]
    fn stand_ins_are_what_the_pattern_matches() {
        let text =
            "[Image #1] [Pasted text] [Pasted Content 1520 chars] [Pasted text #3] [x] [Image #]";
        let found: Vec<&str> = stand_ins(text)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(
            found,
            [
                "[Image #1]",
                "[Pasted text]",
                "[Pasted Content 1520 chars]",
                "[Pasted text #3]"
            ]
        );
        // The line count is optional; a malformed one leaves no stand-in.
        assert!(stand_ins("[Pasted text #3 +x lines]").is_empty());
        assert_eq!(stand_ins("[[Image #2]").len(), 1);
    }

    #[test]
    fn while_working_the_box_is_still_there() {
        let working = screen_with(
            &["\x1b[0m\x1b[38;2;153;153;153m❯\u{a0}\x1b[0m\r"],
            &[
                "\x1b[0m\x1b[38;2;215;119;87m✢ \x1b[0m\x1b[38;2;235;159;127mNuc\x1b[0m\x1b[38;2;215;119;87mleating… \x1b[0m\r",
            ],
        );
        assert_eq!(
            ClaudeInputBox::parse(&working).map(|b| b.is_empty()),
            Some(true)
        );
    }

    #[test]
    fn clearing_keys_cover_every_line() {
        let input = ClaudeInputBox {
            text: "a\nb\nc".into(),
            lines: 3,
        };
        assert_eq!(
            input.clearing_keys(),
            [
                "ctrl+e",
                "ctrl+u",
                "backspace",
                "ctrl+u",
                "backspace",
                "ctrl+u",
                "backspace",
                "ctrl+u"
            ]
        );
    }

    #[test]
    fn no_box_on_a_dialog_or_another_screen() {
        let dialog = [
            rule(),
            " Do you want to create hello.txt?\r".into(),
            " ❯ 1. Yes\r".into(),
            "   2. No\r".into(),
            "\r".into(),
            " Enter to confirm · Esc to cancel".into(),
        ]
        .join("\n");
        assert_eq!(ClaudeInputBox::parse(&dialog), None);
        // A question with a rule between its choices: the lines between the
        // rules are not a box.
        let question = [
            rule(),
            " ☐ Logo source\r".into(),
            "❯ 1. Server first\r".into(),
            "  5. Type something.\r".into(),
            rule(),
            "  6. Chat about this".into(),
        ]
        .join("\n");
        assert_eq!(ClaudeInputBox::parse(&question), None);
        assert_eq!(ClaudeInputBox::parse("user@host:~$ \r\n"), None);
        assert_eq!(ClaudeInputBox::parse(""), None);
    }

    /// Claude Code 2.1.325 kept "… @/tmp/xfiles-….png" in its box after
    /// Herdr's Enter (the completion took it); with a space after it the
    /// message went.
    #[test]
    fn a_message_ending_on_a_mention_gets_a_space() {
        let image = "Which color fills this image? @/tmp/xfiles-f2a7-IMG_1.png";
        assert_eq!(ClaudeInputBox::submittable(image), format!("{image} "));
        assert_eq!(ClaudeInputBox::submittable("@/tmp/a.png"), "@/tmp/a.png ");
        assert_eq!(
            ClaudeInputBox::submittable("Look at\n@/tmp/a.png"),
            "Look at\n@/tmp/a.png "
        );
        // A mention with words after it, a mail address inside a word, or plain text: as typed.
        assert_eq!(
            ClaudeInputBox::submittable("@/tmp/a.png what color is it?"),
            "@/tmp/a.png what color is it?"
        );
        assert_eq!(
            ClaudeInputBox::submittable("write to me@example.com"),
            "write to me@example.com"
        );
        assert_eq!(
            ClaudeInputBox::submittable("Reply with exactly: pong 7351"),
            "Reply with exactly: pong 7351"
        );
        assert_eq!(ClaudeInputBox::submittable("@/tmp/a.png "), "@/tmp/a.png ");
        assert_eq!(ClaudeInputBox::submittable(""), "");
        // Swift splits at any Unicode space, a no-break space too (Kotlin's
        // `\s+` would not).
        assert_eq!(
            ClaudeInputBox::submittable("see\u{a0}@/tmp/a.png"),
            "see\u{a0}@/tmp/a.png "
        );
    }

    /// Not in the Swift tests: one ANSI read serves the other parsers too.
    #[test]
    fn the_plain_text_of_an_ansi_screen_reads_as_a_plain_screen() {
        let ansi = screen(&["❯\u{a0}\x1b[0m\x1b[2mTry \"fix lint errors\"\x1b[0m\r"]);
        let plain = ClaudeInputBox::plain_text(&ansi);
        let rows: Vec<&str> = plain.split('\n').collect();
        assert_eq!(rows[0], "⏺ Done.");
        assert_eq!(rows[2], "─".repeat(80));
        assert_eq!(rows[3], "❯\u{a0}Try \"fix lint errors\"");
        assert_eq!(rows[5], "  Opus 5.5 xhigh │ ~/code/app");
        assert_eq!(rows[6], "  ⏵⏵ auto mode on (shift+tab to cycle)");
        assert!(!plain.contains('\x1b') && !plain.contains('\r'));
        assert_eq!(claude_screens::permission_mode(&plain), Some("auto"));
        assert_eq!(
            claude_screens::background(&plain),
            Some(claude_screens::Background::NONE)
        );
        // A plain read still finds the box, but reads the suggestion as text.
        assert_eq!(
            ClaudeInputBox::parse(&plain).map(|b| b.text),
            Some("Try \"fix lint errors\"".into())
        );
    }
}
