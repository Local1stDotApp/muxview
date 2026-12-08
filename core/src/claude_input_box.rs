// Port of agent/ClaudeInputBox.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G3

use crate::prelude::*;

/// Claude Code's own input box, read off its screen; Codex's box is read into
/// the same shape (`CodexScreens::input_box`) and emptied the same way.
/// Mirrors `ClaudeInputBox` on iOS.
///
/// Herdr types a message after whatever the box already holds, and Claude
/// Code puts a message back in the box when it is stopped before it answers.
/// A message sent from the phone after a stop would go out with the stopped
/// one in front of it, so the box is read, and emptied, before each message.
///
/// Claude Code 2.1.3xx draws the box as a `❯` line between two full-width
/// rules above its footer, with the lines after the first indented by two
/// spaces. An empty box may show a hint in dim text (`❯ Try "how does
/// <filepath> work?"`) or the next message Claude Code suggests, which the
/// ANSI read tells apart from typed text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeInputBox {
    /// What the box holds, a line break between its screen lines. A line the
    /// box wrapped reads as two, so this is close to what was typed, not it.
    pub text: String,
    /// Screen lines the text takes.
    pub lines: i32,
    /// The next message Claude Code suggests, in dim text in the empty box,
    /// which its Tab takes; None when the box holds nothing but a hint.
    pub suggestion: Option<String>,
}

impl ClaudeInputBox {
    /// Hints Claude Code puts in the box that are not typed text.
    const HINTS: &[&str] = &[
        "Press up to edit queued messages",
        "Taking your message back",
        "Message @",
    ];

    /// The required fields; `suggestion` takes its Kotlin default.
    pub fn new(text: &str, lines: i32) -> Self {
        ClaudeInputBox {
            text: text.to_string(),
            lines,
            suggestion: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The box shows a paste or an image by a stand-in (`[Pasted text #2 +40
    /// lines]`, `[Image #1]`), not by its text.
    pub fn has_stand_ins(&self) -> bool {
        STAND_IN.is_match(&self.text)
    }

    /// Whether the box shows `typed`, as far as a screen can: wrapping moves
    /// line breaks and spaces, and a stand-in may hide any part.
    pub fn shows(&self, typed: &str) -> bool {
        let wanted = squeezed(typed);
        if wanted.is_empty() {
            return self.is_empty();
        }
        let stand_ins: Vec<_> = STAND_IN.find_iter(&self.text).collect();
        let (Some(first), Some(last)) = (stand_ins.first(), stand_ins.last()) else {
            return squeezed(&self.text) == wanted;
        };
        let head = squeezed(&self.text[..first.start()]);
        let tail = squeezed(&self.text[last.end()..]);
        kt::utf16_len(&wanted) >= kt::utf16_len(&head) + kt::utf16_len(&tail)
            && wanted.starts_with(&head)
            && wanted.ends_with(&tail)
    }

    /// Keys that empty the box: to the end of the line, then each line cut back
    /// to its start and joined to the one above. Spare presses do nothing on an
    /// empty box. (Ctrl+C would empty it at once, but it also arms "Press
    /// Ctrl-C again to exit".)
    pub fn clearing_keys(&self) -> Vec<String> {
        let mut keys = vec!["ctrl+e".to_string()];
        for _ in 0..self.lines.max(1) {
            keys.push("ctrl+u".to_string());
            keys.push("backspace".to_string());
        }
        keys.push("ctrl+u".to_string());
        keys
    }

    /// What to type so the Enter after it sends `text`. While the cursor sits
    /// on an `@` path to a file that exists, Claude Code offers to complete
    /// it, and Enter takes the completion, so a message that ends on a
    /// mention (an attached image's `@/tmp/…`) stayed in the box. A space
    /// after it closes the offer; the log keeps the message without the
    /// space.
    pub fn submittable(text: &str) -> String {
        let Some(last) = text.chars().next_back() else {
            return text.to_string();
        };
        if kt::is_whitespace(last) {
            return text.to_string();
        }
        // Java's `\s+`: the last word after the last run of ASCII whitespace.
        let word = text.rsplit(is_java_space).next().unwrap_or(text);
        if word.starts_with('@') {
            format!("{text} ")
        } else {
            text.to_string()
        }
    }

    /// Dim text in an empty box that Claude Code offers as the next message
    /// (2.1.337 calls it a prompt suggestion), or None for one of the hints
    /// it shows there instead: the example a new session starts with (`Try
    /// "refactor <filepath>"`), which its Tab doesn't take, and the notes
    /// about queued messages, a message being taken back or a teammate being
    /// viewed.
    pub fn suggestion(dim: &str) -> Option<String> {
        let text = AgentText::trim_spaces(dim);
        if text.is_empty() || text.starts_with("Try \"") {
            return None;
        }
        if Self::HINTS.iter().any(|hint| text.starts_with(hint)) {
            return None;
        }
        Some(text.to_string())
    }

    /// A screen read with `--format ansi`, without its styling.
    pub fn plain_text(screen: &str) -> String {
        screen
            .split('\n')
            .map(|line| StyledLine::new(line).plain)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The box on a screen read with `--format ansi`; None when the screen
    /// shows no box (a dialog, a menu over it, another program).
    pub fn parse(screen: &str) -> Option<ClaudeInputBox> {
        let rows: Vec<StyledLine> = screen.split('\n').map(StyledLine::new).collect();
        let bottom = rows.iter().rposition(StyledLine::is_rule)?;
        let top = rows[..bottom].iter().rposition(StyledLine::is_rule)?;
        if bottom - top <= 1 {
            return None;
        }
        let inside = &rows[top + 1..bottom];
        let first = inside.first()?;
        if !first.plain.starts_with('❯') {
            return None;
        }

        // The prompt mark and the space after it (Claude Code draws a no-break space).
        let start = if matches!(first.plain.chars().nth(1), Some(' ' | '\u{A0}')) {
            2
        } else {
            1
        };
        let mut texts = vec![first.text(start)];
        for row in &inside[1..] {
            // Every line after the first sits under the text, two columns in.
            if !row.plain.is_empty()
                && !row.plain.chars().take(2).all(|c| c == ' ' || c == '\u{A0}')
            {
                return None;
            }
            texts.push(row.text(2));
        }
        // An empty box shows a hint or a suggested message in dim text, over
        // more than one line when it is long.
        if first.is_dim_only(start)
            && inside[1..]
                .iter()
                .all(|row| kt::is_blank(&row.plain) || row.is_dim_only(2))
        {
            let head = &first.plain[kt::utf16_to_byte(&first.plain, start as usize)..];
            let shown = std::iter::once(head)
                .chain(inside[1..].iter().map(|row| row.plain.as_str()))
                .map(AgentText::trim_spaces)
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            return Some(ClaudeInputBox {
                text: String::new(),
                lines: 1,
                suggestion: Self::suggestion(&shown),
            });
        }
        while texts.last().is_some_and(String::is_empty) {
            texts.pop();
        }
        Some(ClaudeInputBox::new(&texts.join("\n"), inside.len() as i32))
    }
}

// Codex shows a long paste as `[Pasted Content 1520 chars]`.
static STAND_IN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\[(?:Pasted text #[0-9]+(?: \+[0-9]+ lines)?|Pasted text|Pasted Content [0-9]+ chars|Image #[0-9]+)\]",
    )
    .expect("STAND_IN is a valid pattern")
});

fn squeezed(text: &str) -> String {
    text.chars().filter(|&c| !kt::is_whitespace(c)).collect()
}

/// Java's `\s`: ASCII whitespace only.
fn is_java_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r')
}

/// `Char.isWhitespace()` on one UTF-16 unit: half of a surrogate pair is not.
fn is_whitespace_unit(unit: u16) -> bool {
    char::from_u32(u32::from(unit)).is_some_and(kt::is_whitespace)
}

/// One screen line with its colours taken out, keeping which characters were
/// dim and which were in reverse video (Claude Code's cursor). Codex's screens
/// are read with it too (`CodexScreens::input_is_empty`). Kotlin builds it from
/// the raw line in its constructor; the owner ports that as `StyledLine::new`.
pub struct StyledLine {
    pub plain: String,
    dim: Vec<bool>,
    inverse: Vec<bool>,
    /// Drawn in the terminal's grey (bright black, `38;5;8` or `90`), as the
    /// Antigravity CLI draws the hint in an empty box.
    grey: Vec<bool>,
}

impl StyledLine {
    /// Reads one raw screen line. The flags are kept per UTF-16 unit, as the
    /// Kotlin indexes them; a half of a surrogate pair that an escape cut off
    /// reads as U+FFFD, one unit like it.
    pub fn new(raw: &str) -> Self {
        let raw: Vec<u16> = raw.encode_utf16().collect();
        let mut text: Vec<u16> = Vec::with_capacity(raw.len());
        let mut dim = Vec::with_capacity(raw.len());
        let mut inverse = Vec::with_capacity(raw.len());
        let mut grey = Vec::with_capacity(raw.len());
        let mut is_dim = false;
        let mut is_inverse = false;
        let mut is_grey = false;
        let mut index = 0;
        while index < raw.len() {
            let unit = raw[index];
            if unit != ESC {
                if unit != u16::from(b'\r') {
                    text.push(unit);
                    dim.push(is_dim);
                    inverse.push(is_inverse);
                    grey.push(is_grey);
                }
                index += 1;
                continue;
            }
            index += 1;
            let Some(&kind) = raw.get(index) else {
                break;
            };
            if kind == u16::from(b'[') {
                index += 1;
                let mut parameters: Vec<u16> = Vec::new();
                let mut last = None;
                while index < raw.len() {
                    let next = raw[index];
                    index += 1;
                    if (0x40..=0x7E).contains(&next) {
                        last = Some(next);
                        break;
                    }
                    parameters.push(next);
                }
                if last != Some(u16::from(b'm')) {
                    continue;
                }
                let parameters = String::from_utf16_lossy(&parameters);
                let codes: Vec<i32> = parameters
                    .split(';')
                    .map(|code| kt::to_int_or_null(code).unwrap_or(0))
                    .collect();
                let mut at = 0;
                while at < codes.len() {
                    match codes[at] {
                        0 => {
                            is_dim = false;
                            is_inverse = false;
                            is_grey = false;
                        }
                        2 => is_dim = true,
                        22 => is_dim = false,
                        7 => is_inverse = true,
                        27 => is_inverse = false,
                        90 => is_grey = true,
                        30..=37 | 39 | 91..=97 => is_grey = false,
                        38 => {
                            is_grey =
                                at + 2 < codes.len() && codes[at + 1] == 5 && codes[at + 2] == 8;
                            if let Some(&form) = codes.get(at + 1) {
                                at += colour_length(form);
                            }
                        }
                        // A colour; 5;n or 2;r;g;b follows.
                        48 | 58 => {
                            if let Some(&form) = codes.get(at + 1) {
                                at += colour_length(form);
                            }
                        }
                        _ => {}
                    }
                    at += 1;
                }
            } else if kind == u16::from(b']') {
                // A title or a link, up to BEL or ESC \.
                index += 1;
                while index < raw.len() {
                    let next = raw[index];
                    index += 1;
                    if next == 0x07 {
                        break;
                    }
                    if next == ESC {
                        index += 1;
                        break;
                    }
                }
            } else {
                index += 1;
            }
        }
        // The screen pads its lines; the padding is not text.
        let mut end = text.len();
        while end > 0 && (text[end - 1] == u16::from(b' ') || text[end - 1] == 0xA0) {
            end -= 1;
        }
        text.truncate(end);
        dim.truncate(end);
        inverse.truncate(end);
        grey.truncate(end);
        StyledLine {
            plain: String::from_utf16_lossy(&text),
            dim,
            inverse,
            grey,
        }
    }

    pub fn is_rule(&self) -> bool {
        let mut marks = 0;
        for c in self.plain.chars().filter(|&c| c != ' ') {
            if c != '─' {
                return false;
            }
            marks += 1;
        }
        marks >= 20
    }

    /// The text from the UTF-16 offset `start` on, no-break spaces as spaces.
    pub fn text(&self, start: i32) -> String {
        let start = usize::try_from(start).unwrap_or(0);
        if start >= kt::utf16_len(&self.plain) {
            return String::new();
        }
        self.plain[kt::utf16_to_byte(&self.plain, start)..].replace('\u{A0}', " ")
    }

    /// The text from `start` on is dim or grey: a hint, not typed text.
    pub fn is_faint_only(&self, start: i32) -> bool {
        let start = usize::try_from(start).unwrap_or(0);
        let mut saw_faint = false;
        for (index, unit) in self.plain.encode_utf16().enumerate().skip(start) {
            if is_whitespace_unit(unit) {
                continue;
            }
            if !(flag(&self.dim, index) || flag(&self.grey, index)) {
                return false;
            }
            saw_faint = true;
        }
        saw_faint
    }

    /// The text from `start` on is dim, but for the cursor on its first
    /// character.
    pub fn is_dim_only(&self, start: i32) -> bool {
        let start = usize::try_from(start).unwrap_or(0);
        let mut saw_dim = false;
        for (index, unit) in self.plain.encode_utf16().enumerate().skip(start) {
            if is_whitespace_unit(unit) {
                continue;
            }
            if flag(&self.dim, index) {
                saw_dim = true;
            } else if !(index == start && flag(&self.inverse, index)) {
                return false;
            }
        }
        saw_dim
    }
}

const ESC: u16 = 0x1B;

/// How many codes a colour's form takes after it: `5;n` or `2;r;g;b`.
fn colour_length(form: i32) -> usize {
    match form {
        5 => 2,
        2 => 4,
        _ => 0,
    }
}

fn flag(flags: &[bool], index: usize) -> bool {
    flags.get(index).copied().unwrap_or(false)
}
