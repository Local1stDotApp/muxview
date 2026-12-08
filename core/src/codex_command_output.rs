// Port of agent/CodexCommandOutput.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G2

use crate::prelude::*;

/// What a slash command sent to Codex printed. Codex CLI (0.169) handles
/// `/status`, `/ps`, `/mcp`, `/diff` and the like itself and writes nothing of
/// them to its log, so they are read off Codex's screen, the way the person
/// would read them at the desk.
///
/// - Most print a block into the conversation over the input box (`/ps`:
///   "Background terminals" and a line per command). What is new since the
///   read before the command is the output.
/// - `/diff` opens a full-screen view: a spaced title (`/ D I F F / / …`), the
///   text, a rule ending in how far down it is (`── 31% ─`), and its keys
///   (`↑/↓ to scroll · pgup/pgdn to page · home/end to jump`, `q close`).
///
/// Commands that open a picker (`/model`) are left to the screen's own
/// handling, and ones that start a turn (`/review`) to the log.
pub struct CodexCommandOutput;

impl CodexCommandOutput {
    /// Output past this is cut: a phone screen of a huge diff helps no one.
    pub const LINE_LIMIT: i32 = 2000;
}

/// One screen of a full-screen view such as `/diff`'s.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodexCommandOutputPage {
    /// "DIFF", from the spaced title.
    pub title: String,
    /// The text lines on screen, without the `~` under its end.
    pub lines: Vec<String>,
    /// How far down the view is; 100 at its end.
    pub percent: i32,
}

impl CodexCommandOutput {
    /// A slash command for Codex itself, typed on one line (`/status`, `/mcp
    /// verbose`). `/new`, `/clear` and `/fork` start another conversation,
    /// which is followed instead.
    pub fn is_command(text: &str) -> bool {
        let trimmed = kt::trim(text);
        if !trimmed.starts_with('/') || trimmed.contains('\n') {
            return false;
        }
        let rest = &trimmed[1..];
        let word = rest
            .find(kt::is_whitespace)
            .map_or(rest, |end| &rest[..end]);
        let Some(first) = word.chars().next() else {
            return false;
        };
        if !first.is_ascii_alphabetic() {
            return false;
        }
        if !word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return false;
        }
        !CodexNewSession::starts(trimmed)
    }

    /// What came into the conversation between two reads of it (the
    /// conversation lines of Codex's screen), without the command's own echo.
    /// The conversation only grows at its end, while a read of its last lines
    /// starts further down each time: `after` is `before` less some lines at
    /// the top, plus what is new. None when the reads do not line up that
    /// way or nothing is new.
    pub fn printed(before: &[String], after: &[String], command: &str) -> Option<String> {
        if let Some(start) = Self::new_lines_start(before, after) {
            return Self::cleaned(&after[start as usize..], command);
        }
        // The end of the conversation changed too (a line Codex redrew): what
        // follows the command's echo, where Codex writes one.
        let typed = kt::trim(command);
        let echo = after.iter().rposition(|line| kt::trim(line) == typed)?;
        Self::cleaned(&after[echo + 1..], command)
    }

    pub fn new_lines_start(before: &[String], after: &[String]) -> Option<i32> {
        // Blank lines at the end of `before` may fill up later; compare
        // without them.
        let mut end = before.len();
        while end > 0 && before[end - 1].is_empty() {
            end -= 1;
        }
        if end == 0 {
            return None;
        }
        let old = &before[..end];
        for dropped in 0..old.len() {
            let kept = &old[dropped..];
            if kept.len() > after.len() {
                continue;
            }
            if &after[..kept.len()] == kept {
                return Some(kept.len() as i32);
            }
        }
        None
    }

    /// The lines as the output to show: no blank lines around it, no echo of
    /// the command, no indent they all share.
    pub fn cleaned(raw: &[String], command: &str) -> Option<String> {
        fn trim_blanks(lines: &[String]) -> &[String] {
            let start = lines
                .iter()
                .position(|line| !kt::is_blank(line))
                .unwrap_or(lines.len());
            let end = lines
                .iter()
                .rposition(|line| !kt::is_blank(line))
                .map_or(start, |last| last + 1);
            &lines[start..end.max(start)]
        }
        let mut lines = trim_blanks(raw);
        let typed = kt::trim(command);
        if let Some(first) = lines.first().map(|line| kt::trim(line)) {
            if first == typed || first == format!("› {typed}") {
                lines = trim_blanks(&lines[1..]);
            }
        }
        if lines.is_empty() {
            return None;
        }
        let leading = |line: &str| line.bytes().take_while(|&b| b == b' ').count();
        let indent = lines
            .iter()
            .filter(|line| kt::is_not_blank(line))
            .map(|line| leading(line))
            .min()
            .unwrap_or(0);
        let mut out: Vec<&str> = lines
            .iter()
            .map(|line| &line[indent.min(leading(line))..])
            .collect();
        if out.len() > Self::LINE_LIMIT as usize {
            out.truncate(Self::LINE_LIMIT as usize);
            out.push("…");
        }
        Some(out.join("\n"))
    }

    /// The commands `/ps` lists ("Background terminals", then `• sleep 240`
    /// per command); empty when none run, None for other output.
    pub fn background_commands(output: &str) -> Option<Vec<String>> {
        let lines: Vec<&str> = output.split('\n').map(kt::trim).collect();
        if lines.first() != Some(&"Background terminals") {
            return None;
        }
        Some(
            lines[1..]
                .iter()
                .filter_map(|line| line.strip_prefix("• "))
                .filter(|command| !command.starts_with("No background terminals"))
                .map(str::to_string)
                .collect(),
        )
    }

    // ---- Full-screen views ----

    /// The full-screen view on screen; None when there is none.
    pub fn page(screen: &str) -> Option<CodexCommandOutputPage> {
        let lines: Vec<String> = screen
            .split('\n')
            .map(|line| line.replace('\r', "").trim_end_matches(' ').to_string())
            .collect();
        let last = lines.iter().rposition(|line| !line.is_empty())?;
        if last < 2 || kt::trim(&lines[last]) != "q close" || !lines[last - 1].contains("to scroll")
        {
            return None;
        }
        let rule = last - 2;
        let percent = Self::percent(&lines[rule])?;
        let top = lines[..rule]
            .iter()
            .position(|line| Self::is_spaced_title(line))?;
        let mut body: Vec<String> = lines[top + 1..rule].to_vec();
        while body
            .last()
            .is_some_and(|line| line == "~" || line.is_empty())
        {
            body.pop();
        }
        let title = lines[top]
            .split('/')
            .map(|part| part.replace(' ', ""))
            .find(|part| !part.is_empty())
            .unwrap_or_default();
        Some(CodexCommandOutputPage {
            title,
            lines: body,
            percent,
        })
    }

    /// `/ D I F F / / / …`
    fn is_spaced_title(line: &str) -> bool {
        if !line.starts_with("/ ") {
            return false;
        }
        let Some(word) = line.split('/').map(kt::trim).find(|part| !part.is_empty()) else {
            return false;
        };
        // One UTF-16 unit each, as Kotlin counts a letter.
        word.split(' ').all(|letter| kt::utf16_len(letter) == 1)
    }

    /// `──── 31% ─` → 31.
    fn percent(line: &str) -> Option<i32> {
        if !line.starts_with('─') || !line.ends_with('─') {
            return None;
        }
        let before = &line[..line.rfind('%')?];
        // Kotlin's `isDigit()` on UTF-16 units: no digit outside the basic
        // plane.
        let digits_start = before
            .char_indices()
            .rev()
            .take_while(|&(_, c)| c.len_utf16() == 1 && kt::is_digit(c))
            .last()
            .map_or(before.len(), |(at, _)| at);
        kt::to_int_or_null(&before[digits_start..])
    }

    /// The pages read so far with the next one after them: a page scrolled
    /// down by fewer lines than it shows starts with lines already read.
    pub fn appending(page: &[String], read: &[String]) -> Vec<String> {
        let most = read.len().min(page.len());
        for overlap in (1..=most).rev() {
            if read[read.len() - overlap..] == page[..overlap] {
                return read.iter().chain(&page[overlap..]).cloned().collect();
            }
        }
        read.iter().chain(page).cloned().collect()
    }

    /// The text of a whole view, as read page by page.
    pub fn view_text(lines: &[String]) -> Option<String> {
        Self::cleaned(lines, "")
    }
}
