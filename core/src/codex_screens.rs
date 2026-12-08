// Port of agent/CodexScreens.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G3

use crate::prelude::*;
use unicode_segmentation::UnicodeSegmentation;

/// Codex CLI's own screens (0.169), as `herdr agent read --source visible`
/// prints them: the footer under its input box, and the pickers `/model` and
/// `/permissions` open. XFiles reads them to change a running session with the
/// keys a person uses at the desk. Mirrors `CodexScreens` on iOS.
///
/// The footer reads `GPT-6-Luna high · ~ · thread name`, with "Plan mode
/// (⇧tab to cycle)" at the end of the line under it while Plan mode is on. A
/// picker is a numbered list over a line of keys (`enter select · esc back`);
/// `›` marks the row the cursor is on, `(current)` the session's value and
/// `(default)` the one its settings name. Codex draws some (the Full Access
/// question) over the conversation, from a column to the right, so rows are
/// read from the column of that keys line.
pub struct CodexScreens;

impl CodexScreens {
    /// A box with more lines than this is read as no box: the walk up from the
    /// footer must not reach a message in the conversation.
    const BOX_LINES: i32 = 14;

    /// The footer under Codex's input box; None when the box is not free: a
    /// picker is up, or a question Codex draws over the conversation with the
    /// box still under it.
    pub fn footer(screen: &str) -> Option<CodexScreensFooter> {
        let lines = plain_lines(screen);
        if lines.iter().any(|line| is_keys_line(line)) {
            return None;
        }
        let at = footer_index(&lines)?;
        let first = kt::trim(lines[at].split(" · ").next().unwrap_or(""));
        let mut words: Vec<&str> = first.split(' ').filter(|word| !word.is_empty()).collect();
        let mut effort = None;
        if let Some(last) = words.last().map(|last| last.to_lowercase()) {
            if is_effort_word(&last) {
                words.pop();
                effort = (last != "default").then_some(last);
            }
        }
        if words.is_empty() {
            return None;
        }
        // Under it: the rest of a wrapped thread name, then the key hints,
        // Plan mode at their end (not a thread name that says "Plan mode").
        let plan = lines[at + 1..]
            .iter()
            .any(|line| is_shortcuts_line(line) && line.contains("Plan mode"));
        Some(CodexScreensFooter {
            model: words.join(" "),
            effort,
            plan,
        })
    }

    /// Whether Codex's input box holds nothing typed, from a screen read with
    /// `--format ansi`. None when the box is not on screen.
    pub fn input_is_empty(ansi_screen: &str) -> Option<bool> {
        Self::input_box(ansi_screen).map(|input| input.is_empty())
    }

    /// Codex's input box, from a screen read with `--format ansi`; None when
    /// the box is not free (a picker or a question is up).
    ///
    /// Herdr types a message after whatever the box holds, as with Claude
    /// Code, so the box is read and emptied before each message. Codex draws
    /// it as a `›` line over its footer, the lines after the first two columns
    /// in, on a shaded band with a blank line under it. An empty box shows a
    /// hint in dim text ("Ask Codex to do anything").
    pub fn input_box(ansi_screen: &str) -> Option<ClaudeInputBox> {
        let rows: Vec<StyledLine> = ansi_screen.split('\n').map(StyledLine::new).collect();
        let lines: Vec<String> = rows
            .iter()
            .map(|row| row.plain.replace('\u{A0}', " "))
            .collect();
        if lines.iter().any(|line| is_keys_line(line)) {
            return None;
        }
        let at = footer_index(&lines)?;
        let start_row = box_index(&lines, at)?;
        let first = &rows[start_row];
        // The prompt mark and the space after it.
        let start = kt::utf16_len(&first.plain).min(2) as i32;
        let mut texts = vec![first.text(start)];
        for row in &rows[start_row + 1..at] {
            texts.push(if row.plain.is_empty() {
                String::new()
            } else {
                row.text(kt::utf16_len(&row.plain).min(2) as i32)
            });
        }
        while texts.last().is_some_and(|text| kt::is_blank(text)) {
            texts.pop();
        }
        // Nothing, or the hint an empty box shows.
        if texts.is_empty() || (texts.len() == 1 && first.is_dim_only(start)) {
            return Some(ClaudeInputBox::new("", 1));
        }
        Some(ClaudeInputBox::new(&texts.join("\n"), texts.len() as i32))
    }

    // ---- Background terminals ----

    /// How many commands Codex keeps running in the background, as the line
    /// over its box says: `1 background terminal running · /ps to view ·
    /// /stop to close`. Herdr reads such a Codex as idle. None when the box is
    /// not on screen (a picker or a question is up).
    pub fn background_terminals(screen: &str) -> Option<i32> {
        let lines = plain_lines(screen);
        if lines.iter().any(|line| is_keys_line(line)) {
            return None;
        }
        let at = footer_index(&lines)?;
        let start_row = box_index(&lines, at)?;
        for line in lines[start_row.saturating_sub(4)..start_row].iter().rev() {
            let words: Vec<&str> = kt::trim(line)
                .split(' ')
                .filter(|word| !word.is_empty())
                .collect();
            if words.len() < 3 {
                continue;
            }
            let Some(count) = kt::to_int_or_null(words[0]) else {
                continue;
            };
            if words[1] == "background" && words[2].starts_with("terminal") {
                return Some(count);
            }
        }
        Some(0)
    }

    /// The conversation over Codex's input box, from a read of its screen
    /// (with scrollback): the lines above the box, without the blank lines and
    /// the background line right over it. None when the box is not on screen
    /// (a picker, a question or a full-screen view is up).
    pub fn conversation(screen: &str) -> Option<Vec<String>> {
        let lines = plain_lines(screen);
        if lines.iter().any(|line| is_keys_line(line)) {
            return None;
        }
        let at = footer_index(&lines)?;
        let mut end = box_index(&lines, at)?;
        while end > 0 {
            let line = kt::trim(&lines[end - 1]);
            let words: Vec<&str> = line.split(' ').filter(|word| !word.is_empty()).collect();
            let is_background = words.len() >= 3
                && kt::to_int_or_null(words[0]).is_some()
                && words[1] == "background"
                && words[2].starts_with("terminal");
            if !(line.is_empty() || is_background) {
                break;
            }
            end -= 1;
        }
        Some(
            lines[..end]
                .iter()
                .map(|line| line.trim_end_matches(' ').to_string())
                .collect(),
        )
    }

    /// Codex is in a turn: its status line (`• Working (3s • esc to
    /// interrupt)`) sits over the box.
    pub fn is_working(screen: &str) -> bool {
        let lines = plain_lines(screen);
        lines[lines.len().saturating_sub(12)..]
            .iter()
            .any(|line| line.contains("esc to interrupt"))
    }

    /// The status line over the box while Codex works, which its log never
    /// holds: `• Working (1m 05s • esc to interrupt)`, "Working" giving way
    /// to what it is thinking about. None when none shows.
    pub fn activity(screen: &str) -> Option<ClaudeScreensActivity> {
        let lines = plain_lines(screen);
        for line in lines[lines.len().saturating_sub(14)..].iter().rev() {
            let trimmed = kt::trim(line);
            let Some(open) = trimmed.find(" (") else {
                continue;
            };
            let Some(close) = trimmed[open + 2..].find(')').map(|at| open + 2 + at) else {
                continue;
            };
            let inside = &trimmed[open + 2..close];
            if !inside.contains("to interrupt") {
                continue;
            }
            let mut elapsed: Option<i32> = None;
            let mut details: Vec<String> = Vec::new();
            for part in inside.split(" • ") {
                let seconds = if elapsed.is_none() && details.is_empty() {
                    ClaudeScreens::seconds(part)
                } else {
                    None
                };
                match seconds {
                    Some(seconds) => elapsed = Some(seconds),
                    None => details.push(part.to_string()),
                }
            }
            let mut after = kt::trim(&trimmed[close + 1..]);
            if let Some(rest) = after.strip_prefix('·') {
                after = kt::trim(rest);
            }
            let mut activity = ClaudeScreensActivity::new(&trimmed[..open], elapsed, &details, &[]);
            activity.codex = true;
            activity.trailing = (!after.is_empty()).then(|| after.to_string());
            return Some(activity);
        }
        None
    }

    /// What Codex shows under its input box: its footer (the model, the
    /// context left, the goal, Plan mode). None when the box is not free.
    pub fn status_lines(screen: &str) -> Option<Vec<String>> {
        let lines = plain_lines(screen);
        if lines.iter().any(|line| is_keys_line(line)) {
            return None;
        }
        let at = footer_index(&lines)?;
        Some(
            lines[at..]
                .iter()
                .map(|line| kt::trim(line.trim_end_matches(' ')))
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect(),
        )
    }

    /// "59s", "1m 05s", "2h 03m 09s", as Codex's status line counts.
    pub fn elapsed(seconds: i32) -> String {
        if seconds < 60 {
            return format!("{seconds}s");
        }
        if seconds < 3600 {
            return format!("{}m {:02}s", seconds / 60, seconds % 60);
        }
        format!(
            "{}h {:02}m {:02}s",
            seconds / 3600,
            (seconds % 3600) / 60,
            seconds % 60
        )
    }

    // ---- One look ----

    pub fn look(screen: &str) -> CodexScreensLook {
        CodexScreensLook {
            dialog: Self::dialog(screen),
            background: Self::background_terminals(screen),
            footer: Self::footer(screen),
        }
    }

    // ---- Waiting at a picker ----

    /// The picker or question Codex waits at, as a dialog to show and answer:
    /// from its question down to its line of keys. Codex draws some of them
    /// ("Implement this plan?" after a plan) while Herdr reads it as idle, so
    /// a turn that ended on one would otherwise look finished, and a message
    /// typed then would land in the picker. None when none is up.
    pub fn dialog(screen: &str) -> Option<String> {
        let lines: Vec<String> = plain_lines(screen)
            .iter()
            .map(|line| kt::trim_end(line).to_string())
            .collect();
        let keys_at = lines.iter().rposition(|line| is_any_keys_line(line))?;
        let first_choice = lines[..keys_at]
            .iter()
            .rposition(|line| choice_number(line) == Some(1))?;
        // The question: the lines right over the choices, up to a blank one.
        let mut start = first_choice;
        let mut index = first_choice;
        while index > 0 && kt::is_blank(&lines[index - 1]) {
            index -= 1;
        }
        while index > 0 && kt::is_not_blank(&lines[index - 1]) {
            start = index - 1;
            index -= 1;
        }
        let mut kept: Vec<&str> = Vec::new();
        for line in &lines[start..=keys_at] {
            if line.is_empty() && kept.last().is_none_or(|last| last.is_empty()) {
                continue;
            }
            kept.push(line);
        }
        Some(kept.join("\n"))
    }

    // ---- Pickers ----

    /// The picker or question on screen; None when there is none.
    pub fn picker(screen: &str) -> Option<CodexScreensPicker> {
        let lines = plain_lines(screen);
        // The keys line closes the picker: `enter select · esc back`.
        let keys_at = lines.iter().rposition(|line| is_keys_line(line))?;
        let keys = &lines[keys_at];
        let column = AgentText::characters(keys)
            .iter()
            .take_while(|character| **character == " ")
            .count() as i64;
        let mut index = keys_at as i64 - 1;
        let mut pending: Vec<String> = Vec::new();
        // Rows read bottom up: a row's wrapped description lines come under it.
        let mut reversed: Vec<(CodexScreensPickerRow, bool)> = Vec::new();
        while index >= 0 {
            let line = slice(&lines[index as usize], column - 2);
            if let Some(choice) = numbered_row(line) {
                let detail = std::iter::once(choice.detail.as_str())
                    .chain(pending.iter().rev().map(String::as_str))
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                reversed.push((
                    CodexScreensPickerRow {
                        number: choice.number,
                        label: choice.label,
                        detail,
                        is_current: choice.is_current,
                        is_default: choice.is_default,
                    },
                    choice.has_cursor,
                ));
                pending.clear();
            } else if !reversed.is_empty() && kt::trim(line).is_empty() && pending.is_empty() {
                // The blank line over the first row: the title is above it.
                index -= 1;
                break;
            } else if !kt::trim(line).is_empty() {
                pending.push(kt::trim(line).to_string());
            } else if reversed.is_empty() {
                pending.clear();
            }
            index -= 1;
        }
        if reversed.is_empty() {
            return None;
        }
        let mut rows = Vec::new();
        let mut cursor = None;
        for (offset, (row, has_cursor)) in reversed.into_iter().rev().enumerate() {
            rows.push(row);
            if has_cursor {
                cursor = Some(offset as i32);
            }
        }
        // Rows are numbered from 1 without a gap.
        if !rows
            .iter()
            .enumerate()
            .all(|(offset, row)| i64::from(row.number) == offset as i64 + 1)
        {
            return None;
        }
        // The title: the lines over the rows up to a blank one (or the top).
        let mut title_lines: Vec<&str> = Vec::new();
        while index >= 0 {
            let line = kt::trim(slice(&lines[index as usize], column));
            if line.is_empty() {
                if !title_lines.is_empty() {
                    break;
                }
            } else {
                title_lines.insert(0, line);
            }
            index -= 1;
        }
        Some(CodexScreensPicker {
            title: title_lines.join(" "),
            rows,
            cursor,
            offers_session_only: keys.contains("s session"),
            enter_saves_default: keys.contains("enter default"),
        })
    }

    /// `model_reasoning_effort` for a level's name in `/model`.
    pub fn effort_value(label: &str) -> Option<String> {
        let value = match label.to_lowercase().as_str() {
            "none" => "none",
            "minimal" => "minimal",
            "low" => "low",
            "medium" => "medium",
            "high" => "high",
            "extra high" => "xhigh",
            "max" => "max",
            "ultra" => "ultra",
            _ => return None,
        };
        Some(value.to_string())
    }

    /// The keys that move a picker's cursor from row `from` to row `to`.
    pub fn moves(from: i32, to: i32) -> Vec<String> {
        let count = (i64::from(to) - i64::from(from)).unsigned_abs() as usize;
        let key = if to >= from { "down" } else { "up" };
        vec![key.to_string(); count]
    }

    /// A Codex list whose numbered choices take no digits: 0.17x's folder
    /// trust question ("Folder access … Trust this folder?") ignores them, and
    /// its keys line offers only `enter continue · esc back`; the arrows move
    /// between its choices. Its plan picker (`enter select`), approvals and
    /// questions do take digits. Mirrors iOS.
    pub fn picks_with_arrows(dialog: &str) -> bool {
        AgentText::lines(dialog, true).iter().any(|line| {
            let words = AgentText::trim_spaces(line);
            words.starts_with("enter continue") && words.contains("esc")
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodexScreensFooter {
    /// The model as Codex names it ("GPT-6-Luna").
    pub model: String,
    /// `model_reasoning_effort`; None where Codex shows "default".
    pub effort: Option<String>,
    pub plan: bool,
}

/// What one read of a resting Codex's screen says.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodexScreensLook {
    /// The picker or question it waits at (see `dialog`).
    pub dialog: Option<String>,
    /// Commands it keeps running; None while the box is not on screen.
    pub background: Option<i32>,
    pub footer: Option<CodexScreensFooter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodexScreensPicker {
    /// The lines above the rows: "Select Reasoning Level for GPT-6-Luna".
    pub title: String,
    pub rows: Vec<CodexScreensPickerRow>,
    /// Index into `rows` of the row the cursor is on.
    pub cursor: Option<i32>,
    /// The keys line offers `s`: the pick holds for this session only.
    pub offers_session_only: bool,
    /// The keys line says `enter default`: Enter would also save the pick
    /// as the default in `config.toml`.
    pub enter_saves_default: bool,
}

impl CodexScreensPicker {
    pub fn current(&self) -> Option<i32> {
        self.rows
            .iter()
            .position(|row| row.is_current)
            .map(|index| index as i32)
    }

    pub fn index_of(&self, label: &str) -> Option<i32> {
        self.rows
            .iter()
            .position(|row| kt::equals_ignore_case(&row.label, label))
            .map(|index| index as i32)
    }

    /// `/model`'s first step: the models.
    pub fn is_model_list(&self) -> bool {
        kt::contains_ignore_case(&self.title, "model and effort")
    }

    /// A model's reasoning levels; "More reasoning…" opens the higher ones.
    pub fn is_reasoning(&self) -> bool {
        kt::contains_ignore_case(&self.title, "reasoning level")
            || kt::contains_ignore_case(&self.title, "advanced reasoning")
    }

    pub fn is_permissions(&self) -> bool {
        kt::contains_ignore_case(&self.title, "permissions")
    }

    /// The model whose levels a reasoning step lists ("… for GPT-6-Luna").
    pub fn reasoning_model(&self) -> Option<String> {
        let at = kt::index_of_ignore_case(&self.title, " for ")?;
        let model = kt::trim(&self.title[at + " for ".len()..]);
        (!model.is_empty()).then(|| model.to_string())
    }

    /// The row that opens the higher levels ("More reasoning…").
    pub fn more_row(&self) -> Option<i32> {
        self.rows
            .iter()
            .position(|row| row.label.starts_with("More reasoning"))
            .map(|index| index as i32)
    }

    /// Each level row's `model_reasoning_effort` value, by row index.
    pub fn levels(&self) -> IndexMap<i32, String> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                CodexScreens::effort_value(&row.label).map(|value| (index as i32, value))
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodexScreensPickerRow {
    pub number: i32,
    /// "Extra high", without the "(current)" mark.
    pub label: String,
    /// The words after it, wrapped lines joined.
    pub detail: String,
    pub is_current: bool,
    pub is_default: bool,
}

/// The words the footer may end its model on.
fn is_effort_word(word: &str) -> bool {
    word == "default" || CodexModelCatalog::EFFORT_ORDER.contains(&word)
}

fn plain_lines(screen: &str) -> Vec<String> {
    // The Kotlin also replaces a space with a space, which changes nothing;
    // a no-break space stays, as it does there.
    screen
        .split('\n')
        .map(|line| line.replace('\r', ""))
        .collect()
}

/// The footer line: two spaces in, ` · ` between its parts, under the input
/// box's `›` line (a blank line may sit between them), and at the bottom of
/// the screen: the shortcuts line may follow it, nothing else.
fn footer_index(lines: &[String]) -> Option<usize> {
    let last = lines.iter().rposition(|line| kt::is_not_blank(line))?;
    // Up from the bottom, past the shortcuts line under the footer (`← for
    // agents · ? for shortcuts`, the same shape) and the end of a thread name
    // that wrapped onto the next line (Codex 0.173), to the line right under
    // the blank one beneath the box. While Codex shows a new effort big in
    // the footer's place (`M A X`), there is none.
    for index in (last.saturating_sub(4).max(1)..=last).rev() {
        let line = &lines[index];
        if !line.starts_with("  ")
            || line.starts_with("   ")
            || !line.contains(" · ")
            || is_shortcuts_line(line)
        {
            continue;
        }
        if kt::is_not_blank(&lines[index - 1]) {
            continue;
        }
        if box_index(lines, index).is_some() {
            return Some(index);
        }
    }
    None
}

/// The key hints under the footer (`← for agents · ? for shortcuts`, Plan
/// mode at their end while it is on).
fn is_shortcuts_line(line: &str) -> bool {
    AgentText::trim_spaces(line).starts_with('←')
}

/// The `›` line of the input box over the footer: up from the footer, the
/// blank line under the box, then the lines a message of several lines takes
/// (two columns in), to its `›` line.
fn box_index(lines: &[String], footer: usize) -> Option<usize> {
    let lowest = footer.saturating_sub(CodexScreens::BOX_LINES as usize);
    for index in (lowest..footer).rev() {
        let line = &lines[index];
        if line.starts_with('›') {
            return numbered_row(line).is_none().then_some(index);
        }
        if !line.is_empty() && !line.starts_with("  ") {
            return None;
        }
    }
    None
}

/// The choice number on a picker row: `› 1. Yes`, `  2. No`.
fn choice_number(raw: &str) -> Option<i32> {
    let mut line = kt::trim(raw);
    if let Some(rest) = line.strip_prefix('›') {
        line = kt::trim(rest);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || !line[digits..].starts_with(". ") {
        return None;
    }
    kt::to_int_or_null(&line[..digits])
}

/// A picker's keys (`enter select · esc back`) or a question's (`tab to add
/// notes | enter to submit answer | esc to interrupt`).
fn is_any_keys_line(line: &str) -> bool {
    if is_keys_line(line) {
        return true;
    }
    let words = kt::trim(line);
    words.contains("enter to ") && words.contains("esc to ")
}

fn is_keys_line(line: &str) -> bool {
    let words = kt::trim(line);
    words.starts_with("enter ") && words.contains("esc")
}

/// The line from `column` on, counted in characters; a shorter line reads as
/// empty.
fn slice(line: &str, column: i64) -> &str {
    let start = usize::try_from(column).unwrap_or(0);
    line.grapheme_indices(true)
        .nth(start)
        .map_or("", |(at, _)| &line[at..])
}

struct NumberedRow {
    number: i32,
    label: String,
    detail: String,
    has_cursor: bool,
    is_current: bool,
    is_default: bool,
}

/// `› 3. High (current)    Greater reasoning depth` → its parts.
fn numbered_row(raw: &str) -> Option<NumberedRow> {
    let (line, has_cursor) = match raw.strip_prefix("› ") {
        Some(rest) => (rest, true),
        None => (raw.strip_prefix("  ")?, false),
    };
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let number = kt::to_int_or_null(&line[..digits])?;
    let rest = line[digits..].strip_prefix(". ")?;
    // The label ends where two spaces start the description.
    let (label, detail) = rest.split_once("  ").unwrap_or((rest, ""));
    let mut label = kt::trim(label);
    let detail = kt::trim(detail).to_string();
    let mut is_current = false;
    let mut is_default = false;
    // Both marks: "Medium (default) (current)" in either order.
    for _ in 0..2 {
        if let Some(rest) = label.strip_suffix(" (current)") {
            label = rest;
            is_current = true;
        }
        if let Some(rest) = label.strip_suffix(" (default)") {
            label = rest;
            is_default = true;
        }
    }
    if label.is_empty() {
        return None;
    }
    Some(NumberedRow {
        number,
        label: label.to_string(),
        detail,
        has_cursor,
        is_current,
        is_default,
    })
}
