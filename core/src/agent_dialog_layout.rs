use crate::prelude::*;

/// A Claude Code dialog sorted into what a native card draws: a title, the
/// code or diff it asks about, its question, its choices and its key hints.
/// It is read from the same screen as the terminal card, and every line of
/// the dialog lands in one part, so the card shows all the terminal does.
/// A dialog that doesn't sort cleanly (no numbered choices, say) has no
/// layout and keeps the terminal card.
///
/// Widths count characters, not UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentDialogLayout {
    pub parts: Vec<AgentDialogLayoutPart>,
    pub choices: Vec<AgentDialogLayoutChoice>,
    pub footer: Option<String>,
}

impl AgentDialogLayout {
    /// The boxes a multi-select choice starts with, and whether each is ticked.
    const BOXES: &[(&str, bool)] = &[
        ("[ ] ", false),
        ("[✔] ", true),
        ("[✓] ", true),
        ("[x] ", true),
        ("[X] ", true),
    ];

    /// A dashed line, as `is_dashed` knows one.
    const DASHED: &str = "╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌";

    /// The marks a line of a list starts with.
    const LIST_MARKS: &[&str] = &["●", "•", "→", "⚠", "- ", "* ", "↳"];

    /// The keys a choice's button sends: its digit, or the arrows from the
    /// marked choice to it and Enter, as at the desk.
    pub fn keys(&self, choice: &AgentDialogLayoutChoice) -> Vec<String> {
        if let Some(key) = &choice.key {
            return vec![key.clone()];
        }
        let Some(marked) = self.choices.iter().find(|it| it.marked) else {
            return Vec::new();
        };
        let steps = choice.position - marked.position;
        let arrow = if steps > 0 { "down" } else { "up" };
        let mut keys = vec![arrow.to_string(); steps.unsigned_abs() as usize];
        keys.push("enter".to_string());
        keys
    }

    // ---- Reading Claude Code's screen ----

    /// The layout of the dialog on a blocked Claude Code's screen; None when
    /// it doesn't sort cleanly.
    pub fn claude(screen: &str) -> Option<AgentDialogLayout> {
        let region = AgentScreenText::dialog_region(screen);
        Self::claude_lines(
            &region.lines,
            AgentScreenText::rule_width(screen),
            region.after_rule,
        )
    }

    /// `top_shown`: the
    /// dialog starts under its rule, so its title is on the screen; without
    /// it, the top scrolled off.
    pub fn claude_lines(
        lines: &[String],
        width: Option<i32>,
        top_shown: bool,
    ) -> Option<AgentDialogLayout> {
        // A rule inside the list ("Chat about this" sits under one) sets a
        // choice apart, as a blank line does. The one under a plan with no room
        // for its end shuts what the dashed line over it opened.
        let mut dashed = 0;
        let shown: Vec<&str> = lines
            .iter()
            .map(|line| {
                dashed += i32::from(is_dashed(line));
                if !AgentScreenText::is_rule_line(line) {
                    line.as_str()
                } else if dashed == 1 && line.starts_with(' ') {
                    dashed += 1;
                    Self::DASHED
                } else {
                    ""
                }
            })
            .collect();
        let mut starts: Vec<(usize, ChoiceStart)> = shown
            .iter()
            .enumerate()
            .filter_map(|(index, line)| choice_start(line).map(|start| (index, start)))
            .collect();
        // What it asks about may be numbered as well (a workflow's phases):
        // the choices start at the last "1." down to the marked one.
        let marked = starts.iter().rposition(|(_, start)| start.marked);
        let until = marked.map_or(starts.len(), |marked| marked + 1);
        let first = starts[..until]
            .iter()
            .rposition(|(_, start)| start.number == Some(1));
        starts.drain(..first.unwrap_or(0));
        let (first_index, first) = starts.first()?;
        if first.number != Some(1) {
            return None;
        }
        for (offset, (_, start)) in starts.iter().enumerate() {
            if start.number != Some(offset as i32 + 1) {
                return None;
            }
        }
        if starts.iter().filter(|(_, start)| start.marked).count() > 1 {
            return None;
        }

        // The choices, each with the lines under it.
        let mut choices: Vec<AgentDialogLayoutChoice> = Vec::new();
        let mut current: Option<OpenChoice> = None;
        let mut apart = false;
        let mut end = shown.len();
        let mut index = *first_index;
        while index < shown.len() {
            let line = shown[index];
            if let Some(start) = choice_start(line) {
                close(&mut current, &mut choices, width);
                current = Some(OpenChoice::new(ChoiceStart { apart, ..start }));
                apart = false;
            } else if AgentText::trim_spaces(line).is_empty()
                || AgentScreenText::is_separator_line(line)
            {
                // A gap: the list goes on only if a choice comes next.
                let next = shown[index + 1..]
                    .iter()
                    .find(|line| !AgentText::trim_spaces(line).is_empty());
                if next.is_none_or(|next| choice_start(next).is_none()) {
                    end = index;
                    break;
                }
                apart = true;
            } else if let Some(open) = current.as_mut() {
                let indent = indentation(line);
                if indent >= open.start.label_column {
                    open.lines.push(line);
                } else if open.start.checked.is_some() && indent > open.start.indent {
                    // A multi-select list's "Next": under the boxes, not under
                    // a label.
                    close(&mut current, &mut choices, width);
                    let mut label = AgentText::trim_spaces(line);
                    let mark_end = AgentText::prefix_end(label, "❯");
                    if let Some(after) = mark_end {
                        label = AgentText::trim_spaces(&label[after..]);
                    }
                    current = Some(OpenChoice::new(ChoiceStart {
                        number: None,
                        marked: mark_end.is_some(),
                        indent,
                        label_column: indent + 1,
                        label: label.to_string(),
                        checked: None,
                        apart,
                    }));
                    apart = false;
                } else {
                    end = index;
                    break;
                }
            }
            index += 1;
        }
        close(&mut current, &mut choices, width);
        // "↓" on a choice: more of them are out of sight, so the arrows to one
        // without a digit can't be counted. It stays among the words below.
        let goes_on = shown[*first_index..end]
            .iter()
            .any(|line| AgentText::trim_spaces(line).starts_with('↓'));
        let mut unreached: Vec<String> = Vec::new();
        if goes_on {
            let (reached, without): (Vec<_>, Vec<_>) =
                choices.into_iter().partition(|it| it.key.is_some());
            choices = reached;
            unreached = without.into_iter().map(|it| it.label).collect();
        }
        if choices.is_empty() {
            return None;
        }

        let footer_lines: Vec<&str> = shown[end..]
            .iter()
            .map(|line| AgentText::trim_spaces(line))
            .filter(|line| !line.is_empty() && !AgentScreenText::is_separator_line(line))
            .collect();
        if !footer_lines.is_empty() {
            unreached.push(join(&footer_lines, width, false));
        }
        let footer = (!unreached.is_empty()).then(|| unreached.join("\n"));

        let parts = head_parts(&shown[..*first_index], width, top_shown);
        Some(AgentDialogLayout {
            parts,
            choices,
            footer,
        })
    }
}

// ---- The head: title, code, question ----

fn head_parts(head: &[&str], width: Option<i32>, top_shown: bool) -> Vec<AgentDialogLayoutPart> {
    let mut lines = trim_blank(head);
    let mut parts = Vec::new();
    let has_tabs = lines.first().is_some_and(|line| is_tabs(line));
    if let Some(first_line) = lines.first().filter(|_| has_tabs) {
        parts.push(AgentDialogLayoutPart::Tabs {
            text: AgentText::trim_spaces(first_line).to_string(),
        });
        lines = &lines[1..];
    }
    let dashed: Vec<usize> = (0..lines.len())
        .filter(|&index| is_dashed(lines[index]))
        .collect();
    let mut before: &[&str] = &[];
    let mut code: Vec<&str> = Vec::new();
    let after: Vec<&str>;
    let open = dashed.first().copied();
    match (open, dashed.last().copied()) {
        (Some(open), Some(shut)) if open != shut => {
            // Claude Code puts what it asks about between two dashed lines.
            before = &lines[..open];
            code = lines[open + 1..shut]
                .iter()
                .map(|&line| if is_dashed(line) { "" } else { line })
                .collect();
            after = lines[shut + 1..].to_vec();
        }
        _ => {
            // Older versions draw one dashed line under it, or none; their
            // code is the run of numbered (diff) or gutter (│) lines. With
            // one dashed line whose top scrolled off, all above it is code.
            let upper: &[&str] = open.map_or(lines, |open| &lines[..open]);
            let lower: &[&str] = open.map_or(&[], |open| &lines[open + 1..]);
            // With the top scrolled off, only a gutter tells code from the
            // words under it: a command's line may well start with a digit.
            let top_known = top_shown || dashed.is_empty();
            let (first, last) = if top_known {
                (
                    upper.iter().position(|line| is_code_line(line)),
                    upper.iter().rposition(|line| is_code_line(line)),
                )
            } else {
                (
                    upper.iter().position(|line| !is_blank(line)),
                    upper.iter().rposition(|line| is_gutter_line(line)),
                )
            };
            match (first, last) {
                (Some(first), Some(last))
                    if first <= last
                        && !(dashed.is_empty()
                            && upper[last + 1..].iter().all(|line| is_blank(line))) =>
                {
                    before = &upper[..first];
                    code = upper[first..=last].to_vec();
                    // The dashed line ends a block, as a blank line does.
                    let mut below = upper[last + 1..].to_vec();
                    if !dashed.is_empty() {
                        below.push("");
                    }
                    below.extend_from_slice(lower);
                    after = below;
                }
                _ if !dashed.is_empty() => {
                    code = upper.to_vec();
                    after = lower.to_vec();
                }
                // A gutter right above the choices marks the question, not
                // code.
                _ => after = lines.to_vec(),
            }
        }
    }

    // Above the code: the title, then lines that say what it is.
    for (number, block) in blocks(before)
        .iter()
        .map(|block| ungutter(block))
        .enumerate()
    {
        if number == 0 {
            if let Some(first) = block.first() {
                parts.push(title(first));
            }
            if block.len() > 1 {
                parts.push(AgentDialogLayoutPart::Text {
                    text: join(&block[1..], width, true),
                });
            }
        } else {
            parts.push(AgentDialogLayoutPart::Text {
                text: join(&block, width, true),
            });
        }
    }
    let trimmed_code = ungutter(trim_blank(&code));
    if !trimmed_code.is_empty() {
        parts.push(AgentDialogLayoutPart::Code {
            lines: code_lines(&trimmed_code),
        });
    }

    // Below it: words, and the question right above the choices.
    let mut rest: Vec<Vec<String>> = blocks(&after).iter().map(|block| ungutter(block)).collect();
    let question = rest.pop();
    if dashed.is_empty()
        && before.is_empty()
        && let Some([heading]) = rest.first().map(Vec::as_slice)
        && is_heading(heading, top_shown && !has_tabs)
    {
        // "Review your answers", "Accessing workspace:": a heading over
        // the rest.
        parts.push(title(heading));
        rest.remove(0);
    }
    for block in &rest {
        parts.push(AgentDialogLayoutPart::Text {
            text: join(block, width, true),
        });
    }
    if let Some(question) = question {
        if question.iter().any(|line| is_list_line(line)) {
            // A list ("● Which platforms…? → Android") keeps its lines.
            let text = question
                .iter()
                .map(|line| AgentText::trim_spaces(line))
                .collect::<Vec<_>>()
                .join("\n");
            parts.push(AgentDialogLayoutPart::Text { text });
        } else {
            let text = join(&question, width, true);
            // Where the title asks ("Run a dynamic workflow?"), these are
            // words about it.
            let title_asks = parts.iter().any(|part| {
                matches!(part, AgentDialogLayoutPart::Title { text, .. } if text.ends_with('?'))
            });
            parts.push(if title_asks && !text.ends_with('?') {
                AgentDialogLayoutPart::Text { text }
            } else {
                AgentDialogLayoutPart::Question { text }
            });
        }
    }
    parts
}

// ---- Choices ----

/// A choice's first line: `❯ 1. Yes`, `  2. [✔] Android`.
struct ChoiceStart {
    number: Option<i32>,
    marked: bool,
    /// Where the line's marker or digit stands, in characters.
    indent: usize,
    /// Where its label starts: lines indented this far belong to it.
    label_column: usize,
    label: String,
    checked: Option<bool>,
    apart: bool,
}

/// A choice being read, with the lines under it so far.
struct OpenChoice<'a> {
    start: ChoiceStart,
    lines: Vec<&'a str>,
}

impl OpenChoice<'_> {
    fn new(start: ChoiceStart) -> Self {
        OpenChoice {
            start,
            lines: Vec::new(),
        }
    }
}

/// The open choice joins the list.
fn close(
    current: &mut Option<OpenChoice>,
    choices: &mut Vec<AgentDialogLayoutChoice>,
    width: Option<i32>,
) {
    let Some(open) = current.take() else {
        return;
    };
    let position = choices.len() as i32;
    choices.push(make_choice(
        &open.start,
        &open.lines,
        width,
        open.start.apart,
        position,
    ));
}

/// `❯ 1. Yes`, `  2. [✔] Android`, and in a low window `↓ 3. No`, where the list
/// goes on.
fn choice_start(line: &str) -> Option<ChoiceStart> {
    let characters = AgentText::characters(line);
    let mut index = 0;
    while index < characters.len() && characters[index] == " " {
        index += 1;
    }
    let indent = index;
    let mut marked = false;
    if index < characters.len() && matches!(characters[index], "❯" | "↑" | "↓") {
        marked = characters[index] == "❯";
        index += 1;
        while index < characters.len() && characters[index] == " " {
            index += 1;
        }
    }
    let digits_start = index;
    while index < characters.len() && matches!(characters[index].as_bytes(), [b'0'..=b'9']) {
        index += 1;
    }
    if index == digits_start
        || index - digits_start > 2
        || index + 1 >= characters.len()
        || characters[index] != "."
        || characters[index + 1] != " "
    {
        return None;
    }
    let number: i32 = characters[digits_start..index].concat().parse().ok()?;
    index += 2;
    let mut label = characters[index..].concat();
    let mut checked = None;
    for &(mark, value) in AgentDialogLayout::BOXES {
        let Some(after) = AgentText::prefix_end(&label, mark) else {
            continue;
        };
        checked = Some(value);
        label = label[after..].to_string();
        index += AgentText::characters(mark).len();
        break;
    }
    Some(ChoiceStart {
        number: Some(number),
        marked,
        indent,
        label_column: index,
        label,
        checked,
        apart: false,
    })
}

static HINT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r" \(((?:shift|ctrl|alt|option|cmd|meta)\+[a-z0-9]+|esc|tab|enter|space)\)$")
        .expect("HINT is a valid pattern")
});

fn make_choice(
    start: &ChoiceStart,
    continuation: &[&str],
    width: Option<i32>,
    set_apart: bool,
    position: i32,
) -> AgentDialogLayoutChoice {
    // A label the terminal wrapped goes on under itself; anything after that
    // is the option's description.
    let mut label_lines: Vec<&str> = vec![&start.label];
    let mut last_full = is_full(
        &(" ".repeat(start.label_column) + &start.label),
        continuation.first().copied(),
        width,
    );
    let mut detail_lines: Vec<&str> = Vec::new();
    for (offset, &line) in continuation.iter().enumerate() {
        if detail_lines.is_empty() && last_full {
            label_lines.push(AgentText::trim_spaces(line));
            last_full = is_full(line, continuation.get(offset + 1).copied(), width);
        } else {
            detail_lines.push(line);
        }
    }
    let mut label = String::new();
    for line in label_lines {
        go_on(&mut label, line);
    }
    let mut hint = None;
    let found = HINT.find(&label).map(|found| {
        (
            found.range(),
            found.as_str()[2..found.len() - 1].to_string(),
        )
    });
    if let Some((range, key)) = found {
        hint = Some(key);
        label.replace_range(range, "");
    }
    let mut note = None;
    if let Some(dot) = AgentText::index_of(&label, " · ") {
        note = Some(label[dot + " · ".len()..].to_string());
        label.truncate(dot);
    }
    let detail = (!detail_lines.is_empty()).then(|| join(&detail_lines, width, true));
    AgentDialogLayoutChoice {
        key: start.number.map(|number| number.to_string()),
        label,
        note,
        hint,
        detail,
        marked: start.marked,
        checked: start.checked,
        set_apart,
        position,
    }
}

// ---- Lines ----

static TITLE_GAP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(" {3,}").expect("TITLE_GAP is a valid pattern"));

fn title(line: &str) -> AgentDialogLayoutPart {
    // Claude Code puts a hint at the far end of some titles ("Fetch · from
    // the web-fetch agent      ctrl+x r to report unwanted prompt").
    let trimmed = AgentText::trim_spaces(line);
    match TITLE_GAP.find(trimmed) {
        None => AgentDialogLayoutPart::Title {
            text: trimmed.to_string(),
            note: None,
        },
        Some(gap) => AgentDialogLayoutPart::Title {
            text: trimmed[..gap.start()].to_string(),
            note: Some(trimmed[gap.end()..].to_string()),
        },
    }
}

fn code_lines(lines: &[String]) -> Vec<AgentDialogLayoutCodeLine> {
    let indent = lines
        .iter()
        .filter(|line| !AgentText::trim_spaces(line).is_empty())
        .map(|line| indentation(line))
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|line| {
            // The indent is spaces that stand alone, one character each; a
            // blank line is spaces and tabs only. The cut counts UTF-16 units.
            let text = if text::utf16_len(line) >= indent {
                line[text::utf16_to_byte(line, indent)..].to_string()
            } else {
                AgentText::trim_spaces(line).to_string()
            };
            // A diff line: its number, then - or +.
            match diff_mark(line) {
                Some('-') => AgentDialogLayoutCodeLine::Removed { text },
                Some('+') => AgentDialogLayoutCodeLine::Added { text },
                _ => AgentDialogLayoutCodeLine::Plain { text },
            }
        })
        .collect()
}

/// The mark after a diff line's number: `-` or `+` where the line reads
/// `^\s*\d+ -` or `^\s*\d+ \+`, with ICU's `\s` and `\d`; otherwise None.
fn diff_mark(line: &str) -> Option<char> {
    let mut chars = line.chars().peekable();
    while chars.next_if(|&c| is_pattern_space(c)).is_some() {}
    let mut digits = 0;
    while chars.next_if(|&c| is_unit_digit(c)).is_some() {
        digits += 1;
    }
    if digits == 0 || chars.next() != Some(' ') {
        return None;
    }
    chars.next().filter(|&c| c == '-' || c == '+')
}

/// ICU's `\s`: `[\t\n\f\r\p{Z}]`.
fn is_pattern_space(ch: char) -> bool {
    matches!(
        ch,
        '\t' | '\n' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// A digit on one UTF-16 unit: half of a surrogate pair is no digit.
fn is_unit_digit(ch: char) -> bool {
    ch.len_utf16() == 1 && ch.is_ascii_digit()
}

/// Lines joined again where the terminal wrapped them. Prose joins every
/// line of a block except one that starts an item of a list, numbered or
/// not; a key hint line joins only lines the terminal filled.
fn join<S: AsRef<str>>(lines: &[S], width: Option<i32>, prose: bool) -> String {
    let mut out = String::new();
    for (index, raw) in lines.iter().enumerate() {
        let raw = raw.as_ref();
        let line = AgentText::trim_spaces(raw);
        if index == 0 {
            out.push_str(line);
            continue;
        }
        let wrapped = if prose {
            !is_list_line(raw) && !is_numbered(line)
        } else {
            is_full(lines[index - 1].as_ref(), Some(raw), width)
        };
        if wrapped {
            go_on(&mut out, line);
        } else {
            out.push('\n');
            out.push_str(line);
        }
    }
    out
}

/// A line goes on where the terminal wrapped it. Wide text breaks between any
/// two characters, with no space there to put back.
fn go_on(text: &mut String, line: &str) {
    let wide = |c: char| ClaudeScreens::display_width(c.encode_utf8(&mut [0; 4])) > 1;
    let broken =
        text.chars().next_back().is_some_and(wide) && line.chars().next().is_some_and(wide);
    if !text.is_empty() && !broken {
        text.push(' ');
    }
    text.push_str(line);
}

/// Whether the terminal moved to a new line because this one was full: the
/// next line's first word would not have fitted, or its first character where
/// that is a wide one. Claude Code leaves two columns at the right free.
fn is_full(line: &str, next: Option<&str>, width: Option<i32>) -> bool {
    let (Some(width), Some(next)) = (width, next) else {
        return false;
    };
    let next = AgentText::trim_spaces(next);
    let Some(next) = ClaudeScreens::next_unit_width(next) else {
        return false;
    };
    ClaudeScreens::display_width(line) + next > width - 2
}

fn blocks<'a>(lines: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut out = Vec::new();
    let mut block = Vec::new();
    for &line in lines {
        if AgentText::trim_spaces(line).is_empty() {
            if !block.is_empty() {
                out.push(std::mem::take(&mut block));
            }
        } else {
            block.push(line);
        }
    }
    if !block.is_empty() {
        out.push(block);
    }
    out
}

fn trim_blank<'a, 'b>(lines: &'b [&'a str]) -> &'b [&'a str] {
    let end = lines
        .iter()
        .rposition(|line| !AgentText::trim_spaces(line).is_empty())
        .map_or(0, |last| last + 1);
    let lines = &lines[..end];
    let start = lines
        .iter()
        .position(|line| !AgentText::trim_spaces(line).is_empty())
        .unwrap_or(lines.len());
    &lines[start..]
}

/// How many spaces start the line, each a character of its own. Spaces are
/// one byte, so the count is also a byte offset.
fn indentation(line: &str) -> usize {
    let mut count = 0;
    while line.as_bytes().get(count) == Some(&b' ') && AgentText::is_boundary(line, count + 1) {
        count += 1;
    }
    count
}

fn is_blank(line: &str) -> bool {
    AgentText::trim_spaces(line).is_empty()
}

/// A line of what a dialog asks about, as older versions draw it: a diff's
/// numbered line (`  12 -  let …`, `  1 hi`) or a gutter line (`│ …`).
/// Matches `^\s*(\d+( |$)|│)`, with ICU's `\s` and `\d`.
fn is_code_line(line: &str) -> bool {
    let mut chars = line.chars().peekable();
    while chars.next_if(|&c| is_pattern_space(c)).is_some() {}
    if chars.peek() == Some(&'│') {
        return true;
    }
    let mut digits = 0;
    while chars.next_if(|&c| is_unit_digit(c)).is_some() {
        digits += 1;
    }
    digits > 0 && matches!(chars.next(), None | Some(' '))
}

fn is_gutter_line(line: &str) -> bool {
    AgentText::has_prefix(AgentText::trim_spaces(line), "│")
}

/// The lines without the gutter (`│ `) the terminal draws down their left
/// side, when every line has it; the native card draws a block instead.
fn ungutter(lines: &[&str]) -> Vec<String> {
    let mut filled = lines.iter().filter(|line| !is_blank(line)).peekable();
    if filled.peek().is_none() || !filled.all(|line| is_gutter_line(line)) {
        return lines.iter().map(|line| line.to_string()).collect();
    }
    lines
        .iter()
        .map(|&line| {
            let Some(bar) = AgentText::first_index(line, '│') else {
                return line.to_string();
            };
            let mut rest = &line[bar + '│'.len_utf8()..];
            if rest.starts_with(' ') && AgentText::is_boundary(rest, 1) {
                rest = &rest[1..];
            }
            format!("{}{rest}", &line[..bar])
        })
        .collect()
}

fn is_dashed(line: &str) -> bool {
    AgentScreenText::is_separator_line(line) && !AgentScreenText::is_rule_line(line)
}

fn is_tabs(line: &str) -> bool {
    AgentText::contains(line, "☐")
        || AgentText::contains(line, "☒")
        || AgentText::contains(line, "✔ Submit")
}

fn is_list_line(line: &str) -> bool {
    let trimmed = AgentText::trim_spaces(line);
    AgentDialogLayout::LIST_MARKS
        .iter()
        .any(|mark| AgentText::has_prefix(trimmed, mark))
}

/// An item of a numbered list: "2. Check".
fn is_numbered(line: &str) -> bool {
    line.split_once(". ").is_some_and(|(number, _)| {
        matches!(number.len(), 1 | 2) && number.bytes().all(|digit| digit.is_ascii_digit())
    })
}

/// A short line that heads what follows: "Review your answers". The first
/// line under a dialog's rule may ask, too: "Run a dynamic workflow?".
fn is_heading(line: &str, may_ask: bool) -> bool {
    let trimmed = AgentText::trim_spaces(line);
    let words = AgentText::split(trimmed, ' ', true);
    if words.is_empty() || words.len() > 6 {
        return false;
    }
    let last = AgentText::last(trimmed);
    !last.is_empty() && last != "." && last != "!" && (may_ask || last != "?")
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentDialogLayoutChoice {
    /// The digit that picks it; None for an entry without one (a
    /// multi-select question's "Next"), which the arrows reach.
    pub key: Option<String>,
    pub label: String,
    /// What follows " · " in its line ("auto mode handles these prompts for
    /// you").
    pub note: Option<String>,
    /// The key its line names last: "shift+tab" for "(shift+tab)".
    pub hint: Option<String>,
    /// The lines under it: an option's description.
    pub detail: Option<String>,
    /// The terminal's marker (❯) is on it: Enter picks it.
    pub marked: bool,
    /// A multi-select box: false for `[ ]`, true for `[✔]`; None without one.
    pub checked: Option<bool>,
    /// A rule sets it apart from the choices above ("Chat about this").
    pub set_apart: bool,
    /// Its place in the list, entries without a digit included.
    pub position: i32,
}

impl AgentDialogLayoutChoice {
    /// The required fields; the rest are empty or false.
    pub fn new(key: Option<&str>, label: &str, position: i32) -> Self {
        AgentDialogLayoutChoice {
            key: key.map(str::to_string),
            label: label.to_string(),
            note: None,
            hint: None,
            detail: None,
            marked: false,
            checked: None,
            set_apart: false,
            position,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentDialogLayoutCodeLine {
    Plain { text: String },
    Added { text: String },
    Removed { text: String },
}

impl AgentDialogLayoutCodeLine {
    pub fn text(&self) -> &str {
        match self {
            AgentDialogLayoutCodeLine::Plain { text }
            | AgentDialogLayoutCodeLine::Added { text }
            | AgentDialogLayoutCodeLine::Removed { text } => text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentDialogLayoutPart {
    /// AskUserQuestion's tabs: "☐ Cache size", "←  ☒ Platforms  ☐ Eviction  ✔
    /// Submit  →".
    Tabs { text: String },
    /// "Edit file"; the note is what the line puts at its far end.
    Title { text: String, note: Option<String> },
    /// Words, wrapped lines joined again.
    Text { text: String },
    /// Lines as the terminal shows them: a diff, a command.
    Code {
        lines: Vec<AgentDialogLayoutCodeLine>,
    },
    /// What the choices answer, right above them.
    Question { text: String },
}

/// A blocked agent's dialog: its text as the terminal card shows it, and its
/// native layout when it has one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentDialogRead {
    pub text: String,
    pub layout: Option<AgentDialogLayout>,
}
