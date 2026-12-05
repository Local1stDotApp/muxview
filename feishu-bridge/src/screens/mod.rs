//! Claude Code's terminal screens, read the way the XFiles apps read them.
//! Ports of `apple/Sources/MuxviewCore/Agents/ClaudeInputBox.swift`,
//! `ClaudeScreens.swift` and `AgentScreenText` (in `HerdrCLI.swift`),
//! cross-checked with their Kotlin twins under
//! `android/agent-core/src/main/kotlin/app/local1st/muxview/agent/`.
//!
//! Text in, values out: the herdr module reads the screen with
//! `herdr agent read <target> --source visible [--format ansi]` and sends
//! the keys these return.
//!
//! - [`claude_input_box::ClaudeInputBox::parse`] wants the `--format ansi`
//!   read. A plain read parses too, but then the dim suggestion an empty box
//!   shows reads as typed text, so a box being emptied never reads empty.
//! - Everything else takes plain text: a read without `--format ansi`, or
//!   [`claude_input_box::ClaudeInputBox::plain_text`] of the ANSI one.
//!
//! Text is handled by `char`, where Swift counts grapheme clusters and
//! Kotlin UTF-16 units. The columns and marks these read are single
//! characters in all three; where a pair differs (an agent mark followed by
//! U+FE0F), `claude_screens::background` follows Kotlin.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the herdr module reads Claude Code's screens with these"
    )
)]

pub mod agent_screen_text;
pub mod claude_input_box;
pub mod claude_screens;

/// Swift's `CharacterSet.whitespaces`: the tab and Unicode's spaces (Zs),
/// not line breaks. Foundation still counts the zero-width space (U+200B).
fn is_space(c: char) -> bool {
    let spaces = [
        '\t', ' ', '\u{a0}', '\u{1680}', '\u{202f}', '\u{205f}', '\u{3000}',
    ];
    spaces.contains(&c) || ('\u{2000}'..='\u{200b}').contains(&c)
}

/// Swift's `Character.isNewline`.
fn is_newline(c: char) -> bool {
    matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Swift's `CharacterSet.whitespacesAndNewlines`.
fn is_space_or_newline(c: char) -> bool {
    is_space(c) || is_newline(c)
}

/// Swift's `trimmingCharacters(in: .whitespaces)`.
fn trim_spaces(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// Swift's `split(separator: " ")`: the words, without the empty ones
/// between spaces.
fn words(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    text.split(' ').filter(|word| !word.is_empty())
}

/// Swift's `split(omittingEmptySubsequences: false, whereSeparator:
/// \.isNewline)`: every Unicode line break, CRLF as one.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let current = rest?;
        match current.char_indices().find(|&(_, c)| is_newline(c)) {
            Some((at, c)) => {
                let width = if c == '\r' && current[at + 1..].starts_with('\n') {
                    2
                } else {
                    c.len_utf8()
                };
                rest = Some(&current[at + width..]);
                Some(&current[..at])
            }
            None => {
                rest = None;
                Some(current)
            }
        }
    })
}

/// The rows of a screen: split at `\n`, a `\r` before it dropped (Swift
/// splits at `"\n"` and `"\r\n"`, which it reads as one character).
fn screen_lines(screen: &str) -> impl Iterator<Item = &str> {
    screen
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_at_every_line_break_and_keep_the_empty_ones() {
        let split: Vec<&str> = lines("a\r\nb\n\nc\rd\u{2028}e\n").collect();
        assert_eq!(split, ["a", "b", "", "c", "d", "e", ""]);
        assert_eq!(lines("").collect::<Vec<_>>(), [""]);
        let rows: Vec<&str> = screen_lines("a\r\nb\n").collect();
        assert_eq!(rows, ["a", "b", ""]);
    }

    #[test]
    fn spaces_are_foundations() {
        assert_eq!(trim_spaces("\u{a0}\t x \u{3000}"), "x");
        assert_eq!(trim_spaces("\nx\n"), "\nx\n", "line breaks are not spaces");
        assert!(is_space_or_newline('\u{85}'));
        assert_eq!(words("  a  b ").collect::<Vec<_>>(), ["a", "b"]);
    }
}
