// Port of agent/transcript/MarkdownDocument.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G2

use crate::prelude::*;

/// Block structure of an agent's Markdown answer. Inline markup stays in the
/// block text; `MarkdownInline` splits it into styled runs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MarkdownBlock {
    Heading(MarkdownBlockHeading),
    Paragraph {
        text: String,
    },
    ListItem(MarkdownBlockListItem),
    Code {
        language: Option<String>,
        text: String,
    },
    Quote {
        text: String,
    },
    Rule,
    Table {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
    },
}

/// `MarkdownBlock.Heading`, a struct of its own: the parser returns one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MarkdownBlockHeading {
    pub level: i32,
    pub text: String,
}

/// `MarkdownBlock.ListItem`, a struct of its own: the parser returns one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MarkdownBlockListItem {
    pub depth: i32,
    pub marker: MarkdownBlockMarker,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MarkdownBlockMarker {
    Bullet,
    Ordered {
        number: String,
    },
    /// A GitHub task item; `line` is the zero-based source line.
    Task {
        checked: bool,
        line: i32,
    },
}

pub struct MarkdownDocument;

impl MarkdownDocument {
    pub fn parse(source: &str) -> Vec<MarkdownBlock> {
        let source = source.replace("\r\n", "\n");
        let lines: Vec<&str> = source.split('\n').collect();
        let mut blocks: Vec<MarkdownBlock> = Vec::new();
        let mut paragraph: Vec<String> = Vec::new();
        let mut quote: Vec<String> = Vec::new();

        fn flush(
            blocks: &mut Vec<MarkdownBlock>,
            paragraph: &mut Vec<String>,
            quote: &mut Vec<String>,
        ) {
            if !paragraph.is_empty() {
                blocks.push(MarkdownBlock::Paragraph {
                    text: paragraph.join(" "),
                });
                paragraph.clear();
            }
            if !quote.is_empty() {
                blocks.push(MarkdownBlock::Quote {
                    text: quote.join(" "),
                });
                quote.clear();
            }
        }

        let mut index = 0;
        while index < lines.len() {
            let raw = lines[index];
            let trimmed = trim_blanks(raw);

            if let Some(fence) = Self::fence_marker(trimmed) {
                flush(&mut blocks, &mut paragraph, &mut quote);
                // The fence is three ASCII characters.
                let language = trim_blanks(&trimmed[fence.len()..]);
                let fence_char = fence.as_bytes()[0] as char;
                let mut body: Vec<&str> = Vec::new();
                index += 1;
                while index < lines.len() {
                    let candidate = trim_blanks(lines[index]);
                    if candidate.starts_with(fence) && candidate.chars().all(|c| c == fence_char) {
                        break;
                    }
                    body.push(lines[index]);
                    index += 1;
                }
                blocks.push(MarkdownBlock::Code {
                    language: (!language.is_empty()).then(|| language.to_string()),
                    text: body.join("\n"),
                });
                index += 1;
                continue;
            }

            if trimmed.is_empty() {
                flush(&mut blocks, &mut paragraph, &mut quote);
                index += 1;
                continue;
            }

            if let Some(heading) = Self::heading(trimmed) {
                flush(&mut blocks, &mut paragraph, &mut quote);
                blocks.push(MarkdownBlock::Heading(heading));
                index += 1;
                continue;
            }

            if Self::is_rule(trimmed) {
                flush(&mut blocks, &mut paragraph, &mut quote);
                blocks.push(MarkdownBlock::Rule);
                index += 1;
                continue;
            }

            if let Some(quoted) = trimmed.strip_prefix('>') {
                if !paragraph.is_empty() {
                    flush(&mut blocks, &mut paragraph, &mut quote);
                }
                quote.push(trim_blanks(quoted).to_string());
                index += 1;
                continue;
            }

            if trimmed.starts_with('|')
                && index + 1 < lines.len()
                && Self::is_table_divider(lines[index + 1])
            {
                flush(&mut blocks, &mut paragraph, &mut quote);
                let header = Self::table_cells(trimmed);
                let mut rows = Vec::new();
                index += 2;
                while index < lines.len() {
                    let row = trim_blanks(lines[index]);
                    if !row.starts_with('|') {
                        break;
                    }
                    rows.push(Self::table_cells(row));
                    index += 1;
                }
                blocks.push(MarkdownBlock::Table { header, rows });
                continue;
            }

            if let Some(item) = Self::list_item(raw, index as i32) {
                flush(&mut blocks, &mut paragraph, &mut quote);
                blocks.push(MarkdownBlock::ListItem(item));
                index += 1;
                continue;
            }

            if !quote.is_empty() {
                flush(&mut blocks, &mut paragraph, &mut quote);
            }
            // A wrapped line under a list item belongs to that item.
            let wraps = paragraph.is_empty()
                && (raw.starts_with(' ') || raw.starts_with('\t'))
                && index > 0
                && kt::is_not_blank(lines[index - 1]);
            match blocks.last_mut() {
                Some(MarkdownBlock::ListItem(last)) if wraps => {
                    last.text = format!("{} {}", last.text, trimmed);
                }
                _ => paragraph.push(trimmed.to_string()),
            }
            index += 1;
        }
        flush(&mut blocks, &mut paragraph, &mut quote);
        blocks
    }

    fn fence_marker(trimmed: &str) -> Option<&'static str> {
        ["```", "~~~"]
            .into_iter()
            .find(|fence| trimmed.starts_with(fence))
    }

    fn heading(trimmed: &str) -> Option<MarkdownBlockHeading> {
        let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
        if !(1..=6).contains(&hashes) {
            return None;
        }
        let rest = &trimmed[hashes..];
        if !rest.is_empty() && !rest.starts_with(' ') {
            return None;
        }
        // Closing hashes ("## Title ##") are decoration.
        let text = trim_blanks(trim_blanks(rest).trim_end_matches('#'));
        Some(MarkdownBlockHeading {
            level: hashes as i32,
            text: text.to_string(),
        })
    }

    fn is_rule(trimmed: &str) -> bool {
        let compact: Vec<char> = trimmed.chars().filter(|&c| c != ' ').collect();
        if compact.len() < 3 || !"-*_".contains(compact[0]) {
            return false;
        }
        compact.iter().all(|&c| c == compact[0])
    }

    fn is_table_divider(line: &str) -> bool {
        let trimmed = trim_blanks(line);
        if !trimmed.contains('-') || !trimmed.contains('|') {
            return false;
        }
        trimmed.chars().all(|c| "|-: ".contains(c))
    }

    fn table_cells(row: &str) -> Vec<String> {
        let mut body = row;
        if let Some(rest) = body.strip_prefix('|') {
            body = rest;
        }
        if let Some(rest) = body.strip_suffix('|') {
            body = rest;
        }
        body.split('|')
            .map(|cell| trim_blanks(cell).to_string())
            .collect()
    }

    fn list_item(raw: &str, line: i32) -> Option<MarkdownBlockListItem> {
        let mut columns = 0;
        let mut start = 0;
        let bytes = raw.as_bytes();
        while start < bytes.len() && (bytes[start] == b' ' || bytes[start] == b'\t') {
            columns += if bytes[start] == b'\t' { 4 } else { 1 };
            start += 1;
        }
        let rest = &raw[start..];
        let depth = columns / 2;
        let head = rest.as_bytes();
        if head.len() >= 2 && b"-*+".contains(&head[0]) && head[1] == b' ' {
            let text = trim_blanks(&rest[2..]);
            for (task_box, checked) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
                let Some(label) = text.strip_prefix(task_box) else {
                    continue;
                };
                if !label.is_empty() && !label.starts_with(' ') {
                    continue;
                }
                return Some(MarkdownBlockListItem {
                    depth,
                    marker: MarkdownBlockMarker::Task { checked, line },
                    text: trim_blanks(label).to_string(),
                });
            }
            return Some(MarkdownBlockListItem {
                depth,
                marker: MarkdownBlockMarker::Bullet,
                text: text.to_string(),
            });
        }
        // Kotlin's `isDigit()` on UTF-16 units: a digit outside the basic
        // plane is a surrogate pair there, which is no digit.
        let digits_end = rest
            .char_indices()
            .find(|&(_, c)| !(c.len_utf16() == 1 && kt::is_digit(c)))
            .map_or(rest.len(), |(at, _)| at);
        let digits = &rest[..digits_end];
        let count = digits.chars().count();
        if count == 0 || count > 9 {
            return None;
        }
        let after = &rest[digits_end..];
        let marks = after.as_bytes();
        if marks.len() < 2 || (marks[0] != b'.' && marks[0] != b')') || marks[1] != b' ' {
            return None;
        }
        Some(MarkdownBlockListItem {
            depth,
            marker: MarkdownBlockMarker::Ordered {
                number: format!("{digits}."),
            },
            text: trim_blanks(&after[2..]).to_string(),
        })
    }
}

/// Kotlin's `trim(' ', '\t')`: spaces and tabs only.
fn trim_blanks(text: &str) -> &str {
    text.trim_matches([' ', '\t'])
}

/// Bold, italic, code, strikethrough and links inside one block, as runs of
/// plain text with their styles. Covers what agents write: `**strong**`,
/// `__strong__`, `*em*`, `_em_` (not inside a word, so snake_case stays),
/// `~~struck~~`, `` `code` ``, `[text](url)`, `![alt](src)` (its alt text),
/// `<https://…>` and backslash escapes. Unclosed markers stay as written.
pub struct MarkdownInline;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MarkdownInlineRun {
    pub text: String,
    pub strong: bool,
    pub emphasis: bool,
    pub code: bool,
    pub strike: bool,
    /// The link's target; the screen makes only web and mail links tappable.
    pub link: Option<String>,
}

impl MarkdownInlineRun {
    /// A plain run (Kotlin's defaults: no style, no link).
    pub fn new(text: impl Into<String>) -> Self {
        MarkdownInlineRun {
            text: text.into(),
            strong: false,
            emphasis: false,
            code: false,
            strike: false,
            link: None,
        }
    }
}

/// The style a run of plain text takes from the markers around it.
#[derive(Debug, Clone, Default, PartialEq)]
struct MarkdownInlineStyle {
    strong: bool,
    emphasis: bool,
    strike: bool,
    link: Option<String>,
}

impl MarkdownInlineStyle {
    fn run(&self, text: String, code: bool) -> MarkdownInlineRun {
        MarkdownInlineRun {
            text,
            strong: self.strong,
            emphasis: self.emphasis,
            code,
            strike: self.strike,
            link: self.link.clone(),
        }
    }
}

/// `[label](target "title")`: the label, the target and where the link ends.
struct MarkdownInlineLink {
    label: Vec<char>,
    target: String,
    end: usize,
}

/// Where an emphasis closes: the marker run's width and the closing run's
/// place.
struct MarkdownInlineSpan {
    width: usize,
    close: usize,
}

// The text is read as characters where Kotlin reads UTF-16 units. Every
// marker is ASCII, so the two agree; where Kotlin asks a unit whether it is a
// letter, a digit or white space, a character outside the basic plane answers
// as its surrogates would (no).
impl MarkdownInline {
    pub fn runs(text: &str) -> Vec<MarkdownInlineRun> {
        let chars: Vec<char> = text.chars().collect();
        let mut out = Vec::new();
        Self::parse(&chars, &MarkdownInlineStyle::default(), &mut out);
        // Neighbours with the same style read as one run.
        let mut merged: Vec<MarkdownInlineRun> = Vec::with_capacity(out.len());
        for run in out {
            if let Some(last) = merged.last_mut() {
                if Self::same_style(last, &run) {
                    last.text.push_str(&run.text);
                    continue;
                }
            }
            if !run.text.is_empty() {
                merged.push(run);
            }
        }
        merged
    }

    /// True for a target the screen may open: a web page or a mail address.
    pub fn is_openable(link: &str) -> bool {
        let scheme = link.find(':').map_or("", |at| &link[..at]).to_lowercase();
        scheme == "http" || scheme == "https" || scheme == "mailto"
    }

    fn same_style(a: &MarkdownInlineRun, b: &MarkdownInlineRun) -> bool {
        a.strong == b.strong
            && a.emphasis == b.emphasis
            && a.code == b.code
            && a.strike == b.strike
            && a.link == b.link
    }

    fn parse(text: &[char], style: &MarkdownInlineStyle, out: &mut Vec<MarkdownInlineRun>) {
        let mut plain = String::new();
        fn emit_plain(
            plain: &mut String,
            style: &MarkdownInlineStyle,
            out: &mut Vec<MarkdownInlineRun>,
        ) {
            if !plain.is_empty() {
                out.push(style.run(std::mem::take(plain), false));
            }
        }

        let mut i = 0;
        while i < text.len() {
            let c = text[i];
            // A backslash keeps the punctuation after it as written.
            if c == '\\' && i + 1 < text.len() && text[i + 1].is_ascii_punctuation() {
                plain.push(text[i + 1]);
                i += 2;
                continue;
            }
            if c == '`' {
                let ticks = count_run(text, i, '`');
                if let Some(close) = Self::find_ticks(text, i + ticks, ticks) {
                    let mut body: String = text[i + ticks..close]
                        .iter()
                        .map(|&c| if c == '\n' { ' ' } else { c })
                        .collect();
                    if body.chars().count() >= 2
                        && body.starts_with(' ')
                        && body.ends_with(' ')
                        && kt::is_not_blank(&body)
                    {
                        body = body[1..body.len() - 1].to_string();
                    }
                    emit_plain(&mut plain, style, out);
                    out.push(style.run(body, true));
                    i = close + ticks;
                } else {
                    plain.extend(&text[i..i + ticks]);
                    i += ticks;
                }
                continue;
            }
            if c == '<' && style.link.is_none() {
                if let Some(end) = text[i + 1..].iter().position(|&c| c == '>') {
                    let end = i + 1 + end;
                    let target: String = text[i + 1..end].iter().collect();
                    if !target.contains(' ') && Self::is_openable(&target) {
                        emit_plain(&mut plain, style, out);
                        let link = MarkdownInlineStyle {
                            link: Some(target.clone()),
                            ..style.clone()
                        };
                        out.push(link.run(target, false));
                        i = end + 1;
                        continue;
                    }
                }
            }
            if (c == '[' || (c == '!' && text.get(i + 1) == Some(&'['))) && style.link.is_none() {
                let open = if c == '!' { i + 1 } else { i };
                if let Some(link) = Self::link(text, open) {
                    emit_plain(&mut plain, style, out);
                    if c == '!' {
                        // An image reads as its alt text.
                        Self::parse(&link.label, style, out);
                    } else {
                        let linked = MarkdownInlineStyle {
                            link: Some(link.target),
                            ..style.clone()
                        };
                        Self::parse(&link.label, &linked, out);
                    }
                    i = link.end;
                    continue;
                }
            }
            if c == '*' || c == '_' || c == '~' {
                let run = count_run(text, i, c);
                if let Some(span) = Self::emphasis(text, i, c, run) {
                    emit_plain(&mut plain, style, out);
                    let inner = &text[i + span.width..span.close];
                    let next = if c == '~' {
                        MarkdownInlineStyle {
                            strike: true,
                            ..style.clone()
                        }
                    } else if span.width >= 3 {
                        MarkdownInlineStyle {
                            strong: true,
                            emphasis: true,
                            ..style.clone()
                        }
                    } else if span.width == 2 {
                        MarkdownInlineStyle {
                            strong: true,
                            ..style.clone()
                        }
                    } else {
                        MarkdownInlineStyle {
                            emphasis: true,
                            ..style.clone()
                        }
                    };
                    Self::parse(inner, &next, out);
                    i = span.close + span.width;
                    continue;
                }
                plain.extend(&text[i..i + run]);
                i += run;
                continue;
            }
            plain.push(c);
            i += 1;
        }
        emit_plain(&mut plain, style, out);
    }

    /// `[label](target "title")` starting at the `[`; None when it is not one.
    fn link(text: &[char], open: usize) -> Option<MarkdownInlineLink> {
        let mut depth = 0;
        let mut i = open;
        let mut close = None;
        while i < text.len() {
            match text[i] {
                '\\' => i += 1,
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(i);
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        let close = close?;
        if text.get(close + 1) != Some(&'(') {
            return None;
        }
        let mut parens = 0;
        let mut j = close + 2;
        let mut end = None;
        while j < text.len() {
            match text[j] {
                '\\' => j += 1,
                '(' => parens += 1,
                ')' => {
                    if parens == 0 {
                        end = Some(j);
                        break;
                    }
                    parens -= 1;
                }
                '\n' => return None,
                _ => {}
            }
            j += 1;
        }
        let end = end?;
        let written: String = text[close + 2..end].iter().collect();
        let mut target = kt::trim(&written);
        // An optional title after the target: `(url "title")`.
        if let Some(space) = target.find(' ') {
            if space > 0 {
                target = &target[..space];
            }
        }
        if target.len() >= 2 && target.starts_with('<') && target.ends_with('>') {
            target = &target[1..target.len() - 1];
        }
        Some(MarkdownInlineLink {
            label: text[open + 1..close].to_vec(),
            target: target.to_string(),
            end: end + 1,
        })
    }

    /// The closing run for the marker run of `count` `marker`s at `start`.
    /// `~` needs two; `_` never opens or closes inside a word.
    fn emphasis(
        text: &[char],
        start: usize,
        marker: char,
        count: usize,
    ) -> Option<MarkdownInlineSpan> {
        let width = if marker == '~' {
            if count != 2 {
                return None;
            }
            2
        } else {
            count.min(3)
        };
        let after = *text.get(start + count)?;
        if kt::is_whitespace(after) {
            return None;
        }
        if marker == '_' && start > 0 && is_letter_or_digit_unit(text[start - 1]) {
            return None;
        }
        let mut i = start + count;
        while i < text.len() {
            let c = text[i];
            if c == '\\' {
                i += 2;
                continue;
            }
            if c == '`' {
                // Markers inside a code span don't count.
                let ticks = count_run(text, i, '`');
                i = match Self::find_ticks(text, i + ticks, ticks) {
                    Some(close) => close + ticks,
                    None => i + ticks,
                };
                continue;
            }
            if c == marker {
                let run = count_run(text, i, marker);
                let before = text[i - 1];
                let next = text.get(i + run).copied();
                // Only a run as long as the opening one closes it, so
                // `*a **b** c*` keeps its inner strong words.
                let closes = run == width
                    && !kt::is_whitespace(before)
                    && !(marker == '_' && next.is_some_and(is_letter_or_digit_unit));
                if closes {
                    return Some(MarkdownInlineSpan { width, close: i });
                }
                i += run;
                continue;
            }
            i += 1;
        }
        None
    }

    fn find_ticks(text: &[char], from: usize, ticks: usize) -> Option<usize> {
        let mut i = from;
        while i < text.len() {
            if text[i] == '`' {
                let run = count_run(text, i, '`');
                if run == ticks {
                    return Some(i);
                }
                i += run;
            } else {
                i += 1;
            }
        }
        None
    }
}

/// How many `c` in a row start at `start`.
fn count_run(text: &[char], start: usize, c: char) -> usize {
    text[start.min(text.len())..]
        .iter()
        .take_while(|&&x| x == c)
        .count()
}

/// Kotlin's `Char.isLetterOrDigit()` on one UTF-16 unit: a character outside
/// the basic plane is a surrogate there, neither.
fn is_letter_or_digit_unit(c: char) -> bool {
    c.len_utf16() == 1 && kt::is_letter_or_digit(c)
}
