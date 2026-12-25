use crate::prelude::*;

/// The Antigravity CLI's own screens (1.5.22), as `herdr agent read --source
/// visible` prints them.
///
/// The input box is a `>` line between two full-width rules, over a footer
/// that says what the keys do and, on the right, the mode, the model and the
/// effort:
///
/// ```text
/// ──────────────────────────────────────────
/// > what was typed
/// ──────────────────────────────────────────
/// ? for shortcuts            auto · Gemini 4 Neon · high
/// ```
///
/// An empty box may show a hint in grey ("Auto mode: edits & safe commands
/// auto-approved"). While the CLI works, a braille spinner and what it does
/// ("Generating...", "Running command...") sit over the box, a tip under them,
/// and the footer reads "esc to cancel". A permission request replaces the box
/// with numbered choices (`> 1. Yes, run command`) that a digit picks, as in
/// Claude Code; turns are set apart by shorter rules.
pub struct AgyScreens;

impl AgyScreens {
    /// The box, from a screen read with `--format ansi`; None when it is not
    /// on screen (a dialog replaced it).
    pub fn input_box(ansi_screen: &str) -> Option<ClaudeInputBox> {
        let rows: Vec<StyledLine> = ansi_screen.split('\n').map(StyledLine::new).collect();
        let lines: Vec<String> = rows.iter().map(|row| row.plain.clone()).collect();
        let (top, bottom) = box_range(&lines)?;
        let inside = &rows[top + 1..bottom];
        let first = inside.first()?;
        let rest = first.plain.strip_prefix('>')?;
        let start = if rest.starts_with(' ') { 2 } else { 1 };
        let mut texts = vec![first.text(start)];
        texts.extend(inside[1..].iter().map(|row| row.plain.trim().to_string()));
        while texts.last().is_some_and(|text| text.trim().is_empty()) {
            texts.pop();
        }
        if texts.is_empty() || (inside.len() == 1 && first.is_faint_only(start)) {
            return Some(ClaudeInputBox::new("", 1));
        }
        Some(ClaudeInputBox::new(&texts.join("\n"), inside.len() as i32))
    }

    /// The spinner's line over the box while the CLI works ("Generating...",
    /// "Running command..."), with the tip under it as a note. None when none
    /// shows.
    pub fn activity(screen: &str) -> Option<ClaudeScreensActivity> {
        let lines = GrokScreens::plain_lines(screen);
        let end = box_range(&lines).map_or(lines.len(), |(top, _)| top);
        for index in (end.saturating_sub(10)..end).rev() {
            let trimmed = lines[index].trim();
            let Some(mark) = trimmed.chars().next() else {
                continue;
            };
            if !GrokScreens::is_spinner(mark) {
                continue;
            }
            let verb = trimmed.trim_start_matches(GrokScreens::is_spinner).trim();
            if verb.is_empty() {
                continue;
            }
            let notes: Vec<String> = lines[index + 1..end]
                .iter()
                .map(|line| line.trim())
                .filter(|line| !line.is_empty() && !Self::is_rule(line))
                .map(|line| line.strip_prefix("└ ").unwrap_or(line).to_string())
                .collect();
            return Some(ClaudeScreensActivity::new(verb, None, &[], &notes));
        }
        None
    }

    /// The footer under the box. None when the box is not on screen.
    pub fn status_lines(screen: &str) -> Option<Vec<String>> {
        let lines = GrokScreens::plain_lines(screen);
        let (_, bottom) = box_range(&lines)?;
        Some(
            lines[bottom + 1..]
                .iter()
                .map(|line| line.trim())
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect(),
        )
    }

    /// The footer's mode, model and effort; None when the box is not on
    /// screen (a picker or a dialog is up).
    pub fn footer(screen: &str) -> Option<AgyScreensFooter> {
        let lines = GrokScreens::plain_lines(screen);
        let (_, bottom) = box_range(&lines)?;
        let line = lines[bottom + 1..]
            .iter()
            .find(|line| !line.trim().is_empty())?;
        // The right side, set apart from the key hints by a run of spaces.
        let right = line
            .split("  ")
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .last()?;
        if !right.contains(" · ") {
            return None;
        }
        let parts: Vec<&str> = right.split(" · ").collect();
        match parts.as_slice() {
            [mode, model, effort] => Some(AgyScreensFooter {
                mode: Self::mode(mode),
                model: model.to_string(),
                effort: Some(effort.to_lowercase()),
            }),
            [model, effort] => Some(AgyScreensFooter {
                mode: "default".to_string(),
                model: model.to_string(),
                effort: Some(effort.to_lowercase()),
            }),
            _ => None,
        }
    }

    pub fn mode(shown: &str) -> String {
        let lower = shown.to_lowercase();
        if lower == "accept-edits" {
            "acceptEdits".to_string()
        } else {
            lower
        }
    }

    pub fn model_picker(screen: &str) -> Option<AgyScreensModelPicker> {
        let lines = GrokScreens::plain_lines(screen);
        let title = lines
            .iter()
            .rposition(|line| line.trim() == "Switch Model")?;
        let mut rows: Vec<GrokScreensPickerRow> = Vec::new();
        let mut cursor = None;
        for line in &lines[title + 1..] {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("Search:")
                || Self::is_rule(line)
                || trimmed.chars().all(|c| c == '─')
            {
                continue;
            }
            if trimmed.starts_with("Effort") || trimmed.starts_with("Keyboard:") {
                break;
            }
            let mut label = trimmed;
            if let Some(rest) = label.strip_prefix("> ") {
                cursor = Some(rows.len() as i32);
                label = rest;
            }
            let current = label.strip_suffix("(current)");
            if let Some(rest) = current {
                label = rest;
            }
            rows.push(GrokScreensPickerRow {
                label: label.trim().to_string(),
                mark: current.map(|_| "(current)".to_string()),
            });
        }
        if rows.is_empty() {
            return None;
        }
        Some(AgyScreensModelPicker {
            rows,
            cursor,
            slider: Self::slider(&lines[title..]),
        })
    }

    /// The `/effort` slider ("Set Effort").
    pub fn effort_slider(screen: &str) -> Option<AgyScreensEffortSlider> {
        let lines = GrokScreens::plain_lines(screen);
        let title = lines.iter().rposition(|line| line.trim() == "Set Effort")?;
        Self::slider(&lines[title..])
    }

    pub fn slider(lines: &[String]) -> Option<AgyScreensEffortSlider> {
        let at = lines
            .iter()
            .position(|line| line.contains('◂') && line.contains('▸'))?;
        let levels: Vec<String> = lines
            .get(at + 1)?
            .split(' ')
            .filter(|level| !level.is_empty())
            .map(str::to_string)
            .collect();
        let marks: Vec<char> = lines[at]
            .chars()
            .filter(|&c| c == '●' || c == '◉' || c == '○')
            .collect();
        if levels.is_empty() || marks.len() != levels.len() {
            return None;
        }
        Some(AgyScreensEffortSlider {
            levels,
            selected: marks.iter().position(|&c| c == '◉').map(|at| at as i32),
        })
    }

    /// The box's two rules: the last full-width pair with the box's `>` line
    /// between them and only the footer under them. A dialog's rule has the
    /// dialog under it; the rules between turns are shorter.
    pub fn r#box(lines: &[String]) -> Option<(i32, i32)> {
        box_range(lines).map(|(top, bottom)| (top as i32, bottom as i32))
    }

    pub fn is_rule(line: &str) -> bool {
        let marks: Vec<char> = line.chars().filter(|&c| c != ' ').collect();
        marks.len() >= 20 && marks.iter().all(|&c| c == '─')
    }
}

/// `AgyScreens::box` as indexes into `lines`.
fn box_range(lines: &[String]) -> Option<(usize, usize)> {
    // A rule holds only spaces and `─`, so its UTF-16 length is its count of
    // characters.
    let rule_width = |line: &String| {
        if AgyScreens::is_rule(line) {
            line.trim().chars().count()
        } else {
            0
        }
    };
    let width = lines.iter().map(rule_width).max().unwrap_or(0);
    if width < 20 {
        return None;
    }
    let full = |line: &String| rule_width(line) == width;
    let bottom = lines.iter().rposition(full)?;
    let top = lines[..bottom].iter().rposition(full)?;
    if bottom - top <= 1 {
        return None;
    }
    if !lines[top + 1].trim().starts_with('>') {
        return None;
    }
    if lines[bottom + 1..]
        .iter()
        .filter(|line| !line.trim().is_empty())
        .count()
        > 3
    {
        return None;
    }
    Some((top, bottom))
}

/// What the footer's right side says the session runs: "auto · Gemini 4
/// Neon · high". `mode` by Claude Code's names (`accept-edits` is
/// `acceptEdits`); the default mode shows none and reads `default`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgyScreensFooter {
    pub mode: String,
    pub model: String,
    pub effort: Option<String>,
}

/// The `/model` picker ("Switch Model"): the models, the one under `>` the
/// cursor and the one marked "(current)", and under them the effort slider
/// for the model under the cursor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgyScreensModelPicker {
    pub rows: Vec<GrokScreensPickerRow>,
    pub cursor: Option<i32>,
    pub slider: Option<AgyScreensEffortSlider>,
}

/// An effort slider (`◂ ●━━━◉───○ ▸` over "low medium high"): the levels, and
/// the one under `◉`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgyScreensEffortSlider {
    pub levels: Vec<String>,
    pub selected: Option<i32>,
}

/// The screens of every kind of agent, for the parts XFiles reads the same way
/// whichever agent draws them.
pub struct AgentScreens;

impl AgentScreens {
    /// The input box, from a screen read with `--format ansi`. `plain`: the
    /// screen came without its colours (herdr-core keeps none for a reader),
    /// so a hint in an empty box reads like typed text; the agents' own hints
    /// are known by their words. `plain` is usually false.
    pub fn input_box(kind: AgentKind, ansi_screen: &str, plain: bool) -> Option<ClaudeInputBox> {
        let found = match kind {
            AgentKind::Claude => ClaudeInputBox::parse(ansi_screen),
            AgentKind::Codex => CodexScreens::input_box(ansi_screen),
            AgentKind::Grok => GrokScreens::input_box(ansi_screen),
            AgentKind::Agy => AgyScreens::input_box(ansi_screen),
        };
        match found {
            Some(input) if plain && input.lines == 1 && Self::is_hint(kind, &input.text) => {
                Some(ClaudeInputBox::new("", 1))
            }
            other => other,
        }
    }

    /// What an agent shows in its empty box: Claude Code's suggestion
    /// (`Try "how does <filepath> work?"`), its note on queued messages or whom
    /// a message goes to, Codex's "Ask Codex to do anything", the Antigravity
    /// CLI's mode ("Auto mode: … (shift+tab to cycle)"). Grok Build shows none.
    pub fn is_hint(kind: AgentKind, text: &str) -> bool {
        let shown = text.trim();
        match kind {
            AgentKind::Claude => ClaudeInputBox::is_hint(shown),
            AgentKind::Codex => shown == "Ask Codex to do anything",
            AgentKind::Agy => shown.ends_with("(shift+tab to cycle)") && shown.contains(" mode"),
            AgentKind::Grok => false,
        }
    }

    /// The line the agent shows while it works, which its log never holds.
    pub fn activity(kind: AgentKind, screen: &str) -> Option<ClaudeScreensActivity> {
        match kind {
            AgentKind::Claude => ClaudeScreens::activity(screen),
            AgentKind::Codex => CodexScreens::activity(screen),
            AgentKind::Grok => GrokScreens::activity(screen),
            AgentKind::Agy => AgyScreens::activity(screen),
        }
    }

    /// What the agent shows around its box besides what was typed. While it
    /// shows no box (a dialog or a menu is up, it is starting) or nothing
    /// around it, the terminal's last lines, so a client asked for them always
    /// has something to show. Empty only when the terminal is.
    pub fn status_lines(kind: AgentKind, screen: &str) -> Vec<String> {
        let around = match kind {
            AgentKind::Claude => ClaudeScreens::status_lines(screen),
            AgentKind::Codex => CodexScreens::status_lines(screen),
            AgentKind::Grok => GrokScreens::status_lines(screen),
            AgentKind::Agy => AgyScreens::status_lines(screen),
        };
        around.filter(|lines| !lines.is_empty()).unwrap_or_else(|| {
            let last = Self::dialog(kind, screen);
            last.trim_end().lines().map(str::to_string).collect()
        })
    }

    /// The dialog a blocked agent waits at, as its terminal draws it.
    pub fn dialog(kind: AgentKind, screen: &str) -> String {
        if kind == AgentKind::Codex {
            // Codex's question tool ("Question 1/1") opens at its question.
            if let Some(question) = CodexScreens::dialog(screen)
                && question.trim_start().starts_with("Question ")
            {
                return question;
            }
        }
        if kind == AgentKind::Grok
            && let Some(dialog) = GrokScreens::dialog(screen)
        {
            return dialog;
        }
        AgentScreenText::dialog(screen, 40)
    }

    /// A dialog the agent shows while Herdr reads it as idle: Codex's pickers
    /// and questions, Grok's trust question, what Claude Code asks before its
    /// box first shows, or before a switch during a turn. A message typed then
    /// would answer it. None when none
    /// is up, and for agents whose every dialog Herdr reads as blocked.
    pub fn idle_dialog(kind: AgentKind, screen: &str) -> Option<String> {
        match kind {
            AgentKind::Codex => CodexScreens::dialog(screen),
            AgentKind::Grok => GrokScreens::dialog(screen),
            AgentKind::Claude => ClaudeScreens::start_question(screen).or_else(|| {
                let asks = ClaudeScreens::front(screen) == Some(ClaudeScreensFront::Asks);
                asks.then(|| AgentScreenText::dialog(screen, 40))
            }),
            AgentKind::Agy => None,
        }
    }

    /// The keys that pick a dialog's choices.
    pub fn choice_keys(kind: AgentKind, dialog: &str) -> Vec<String> {
        if kind == AgentKind::Grok {
            GrokScreens::choice_keys(dialog)
        } else {
            AgentScreenText::choice_keys(dialog)
        }
    }

    /// The keys a dialog's buttons send, labels first: its numbered choices,
    /// then what moves between them and what answers. Grok Build's permission
    /// prompt moves with Tab (its always-approve row has no number), takes
    /// Enter, and cancels with Ctrl+c; its Esc only moves the focus to the
    /// scrollback, so it gets no button there. It does under "Subagents are
    /// still running. Stop them?", where it leaves everything running. The
    /// others move with the arrows and cancel with Esc.
    pub fn dialog_keys(kind: AgentKind, dialog: &str) -> Vec<(String, String)> {
        let pair = |label: &str, key: &str| (label.to_string(), key.to_string());
        let mut keys: Vec<(String, String)> = Self::choice_keys(kind, dialog)
            .into_iter()
            .map(|key| (key.clone(), key))
            .collect();
        // Claude Code's detailed transcript, over a dialog: it takes only the
        // way out of it.
        if kind == AgentKind::Claude && dialog.trim_start().starts_with("dialog waiting · ") {
            return vec![pair("esc", "esc")];
        }
        if kind == AgentKind::Grok {
            if dialog.contains("Tab:") {
                keys.push(pair("tab", "tab"));
            }
            keys.push(pair("⏎", "enter"));
            if dialog.contains("Ctrl+c:cancel") {
                keys.push(pair("ctrl+c", "ctrl+c"));
            }
            if dialog.contains("Esc:keep running") {
                keys.push(pair("esc", "esc"));
            }
            return keys;
        }
        if keys.is_empty() {
            keys.push(pair("↑", "up"));
            keys.push(pair("↓", "down"));
        }
        keys.push(pair("esc", "esc"));
        keys.push(pair("⏎", "enter"));
        keys
    }

    /// What a dialog's button sends: its key, except a numbered choice in a
    /// Codex list that takes no digits (`CodexScreens::picks_with_arrows`),
    /// where the arrows move from the marked choice to it and Enter picks it,
    /// as at the desk. A digit sent there did nothing.
    pub fn keys_pressed(key: &str, kind: AgentKind, dialog: &str) -> Vec<String> {
        let target = key.parse::<i32>().ok();
        let Some(target) =
            target.filter(|_| kind == AgentKind::Codex && CodexScreens::picks_with_arrows(dialog))
        else {
            return vec![key.to_string()];
        };
        let Some(marked) = AgentScreenText::marked_choice(dialog) else {
            return vec![key.to_string()];
        };
        let steps = target - marked;
        let arrow = if steps > 0 { "down" } else { "up" };
        let mut keys = vec![arrow.to_string(); steps.unsigned_abs() as usize];
        keys.push("enter".to_string());
        keys
    }
}
