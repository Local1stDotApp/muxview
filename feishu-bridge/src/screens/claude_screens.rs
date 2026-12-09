//! Claude Code's own screens for changing a running session, read off its
//! terminal: the permission mode in its footer, the `/model` picker, the
//! `/effort` slider, the question it may ask before a switch, and the
//! background work listed under its footer. Port of `ClaudeScreens.swift`
//! (and `ClaudeScreens.kt`). Each function takes a plain screen: a read
//! without `--format ansi`, or `ClaudeInputBox::plain_text` of one with it.
//!
//! XFiles changes a running session the way a person does at the desk, with
//! Claude Code's own keys: Shift+Tab steps through the permission modes, and
//! the pickers' `s` key applies a model or an effort to this session only.
//! Neither writes a settings file. Enter would save the pick as the default
//! for new sessions, and a digit picks a row the same way; neither is sent.
//!
//! Checked against Claude Code 2.1.325 (2026-11-14).

use super::{is_space_or_newline, screen_lines, trim_spaces, words};

/// `claude --effort` levels, lowest first (`AgentStartOptions.efforts`).
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

// ---- Permission mode ----

/// The modes Shift+Tab steps through, in its order. Bypass is in the cycle
/// only when Claude Code started with `--dangerously-skip-permissions` or
/// `--allow-dangerously-skip-permissions`.
pub const MODE_CYCLE: [&str; 5] = [
    "auto",
    "default",
    "acceptEdits",
    "plan",
    "bypassPermissions",
];

/// The footer's words for each mode. Manual is `default` in settings and on
/// the command line.
const FOOTER_MODES: [(&str, &str); 8] = [
    ("bypass permissions on", "bypassPermissions"),
    ("accept edits on", "acceptEdits"),
    ("plan mode on", "plan"),
    ("auto mode on", "auto"),
    ("manual mode on", "default"),
    ("default mode on", "default"),
    ("don't ask mode on", "dontAsk"),
    ("don’t ask mode on", "dontAsk"),
];

/// The mode the footer names, under the input box. `None` when the screen
/// has no box (a menu or a dialog is up), or a footer that names none,
/// which is how versions before 2.1.3xx show Manual.
pub fn permission_mode(screen: &str) -> Option<&'static str> {
    let lines = plain_lines(screen);
    let bottom_rule = lines.iter().rposition(|line| is_rule(line))?;
    lines[bottom_rule + 1..].iter().find_map(|line| {
        let lowered = line.to_lowercase();
        FOOTER_MODES
            .iter()
            .find(|(words, _)| lowered.contains(words))
            .map(|&(_, mode)| mode)
    })
}

/// The effort Claude Code shows over its input box (`◉ xhigh · /effort`);
/// `None` when it shows none (automatic effort, or a model without one).
pub fn effort_indicator(screen: &str) -> Option<&'static str> {
    let lines = plain_lines(screen);
    let bottom_rule = lines.iter().rposition(|line| is_rule(line))?;
    let top_rule = lines[..bottom_rule]
        .iter()
        .rposition(|line| is_rule(line))?;
    // On the line over the box, or the box's own top edge.
    lines[top_rule.saturating_sub(2)..=top_rule]
        .iter()
        .rev()
        .find_map(|line| {
            let marker = line.find(" · /effort")?;
            effort(words(&line[..marker]).next_back().unwrap_or_default())
        })
}

// ---- Background work ----

/// What Claude Code runs in the background, as its footer and the list
/// under it show: `· 2 shells ·`, then `⏺ main` and a row per agent
/// (`◯ general-purpose  Run sleep 120      6s · ↓ 31.2k tokens`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Background {
    pub shells: usize,
    pub agents: Vec<BackgroundAgent>,
}

/// `ClaudeScreens.Background.Agent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundAgent {
    /// The agent's type, as Claude Code names it (`general-purpose`).
    pub name: String,
    /// What it is doing, in its own words; may be empty.
    pub activity: String,
    /// How long it has run (`6s`, `33m 25s`).
    pub elapsed: Option<String>,
}

impl Background {
    pub const NONE: Self = Self {
        shells: 0,
        agents: Vec::new(),
    };

    pub fn count(&self) -> usize {
        self.shells + self.agents.len()
    }
}

/// `None` when the screen has no input box (a menu or a dialog is up).
pub fn background(screen: &str) -> Option<Background> {
    let lines = plain_lines(screen);
    let bottom_rule = lines.iter().rposition(|line| is_rule(line))?;
    if !lines[..bottom_rule].iter().any(|line| is_rule(line)) {
        return None;
    }
    let mut shells = 0;
    let mut agents = Vec::new();
    for line in &lines[bottom_rule + 1..] {
        let trimmed = trim_spaces(line);
        if let Some(count) = shell_count(trimmed) {
            shells = count;
            continue;
        }
        let mut chars = trimmed.chars();
        if !chars.next().is_some_and(|mark| AGENT_MARKS.contains(&mark)) {
            continue;
        }
        // A mark drawn as an emoji carries a variation selector (Kotlin
        // drops it; Swift reads the pair as one character, not a mark).
        let rest = chars.as_str().trim_start_matches('\u{fe0f}');
        let columns: Vec<&str> = trim_spaces(rest)
            .split("  ")
            .map(trim_spaces)
            .filter(|column| !column.is_empty())
            .collect();
        let Some(&name) = columns.first() else {
            continue;
        };
        if name == "main" {
            continue;
        }
        let stats = if columns.len() > 2 {
            columns.last().copied()
        } else if columns.len() == 2 && is_stats(columns[1]) {
            Some(columns[1])
        } else {
            None
        };
        let activity = if columns.len() > 2 || (stats.is_none() && columns.len() == 2) {
            columns[1]
        } else {
            ""
        };
        let elapsed = stats
            .map(|stats| trim_spaces(stats.split(" · ").next().unwrap_or_default()).to_owned());
        agents.push(BackgroundAgent {
            name: name.to_owned(),
            activity: activity.to_owned(),
            elapsed,
        });
    }
    Some(Background { shells, agents })
}

const AGENT_MARKS: [char; 11] = ['◯', '○', '◉', '●', '◐', '◑', '◒', '◓', '⏺', '✓', '✗'];

/// `· 2 shells ·` or `1 active shell` in the footer.
fn shell_count(line: &str) -> Option<usize> {
    line.split('·').find_map(|part| {
        let words: Vec<&str> = words(trim_spaces(part)).collect();
        if words.len() < 2 {
            return None;
        }
        let number = words[0].parse().ok()?;
        let noun = if words.len() >= 3 && words[1] == "active" {
            words[2]
        } else {
            words[1]
        };
        (noun == "shell" || noun == "shells").then_some(number)
    })
}

/// `6s · ↓ 31.2k tokens`: how long, and how much (`^\d+[hms]`).
fn is_stats(text: &str) -> bool {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    text.contains("tokens") || (rest.len() < text.len() && rest.starts_with(['h', 'm', 's']))
}

// ---- Model picker ----

/// The `/model` picker: "Select model", numbered rows, a `❯` on the row the
/// cursor is on, a `✔` on the session's model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPicker {
    pub rows: Vec<ModelPickerRow>,
    /// Index into `rows`; `None` when the cursor is elsewhere ("More models").
    pub cursor: Option<usize>,
    /// The footer offers "s to use this session only".
    pub offers_session_only: bool,
    /// The effort the row under the cursor would run at
    /// (`◐ Medium effort (default) ←/→ to adjust`); `None` for automatic.
    pub effort: Option<&'static str>,
}

/// `ClaudeScreens.ModelPicker.Row`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPickerRow {
    pub number: u32,
    /// The name column ("Opus 5.5", "Default (recommended)").
    pub label: String,
    pub is_current: bool,
}

impl ModelPicker {
    /// The row for a `--model` alias (`opus`, `sonnet`…): the one whose name
    /// starts with the family, not "Default", which names its model only in
    /// the description.
    pub fn index_of_model(&self, alias: &str) -> Option<usize> {
        let family = alias.to_lowercase();
        self.rows
            .iter()
            .position(|row| row.label.to_lowercase().starts_with(&family))
    }
}

pub fn model_picker(screen: &str) -> Option<ModelPicker> {
    let lines = plain_lines(screen);
    let title = lines
        .iter()
        .rposition(|line| trim_spaces(line) == "Select model")?;
    let mut rows = Vec::new();
    let mut cursor = None;
    let mut session_only = false;
    let mut current_effort = None;
    for line in &lines[title + 1..] {
        if line.contains("this session only") {
            session_only = true;
        }
        if let Some(marker) = line.find(" effort")
            && line.contains("←/→")
        {
            let word = words(&line[..marker])
                .next_back()
                .unwrap_or_default()
                .to_lowercase();
            if let Some(level) = effort(&word) {
                current_effort = Some(level);
            }
        }
        let Some(choice) = numbered_choice(line) else {
            continue;
        };
        let mut label = choice.text;
        if let Some(gap) = label.find("  ") {
            label = &label[..gap];
        }
        let is_current = label.contains('✔');
        let label = trim_spaces(&label.replace('✔', "")).to_owned();
        if choice.has_cursor {
            cursor = Some(rows.len());
        }
        rows.push(ModelPickerRow {
            number: choice.number,
            label,
            is_current,
        });
    }
    if rows.is_empty() {
        return None;
    }
    Some(ModelPicker {
        rows,
        cursor,
        offers_session_only: session_only,
        effort: current_effort,
    })
}

// ---- Effort slider ----

/// The `/effort` slider: the levels in a row, with `▲` above the chosen one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffortSlider {
    pub levels: Vec<&'static str>,
    /// Index into `levels`; `None` while the effort is automatic (no `▲`).
    pub selected: Option<usize>,
    pub offers_session_only: bool,
}

pub fn effort_slider(screen: &str) -> Option<EffortSlider> {
    let lines = plain_lines(screen);
    let labels_index = lines.iter().rposition(|line| is_effort_labels(line))?;
    let labels: Vec<char> = lines[labels_index].chars().collect();
    // Each level and the column it starts at.
    let mut levels: Vec<(&'static str, usize)> = Vec::new();
    let mut column = 0;
    while column < labels.len() {
        if labels[column] == ' ' {
            column += 1;
            continue;
        }
        let start = column;
        while column < labels.len() && labels[column] != ' ' {
            column += 1;
        }
        let word: String = labels[start..column].iter().collect();
        let Some(level) = effort(&word) else { break };
        levels.push((level, start));
    }
    let mark = labels_index
        .checked_sub(1)
        .and_then(|above| lines[above].chars().position(|c| c == '▲'));
    // The level whose middle is nearest the mark.
    let selected = mark.and_then(|mark| {
        let distance = |(name, start): &(&str, usize)| {
            (*start as f64 + (name.chars().count() as f64 - 1.0) / 2.0 - mark as f64).abs()
        };
        (0..levels.len()).min_by(|&a, &b| distance(&levels[a]).total_cmp(&distance(&levels[b])))
    });
    let session_only = lines[labels_index..]
        .iter()
        .any(|line| line.contains("this session only"));
    Some(EffortSlider {
        levels: levels.into_iter().map(|(name, _)| name).collect(),
        selected,
        offers_session_only: session_only,
    })
}

/// `low     medium     high     xhigh      max      Tab to toggle`: the
/// levels first, then the Ultracode hint.
fn is_effort_labels(line: &str) -> bool {
    let levels: Vec<&str> = words(line)
        .take_while(|word| EFFORTS.contains(word))
        .collect();
    levels.len() >= 3 && levels[0] == "low" && levels.contains(&"high")
}

// ---- Confirmation ----

/// A question Claude Code asks before it switches ("Switch model? … full
/// history gets re-read"), with its numbered answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    pub message: String,
    pub choices: Vec<QuestionChoice>,
}

/// `ClaudeScreens.Question.Choice`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionChoice {
    /// The digit that picks it.
    pub key: String,
    pub label: String,
}

/// The question at the bottom of the screen: a line ending in "?" under the
/// panel's top edge, what it says, then two or more numbered answers.
///
/// A permission dialog ("Create file … Do you want to create hello.txt?")
/// opens on its tool, not on its question, so it is not one of these; read
/// it with `agent_screen_text`.
pub fn question(screen: &str) -> Option<Question> {
    let lines = plain_lines(screen);
    // A side question ends in "?" too, and its answer may number things.
    if side_panel_edge(&lines).is_some() {
        return None;
    }
    let edge = lines
        .iter()
        .rposition(|line| is_rule(line) || is_panel_edge(line))?;
    let body: Vec<&str> = lines[edge + 1..]
        .iter()
        .map(|line| trim_spaces(line))
        .collect();
    let title_index = body.iter().position(|line| !line.is_empty())?;
    let title = body[title_index];
    if !title.ends_with('?') {
        return None;
    }
    let mut message = Vec::new();
    let mut choices = Vec::new();
    for &line in &body[title_index + 1..] {
        if let Some(choice) = numbered_choice(line) {
            choices.push(QuestionChoice {
                key: choice.number.to_string(),
                label: choice.text.to_owned(),
            });
        } else if choices.is_empty() {
            message.push(line);
        }
    }
    if choices.len() < 2 {
        return None;
    }
    let message = at_most_two_line_breaks(&message.join("\n"));
    Some(Question {
        title: title.to_owned(),
        message: message.trim_matches(is_space_or_newline).to_owned(),
        choices,
    })
}

/// Swift's `replacingOccurrences(of: #"\n{3,}"#, with: "\n\n")`.
fn at_most_two_line_breaks(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut run = 0;
    for c in text.chars() {
        run = if c == '\n' { run + 1 } else { 0 };
        if run <= 2 {
            kept.push(c);
        }
    }
    kept
}

// ---- Keys ----

/// Presses that move a cursor from `from` to `to`.
pub fn moves<'a>(from: usize, to: usize, back: &'a str, forward: &'a str) -> Vec<&'a str> {
    if to >= from {
        vec![forward; to - from]
    } else {
        vec![back; from - to]
    }
}

// ---- Working line ----

/// The marks Claude Code's spinner turns through.
const SPINNER_MARKS: [char; 8] = ['·', '✢', '✳', '✶', '✻', '✽', '*', '∗'];

/// The lines Claude Code draws over its input box while it works, which its
/// log never holds: `✽ Processing… (25m 7s · ↓ 105.6k tokens)`, then those
/// under it down to the box (`⎿ Tip: …`, a notice), each trimmed. `None`
/// when the screen shows none, or no box. As `ClaudeScreens.activity`, kept
/// as the screen words it. A side question's panel takes the box's place,
/// and the working line stays over it while the turn goes on.
pub fn activity(screen: &str) -> Option<Vec<String>> {
    let lines = plain_lines(screen);
    let (index, top) = working_line(&lines)?;
    let mut shown = vec![trim_spaces(&lines[index]).to_owned()];
    shown.extend(
        lines[index + 1..top]
            .iter()
            .map(|line| trim_spaces(line))
            .filter(|line| !line.is_empty())
            .map(str::to_owned),
    );
    Some(shown)
}

/// Where the working line stands, and the top of the input box (or of a
/// side question's panel) under it.
fn working_line(lines: &[String]) -> Option<(usize, usize)> {
    let top = match side_panel_edge(lines) {
        Some(edge) => edge,
        None => {
            let bottom = lines.iter().rposition(|line| is_rule(line))?;
            lines[..bottom].iter().rposition(|line| is_rule(line))?
        }
    };
    // Close over the box; the answer's own lines are further up.
    (top.saturating_sub(8)..top).rev().find_map(|index| {
        let line = trim_spaces(&lines[index]);
        let starts_with_spinner = line
            .chars()
            .next()
            .is_some_and(|c| SPINNER_MARKS.contains(&c));
        let ellipsis_near = line
            .find('…')
            .is_some_and(|at| line[..at].chars().count() < 60);
        (starts_with_spinner && ellipsis_near).then_some((index, top))
    })
}

// ---- Step under way ----

/// A step Claude Code draws as under way over its working line: what a
/// call is doing, and the call under it.
///
/// ```text
/// ● Downloading four screenshots · 6s
///   ⎿  $ curl -sO https://example.com/a.png (7s)
///      (ctrl+b to run in background)
///
/// ✽ Processing… (2m 5s · ↓ 9.2k tokens)
/// ```
///
/// The screen is the only place sure to have it while the call runs: Claude
/// Code 2.1.333 wrote a call to its log when the call ended, with its
/// result (checked 2026-12-01; a shell command 30 s into its run was not in
/// the log), and 2.1.334 writes some calls as they start and others later
/// (checked 2026-12-02); 2.1.335 wrote a web-fetch agent and a shell command
/// made together a second or two after both had started (checked
/// 2026-12-03). The step stays drawn after its call has ended, its dot
/// still grey, until words or another step follow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// The step's own line, as the terminal words it, its line breaks
    /// undone: "Downloading four screenshots · 6s".
    pub title: String,
    /// The lines under it, each as the terminal words it, from its `⎿` on.
    pub under: Vec<String>,
}

/// How many lines of a step a client shows; an agent under way lists its
/// own steps under its line, and they change as it goes.
const STEP_LINES: usize = 12;

/// How many steps under way a screen is read for, from its working line up.
const MOST_STEPS: usize = 8;

/// The step under way on a screen read with `--format ansi`, the last of
/// [`steps`]. `None` when the last thing over the working line is no step
/// under way, or the screen shows no working line.
#[cfg(test)]
pub fn step(screen: &str) -> Option<Step> {
    steps(screen).pop()
}

/// The steps under way on a screen read with `--format ansi`, top first:
/// calls made together run side by side, and Claude Code draws each one it
/// doesn't fold on a line of its own (a fetch beside a shell command), each
/// block over the working line behind a dot of its own. Their colours tell
/// them from the rest. Claude Code draws the dot before a step under way
/// grey, and blinks it (a grey dot, then grey spaces in its place); a
/// finished call's dot is green or red, the model's words have a dot in the
/// text's colour, and a folded run of finished calls starts with spaces of
/// no colour. Empty when the last thing over the working line is none of
/// that, or the screen shows no working line.
pub fn steps(screen: &str) -> Vec<Step> {
    let raw: Vec<&str> = screen_lines(screen).collect();
    let lines = plain_lines(&super::claude_input_box::ClaudeInputBox::plain_text(screen));
    if lines.len() != raw.len() {
        return Vec::new();
    }
    let Some((working, top)) = working_line(&lines) else {
        return Vec::new();
    };
    let columns = display_width(lines[top].trim_end_matches(' '));
    let mut steps = Vec::new();
    let mut below = working;
    while steps.len() < MOST_STEPS {
        let Some(end) = lines[..below].iter().rposition(|line| !is_blank(line)) else {
            break;
        };
        let end = end + 1;
        let start = lines[..end]
            .iter()
            .rposition(|line| is_blank(line))
            .map_or(0, |blank| blank + 1);
        below = start;
        // A message typed while the turn runs waits between the steps and
        // the working line ("❯ …", "⎿ Queued · ctrl+enter to send now").
        let queued = lines[start].starts_with('❯')
            && lines[start..end]
                .iter()
                .any(|line| trim_spaces(line).starts_with("⎿") && line.contains("Queued"));
        if queued && steps.is_empty() {
            continue;
        }
        if !starts_under_way(raw[start]) {
            break;
        }
        match block_step(&lines[start..end], columns) {
            Some(step) => steps.push(step),
            None => break,
        }
    }
    steps.reverse();
    steps
}

/// A step under way, from the block of lines the screen draws it in.
fn block_step(block: &[String], columns: usize) -> Option<Step> {
    let mark_width = |line: &str| line.chars().take(2).count();
    let first_under = block
        .iter()
        .position(|line| trim_spaces(line).starts_with('⎿'))
        .unwrap_or(block.len());
    let title = rejoined(
        block[..first_under].iter().enumerate().map(|(n, line)| {
            // The dot and its space, or the two columns a later line is in.
            let cut = if n == 0 {
                mark_width(line)
            } else {
                line.chars().take_while(|&c| c == ' ').count().min(2)
            };
            (line.chars().skip(cut).collect::<String>(), cut)
        }),
        columns,
    )
    .join(" ");
    let title = trim_spaces(&title).to_owned();
    if title.is_empty() {
        return None;
    }
    let under = rejoined(
        block[first_under..].iter().map(|line| {
            let indent = line.chars().take_while(|&c| c == ' ').count();
            (line.chars().skip(indent).collect::<String>(), indent)
        }),
        columns,
    )
    .into_iter()
    .take(STEP_LINES)
    .map(|line| match line.strip_prefix('⎿') {
        Some(rest) => format!("⎿ {}", trim_spaces(rest)),
        None => line,
    })
    .collect();
    Some(Step { title, under })
}

/// A word this long that fills its line to the edge was cut by the
/// terminal (a path, a URL), not moved to the next line.
const CUT_WORD: usize = 20;

/// Lines the terminal broke put back together: a line runs on into the
/// next when the next one's first word would not have fit after it. They
/// join with a space, but for a long word cut at the screen's edge, which
/// goes on with none. A line that starts a new `⎿` is its own. Each line
/// comes with the columns left of it.
fn rejoined(lines: impl Iterator<Item = (String, usize)>, columns: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut previous_width = 0;
    for (line, indent) in lines {
        let line = line.trim_end_matches(' ').to_owned();
        let width = indent + display_width(&line);
        let word_width = line.split(' ').next().map_or(0, display_width);
        let ran_on =
            !out.is_empty() && !line.starts_with('⎿') && previous_width + 1 + word_width >= columns;
        match out.last_mut() {
            Some(last) if ran_on => {
                let cut = previous_width >= columns
                    && last.rsplit(' ').next().map_or(0, display_width) >= CUT_WORD;
                if !cut {
                    last.push(' ');
                }
                last.push_str(&line);
            }
            _ => out.push(line),
        }
        previous_width = width;
    }
    out
}

/// Whether a raw screen line starts with the mark of a step under way: a
/// dot (`●`, or `⏺` where Claude Code runs on macOS), or the spaces a
/// blinking dot leaves, in grey.
fn starts_under_way(raw: &str) -> bool {
    let mut grey = false;
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            return grey && matches!(c, '●' | '⏺' | ' ');
        }
        if chars.next() != Some('[') {
            return false;
        }
        let mut parameters = String::new();
        let mut last = None;
        for next in chars.by_ref() {
            if ('\u{40}'..='\u{7e}').contains(&next) {
                last = Some(next);
                break;
            }
            parameters.push(next);
        }
        if last != Some('m') {
            continue;
        }
        let codes: Vec<u32> = parameters
            .split(';')
            .map(|code| code.parse().unwrap_or(0))
            .collect();
        let mut index = 0;
        while index < codes.len() {
            match codes[index..] {
                [0, ..] | [39, ..] | [22, ..] => grey = false,
                // Dim, or bright black.
                [2, ..] | [90, ..] => grey = true,
                [38, 2, r, g, b, ..] => {
                    // Neither the text's own white or black.
                    grey = r == g && g == b && (40..=215).contains(&r);
                    index += 4;
                }
                [38, 5, n, ..] => {
                    grey = n == 8 || (236..=251).contains(&n);
                    index += 2;
                }
                [30..=37, ..] | [91..=97, ..] => grey = false,
                _ => {}
            }
            index += 1;
        }
    }
    false
}

// ---- Side question ----

/// Claude Code's `/btw` panel. It takes the input box's place until Esc (or
/// Enter, or Space) closes it: the side questions asked so far, the answer
/// to the one shown, and a footer of keys. Claude Code asks with
/// `skipTranscript`, so none of it reaches the log; the screen is the only
/// place it shows. While it is up, the panel takes every key, and a message
/// typed then is lost: Esc goes first. Port of `ClaudeScreens.SideQuestion`;
/// checked against Claude Code 2.1.329 (2026-11-20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideQuestion {
    /// The panel as a card shows it: the questions, the answer with the
    /// terminal's own line breaks undone, and the footer.
    pub text: String,
    /// The question shown: the last `/btw` line.
    pub question: String,
    /// The answer the panel shows; empty while it is being worked out.
    pub answer: String,
    /// The answer runs on past what the panel shows (`↑/↓ to scroll`).
    pub scrolls: bool,
    /// The keys the footer offers, in its order.
    pub keys: Vec<SideKey>,
}

/// A key the panel's footer offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideKey {
    /// What the key reads as (`↑`, `⇧←`, `f`, `esc`).
    pub label: String,
    /// What Herdr sends; [`SIDE_COPY_KEY`] is done by the client.
    pub key: String,
    /// The footer's words for it (`fork`, `close`).
    pub action: String,
}

/// The apps' copy key: Claude Code's `c` copies to the clipboard of the
/// computer it runs on.
pub const SIDE_COPY_KEY: &str = "copy";

/// `/btw why?`: a message that opens the panel instead of a turn.
pub fn is_side_question(text: &str) -> bool {
    let trimmed = text.trim_matches(is_space_or_newline);
    trimmed == "/btw" || trimmed.starts_with("/btw ") || trimmed.starts_with("/btw\n")
}

pub fn side_question(screen: &str) -> Option<SideQuestion> {
    let lines = plain_lines(screen);
    let edge = side_panel_edge(&lines)?;
    let columns = lines[edge].chars().count();
    let mut body: Vec<&str> = lines[edge + 1..].iter().map(String::as_str).collect();
    while body.last().is_some_and(|l| is_blank(l)) {
        body.pop();
    }
    while body.first().is_some_and(|l| is_blank(l)) {
        body.remove(0);
    }
    if body.is_empty() {
        return None;
    }

    let mut heads: Vec<String> = Vec::new();
    let mut index = 0;
    while index < body.len() {
        let trimmed = trim_spaces(body[index]);
        if !trimmed.starts_with("/btw") && !is_earlier_count(trimmed) {
            break;
        }
        heads.push(trimmed.to_owned());
        index += 1;
    }
    let question = heads.iter().rev().find(|h| h.starts_with("/btw"))?.clone();

    let mut rest: Vec<&str> = body[index..].to_vec();
    let mut footer: Option<String> = None;
    if rest.last().is_some_and(|l| is_side_footer(l)) {
        footer = rest.pop().map(|l| trim_spaces(l).to_owned());
    }
    let mut answer_lines: Vec<String> = rest.into_iter().map(without_scroll_mark).collect();
    while answer_lines.first().is_some_and(|l| is_blank(l)) {
        answer_lines.remove(0);
    }
    while answer_lines.last().is_some_and(|l| is_blank(l)) {
        answer_lines.pop();
    }
    let indent = answer_lines
        .iter()
        .filter(|l| !is_blank(l))
        .map(|l| l.chars().take_while(|&c| c == ' ').count())
        .min()
        .unwrap_or(0);
    let answer_text = unwrapped(&answer_lines, columns, indent);
    let answering = answer_lines.len() == 1 && is_working(&answer_lines[0]);

    // Claude Code adds "· " and a notice after the hints; only hints name keys.
    let hints: Vec<&str> = footer
        .as_deref()
        .map(|f| {
            f.split(" · ")
                .map(trim_spaces)
                .filter(|h| h.contains(" to "))
                .collect()
        })
        .unwrap_or_default();
    let scrolls = hints.iter().any(|h| h.ends_with(" to scroll"));
    let key = |label: &str, key: &str, action: &str| SideKey {
        label: label.to_owned(),
        key: key.to_owned(),
        action: action.to_owned(),
    };
    let mut keys = Vec::new();
    for hint in &hints {
        let Some((chord, action)) = hint.split_once(" to ") else {
            continue;
        };
        match chord.to_lowercase().as_str() {
            "↑/↓" => {
                keys.push(key("↑", "up", action));
                keys.push(key("↓", "down", action));
            }
            "⇧←/→" | "shift+←/→" | "shift+left/right" => {
                keys.push(key("⇧←", "shift+left", action));
                keys.push(key("⇧→", "shift+right", action));
            }
            // Only an answer read whole is copied.
            "c" if !scrolls && !answering => keys.push(key("c", SIDE_COPY_KEY, action)),
            "f" => keys.push(key("f", "f", action)),
            "x" => keys.push(key("x", "x", action)),
            "esc" => keys.push(key("esc", "esc", action)),
            _ => {}
        }
    }
    // Esc always closes it, whatever the footer shows meanwhile ("Forking…").
    if !keys.iter().any(|k| k.key == "esc") {
        keys.push(key("esc", "esc", "close"));
    }

    let mut shown = heads;
    if !answer_text.is_empty() {
        shown.push(String::new());
        shown.push(answer_text.clone());
    }
    if let Some(footer) = &footer {
        shown.push(String::new());
        shown.push(footer.clone());
    }
    Some(SideQuestion {
        text: shown.join("\n"),
        question: trim_spaces(&question[4..]).to_owned(),
        answer: if answering {
            String::new()
        } else {
            answer_text
        },
        scrolls,
        keys,
    })
}

/// The panel's top edge: a `▔` line with a `/btw` line (or the count of
/// earlier ones) as the first thing under it.
fn side_panel_edge(lines: &[String]) -> Option<usize> {
    let edge = lines.iter().rposition(|line| is_panel_edge(line))?;
    let next = lines[edge + 1..].iter().find(|l| !is_blank(l))?;
    let next = trim_spaces(next);
    (next.starts_with("/btw ") || next == "/btw" || is_earlier_count(next)).then_some(edge)
}

/// `(+3 earlier /btw)`.
fn is_earlier_count(line: &str) -> bool {
    line.starts_with("(+") && line.ends_with(" earlier /btw)")
}

fn is_side_footer(line: &str) -> bool {
    let lowered = line.to_lowercase();
    lowered.contains("esc to close") || lowered.contains("forking…")
}

/// `✳ Answering…`, a spinner mark and a word.
fn is_working(line: &str) -> bool {
    let trimmed = trim_spaces(line);
    trimmed
        .chars()
        .next()
        .is_some_and(|c| SPINNER_MARKS.contains(&c))
        && trimmed.contains('…')
}

/// The `↑` or `↓` the answer's box draws at its right edge when it scrolls.
fn without_scroll_mark(line: &str) -> String {
    let Some(before) = line.strip_suffix(['↑', '↓']) else {
        return line.to_owned();
    };
    if !before.ends_with("  ") && !before.chars().all(|c| c == ' ') {
        return line.to_owned();
    }
    before.trim_end_matches(' ').to_owned()
}

/// The answer's lines, `indent` columns in, as one text: a line the terminal
/// broke because the next word did not fit runs on, so a client wraps it to
/// its own width. Lists, tables and code keep their lines.
pub fn unwrapped(lines: &[String], columns: usize, indent: usize) -> String {
    // The box leaves the panel's margins and a column for its scroll marks.
    let width = columns.saturating_sub(indent + 1);
    let mut out: Vec<String> = Vec::new();
    let mut previous_width = 0;
    for raw in lines {
        let spaces = raw.chars().take_while(|&c| c == ' ').count();
        let line: String = raw.chars().skip(indent.min(spaces)).collect();
        let trimmed_end = line.trim_end_matches(' ').to_owned();
        let joins = match (out.last(), first_unit(&trimmed_end)) {
            (Some(last), Some(word)) => {
                let word_width = display_width(&word);
                let gap = usize::from(!(word_width > 1 && word.chars().count() == 1));
                !is_blank(last)
                    && !starts_own_line(&trimmed_end)
                    && !last.contains('│')
                    && !trimmed_end.starts_with(' ')
                    && previous_width + gap + word_width > width
            }
            _ => false,
        };
        if joins {
            let last = out.last_mut().expect("joins only after a line");
            // Wide text breaks between characters, with no space to put back.
            let wide = last
                .chars()
                .last()
                .is_some_and(|c| display_width(&c.to_string()) > 1)
                || trimmed_end
                    .chars()
                    .next()
                    .is_some_and(|c| display_width(&c.to_string()) > 1);
            if !wide {
                last.push(' ');
            }
            last.push_str(&trimmed_end);
        } else {
            out.push(trimmed_end.clone());
        }
        previous_width = display_width(&trimmed_end);
    }
    out.join("\n")
}

/// What the terminal could not fit on the line before: the first word, or
/// the first character of wide text, which breaks anywhere.
fn first_unit(line: &str) -> Option<String> {
    let first = line.chars().next()?;
    if display_width(&first.to_string()) > 1 {
        return Some(first.to_string());
    }
    line.split(' ').find(|w| !w.is_empty()).map(str::to_owned)
}

/// A list item, a heading, a table row or a fence: a line of its own.
fn starts_own_line(line: &str) -> bool {
    let trimmed = trim_spaces(line);
    if ["- ", "* ", "• ", "# ", "> ", "```", "│", "┌", "├", "└", "|"]
        .iter()
        .any(|p| trimmed.starts_with(p))
    {
        return true;
    }
    let after = trimmed.trim_start_matches(|c: char| c.is_ascii_digit());
    after.len() < trimmed.len() && (after.starts_with(". ") || after.starts_with(") "))
}

/// Terminal columns: East Asian wide characters and emoji take two.
pub fn display_width(text: &str) -> usize {
    text.chars()
        .map(|c| {
            let value = u32::from(c);
            let zero = matches!(value, 0x0300..=0x036F | 0x200D | 0xFE00..=0xFE0F);
            let wide = matches!(value,
                0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF
                | 0x4E00..=0x9FFF | 0xA000..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
                | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1F64F
                | 0x1F900..=0x1F9FF | 0x20000..=0x3FFFD);
            if zero {
                0
            } else if wide {
                2
            } else {
                1
            }
        })
        .sum()
}

fn is_blank(line: &str) -> bool {
    line.chars().all(|c| c == ' ')
}

// ---- Lines ----

fn effort(word: &str) -> Option<&'static str> {
    EFFORTS.into_iter().find(|&level| level == word)
}

fn plain_lines(screen: &str) -> Vec<String> {
    screen_lines(screen)
        .map(|line| line.replace('\u{a0}', " "))
        .collect()
}

/// `❯ 2.  Opus 5.5 ✔   For complex work` → (2, "Opus 5.5 ✔   For complex work", cursor).
struct NumberedChoice<'a> {
    number: u32,
    text: &'a str,
    has_cursor: bool,
}

fn numbered_choice(raw: &str) -> Option<NumberedChoice<'_>> {
    let mut line = trim_spaces(raw);
    let mut has_cursor = false;
    if let Some(rest) = line.strip_prefix(['❯', '>']) {
        has_cursor = true;
        line = trim_spaces(rest);
    }
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = &line[..line.len() - rest.len()];
    if digits.is_empty() {
        return None;
    }
    let number = digits.parse().ok()?;
    let text = rest.strip_prefix('.')?;
    Some(NumberedChoice {
        number,
        text: trim_spaces(text),
        has_cursor,
    })
}

fn is_rule(line: &str) -> bool {
    let mut marks = 0;
    for c in line.chars().filter(|&c| c != ' ') {
        if c != '─' {
            return false;
        }
        marks += 1;
    }
    marks >= 20
}

/// The top edge Claude Code draws over a picker or a question.
fn is_panel_edge(line: &str) -> bool {
    line.chars().filter(|&c| c == '▔').count() >= 20
}

#[cfg(test)]
mod tests {
    //! Claude Code 2.1.325's screens, as `herdr agent read --source visible`
    //! printed them on 2026-11-14. Port of `ClaudeScreensTests.swift`, with
    //! the assertions `ClaudeScreensTest.kt` adds.

    use super::*;

    fn rule() -> String {
        "─".repeat(80)
    }

    fn edge() -> String {
        "▔".repeat(80)
    }

    fn idle(footer: &str) -> String {
        [
            " ▐▛███▛█   Claude Code v2.1.325".to_owned(),
            String::new(),
            format!("{}◉ xhigh · /effort", " ".repeat(70)),
            rule(),
            "❯\u{a0}Try \"fix lint errors\"".to_owned(),
            rule(),
            "  Opus 5.5 xhigh │ ~/code/harbor │  main".to_owned(),
            "  ░░░░░░░░░░░░ --% │ $0.00 │ 0m │ +0 -0".to_owned(),
            format!("  {footer}"),
        ]
        .join("\n")
    }

    #[test]
    fn the_working_line_and_its_tip_come_off_the_screen() {
        let screen = format!(
            "⏺ Reading the log.\n\n✽ Processing… (25m 7s · ↓ 105.6k tokens · thinking with xhigh effort)\n  ⎿  Tip: Use /btw to ask a quick side question\n\n{}\n❯ \n{}\n  ⏵⏵ bypass permissions on\n",
            rule(),
            rule()
        );
        assert_eq!(
            activity(&screen),
            Some(vec![
                "✽ Processing… (25m 7s · ↓ 105.6k tokens · thinking with xhigh effort)".to_owned(),
                "⎿  Tip: Use /btw to ask a quick side question".to_owned(),
            ])
        );
        // At its prompt, Claude Code draws none; "…" in an answer is not one.
        let idle = format!("⏺ Done… mostly.\n\n{}\n❯ \n{}\n", rule(), rule());
        assert_eq!(activity(&idle), None);
    }

    // Claude Code 2.1.333's colours, as `herdr agent read --source visible
    // --format ansi` printed them on 2026-12-01 (its dark theme): grey for a
    // step under way and for what is under any step, white for the model's
    // words, green for a finished call.
    const GREY: &str = "\u{1b}[0m\u{1b}[38;2;153;153;153m";
    const WHITE: &str = "\u{1b}[0m\u{1b}[38;2;255;255;255m";
    const GREEN: &str = "\u{1b}[0m\u{1b}[38;2;78;186;101m";
    const ORANGE: &str = "\u{1b}[0m\u{1b}[38;2;215;119;87m";
    const RESET: &str = "\u{1b}[0m";

    /// A turn under way: what the screen shows over the working line, then
    /// the working line, the input box (60 columns) and the footer.
    fn working(over: &[String]) -> String {
        let rule = "─".repeat(60);
        let mut lines = vec![
            format!("{WHITE}● {RESET}The shots are missing; fetching them."),
            String::new(),
        ];
        lines.extend(over.iter().cloned());
        lines.extend([
            String::new(),
            format!(
                "{ORANGE}✽{RESET} {ORANGE}Processing… {RESET}{GREY}(2m 5s · ↓ 9.2k tokens){RESET}"
            ),
            String::new(),
            format!("{GREY}{rule}{RESET}"),
            "❯\u{a0}".to_owned(),
            format!("{GREY}{rule}{RESET}"),
            "  ⏵⏵ bypass permissions on (shift+tab to cycle) · esc to interrupt".to_owned(),
        ]);
        lines.join("\r\n")
    }

    fn download(mark: &str) -> Vec<String> {
        vec![
            format!("{GREY}{mark}{RESET}Downloading four screenshots · 6s"),
            format!("{GREY}  ⎿  $ curl -sO https://example.com/a.png (7s){RESET}"),
            format!("{GREY}     (ctrl+b to run in background){RESET}"),
        ]
    }

    fn downloading() -> Step {
        Step {
            title: "Downloading four screenshots · 6s".into(),
            under: vec![
                "⎿ $ curl -sO https://example.com/a.png (7s)".into(),
                "(ctrl+b to run in background)".into(),
            ],
        }
    }

    #[test]
    fn the_step_under_way_comes_off_the_screen() {
        assert_eq!(step(&working(&download("● "))), Some(downloading()));
        // The dot blinks: grey spaces stand where it was.
        assert_eq!(step(&working(&download("  "))), Some(downloading()));
        // On macOS the dot is `⏺` (Claude Code 2.1.340), in both blinks.
        assert_eq!(
            step(&working(&download(&format!("⏺{RESET} ")))),
            Some(downloading())
        );
        assert_eq!(
            step(&working(&download(&format!(" {RESET} ")))),
            Some(downloading())
        );
        // The working line the same screen has is read as before.
        assert_eq!(
            activity(&super::super::claude_input_box::ClaudeInputBox::plain_text(
                &working(&download("● "))
            )),
            Some(vec!["✽ Processing… (2m 5s · ↓ 9.2k tokens)".to_owned()])
        );
    }

    /// Calls made together run side by side: each Claude Code doesn't fold
    /// is a step of its own behind its own dot, read top first.
    #[test]
    fn steps_side_by_side_come_off_the_screen_top_first() {
        let fetch = vec![
            format!("{GREY}● {RESET}\u{1b}[1mFetch{RESET}(https://example.com/guide/headings)"),
            format!("{GREY}  ⎿ \u{a0}Fetching…{RESET}"),
        ];
        let fetching = Step {
            title: "Fetch(https://example.com/guide/headings)".into(),
            under: vec!["⎿ Fetching…".into()],
        };
        let both = [fetch.clone(), vec![String::new()], download("● ")].concat();
        assert_eq!(steps(&working(&both)), [fetching.clone(), downloading()]);
        assert_eq!(step(&working(&both)), Some(downloading()));
        // A message waiting to be sent stands under them.
        let mut queued = both.clone();
        queued.extend([
            String::new(),
            "❯ and the lists too".to_owned(),
            format!("{GREY}  ⎿  Queued · ctrl+enter to send now{RESET}"),
        ]);
        assert_eq!(steps(&working(&queued)), [fetching, downloading()]);
        // Over a call that has ended, only what runs under it is read; the
        // log holds the calls made before that one.
        let finished = vec![
            format!("{GREEN}● {RESET}\u{1b}[1mUpdate{RESET}(notes.md)"),
            format!("{GREY}  ⎿  Added 3 lines{RESET}"),
        ];
        let over = [
            fetch,
            vec![String::new()],
            finished,
            vec![String::new()],
            download("● "),
        ]
        .concat();
        assert_eq!(steps(&working(&over)), [downloading()]);
    }

    #[test]
    fn a_message_waiting_to_be_sent_stands_under_the_step() {
        let mut over = download("● ");
        over.extend([
            String::new(),
            "❯ and the fifth one too".to_owned(),
            format!("{GREY}  ⎿  Queued · ctrl+enter to send now{RESET}"),
        ]);
        assert_eq!(step(&working(&over)), Some(downloading()));
    }

    #[test]
    fn a_step_with_nothing_under_it_is_its_line() {
        // A run of calls under way, and the advisor.
        let run = format!(
            "{GREY}●{RESET} Running {RESET}\u{1b}[1m1{RESET} shell command, writing {RESET}\u{1b}[1m1{RESET} memory…"
        );
        assert_eq!(
            step(&working(&[run])),
            Some(Step {
                title: "Running 1 shell command, writing 1 memory…".into(),
                under: Vec::new(),
            })
        );
        let advisor =
            format!("{GREY}●{RESET} {RESET}\u{1b}[1mAdvising{RESET}{GREY} using Fable 5.2{RESET}");
        assert_eq!(
            step(&working(&[advisor])).map(|step| step.title),
            Some("Advising using Fable 5.2".to_owned())
        );
    }

    #[test]
    fn lines_the_terminal_broke_run_on() {
        // Broken between words: the words keep their space.
        let command = [
            format!("{GREY}● {RESET}Copying the shots"),
            format!("{GREY}  ⎿  $ for shot in menu boost-tap boost-press settings; do{RESET}"),
            format!("{GREY}     cp shots/$shot.png out/; done; ls out | wc -l; echo{RESET}"),
            format!("{GREY}     copied…{RESET}"),
        ];
        assert_eq!(
            step(&working(&command)).unwrap().under,
            [
                "⎿ $ for shot in menu boost-tap boost-press settings; do cp shots/$shot.png out/; done; ls out | wc -l; echo copied…"
            ]
        );
        // A path cut at the screen's edge goes on with no space; a command
        // with line breaks of its own keeps them.
        let path = [
            format!("{GREY}● {RESET}Reading /tmp/shots/2026-12-01/long-press-menu-on-a-message-b"),
            "  ubble.png".to_owned(),
            format!("{GREY}  ⎿  $ python3 - <<'EOF'{RESET}"),
            format!("{GREY}     print(1){RESET}"),
        ];
        assert_eq!(
            step(&working(&path)),
            Some(Step {
                title: "Reading /tmp/shots/2026-12-01/long-press-menu-on-a-message-bubble.png"
                    .into(),
                under: vec!["⎿ $ python3 - <<'EOF'".into(), "print(1)".into()],
            })
        );
    }

    #[test]
    fn what_has_ended_is_not_a_step_under_way() {
        // The model's words, a finished call, a folded run of finished
        // calls: the log holds all of them.
        let words = format!("{WHITE}● {RESET}All four are there now.");
        let finished = [
            format!("{GREEN}● {RESET}\u{1b}[1mUpdate{RESET}(notes.md)"),
            format!("{GREY}  ⎿  Added 3 lines{RESET}"),
        ];
        let folded = format!(
            "  {GREY}Read {RESET}\u{1b}[1m{GREY}3{RESET}{GREY} files, ran {RESET}\u{1b}[1m{GREY}2{RESET}{GREY} shell commands{RESET}"
        );
        assert_eq!(step(&working(&[words])), None);
        assert_eq!(step(&working(&finished)), None);
        assert_eq!(step(&working(&[folded])), None);
        assert_eq!(step(&working(&[])), None);
        // At its prompt Claude Code draws no working line, and no step.
        let rule = "─".repeat(60);
        let idle = [
            download("● "),
            vec![String::new(), rule.clone(), "❯ ".into(), rule],
        ]
        .concat();
        assert_eq!(step(&idle.join("\n")), None);
        // A screen read without its colours can't tell.
        assert_eq!(
            step(&super::super::claude_input_box::ClaudeInputBox::plain_text(
                &working(&download("● "))
            )),
            None
        );
    }

    #[test]
    fn footer_names_each_mode() {
        assert_eq!(
            permission_mode(&idle("⏵⏵ auto mode on (shift+tab to cycle) · ← 1 agent")),
            Some("auto")
        );
        assert_eq!(
            permission_mode(&idle("⏸ manual mode on · ← 1 agent")),
            Some("default")
        );
        assert_eq!(
            permission_mode(&idle("⏵⏵ accept edits on (shift+tab to cycle)")),
            Some("acceptEdits")
        );
        assert_eq!(
            permission_mode(&idle("⏸ plan mode on (shift+tab to cycle)")),
            Some("plan")
        );
        assert_eq!(
            permission_mode(&idle(
                "⏵⏵ bypass permissions on (shift+tab to cycle) · ← 1 agent"
            )),
            Some("bypassPermissions")
        );
        assert_eq!(permission_mode(&idle("? for shortcuts")), None);
    }

    #[test]
    fn effort_over_the_box() {
        assert_eq!(effort_indicator(&idle("⏵⏵ auto mode on")), Some("xhigh"));
        let low = idle("⏵⏵ auto mode on").replace("◉ xhigh · /effort", "○ low · /effort");
        assert_eq!(effort_indicator(&low), Some("low"));
        let none = idle("⏵⏵ auto mode on").replace("◉ xhigh · /effort", "");
        assert_eq!(effort_indicator(&none), None);
    }

    #[test]
    fn footer_is_read_below_the_box_only() {
        // The words in the conversation above the box are not the footer.
        let screen = "⏺ Turn plan mode on (shift+tab to cycle) when you are ready.\n".to_owned()
            + &idle("⏸ manual mode on");
        assert_eq!(permission_mode(&screen), Some("default"));
    }

    /// From `ClaudeScreensTest.kt`.
    #[test]
    fn a_screen_read_with_carriage_returns_reads_the_same() {
        let screen = idle("⏸ plan mode on (shift+tab to cycle)").replace('\n', "\r\n");
        assert_eq!(permission_mode(&screen), Some("plan"));
        assert_eq!(effort_indicator(&screen), Some("xhigh"));
    }

    fn model_picker_screen() -> String {
        [
            "     ▐▛███▛█   Claude Code v2.1.325",
            "",
            &"▔".repeat(80),
            "   Select model",
            "   Switch between Claude models. Your pick becomes the default for new sessions. For other/previous model names,",
            "   specify with --model.",
            "",
            "     1.  Default (recommended)  Sonnet 5.5 · Efficient for routine tasks",
            "   ❯ 2.  Opus 5.5 ✔             For complex work and everyday tasks",
            "     3.  Fable 5.2              For your toughest challenges",
            "     4.  Sonnet 5.5             Most efficient for simpler tasks",
            "     5.  Haiku 5.5              Fastest for quick answers",
            "     ▸   More models",
            "",
            "   ◉ xHigh effort ←/→ to adjust",
            "",
            "   Enter to set as default · s to use this session only · Esc to cancel",
        ]
        .join("\n")
    }

    #[test]
    fn model_picker_rows() {
        let picker = model_picker(&model_picker_screen()).unwrap();
        let labels: Vec<&str> = picker.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Default (recommended)",
                "Opus 5.5",
                "Fable 5.2",
                "Sonnet 5.5",
                "Haiku 5.5"
            ]
        );
        let current: Vec<bool> = picker.rows.iter().map(|row| row.is_current).collect();
        assert_eq!(current, [false, true, false, false, false]);
        let numbers: Vec<u32> = picker.rows.iter().map(|row| row.number).collect();
        assert_eq!(numbers, [1, 2, 3, 4, 5]);
        assert_eq!(picker.cursor, Some(1));
        assert!(picker.offers_session_only);
        assert_eq!(picker.effort, Some("xhigh"));
        let medium = model_picker(&model_picker_screen().replace(
            "◉ xHigh effort ←/→ to adjust",
            "◐ Medium effort (default) ←/→ to adjust",
        ))
        .unwrap();
        assert_eq!(medium.effort, Some("medium"));
        assert_eq!(
            picker.index_of_model("sonnet"),
            Some(3),
            "the named row, not Default, which mentions Sonnet"
        );
        assert_eq!(picker.index_of_model("fable"), Some(2));
        assert_eq!(picker.index_of_model("opusplan"), None);
        assert_eq!(moves(1, 3, "up", "down"), ["down", "down"]);
        assert_eq!(moves(3, 1, "up", "down"), ["up", "up"]);
        assert!(moves(2, 2, "up", "down").is_empty());
    }

    #[test]
    fn no_picker_on_an_idle_screen() {
        assert_eq!(model_picker(&idle("⏵⏵ auto mode on")), None);
        assert_eq!(effort_slider(&idle("⏵⏵ auto mode on")), None);
        assert_eq!(question(&idle("⏵⏵ auto mode on")), None);
    }

    fn slider(mark_at: Option<usize>) -> String {
        let track = match mark_at {
            Some(column) => format!(
                "{}{}▲{}",
                " ".repeat(29),
                "─".repeat(column - 29),
                "─".repeat(70 - column)
            ),
            None => format!("{}{}", " ".repeat(29), "─".repeat(42)),
        };
        [
            format!("{} ○ low · /effort ▔", "▔".repeat(60)),
            "   Effort".to_owned(),
            String::new(),
            format!(
                "{}Faster                             Smarter",
                " ".repeat(29)
            ),
            format!("{track}      Ultracode  off"),
            format!(
                "{}low     medium     high     xhigh      max      Tab to toggle",
                " ".repeat(29)
            ),
            String::new(),
            format!(
                "{}~0.9x the estimated cost of medium (the default)",
                " ".repeat(36)
            ),
            String::new(),
            String::new(),
            "   ←/→ to adjust · Enter to confirm · s for this session only · Esc to cancel"
                .to_owned(),
        ]
        .join("\n")
    }

    #[test]
    fn effort_slider_reads_the_mark() {
        let low = effort_slider(&slider(Some(30))).unwrap();
        assert_eq!(low.levels, ["low", "medium", "high", "xhigh", "max"]);
        assert_eq!(low.selected, Some(0));
        assert!(low.offers_session_only);
        assert_eq!(effort_slider(&slider(Some(49))).unwrap().selected, Some(2));
        assert_eq!(effort_slider(&slider(Some(69))).unwrap().selected, Some(4));
        assert_eq!(
            effort_slider(&slider(None)).unwrap().selected,
            None,
            "automatic effort has no mark"
        );
    }

    #[test]
    fn switch_question() {
        let screen = [
            "✻ Cogitated for 1s · done 6:16 PM",
            "",
            &edge(),
            "   Switch model?",
            "   Your next response will be slower and use more tokens",
            "",
            "   This conversation is cached for the current model. Switching to Opus 5.5 means the full history gets re-read.",
            "",
            "   ❯ 1. Yes, switch to Opus 5.5",
            "     2. No, go back",
        ]
        .join("\n");
        let question = question(&screen).unwrap();
        assert_eq!(question.title, "Switch model?");
        assert!(
            question
                .message
                .starts_with("Your next response will be slower")
        );
        assert!(question.message.ends_with("gets re-read."));
        assert!(
            question.message.contains("tokens\n\nThis conversation"),
            "one blank line between the paragraphs"
        );
        let keys: Vec<&str> = question.choices.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["1", "2"]);
        let labels: Vec<&str> = question.choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Yes, switch to Opus 5.5", "No, go back"]);
        assert_eq!(
            super::question(&model_picker_screen()),
            None,
            "the picker asks nothing"
        );
    }

    /// Not in the Swift tests: three or more line breaks become two.
    #[test]
    fn a_question_keeps_one_blank_line_between_paragraphs() {
        assert_eq!(
            at_most_two_line_breaks("a\n\n\n\nb\nc\n\nd"),
            "a\n\nb\nc\n\nd"
        );
    }

    fn background_screen() -> String {
        [
            "✻ Crunched for 11s · done 8:10 PM · 2 shells still running".to_owned(),
            String::new(),
            rule(),
            "❯ is the sleep 150 finished yet".to_owned(),
            rule(),
            "  Sonnet 5.5 low │ /private/tmp/claude-501/xf9proj".to_owned(),
            "  ░░░░░░░░░░░░ 6% │ 7d 7% ↻6d0h │ $0.79 │ 91m │ +0 -0".to_owned(),
            "  ⏵⏵ bypass permissions on · 2 shells · ← 1 agent".to_owned(),
            String::new(),
            "  ⏺ main".to_owned(),
            format!(
                "  ◯ general-purpose  Run sleep 120{}6s · ↓ 31.2k tokens",
                " ".repeat(64)
            ),
        ]
        .join("\n")
    }

    #[test]
    fn background_work_under_the_footer() {
        let screen = background_screen();
        let work = background(&screen).unwrap();
        assert_eq!(work.shells, 2);
        assert_eq!(
            work.agents,
            [BackgroundAgent {
                name: "general-purpose".into(),
                activity: "Run sleep 120".into(),
                elapsed: Some("6s".into()),
            }]
        );
        let agent = &work.agents[0];
        assert_eq!(
            (
                agent.name.as_str(),
                agent.activity.as_str(),
                agent.elapsed.as_deref()
            ),
            ("general-purpose", "Run sleep 120", Some("6s"))
        );
        assert_eq!(work.count(), 3);
        assert_eq!(
            background(&idle("⏵⏵ auto mode on (shift+tab to cycle) · ← 1 agent")),
            Some(Background::NONE)
        );
        assert_eq!(
            background(&idle("⏸ plan mode on · 1 active shell")).map(|work| work.shells),
            Some(1)
        );
        assert_eq!(
            background(&model_picker_screen()),
            None,
            "no input box: a menu is up"
        );
        // From the Kotlin test: an agent row with only its stats, and one
        // with only its activity.
        let short = screen.replace(&format!("Run sleep 120{}", " ".repeat(64)), &" ".repeat(10))
            + "\n  ◯ Explore  Read the docs";
        assert_eq!(
            background(&short).map(|work| work.agents),
            Some(vec![
                BackgroundAgent {
                    name: "general-purpose".into(),
                    activity: String::new(),
                    elapsed: Some("6s".into()),
                },
                BackgroundAgent {
                    name: "Explore".into(),
                    activity: "Read the docs".into(),
                    elapsed: None,
                },
            ])
        );
        // As Kotlin reads it: a mark drawn as an emoji, with its variation selector.
        let emoji = screen.replace("◯ general-purpose", "⏺\u{fe0f} general-purpose");
        assert_eq!(
            background(&emoji).map(|work| work.agents),
            Some(work.agents)
        );
    }

    #[test]
    fn cycle_has_every_mode_the_menu_offers() {
        // `AgentStartOptions.modes`: `AgentPermissions.knownModes` and Bypass.
        let modes = [
            "default",
            "acceptEdits",
            "plan",
            "auto",
            "bypassPermissions",
        ];
        let mut cycle = MODE_CYCLE.to_vec();
        cycle.sort_unstable();
        let mut offered = modes.to_vec();
        offered.sort_unstable();
        assert_eq!(cycle, offered);
    }

    // ---- Side question: Claude Code 2.1.329's `/btw` panel, 119 columns,
    // read on 2026-11-20 (port of `ClaudeSideQuestionTests.swift`).

    fn side_edge() -> String {
        "▔".repeat(119)
    }

    /// Asked while a turn runs: the working line stays over the panel.
    fn during_turn() -> String {
        [
            "❯ Run the shell command: sleep 25 && echo done. Then say ok.",
            "  Ran 2 shell commands · 1 failed",
            "",
            "⏺ Waiting for background work…",
            "",
            "· Combobulating… (13s · ↓ 307 tokens)",
            "  ⎿  Tip: Use git worktrees to run multiple Claude sessions in parallel.",
            "",
            &side_edge(),
            "  /btw which of those is the oldest, in one sentence?",
            "  /btw what does the sleep command do, briefly?",
            "",
            "    sleep pauses for the number of seconds you give it, so sleep 25 && echo done waits 25 seconds and then prints",
            "    \"done\". When I tried to run it earlier, the harness blocked it because it doesn't allow plain foreground sleeps,",
            "    so nothing was printed.",
            "",
            "  ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close",
            "",
        ]
        .join("\n")
    }

    #[test]
    fn a_side_question_reads_its_questions_answer_and_keys() {
        let side = side_question(&during_turn()).unwrap();
        assert_eq!(side.question, "what does the sleep command do, briefly?");
        // The terminal's line breaks are undone; a client wraps it to its own width.
        assert_eq!(
            side.answer,
            "sleep pauses for the number of seconds you give it, so sleep 25 && echo done waits 25 seconds and then prints \
             \"done\". When I tried to run it earlier, the harness blocked it because it doesn't allow plain foreground sleeps, \
             so nothing was printed."
        );
        assert!(!side.scrolls);
        let labels: Vec<&str> = side.keys.iter().map(|k| k.label.as_str()).collect();
        assert_eq!(labels, ["⇧←", "⇧→", "c", "f", "x", "esc"]);
        let keys: Vec<&str> = side.keys.iter().map(|k| k.key.as_str()).collect();
        assert_eq!(
            keys,
            ["shift+left", "shift+right", SIDE_COPY_KEY, "f", "x", "esc"]
        );
        let actions: Vec<&str> = side.keys.iter().map(|k| k.action.as_str()).collect();
        assert_eq!(
            actions,
            ["browse", "browse", "copy", "fork", "clear history", "close"]
        );
        assert_eq!(
            side.text,
            format!(
                "/btw which of those is the oldest, in one sentence?\n\
                 /btw what does the sleep command do, briefly?\n\n{}\n\n\
                 ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close",
                side.answer
            )
        );
    }

    #[test]
    fn the_working_line_stays_readable_over_the_side_panel() {
        assert_eq!(
            activity(&during_turn()),
            Some(vec![
                "· Combobulating… (13s · ↓ 307 tokens)".to_owned(),
                "⎿  Tip: Use git worktrees to run multiple Claude sessions in parallel.".to_owned(),
            ])
        );
        // An answer that numbers things is not a question waiting on a choice.
        assert_eq!(question(&during_turn()), None);
    }

    #[test]
    fn a_side_question_while_it_is_answered() {
        let screen = [
            "✻ Baked for 5s · done 9:13 AM",
            &side_edge(),
            "  /btw which of those is the oldest, in one sentence?",
            "",
            "    ✳ Answering…",
            "",
            "  ⇧←/→ to browse · x to clear history · Esc to close",
        ]
        .join("\n");
        let side = side_question(&screen).unwrap();
        assert_eq!(side.answer, "");
        assert!(side.text.contains("✳ Answering…"));
        let keys: Vec<&str> = side.keys.iter().map(|k| k.key.as_str()).collect();
        assert_eq!(keys, ["shift+left", "shift+right", "x", "esc"]);
        // No working line: the turn before it ended.
        assert_eq!(activity(&screen), None);
    }

    #[test]
    fn a_long_side_answer_scrolls_in_its_box() {
        let mut lines = vec![
            side_edge(),
            "  (+1 earlier /btw)".into(),
            "  /btw what does the sleep command do, briefly?".into(),
            "  /btw list the numbers 1 to 60, one per line, each followed by its square".into(),
            String::new(),
        ];
        for number in 7..=30 {
            let mut line = format!("    {number} — {}", number * number);
            let pad = 116 - line.chars().count();
            if number == 7 {
                line += &format!("{}↑", " ".repeat(pad));
            }
            if number == 30 {
                line += &format!("{}↓", " ".repeat(pad));
            }
            lines.push(line);
        }
        lines.push(String::new());
        lines.push(
            "  ↑/↓ to scroll · ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close".into(),
        );
        let side = side_question(&lines.join("\n")).unwrap();
        assert!(side.scrolls);
        // Its own lines stay, without the box's scroll marks.
        assert_eq!(side.answer.lines().next(), Some("7 — 49"));
        assert_eq!(side.answer.lines().last(), Some("30 — 900"));
        assert!(side.text.starts_with("(+1 earlier /btw)\n/btw what does"));
        // Part of an answer is not copied; ↑/↓ read on, as at the desk.
        let labels: Vec<&str> = side.keys.iter().map(|k| k.label.as_str()).collect();
        assert_eq!(labels, ["↑", "↓", "⇧←", "⇧→", "f", "x", "esc"]);
    }

    #[test]
    fn side_answers_keep_lists_and_wide_text_right() {
        let lines: Vec<String> = [
            "    Steps:",
            "    1. Open the panel",
            "    2. Read the answer",
            "    灯塔在挪威南端，最早在一六五五年点亮，是挪威最",
            "    古老的灯塔。",
        ]
        .map(str::to_owned)
        .to_vec();
        // A 47-column box holds 23 wide characters (46 columns); the next one did not fit.
        assert_eq!(
            unwrapped(&lines, 52, 4),
            "Steps:\n1. Open the panel\n2. Read the answer\n灯塔在挪威南端，最早在一六五五年点亮，是挪威最古老的灯塔。"
        );
        assert_eq!(display_width("灯塔 ok"), 7);
    }

    #[test]
    fn no_side_question_on_an_idle_screen_or_under_other_panels() {
        let rule = "─".repeat(119);
        let idle = format!("✻ Baked for 5s\n{rule}\n❯ \n{rule}\n  ⏵⏵ auto mode on");
        assert_eq!(side_question(&idle), None);
        let picker = format!(
            "{}\n  Select model\n  ❯ 1. Default (recommended)\n    2. Opus 5.5",
            side_edge()
        );
        assert_eq!(side_question(&picker), None);
    }

    #[test]
    fn tells_a_side_question_from_other_messages() {
        assert!(is_side_question("/btw why?"));
        assert!(is_side_question("  /btw what next  "));
        assert!(!is_side_question("/btwx"));
        assert!(!is_side_question("by the way /btw"));
    }
}
