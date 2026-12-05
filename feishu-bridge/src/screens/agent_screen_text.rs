//! The part of an agent's screen that asks the person something: the
//! permission or question dialog a blocked agent waits on, and the digits
//! that answer it. Port of `AgentScreenText` in `HerdrCLI.swift` (and
//! `HerdrCLI.kt`), without Codex's no-rule fallback and the failed-start
//! lines. Takes a plain screen (`herdr agent read <target> --source visible`).
//!
//! The iOS app shows the dialog as text and offers a key per digit
//! `choice_keys` finds (`up` and `down` when there is none), then `esc` and
//! `enter`; a tap sends that one key, as the desk does.

use super::{lines, trim_spaces};

/// How many lines `dialog` keeps: the end of a longer one.
pub const DIALOG_MAX_LINES: usize = 40;

/// The dialog a blocked agent is waiting on: what follows the last
/// full-width rule on its screen, the same region Herdr reads to decide the
/// agent is blocked. Falls back to the last lines of the screen. Claude
/// Code's questions draw a rule inside their list of choices ("6. Chat about
/// this" sits under one), so a list that goes on below a rule starts at the
/// rule above it. At most `max_lines` lines, the last ones.
pub fn dialog(screen: &str, max_lines: usize) -> String {
    let mut lines: Vec<&str> = lines(screen).map(str::trim_end).collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    let mut start = lines.iter().rposition(|line| is_rule(line));
    while let Some(rule) = start
        && let Some(next) = lines[rule + 1..]
            .iter()
            .find(|line| !trim_spaces(line).is_empty())
        && choice_number(next).is_some_and(|number| number > 1)
    {
        // No rule above: the screen's last lines, as with no rule at all.
        start = lines[..rule].iter().rposition(|line| is_rule(line));
    }
    if let Some(rule) = start
        && rule < lines.len() - 1
    {
        lines.drain(..=rule);
    }
    let mut kept: Vec<&str> = Vec::new();
    for line in lines {
        // Dashed separators inside the dialog (around a diff, say) wrap into
        // several lines of dots on a phone; the text reads fine without them.
        let line = if is_separator(line) { "" } else { line };
        // Blank runs waste a phone screen; keep one.
        if line.is_empty() && kept.last().is_none_or(|last| last.is_empty()) {
            continue;
        }
        kept.push(line);
    }
    kept[kept.len().saturating_sub(max_lines)..].join("\n")
}

/// Digits the dialog offers as numbered choices (`❯ 1. Yes`, `2. No`).
pub fn choice_keys(dialog: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for number in lines(dialog).filter_map(choice_number) {
        let key = number.to_string();
        if number < 10 && !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// The line a dialog opens on when it is taller than its card: where its
/// question starts, above the first choice (`❯ 1. Yes`). An edit's question
/// sits under the whole diff; read from the top, the question and its
/// choices were out of sight. Up to four lines of the question show; `None`
/// when there is no numbered choice.
pub fn question_line(dialog: &str) -> Option<usize> {
    let lines: Vec<&str> = lines(dialog).collect();
    let first = lines
        .iter()
        .position(|line| choice_number(line) == Some(1))?;
    let blank = |index: usize| trim_spaces(lines[index]).is_empty();
    let Some(last) = (0..first).rev().find(|&index| !blank(index)) else {
        return Some(first);
    };
    let mut start = last;
    while start > 0 && !blank(start - 1) && last - (start - 1) < 4 {
        start -= 1;
    }
    Some(start)
}

/// The number of a choice line (`❯ 2. No`, `  6. Chat about this`).
fn choice_number(raw: &str) -> Option<u32> {
    let mut line = trim_spaces(raw);
    // Claude Code marks the selected choice with ❯, Codex with ›.
    if let Some(rest) = line.strip_prefix(['❯', '›', '>']) {
        line = trim_spaces(rest);
    }
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = &line[..line.len() - rest.len()];
    if digits.is_empty() || !rest.starts_with('.') {
        return None;
    }
    digits.parse().ok()
}

fn is_rule(line: &str) -> bool {
    let trimmed = trim_spaces(line);
    trimmed.chars().count() >= 20 && trimmed.chars().all(|c| c == '─')
}

const SEPARATOR_MARKS: [char; 11] = ['╌', '╍', '┄', '┅', '┈', '┉', '─', '━', '═', '-', '·'];

fn is_separator(line: &str) -> bool {
    let trimmed = trim_spaces(line);
    trimmed.chars().count() >= 20 && trimmed.chars().all(|c| SEPARATOR_MARKS.contains(&c))
}

#[cfg(test)]
mod tests {
    //! Port of the `AgentScreenText` tests in `AgentHerdrTests.swift` (Claude
    //! Code's dialogs), with the one `AgentHerdrTest.kt` adds.

    use super::*;

    fn lines_of(text: &str) -> Vec<&str> {
        text.split('\n').collect()
    }

    #[test]
    fn a_long_dialog_opens_at_its_question() {
        // Claude Code's overwrite question under its diff; the dashed
        // separator above the question became a blank line.
        let mut edit: Vec<String> = vec!["Overwrite file".into(), "src/theme/tokens.ts".into()];
        edit.extend((29..=50).map(|n| format!("{n} +  line {n}")));
        edit.extend(
            [
                "",
                "Do you want to overwrite tokens.ts?",
                "❯ 1. Yes",
                "  2. Yes, and switch to accept edits for this session (shift+tab)",
                "  3. No",
                "",
                "Esc to cancel · Tab to amend",
            ]
            .map(String::from),
        );
        assert_eq!(question_line(&edit.join("\n")), Some(25));
        // AskUserQuestion: a question over two lines, a header above it.
        let ask = [
            "☐ Logo source",
            "",
            "│ Where should the rows get their logos? (Every option keeps",
            "│ today's generic icons as the fallback.)",
            "",
            "❯ 1. Server first, then web (Recommended)",
            "  2. Only from the server",
        ]
        .join("\n");
        assert_eq!(question_line(&ask), Some(2));
        // No blank line above the question: at most four lines of it.
        let tight = [
            "Edit file",
            "Sources/Map/TileCache.swift",
            "12 -  let capacity = 200 * MB",
            "12 +  let capacity = 500 * MB",
            "Do you want to make this edit to TileCache.swift?",
            "❯ 1. Yes",
        ];
        assert_eq!(question_line(&tight.join("\n")), Some(1));
        assert_eq!(question_line("Esc to interrupt"), None);
    }

    #[test]
    fn a_dangerous_bash_command_keeps_its_question() {
        // Claude Code's Bash prompt for a command taller than the screen: its
        // rule has scrolled off, each row sits behind a │ gutter, and the
        // dangerous-rm warning comes between the command and the question.
        // On the phone this card showed only the command, cut off with "…".
        let mut screen: Vec<String> = [
            "   │ out = {}",
            "   │ for name, child in [(\"LAN answers\", \"bin\"), (\"Host answers\", \"bin\"),",
            "   (\"FTP on this subnet\", \"demo\")]:",
        ]
        .map(String::from)
        .to_vec();
        screen.extend((1..=30).map(|n| format!("   │     time.sleep(1.0)   # step {n}")));
        screen.push("   │ python3 $L/final.py $L $D".into());
        screen.push(format!(" {}", "╌".repeat(67)));
        screen.extend(
            [
                "   Dangerous rm operation on possibly-empty variable path: $D/*.png in",
                "   `rm -f $D/*.png $D/*.mp4` (rewrite it as \"${D:?}\"/*.png or use a",
                "   literal path)",
                "",
                " Do you want to proceed?",
                " ❯ 1. Yes",
                "   2. No",
                "",
                " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
            ]
            .map(String::from),
        );
        let dialog = dialog(&screen.join("\n"), DIALOG_MAX_LINES);
        let lines = lines_of(&dialog);
        assert!(dialog.contains("Dangerous rm operation"), "{dialog}");
        assert_eq!(
            lines[lines.len() - 5..],
            [
                " Do you want to proceed?",
                " ❯ 1. Yes",
                "   2. No",
                "",
                " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
            ]
        );
        assert_eq!(
            question_line(&dialog).map(|line| lines[line]),
            Some(" Do you want to proceed?")
        );
        assert_eq!(choice_keys(&dialog), ["1", "2"]);
    }

    /// `herdr agent read --source visible` while Claude Code asked to write a file.
    fn write_dialog() -> String {
        [
            " ▐▛███▛█   Claude Code v2.1.322",
            "▝▜██████▀  Haiku 5.5 · Claude Ultra",
            "",
            "❯ Create a file named hello.txt containing the word hi. Use the Write tool.",
            "",
            "⏺ Write(hello.txt)",
            "",
            &"─".repeat(71),
            " Create file",
            " hello.txt",
            &"╌".repeat(71),
            "  1 hi",
            &"╌".repeat(71),
            " Do you want to create hello.txt?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend",
            "",
            "",
        ]
        .join("\n")
    }

    #[test]
    fn dialog_is_what_follows_the_last_rule() {
        let dialog = dialog(&write_dialog(), DIALOG_MAX_LINES);
        assert!(dialog.starts_with(" Create file"), "{dialog}");
        assert!(dialog.contains("Do you want to create hello.txt?"));
        assert!(dialog.ends_with("Esc to cancel · Tab to amend"));
        assert!(!dialog.contains("Claude Code v2.1.322"));
        assert_eq!(choice_keys(&dialog), ["1", "2", "3"]);
    }

    #[test]
    fn dialog_without_numbers_offers_no_digit_keys() {
        let trust = [
            &"─".repeat(71),
            " Accessing workspace:",
            "",
            " /home/dev/code/xfiles",
            "",
            " ❯ No, exit",
            "   Yes, I trust this folder",
            "",
            " Enter to confirm · Esc to cancel",
        ]
        .join("\n");
        let dialog = dialog(&trust, DIALOG_MAX_LINES);
        assert!(dialog.contains("Yes, I trust this folder"));
        assert!(choice_keys(&dialog).is_empty());
    }

    #[test]
    fn long_dialog_keeps_its_end() {
        let lines = (1..=60)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let dialog = dialog(&lines, 10);
        assert_eq!(dialog.split('\n').count(), 10);
        assert!(dialog.ends_with("line 60"));
    }

    /// Claude Code's question (AskUserQuestion) as 2.1.323 draws it, read
    /// from a real screen: a rule sits between the fifth choice and the
    /// sixth, and the whole of it is longer than 18 lines.
    #[test]
    fn a_question_with_a_rule_inside_its_choices_keeps_them_all() {
        let rule = "─".repeat(73);
        let screen = [
            "⏺ Neither logo is shown in the app today, so I'm checking the other sources",
            "  for Claude Code's logo next. · summary",
            &rule,
            " ☐ Logo source",
            "",
            "│ There's no logo in ~/.claude or ~/.codex. Where should the Claude Code",
            "│ and Codex rows get their logos? (Every option keeps today's generic",
            "│ icons as the fallback.)",
            "",
            "❯ 1. Server first, then web (Recommended)",
            "     Read from the server (Codex from ChatGPT.app, Claude from",
            "     Claude.app); if missing, download and cache claude.ai's icon for",
            "     Claude. Nothing bundled. Claude Code shows its logo on any server;",
            "     Codex only on Macs with the ChatGPT app.",
            "  2. Only from the server",
            "     Use a logo only if that server has one, never go online. On this Mac",
            "     only Codex would change (via ChatGPT.app); Claude Code stays",
            "     generic, and CLI-only Linux servers likely show neither.",
            "  3. Bundle both logos",
            "     Always correct and works offline, but puts their trademarked artwork",
            "     in the app (on Android, in GPL :app-common), which you wanted to",
            "     avoid.",
            "  4. Keep generic icons",
            "     Don't change anything.",
            "  5. Type something.",
            &rule,
            "  6. Chat about this",
            "",
            "Enter to select · ↑/↓ to navigate · Esc to cancel",
        ]
        .join("\n");
        let dialog = dialog(&screen, DIALOG_MAX_LINES);
        assert!(dialog.starts_with(" ☐ Logo source"), "{dialog}");
        assert!(dialog.contains("Where should the Claude Code"));
        assert!(dialog.contains("❯ 1. Server first, then web (Recommended)"));
        assert!(dialog.contains("  6. Chat about this"));
        assert!(
            !dialog.contains('─'),
            "the rule inside the list is left out"
        );
        assert!(!dialog.contains("checking the other sources"));
        assert_eq!(choice_keys(&dialog), ["1", "2", "3", "4", "5", "6"]);

        // With the top of the question scrolled away, the screen's last lines.
        let cut = screen.split('\n').skip(4).collect::<Vec<_>>().join("\n");
        let partial = super::dialog(&cut, DIALOG_MAX_LINES);
        assert!(partial.contains("❯ 1. Server first"), "{partial}");
        assert!(partial.ends_with("Esc to cancel"));
    }

    /// The file-creation question as Claude Code 2.1 draws it: a dashed box
    /// around the new file's text.
    #[test]
    fn dashed_separators_inside_a_dialog_are_left_out() {
        let dashes = "╌".repeat(119);
        let screen = [
            "❯ Create a file named hello.txt",
            &"─".repeat(119),
            " Create file",
            " hello.txt",
            &dashes,
            "  1 hi",
            &dashes,
            " Do you want to create hello.txt?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend",
        ]
        .join("\n");
        let dialog = dialog(&screen, DIALOG_MAX_LINES);
        assert!(!dialog.contains('╌'));
        assert!(dialog.contains("  1 hi"));
        assert!(
            dialog.starts_with(
                " Create file\n hello.txt\n\n  1 hi\n\n Do you want to create hello.txt?"
            ),
            "{dialog}"
        );
        assert_eq!(choice_keys(&dialog), ["1", "2", "3"]);
    }

    /// From `AgentHerdrTest.kt`: text handling Swift gets from Foundation.
    #[test]
    fn a_screen_with_windows_line_ends_and_no_break_spaces_reads_the_same() {
        // CRLF is one line break, and a terminal's no-break space is trailing space too.
        assert_eq!(
            dialog("a\r\nb\r\n\r\n\r\nc  \u{a0}\t\r\n", DIALOG_MAX_LINES),
            "a\nb\n\nc"
        );
        // A rule shorter than 20 marks is text, not the start of a dialog.
        let short = format!("{}\nshort rule above", "─".repeat(19));
        assert_eq!(dialog(&short, DIALOG_MAX_LINES), short);
    }

    /// Not in the Swift tests: a rule on the last line is not a dialog's
    /// top, and a choice past 9 has no digit key.
    #[test]
    fn a_rule_at_the_bottom_keeps_the_whole_screen() {
        let screen = format!("Above\nquestion?\n  1. Yes\n{}", "─".repeat(30));
        assert_eq!(
            dialog(&screen, DIALOG_MAX_LINES),
            "Above\nquestion?\n  1. Yes\n",
            "the rule itself reads as a separator"
        );
        assert_eq!(choice_keys("❯ 1. a\n  10. b\n  2. c\n› 2. d"), ["1", "2"]);
    }
}
