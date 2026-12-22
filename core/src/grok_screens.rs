use crate::prelude::*;

/// Grok Build's own screens (1.0.92), as `herdr agent read --source visible`
/// prints them.
///
/// The input box is a rounded frame over a line of key hints, with the model
/// and the permission mode set into its bottom edge:
///
/// ```text
/// ╭──────────────────────────────╮
/// │ ❯ what was typed             │
/// ╰──── Grok 4.7 (high) · always-approve ─╯
/// Shift+Tab:mode  │  Ctrl+x:shortcuts
/// ```
///
/// While Grok works, a line over the box shows what it does, with a braille
/// spinner and a `[stop]` chip at its end. In an empty box Grok Build 2 may
/// suggest the next message, in grey, and the hints then begin with
/// `Tab/→:accept suggestion`. A permission request or a question
/// replaces the box with a list of choices in a `┃` gutter, each with the key
/// that picks it (`2 (●) Yes, proceed`). The first run in a folder asks
/// whether to trust it (`Yes, proceed  y`), which Herdr reads as idle: a
/// message typed then would answer it, and one starting with `n` would quit
/// Grok.
pub struct GrokScreens;

impl GrokScreens {
    pub const TRUST_QUESTION: &str = "Do you trust the contents of this directory?";

    /// The key hint under a box whose text is Grok's suggestion. It is gone
    /// with the first letter typed.
    const SUGGESTION_HINT: &str = ":accept suggestion";

    /// The box, from a screen read with `--format ansi`; None when it is not
    /// on screen (a dialog replaced it).
    pub fn input_box(ansi_screen: &str) -> Option<ClaudeInputBox> {
        let rows: Vec<StyledLine> = ansi_screen.split('\n').map(StyledLine::new).collect();
        let lines: Vec<String> = rows.iter().map(|row| row.plain.clone()).collect();
        if Self::dialog_lines(&lines).is_some() {
            return None;
        }
        let (top, bottom) = box_range(&lines)?;
        let inside = &rows[top + 1..bottom];
        let first = inside.first()?;
        // Columns count UTF-16 units.
        let mark = text::byte_to_utf16(&first.plain, first.plain.find('❯')?);
        let mut start = mark + 1;
        if first.plain[text::utf16_to_byte(&first.plain, start)..].starts_with(' ') {
            start += 1;
        }
        let mut texts: Vec<String> = Vec::new();
        for row in inside {
            let mut characters = row.plain.as_str();
            let open = text::byte_to_utf16(characters, characters.find('│')?);
            if let Some(close) = characters.rfind('│')
                && text::byte_to_utf16(characters, close) > open
            {
                characters = &characters[..close];
            }
            let from = (open + 1).max(start);
            let text = if from < text::utf16_len(characters) {
                &characters[text::utf16_to_byte(characters, from)..]
            } else {
                ""
            };
            texts.push(Self::trimming_trailing(text));
        }
        while texts.last().is_some_and(|text| text.trim().is_empty()) {
            texts.pop();
        }
        let suggests = lines[bottom + 1..]
            .iter()
            .any(|line| line.contains(Self::SUGGESTION_HINT));
        if texts.is_empty() || suggests || (texts.len() == 1 && first.is_faint_only(start as i32)) {
            let mut empty = ClaudeInputBox::new("", 1);
            if suggests {
                let words: Vec<&str> = texts.iter().map(|text| text.trim()).collect();
                empty.suggestion = Some(words.join(" ")).filter(|text| !text.is_empty());
            }
            return Some(empty);
        }
        Some(ClaudeInputBox::new(&texts.join("\n"), texts.len() as i32))
    }

    /// The line over the box while Grok works, without its spinner and its
    /// chips: "Waiting for response… 2.5s", then the turn's time and tokens
    /// ("2.5s ⇣1.33k"). A question or a permission request shows `◆` in the
    /// spinner's place. None when none shows.
    pub fn activity(screen: &str) -> Option<ClaudeScreensActivity> {
        let lines = Self::plain_lines(screen);
        // Over the box, or over the choices that replaced it.
        let end = box_range(&lines)
            .map(|(top, _)| top)
            .or_else(|| lines.iter().position(|line| is_gutter(line)))
            .unwrap_or(lines.len());
        for index in (end.saturating_sub(12)..end).rev() {
            let mut trimmed = lines[index].trim();
            let Some(mark) = trimmed.chars().next() else {
                continue;
            };
            if !(Self::is_spinner(mark) || mark == '◆') || !trimmed.ends_with("[stop]") {
                continue;
            }
            trimmed = trimmed[mark.len_utf8()..].trim();
            // The chips at the end: `[↓]`, `[stop]`.
            while trimmed.ends_with(']') {
                let Some(open) = trimmed.rfind('[') else {
                    break;
                };
                trimmed = trimmed[..open].trim();
            }
            let parts: Vec<&str> = trimmed
                .split("   ")
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect();
            let Some(verb) = parts.first() else {
                continue;
            };
            let rest = parts[1..].join(" ");
            let mut activity = ClaudeScreensActivity::new(verb, None, &[], &[]);
            activity.trailing = (!rest.is_empty()).then_some(rest);
            return Some(activity);
        }
        None
    }

    /// What Grok shows with its box besides what was typed: the model and the
    /// mode on the box's edge, and the key hints under it. None when the box
    /// is not on screen.
    pub fn status_lines(screen: &str) -> Option<Vec<String>> {
        let lines = Self::plain_lines(screen);
        if Self::dialog_lines(&lines).is_some() {
            return None;
        }
        let (_, bottom) = box_range(&lines)?;
        let mut shown = Vec::new();
        let edge = box_edge(&lines[bottom]);
        if !edge.is_empty() {
            shown.push(edge.to_string());
        }
        shown.extend(
            lines[bottom + 1..]
                .iter()
                .map(|line| line.trim())
                .filter(|line| !line.is_empty())
                .map(str::to_string),
        );
        Some(shown)
    }

    /// The edge's model, effort and mode; None when the box is not on screen.
    pub fn look(screen: &str) -> Option<GrokScreensLook> {
        let lines = Self::plain_lines(screen);
        if Self::dialog_lines(&lines).is_some() {
            return None;
        }
        let (_, bottom) = box_range(&lines)?;
        let edge = box_edge(&lines[bottom]);
        let (first, rest) = edge.split_once(" · ").unwrap_or((edge, ""));
        if first.is_empty() {
            return None;
        }
        let mut model = first;
        let mut effort = None;
        if let Some(open) = first.rfind('(')
            && first.ends_with(')')
        {
            model = first[..open].trim();
            effort = Some(first[open + 1..first.len() - 1].to_lowercase());
        }
        Some(GrokScreensLook {
            model: model.to_string(),
            effort,
            mode: Self::mode(&rest.to_lowercase()),
        })
    }

    /// A mode as the edge names it, by `--permission-mode`'s names.
    pub fn mode(shown: &str) -> String {
        match shown {
            "" => "default",
            "always-approve" => AgentStartOptions::BYPASS_MODE,
            "auto-review" => "auto",
            "accept-edits" => "acceptEdits",
            _ => shown,
        }
        .to_string()
    }

    pub fn picker(screen: &str) -> Option<GrokScreensPicker> {
        let lines = Self::plain_lines(screen);
        let (top, _) = box_range(&lines)?;
        if top < 2 {
            return None;
        }
        let inside = lines.get(top + 1)?.trim();
        let mut command = inside.strip_prefix('│')?.trim();
        if let Some(rest) = command.strip_suffix('│') {
            command = rest.trim();
        }
        if let Some(rest) = command.strip_prefix('❯') {
            command = rest.trim();
        }
        if !command.starts_with('/') {
            return None;
        }
        // The closing rule right over the box, the opening one (ending in the
        // count) above the rows.
        if !Self::is_rule(&lines[top - 1]) {
            return None;
        }
        let start = lines[..top - 1]
            .iter()
            .rposition(|line| Self::is_rule(line))?;
        if start >= top - 2 {
            return None;
        }
        let rows = &lines[start + 1..top - 1];
        let cursor_line = rows.iter().position(|line| line.trim().starts_with('❯'))?;
        let cursor_row = &rows[cursor_line];
        let mark = text::byte_to_utf16(cursor_row, cursor_row.find('❯')?);
        let texts: Vec<String> = rows
            .iter()
            .map(|line| {
                if mark + 2 < text::utf16_len(line) {
                    Self::trimming_trailing(&line[text::utf16_to_byte(line, mark + 2)..])
                } else {
                    String::new()
                }
            })
            .collect();
        // The labels are padded to one width, so a row's description starts
        // where the others' do, even after a mark that leaves one space.
        let column =
            Self::description_column(&texts).and_then(|column| usize::try_from(column).ok());
        let mut parsed = Vec::new();
        for text in &texts {
            let mut label = text.as_str();
            if let Some(column) = column {
                let units: Vec<u16> = text.encode_utf16().collect();
                if units.len() > column && column >= 1 && units[column - 1] == u16::from(b' ') {
                    label = &text[..text::utf16_to_byte(text, column)];
                }
            }
            label = label.trim();
            let mut found = None;
            for word in ["(current)", "(active)"] {
                if let Some(rest) = label.strip_suffix(word) {
                    found = Some(word.to_string());
                    label = rest.trim();
                }
            }
            parsed.push(GrokScreensPickerRow {
                label: label.to_string(),
                mark: found,
            });
        }
        if parsed.is_empty() || parsed.iter().any(|row| row.label.is_empty()) {
            return None;
        }
        Some(GrokScreensPicker {
            command: command.to_string(),
            rows: parsed,
            cursor: Some(cursor_line as i32),
        })
    }

    /// Where the rows' descriptions start: the first word after a gap of two
    /// spaces or more, the same in most rows (the leftmost on a tie). A UTF-16
    /// column.
    pub fn description_column(texts: &[String]) -> Option<i32> {
        let space = u16::from(b' ');
        let mut columns: HashMap<usize, i32> = HashMap::new();
        for text in texts {
            let units: Vec<u16> = text.encode_utf16().collect();
            for index in 2..units.len() {
                if units[index] != space && units[index - 1] == space && units[index - 2] == space {
                    *columns.entry(index).or_insert(0) += 1;
                    break;
                }
            }
        }
        columns
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(column, _)| column as i32)
    }

    pub fn is_rule(line: &str) -> bool {
        let marks: Vec<char> = line.chars().filter(|&c| c != ' ').collect();
        // The opening rule ends in the count of rows: "────4─".
        marks.len() >= 20
            && marks[0] == '─'
            && marks
                .iter()
                .all(|&c| c == '─' || (c.len_utf16() == 1 && c.is_ascii_digit()))
    }

    /// The question Grok waits at, as its terminal draws it: the trust
    /// question of a first run in a folder, or the choices in their gutter,
    /// with the key hints under them. None when none is up.
    pub fn dialog(screen: &str) -> Option<String> {
        Self::dialog_lines(&Self::plain_lines(screen))
    }

    /// `dialog` on lines already read.
    pub fn dialog_lines(lines: &[String]) -> Option<String> {
        if let Some(ask) = lines
            .iter()
            .rposition(|line| line.contains(Self::TRUST_QUESTION))
        {
            let mut end = ask;
            for (index, line) in lines.iter().enumerate().skip(ask) {
                if line.trim().is_empty() {
                    continue;
                }
                end = index;
                if Self::trust_key(line).as_deref() == Some("n") {
                    break;
                }
            }
            // Centred on the screen; the lines keep their own spacing.
            let shown: Vec<&str> = lines[ask..=end].iter().map(|line| line.trim()).collect();
            return Some(tidy(&shown));
        }
        let last = lines.iter().rposition(|line| is_gutter(line))?;
        let mut first = last;
        while first > 0 && is_gutter(&lines[first - 1]) {
            first -= 1;
        }
        let mut block: Vec<&str> = lines[first..=last]
            .iter()
            .map(|line| {
                let trimmed = line.trim();
                let text = trimmed
                    .chars()
                    .next()
                    .map_or(trimmed, |gutter| &trimmed[gutter.len_utf8()..]);
                match text.strip_prefix("  ") {
                    Some(rest) => rest,
                    None => text.trim(),
                }
            })
            .collect();
        if !block.iter().any(|line| Self::choice_key(line).is_some()) {
            return None;
        }
        // The key hints under the choices ("2/4:select  │  Tab:next option").
        let hints = lines[last + 1..]
            .iter()
            .find(|line| !line.trim().is_empty());
        if let Some(hints) = hints
            && (hints.contains(":select")
                || hints.contains(":dismiss")
                || hints.contains(":cancel"))
        {
            block.push("");
            block.push(hints.trim());
        }
        Some(tidy(&block))
    }

    /// The keys that pick a dialog's choices, in its order: the digit or
    /// letter before a choice (`2 (●) Yes, proceed`), or the letter after one
    /// in the trust question (`Yes, proceed  y`).
    pub fn choice_keys(dialog: &str) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        let trust = dialog.contains(Self::TRUST_QUESTION);
        for line in AgentText::lines(dialog, true) {
            let key = if trust {
                Self::trust_key(line)
            } else {
                Self::choice_key(line)
            };
            let Some(key) = key else {
                continue;
            };
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    }

    /// `y` in "Yes, proceed                 y".
    pub fn trust_key(line: &str) -> Option<String> {
        let trimmed = line.trim();
        let key = trimmed.chars().next_back()?;
        // Reads one UTF-16 unit: half of a surrogate pair is no letter.
        if key.len_utf16() != 1
            || !key.is_alphabetic()
            || !key.is_lowercase()
            || !trimmed[..trimmed.len() - key.len_utf8()].ends_with("  ")
        {
            return None;
        }
        Some(key.to_string())
    }

    /// `2` in "2 (●) Yes, proceed"; None for a choice without a key.
    pub fn choice_key(line: &str) -> Option<String> {
        let words: Vec<&str> = line
            .trim()
            .split(' ')
            .filter(|word| !word.is_empty())
            .collect();
        if words.len() < 2 || text::utf16_len(words[0]) != 1 {
            return None;
        }
        let key = words[0].chars().next()?;
        if !(key.is_ascii_digit() || key.is_lowercase()) || (words[1] != "(●)" && words[1] != "(○)")
        {
            return None;
        }
        Some(key.to_string())
    }

    /// The box's top and bottom edges, the last ones on the screen.
    pub fn r#box(lines: &[String]) -> Option<(i32, i32)> {
        box_range(lines).map(|(top, bottom)| (top as i32, bottom as i32))
    }

    pub fn is_spinner(char: char) -> bool {
        ('\u{2801}'..='\u{28FF}').contains(&char)
    }

    pub fn plain_lines(screen: &str) -> Vec<String> {
        screen
            .split('\n')
            .map(|line| StyledLine::new(line).plain.replace('\u{A0}', " "))
            .collect()
    }

    pub fn trimming_trailing(text: &str) -> String {
        text.trim_end_matches(' ').to_string()
    }
}

/// `GrokScreens::box` as indexes into `lines`.
fn box_range(lines: &[String]) -> Option<(usize, usize)> {
    let bottom = lines
        .iter()
        .rposition(|line| line.trim().starts_with("╰─"))?;
    let top = lines[..bottom]
        .iter()
        .rposition(|line| line.trim().starts_with("╭─"))?;
    if bottom - top <= 1 {
        return None;
    }
    if !lines[top + 1..bottom]
        .iter()
        .all(|line| line.trim().starts_with('│'))
    {
        return None;
    }
    Some((top, bottom))
}

/// The box's bottom edge without its corners and rules: what it says.
fn box_edge(line: &str) -> &str {
    line.trim_matches(|c| c == ' ' || c == '╰' || c == '╯' || c == '─')
}

fn is_gutter(line: &str) -> bool {
    line.trim().starts_with('┃')
}

fn tidy(lines: &[&str]) -> String {
    let mut kept: Vec<String> = Vec::new();
    for line in lines {
        let line = GrokScreens::trimming_trailing(line);
        if line.is_empty() && kept.last().is_none_or(String::is_empty) {
            continue;
        }
        kept.push(line);
    }
    while kept.last().is_some_and(String::is_empty) {
        kept.pop();
    }
    kept.join("\n")
}

/// What the box's bottom edge says the session runs: "Grok 4.7 (high) ·
/// always-approve". `mode` by `--permission-mode`'s names: Grok's Normal (no
/// mode on the edge) is `default`, Auto-review `auto`, Always-Approve
/// `bypassPermissions`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GrokScreensLook {
    pub model: String,
    pub effort: Option<String>,
    pub mode: String,
}

/// One of Grok's lists over its box, what `/model` and `/effort` open: its
/// rows between two rules (the first ends in their count), the one under
/// `❯` the cursor, the current one marked "(current)" or "(active)".
/// `command` is what the box holds meanwhile ("/model <model> [window]
/// [effort]", then "/model Grok 4.6" once a model is picked).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GrokScreensPicker {
    pub command: String,
    pub rows: Vec<GrokScreensPickerRow>,
    pub cursor: Option<i32>,
}

impl GrokScreensPicker {
    /// What the rows are: context windows ("256k", "500k"), efforts, or models.
    pub fn choice(&self) -> AgentLiveChoice {
        if self.command.starts_with("/effort") {
            return AgentLiveChoice::Effort;
        }
        let parts: Vec<&str> = self
            .command
            .split(' ')
            .filter(|part| !part.is_empty())
            .collect();
        if parts.first() != Some(&"/model") || parts.len() <= 1 || self.command.contains('<') {
            return AgentLiveChoice::Model;
        }
        let windows = self.rows.iter().all(|row| {
            let Some(first) = row.label.split(' ').find(|word| !word.is_empty()) else {
                return false;
            };
            let Some(unit) = first.chars().next_back() else {
                return false;
            };
            text::utf16_len(first) > 1
                && matches!(unit, 'k' | 'K' | 'm' | 'M')
                && first[..first.len() - 1]
                    .chars()
                    .all(|c| (c.len_utf16() == 1 && c.is_ascii_digit()) || c == '.')
        });
        if windows {
            AgentLiveChoice::Window
        } else {
            AgentLiveChoice::Effort
        }
    }
}

/// `mark`: the agent's word for the current row, "(current)" or "(active)".
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GrokScreensPickerRow {
    pub label: String,
    pub mark: Option<String>,
}

impl GrokScreensPickerRow {
    /// A row with no mark (no mark unless set).
    pub fn new(label: &str) -> Self {
        GrokScreensPickerRow {
            label: label.to_string(),
            mark: None,
        }
    }

    pub fn is_current(&self) -> bool {
        self.mark.is_some()
    }
}
