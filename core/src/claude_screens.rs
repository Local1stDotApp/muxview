// Port of agent/ClaudeScreens.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G3

use crate::prelude::*;

/// Claude Code's own screens for changing a running session, read off its
/// terminal: the permission mode in its footer, the `/model` picker, the
/// `/effort` slider, and the question it may ask before a switch. Mirrors
/// `ClaudeScreens` on iOS.
///
/// XFiles changes a running session the way a person does at the desk, with
/// Claude Code's own keys: Shift+Tab steps through the permission modes, and
/// the pickers' `s` key applies a model or an effort to this session only.
/// Neither writes a settings file. Enter would save the pick as the default
/// for new sessions, and a digit picks a row the same way; neither is sent.
///
/// Checked against Claude Code 2.1.325 (2026-11-14).
pub struct ClaudeScreens;

impl ClaudeScreens {
    /// The modes Shift+Tab steps through, in its order. Bypass is in the
    /// cycle only when Claude Code started with `--dangerously-skip-permissions`
    /// or `--allow-dangerously-skip-permissions`.
    pub const MODE_CYCLE: &[&str] = &[
        "auto",
        "default",
        "acceptEdits",
        "plan",
        "bypassPermissions",
    ];

    /// The footer's words for each mode. Manual is `default` in settings and
    /// on the command line.
    const FOOTER_MODES: &[(&str, &str)] = &[
        ("bypass permissions on", "bypassPermissions"),
        ("accept edits on", "acceptEdits"),
        ("plan mode on", "plan"),
        ("auto mode on", "auto"),
        ("manual mode on", "default"),
        ("default mode on", "default"),
        ("don't ask mode on", "dontAsk"),
        ("don’t ask mode on", "dontAsk"),
    ];

    /// The marks before a background agent's row.
    const AGENT_MARKS: &[char] = &['◯', '○', '◉', '●', '◐', '◑', '◒', '◓', '⏺', '✓', '✗'];

    /// The spinner's frames, which start the working line.
    const SPINNER_MARKS: &[char] = &['·', '✢', '✳', '✶', '✻', '✽', '*', '∗'];

    /// A word this long that fills its line to the edge was cut by the
    /// terminal (a path, a URL), not moved to the next line.
    const CUT_WORD: i32 = 20;

    // ---- Permission mode ----

    /// The mode the footer names, under the input box. None when the screen
    /// has no box (a menu or a dialog is up), or a footer that names none,
    /// which is how versions before 2.1.3xx show Manual.
    pub fn permission_mode(screen: &str) -> Option<String> {
        let lines = plain_lines(screen);
        let bottom_rule = lines.iter().rposition(|line| is_rule(line))?;
        for line in &lines[bottom_rule + 1..] {
            let lowered = line.to_lowercase();
            if let Some((_, mode)) = Self::FOOTER_MODES
                .iter()
                .find(|(words, _)| lowered.contains(words))
            {
                return Some(mode.to_string());
            }
        }
        None
    }

    /// The effort Claude Code shows over its input box (`◉ xhigh · /effort`);
    /// None when it shows none (automatic effort, or a model without one).
    pub fn effort_indicator(screen: &str) -> Option<String> {
        let lines = plain_lines(screen);
        let bottom_rule = lines.iter().rposition(|line| is_rule(line))?;
        let top_rule = lines[..bottom_rule]
            .iter()
            .rposition(|line| is_rule(line))?;
        // On the line over the box, or the box's own top edge.
        for index in (top_rule.saturating_sub(2)..=top_rule).rev() {
            let line = &lines[index];
            let Some(marker) = line.find(" · /effort") else {
                continue;
            };
            let word = words(&line[..marker]).last().copied().unwrap_or("");
            if AgentStartOptions::EFFORTS.contains(&word) {
                return Some(word.to_string());
            }
        }
        None
    }

    // ---- Background work ----

    /// None when the screen has no input box (a menu or a dialog is up).
    pub fn background(screen: &str) -> Option<ClaudeScreensBackground> {
        let lines = plain_lines(screen);
        let bottom_rule = lines.iter().rposition(|line| is_rule(line))?;
        lines[..bottom_rule]
            .iter()
            .rposition(|line| is_rule(line))?;
        let mut shells = 0;
        let mut agents = Vec::new();
        for line in &lines[bottom_rule + 1..] {
            let trimmed = kt::trim(line);
            if let Some(count) = shell_count(trimmed) {
                shells = count;
                continue;
            }
            let Some(first) = trimmed.chars().next() else {
                continue;
            };
            if !Self::AGENT_MARKS.contains(&first) {
                continue;
            }
            // A mark drawn as an emoji carries a variation selector.
            let rest = kt::trim(trimmed[first.len_utf8()..].trim_start_matches('\u{FE0F}'));
            let columns: Vec<&str> = rest
                .split("  ")
                .map(kt::trim)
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
            let elapsed =
                stats.map(|stats| kt::trim(stats.split(" · ").next().unwrap_or(stats)).to_string());
            agents.push(ClaudeScreensBackgroundAgent {
                name: name.to_string(),
                activity: activity.to_string(),
                elapsed,
            });
        }
        Some(ClaudeScreensBackground { shells, agents })
    }

    // ---- Working line ----

    /// None when the screen shows no working line (or no input box). A side
    /// question's panel takes the box's place, and the working line stays
    /// over it while the turn goes on.
    pub fn activity(screen: &str) -> Option<ClaudeScreensActivity> {
        let lines = plain_lines(screen);
        let found = working_line(&lines)?;
        let index = found.index;
        let trimmed = kt::trim(&lines[index]);
        let ellipsis = trimmed.find('…')? + '…'.len_utf8();
        let verb = &trimmed[..ellipsis];
        let mut elapsed: Option<i32> = None;
        let mut details: Vec<String> = Vec::new();
        let after = kt::trim(&trimmed[ellipsis..]);
        match after.rfind(')') {
            Some(close) if after.starts_with('(') && close > 0 => {
                for part in after[1..close]
                    .split(" · ")
                    .map(kt::trim)
                    .filter(|part| !part.is_empty())
                {
                    let secs = if elapsed.is_none() && details.is_empty() {
                        Self::seconds(part)
                    } else {
                        None
                    };
                    match secs {
                        Some(secs) => elapsed = Some(secs),
                        None => details.push(part.to_string()),
                    }
                }
            }
            _ => {
                if !after.is_empty() {
                    details.push(after.to_string());
                }
            }
        }
        let notes: Vec<String> = lines[index + 1..found.top]
            .iter()
            .map(|line| kt::trim(line))
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        let mut activity = ClaudeScreensActivity::new(verb, elapsed, &details, &notes);
        activity.progress = progress(index, &lines);
        Some(activity)
    }

    /// The working line on a screen read with `--format ansi`, with the steps
    /// under way over it, which only the colours tell from calls that have
    /// ended. A screen without colours (herdr-core keeps none) keeps what the
    /// plain reading finds under the nearest call (`ClaudeScreensActivity::progress`).
    pub fn activity_from_ansi(ansi_screen: &str) -> Option<ClaudeScreensActivity> {
        let mut activity = Self::activity(&ClaudeInputBox::plain_text(ansi_screen))?;
        if !ansi_screen.contains("\u{1B}[") {
            return Some(activity);
        }
        activity.steps = Self::steps(ansi_screen);
        activity.progress = Vec::new();
        Some(activity)
    }

    // ---- Steps under way ----

    /// The steps under way on a screen read with `--format ansi`, top first:
    /// calls made together run side by side, and Claude Code draws each one it
    /// doesn't fold on a line of its own (a fetch beside a shell command),
    /// each block over the working line behind a dot of its own. Their colours
    /// tell them from the rest. Claude Code draws the dot before a step under
    /// way grey, and blinks it (a grey dot, then grey spaces in its place); a
    /// finished call's dot is green or red, the model's words have a dot in
    /// the text's colour, and a folded run of finished calls starts with
    /// spaces of no colour. Empty when the last thing over the working line is
    /// none of that, or the screen shows no working line. Every step and every
    /// line under one shows, as many as the screen has room for (the bridge
    /// caps them for its card's sake).
    pub fn steps(screen: &str) -> Vec<ClaudeScreensStep> {
        let raw = screen_lines(screen);
        let lines = plain_lines(&ClaudeInputBox::plain_text(screen));
        if lines.len() != raw.len() {
            return Vec::new();
        }
        let Some(found) = working_line(&lines) else {
            return Vec::new();
        };
        let columns = Self::display_width(lines[found.top].trim_end_matches(' '));
        let mut steps = Vec::new();
        let mut below = found.index;
        while let Some(last) = lines[..below].iter().rposition(|line| !is_blank(line)) {
            let end = last + 1;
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
                    .any(|line| kt::trim(line).starts_with('⎿') && line.contains("Queued"));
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

    /// The steps whose call the log does not hold with its result yet. Claude
    /// Code keeps a call that has come back drawn as a step, its dot still
    /// grey, until words or another step follow it, and the clients show it
    /// there as long as the terminal does; this is for a reader that wants only
    /// what still runs. A step the log holds without its result is still under
    /// way and stays, with what the screen draws under it. Unsure, a step
    /// stays: a repeat sooner than a loss. As the Feishu bridge's
    /// `is_last_call` and `is_logged_fetch`.
    pub fn unlogged(
        steps: &[ClaudeScreensStep],
        beside: Option<&SessionTranscript>,
    ) -> Vec<ClaudeScreensStep> {
        let Some(beside) = beside else {
            return steps.to_vec();
        };
        if steps.is_empty() {
            return Vec::new();
        }
        let turn_start = beside
            .entries
            .iter()
            .rposition(|entry| entry.kind == SessionTranscriptEntryKind::User)
            .map_or(0, |last_user| last_user + 1);
        let turn = &beside.entries[turn_start..];
        steps
            .iter()
            .filter(|step| {
                let calls = Self::logged_calls(step, turn);
                calls.is_empty()
                    || calls.iter().any(|call| {
                        call.call
                            .as_ref()
                            .is_none_or(|id| beside.open_calls.contains(id))
                    })
            })
            .cloned()
            .collect()
    }

    /// The calls in the turn's log a step stands for. A fetch is found by its
    /// address ("Fetch(https://…)"). Any other step is the turn's last call
    /// that is no fetch, when the turn ends in a call or its result (a thought
    /// or a note after the call is printed after it on the screen too, so a
    /// step under those is a later one) and the step shows the start or the
    /// end of what that call was given.
    pub fn logged_calls(
        step: &ClaudeScreensStep,
        turn: &[SessionTranscriptEntry],
    ) -> Vec<SessionTranscriptEntry> {
        let fetch = SessionTranscriptScanner::WEB_FETCH_NAME;
        let shown = squeezed(&step.title);
        if let Some(address) = shown
            .strip_prefix(fetch)
            .and_then(|rest| rest.strip_prefix('('))
        {
            return turn
                .iter()
                .filter(|entry| {
                    let SessionTranscriptEntryKind::Tool { name } = &entry.kind else {
                        return false;
                    };
                    if name != fetch {
                        return false;
                    }
                    let url = squeezed(title_input(name, &entry.text));
                    !url.is_empty() && address.starts_with(&format!("{url})"))
                })
                .cloned()
                .collect();
        }
        let ends_in_call = matches!(
            turn.last().map(|entry| &entry.kind),
            Some(
                SessionTranscriptEntryKind::Tool { .. }
                    | SessionTranscriptEntryKind::ToolResult { .. }
            )
        );
        if !ends_in_call {
            return Vec::new();
        }
        let Some((call, name)) = turn.iter().rev().find_map(|entry| match &entry.kind {
            SessionTranscriptEntryKind::Tool { name } if name != fetch => Some((entry, name)),
            _ => None,
        }) else {
            return Vec::new();
        };
        let given: Vec<u16> = squeezed(title_input(name, &call.text))
            .encode_utf16()
            .collect();
        if given.is_empty() {
            return Vec::new();
        }
        let seen: Vec<u16> = squeezed(&format!("{} {}", step.title, step.under.join(" ")))
            .encode_utf16()
            .collect();
        if shows_given(&seen, &given) {
            vec![call.clone()]
        } else {
            Vec::new()
        }
    }

    /// What Claude Code shows around its input box besides the box: the
    /// notices over it on the right ("Update available · …", the effort),
    /// and everything under it (a status line, the footer, the agents in the
    /// background). None when the box is not on screen.
    pub fn status_lines(screen: &str) -> Option<Vec<String>> {
        let lines = plain_lines(screen);
        let bottom_rule = lines.iter().rposition(|line| is_rule(line))?;
        let top_rule = lines[..bottom_rule]
            .iter()
            .rposition(|line| is_rule(line))?;
        let mut over = Vec::new();
        for line in lines[..top_rule].iter().rev() {
            let indent = line.bytes().take_while(|&byte| byte == b' ').count();
            if indent < 20 || kt::trim(line).is_empty() {
                break;
            }
            over.insert(0, kt::trim(line).to_string());
        }
        let under = lines[bottom_rule + 1..]
            .iter()
            .map(|line| line.trim_end_matches(' '))
            .filter(|line| !kt::trim(line).is_empty())
            .map(str::to_string);
        over.extend(under);
        Some(over)
    }

    /// `25m 7s`, `1h 2m 5s`, `45s` → seconds; None for anything else.
    pub fn seconds(text: &str) -> Option<i32> {
        let words = words(text);
        if words.is_empty() {
            return None;
        }
        let mut total: i32 = 0;
        for word in words {
            let scale = match word.chars().next_back() {
                Some('d') => 86_400,
                Some('h') => 3600,
                Some('m') => 60,
                Some('s') => 1,
                _ => return None,
            };
            let value = kt::to_int_or_null(&word[..word.len() - 1])?;
            total = total.wrapping_add(value.wrapping_mul(scale));
        }
        Some(total)
    }

    // ---- Model picker ----

    pub fn model_picker(screen: &str) -> Option<ClaudeScreensModelPicker> {
        let lines = plain_lines(screen);
        let title = lines
            .iter()
            .rposition(|line| kt::trim(line) == "Select model")?;
        let mut rows = Vec::new();
        let mut cursor = None;
        let mut session_only = false;
        let mut effort = None;
        for line in &lines[title + 1..] {
            if line.contains("this session only") {
                session_only = true;
            }
            if let Some(marker) = line.find(" effort") {
                if line.contains("←/→") {
                    let word = words(&line[..marker])
                        .last()
                        .map(|word| word.to_lowercase())
                        .unwrap_or_default();
                    if AgentStartOptions::EFFORTS.contains(&word.as_str()) {
                        effort = Some(word);
                    }
                }
            }
            let Some(choice) = numbered_choice(line) else {
                continue;
            };
            let mut label = choice.text.as_str();
            if let Some(gap) = label.find("  ") {
                label = &label[..gap];
            }
            let is_current = label.contains('✔');
            let label = kt::trim(&label.replace('✔', "")).to_string();
            if choice.has_cursor {
                cursor = Some(rows.len() as i32);
            }
            rows.push(ClaudeScreensModelPickerRow {
                number: choice.number,
                label,
                is_current,
            });
        }
        if rows.is_empty() {
            return None;
        }
        Some(ClaudeScreensModelPicker {
            rows,
            cursor,
            offers_session_only: session_only,
            effort,
        })
    }

    // ---- Effort slider ----

    pub fn effort_slider(screen: &str) -> Option<ClaudeScreensEffortSlider> {
        let lines = plain_lines(screen);
        let labels_index = lines.iter().rposition(|line| is_effort_labels(line))?;
        // Each level and the column it starts at, in UTF-16 units as the
        // Kotlin counts them.
        let labels: Vec<u16> = lines[labels_index].encode_utf16().collect();
        let space = u16::from(b' ');
        let mut levels: Vec<(String, usize)> = Vec::new();
        let mut column = 0;
        while column < labels.len() {
            if labels[column] == space {
                column += 1;
                continue;
            }
            let start = column;
            while column < labels.len() && labels[column] != space {
                column += 1;
            }
            let word = String::from_utf16_lossy(&labels[start..column]);
            if !AgentStartOptions::EFFORTS.contains(&word.as_str()) {
                break;
            }
            levels.push((word, start));
        }
        let mark = labels_index.checked_sub(1).and_then(|above| {
            let line = &lines[above];
            line.find('▲').map(|at| kt::byte_to_utf16(line, at))
        });
        // The level whose middle is nearest the mark.
        let selected = mark.and_then(|mark| {
            levels
                .iter()
                .enumerate()
                .map(|(index, (name, start))| {
                    let middle = *start as f64 + (kt::utf16_len(name) as f64 - 1.0) / 2.0;
                    (index, (middle - mark as f64).abs())
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(index, _)| index as i32)
        });
        let session_only = lines[labels_index..]
            .iter()
            .any(|line| line.contains("this session only"));
        Some(ClaudeScreensEffortSlider {
            levels: levels.into_iter().map(|(name, _)| name).collect(),
            selected,
            offers_session_only: session_only,
        })
    }

    // ---- Confirmation ----

    /// The question at the bottom of the screen: a line ending in "?" under
    /// the panel's top edge, what it says, then two or more numbered answers.
    pub fn question(screen: &str) -> Option<ClaudeScreensQuestion> {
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
            .map(|line| kt::trim(line))
            .collect();
        let title_index = body.iter().position(|line| !line.is_empty())?;
        let title = body[title_index];
        if !title.ends_with('?') {
            return None;
        }
        let mut message: Vec<&str> = Vec::new();
        let mut choices = Vec::new();
        for &line in &body[title_index + 1..] {
            if let Some(choice) = numbered_choice(line) {
                choices.push(ClaudeScreensQuestionChoice {
                    key: choice.number.to_string(),
                    label: choice.text,
                });
            } else if choices.is_empty() {
                message.push(line);
            }
        }
        if choices.len() < 2 {
            return None;
        }
        let joined = message.join("\n");
        let text = kt::trim(&BLANK_RUNS.replace_all(&joined, "\n\n")).to_string();
        Some(ClaudeScreensQuestion {
            title: title.to_string(),
            message: text,
            choices,
        })
    }

    // ---- Side question ----

    /// `/btw why?`: a message that opens the panel instead of a turn.
    pub fn is_side_question(text: &str) -> bool {
        let trimmed = kt::trim(text);
        trimmed == "/btw" || trimmed.starts_with("/btw ") || trimmed.starts_with("/btw\n")
    }

    pub fn side_question(screen: &str) -> Option<ClaudeScreensSideQuestion> {
        let lines = plain_lines(screen);
        let edge = side_panel_edge(&lines)?;
        let columns = kt::utf16_len(&lines[edge]) as i32;
        let mut body: &[String] = &lines[edge + 1..];
        while body.last().is_some_and(|line| is_blank(line)) {
            body = &body[..body.len() - 1];
        }
        while body.first().is_some_and(|line| is_blank(line)) {
            body = &body[1..];
        }
        if body.is_empty() {
            return None;
        }

        let mut heads: Vec<String> = Vec::new();
        let mut index = 0;
        while index < body.len() {
            let trimmed = kt::trim(&body[index]);
            if !trimmed.starts_with("/btw") && !is_earlier_count(trimmed) {
                break;
            }
            heads.push(trimmed.to_string());
            index += 1;
        }
        let question = heads
            .iter()
            .rev()
            .find(|head| head.starts_with("/btw"))?
            .clone();

        let mut rest: Vec<&str> = body[index..].iter().map(String::as_str).collect();
        let mut footer: Option<String> = None;
        if rest.last().is_some_and(|line| is_side_footer(line)) {
            footer = rest.pop().map(|line| kt::trim(line).to_string());
        }
        let mut answer_lines: Vec<String> =
            rest.iter().map(|line| without_scroll_mark(line)).collect();
        while answer_lines.first().is_some_and(|line| is_blank(line)) {
            answer_lines.remove(0);
        }
        while answer_lines.last().is_some_and(|line| is_blank(line)) {
            answer_lines.pop();
        }
        let indent = answer_lines
            .iter()
            .filter(|line| !is_blank(line))
            .map(|line| line.bytes().take_while(|&byte| byte == b' ').count())
            .min()
            .unwrap_or(0) as i32;
        let answer_text = Self::unwrapped(&answer_lines, columns, indent);
        let answering = answer_lines.len() == 1 && is_working(&answer_lines[0]);

        // Claude Code adds "· " and a notice after the hints; only hints name keys.
        let hints: Vec<&str> = footer
            .as_deref()
            .map(|footer| {
                footer
                    .split(" · ")
                    .map(kt::trim)
                    .filter(|hint| hint.contains(" to "))
                    .collect()
            })
            .unwrap_or_default();
        let scrolls = hints.iter().any(|hint| hint.ends_with(" to scroll"));
        let mut keys: Vec<ClaudeScreensSideQuestionKey> = Vec::new();
        let key = |label: &str, key: &str, action: &str| ClaudeScreensSideQuestionKey {
            label: label.to_string(),
            key: key.to_string(),
            action: action.to_string(),
        };
        for hint in &hints {
            let Some(at) = hint.find(" to ") else {
                continue;
            };
            let chord = hint[..at].to_lowercase();
            let action = &hint[at + 4..];
            match chord.as_str() {
                "↑/↓" => {
                    keys.push(key("↑", "up", action));
                    keys.push(key("↓", "down", action));
                }
                "⇧←/→" | "shift+←/→" | "shift+left/right" => {
                    keys.push(key("⇧←", "shift+left", action));
                    keys.push(key("⇧→", "shift+right", action));
                }
                // Only an answer read whole is copied from here.
                "c" => {
                    if !scrolls && !answering {
                        keys.push(key("c", ClaudeScreensSideQuestion::COPY_KEY, action));
                    }
                }
                "f" | "x" => keys.push(key(&chord, &chord, action)),
                "esc" => keys.push(key("esc", "esc", action)),
                _ => {}
            }
        }
        // Esc always closes it, whatever the footer shows meanwhile ("Forking…").
        if !keys.iter().any(|it| it.key == "esc") {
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
        Some(ClaudeScreensSideQuestion {
            text: shown.join("\n"),
            question: kt::trim(&question[4..]).to_string(),
            answer: if answering {
                String::new()
            } else {
                answer_text
            },
            scrolls,
            keys,
        })
    }

    /// The answer's lines, `indent` columns in, as one text: a line the
    /// terminal broke because the next word did not fit runs on, so a phone
    /// wraps it to its own width. Lists, tables and code keep their lines.
    pub fn unwrapped(lines: &[String], columns: i32, indent: i32) -> String {
        // The box leaves the panel's margins and a column for its scroll marks.
        let width = columns.wrapping_sub(indent).wrapping_sub(1);
        let indent = usize::try_from(indent).unwrap_or(0);
        let mut out: Vec<String> = Vec::new();
        let mut previous_width: i32 = 0;
        for raw in lines {
            let spaces = raw.bytes().take_while(|&byte| byte == b' ').count();
            let line = &raw[indent.min(spaces)..];
            let trimmed_end = line.trim_end_matches(' ');
            let word = first_unit(trimmed_end);
            if let (Some(last), Some(word)) = (out.last_mut(), word) {
                let word_width = Self::display_width(word);
                let gap = if word_width > 1 && word.chars().count() == 1 {
                    0
                } else {
                    1
                };
                if !is_blank(last)
                    && !trimmed_end.is_empty()
                    && !starts_own_line(trimmed_end)
                    && !last.contains('│')
                    && !trimmed_end.starts_with(' ')
                    && previous_width + gap + word_width > width
                {
                    // Wide text breaks between characters, with no space to put back.
                    let wide = last.chars().next_back().is_some_and(|c| char_width(c) > 1)
                        || trimmed_end
                            .chars()
                            .next()
                            .is_some_and(|c| char_width(c) > 1);
                    if !wide {
                        last.push(' ');
                    }
                    last.push_str(trimmed_end);
                    previous_width = Self::display_width(trimmed_end);
                    continue;
                }
            }
            out.push(trimmed_end.to_string());
            previous_width = Self::display_width(trimmed_end);
        }
        out.join("\n")
    }

    /// Terminal columns: East Asian wide characters and emoji take two.
    pub fn display_width(text: &str) -> i32 {
        if text.is_ascii() {
            return text.len() as i32;
        }
        text.chars().map(char_width).sum()
    }

    // ---- Keys ----

    /// Presses that move a cursor from `from` to `to`.
    pub fn moves(from: i32, to: i32, back: &str, forward: &str) -> Vec<String> {
        let count = (i64::from(to) - i64::from(from)).unsigned_abs() as usize;
        let key = if to >= from { forward } else { back };
        vec![key.to_string(); count]
    }
}

/// What Claude Code runs in the background, as its footer and the list
/// under it show: `· 2 shells ·`, then `⏺ main` and a row per agent
/// (`◯ general-purpose  Run sleep 120      6s · ↓ 31.2k tokens`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensBackground {
    pub shells: i32,
    pub agents: Vec<ClaudeScreensBackgroundAgent>,
}

impl ClaudeScreensBackground {
    pub const NONE: ClaudeScreensBackground = ClaudeScreensBackground {
        shells: 0,
        agents: Vec::new(),
    };

    pub fn count(&self) -> i32 {
        self.shells + self.agents.len() as i32
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensBackgroundAgent {
    /// The agent's type, as Claude Code names it (`general-purpose`).
    pub name: String,
    /// What it is doing, in its own words; may be empty.
    pub activity: String,
    /// How long it has run (`6s`, `33m 25s`).
    pub elapsed: Option<String>,
}

/// The line Claude Code draws over its input box while it works, which
/// its log never holds: `✽ Processing… (25m 7s · ↓ 105.6k tokens ·
/// thinking with xhigh effort)`, and the lines under it down to the box
/// (`⎿ Tip: …`, a notice).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensActivity {
    /// `✽ Processing…`.
    pub verb: String,
    /// The time it shows, in seconds; None when it shows none.
    pub elapsed: Option<i32>,
    /// The rest of the parentheses, in its order (`↓ 105.6k tokens`).
    pub details: Vec<String>,
    /// The lines under it, trimmed.
    pub notes: Vec<String>,
    /// Codex's way: "1m 05s" and " • " in the parentheses
    /// (`• Working (1m 05s • esc to interrupt)`), and words after them.
    pub codex: bool,
    pub trailing: Option<String>,
    /// What the terminal draws under the call in progress, over the
    /// working line: a subagent's latest steps ("+12 more tool uses"), a
    /// command's output as it comes. Read off a screen without colours;
    /// one with them gives `steps` instead.
    pub progress: Vec<String>,
    /// The steps the terminal draws as under way over the working line,
    /// top first, from a screen read with its colours (`activity_from_ansi`).
    pub steps: Vec<ClaudeScreensStep>,
}

impl ClaudeScreensActivity {
    /// The required fields; the rest take their Kotlin defaults.
    pub fn new(verb: &str, elapsed: Option<i32>, details: &[String], notes: &[String]) -> Self {
        ClaudeScreensActivity {
            verb: verb.to_string(),
            elapsed,
            details: details.to_vec(),
            notes: notes.to_vec(),
            codex: false,
            trailing: None,
            progress: Vec::new(),
            steps: Vec::new(),
        }
    }

    /// The line as the terminal shows it, `seconds` later than it was read
    /// (Kotlin's default is 0).
    pub fn line(&self, seconds: i32) -> String {
        match self.parenthetical(seconds) {
            Some(parenthetical) => format!("{} {parenthetical}", self.verb),
            None => self.verb.clone(),
        }
    }

    /// `(25m 9s · ↓ 105.6k tokens)`, `seconds` later than it was read
    /// (Kotlin's default is 0).
    pub fn parenthetical(&self, seconds: i32) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(elapsed) = self.elapsed {
            let shown = elapsed.wrapping_add(seconds.max(0));
            parts.push(if self.codex {
                CodexScreens::elapsed(shown)
            } else {
                SessionTranscriptScanner::duration(f64::from(shown.wrapping_mul(1000)))
            });
        }
        parts.extend(self.details.iter().cloned());
        if parts.is_empty() {
            return self.trailing.clone();
        }
        let separator = if self.codex { " • " } else { " · " };
        let trailing = self
            .trailing
            .as_ref()
            .map(|trailing| format!(" · {trailing}"))
            .unwrap_or_default();
        Some(format!("({}){trailing}", parts.join(separator)))
    }
}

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
/// The screen is the only place sure to have it while the call runs:
/// Claude Code 2.1.333 writes a call to its log when the call ends, with
/// its result, 2.1.334 writes some calls as they start and others later,
/// and 2.1.335 wrote a web-fetch agent and a shell command made together a
/// second or two after both had started. The step stays drawn after its
/// call has ended, its dot still grey, until words or another step follow
/// it. As the Feishu bridge reads it (`claude_screens::Step`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensStep {
    /// The step's own line, as the terminal words it, its line breaks undone.
    pub title: String,
    /// The lines under it, each as the terminal words it, from its `⎿` on.
    pub under: Vec<String>,
}

/// The `/model` picker: "Select model", numbered rows, a `❯` on the row the
/// cursor is on, a `✔` on the session's model.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensModelPicker {
    pub rows: Vec<ClaudeScreensModelPickerRow>,
    /// Index into `rows`; None when the cursor is elsewhere ("More models").
    pub cursor: Option<i32>,
    /// The footer offers "s to use this session only".
    pub offers_session_only: bool,
    /// The effort the row under the cursor would run at
    /// (`◐ Medium effort (default) ←/→ to adjust`); None for automatic.
    pub effort: Option<String>,
}

impl ClaudeScreensModelPicker {
    /// The row for a `--model` alias (`opus`, `sonnet`…): the one whose
    /// name starts with the family, not "Default", which names its model
    /// only in the description.
    pub fn index_of_model(&self, alias: &str) -> Option<i32> {
        let family = alias.to_lowercase();
        self.rows
            .iter()
            .position(|row| row.label.to_lowercase().starts_with(&family))
            .map(|index| index as i32)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensModelPickerRow {
    pub number: i32,
    /// The name column ("Opus 5.5", "Default (recommended)").
    pub label: String,
    pub is_current: bool,
}

/// The `/effort` slider: the levels in a row, with `▲` above the chosen one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensEffortSlider {
    pub levels: Vec<String>,
    /// Index into `levels`; None while the effort is automatic (no `▲`).
    pub selected: Option<i32>,
    pub offers_session_only: bool,
}

/// A question Claude Code asks before it switches ("Switch model? … full
/// history gets re-read"), with its numbered answers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensQuestion {
    pub title: String,
    pub message: String,
    pub choices: Vec<ClaudeScreensQuestionChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensQuestionChoice {
    /// The digit that picks it.
    pub key: String,
    pub label: String,
}

/// Claude Code's `/btw` panel. It takes the input box's place until Esc
/// (or Enter, or Space) closes it: the side questions asked so far, the
/// answer to the one shown, and a footer of keys. Claude Code asks with
/// `skipTranscript`, so none of it reaches the log; the screen is the only
/// place it shows. While it is up, the panel takes every key, and a message
/// typed then is lost: Esc goes first (`AgentRemote::prompt`).
///
/// Port of the Swift `ClaudeScreens.SideQuestion`; checked against Claude
/// Code 2.1.329 (2026-11-20).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensSideQuestion {
    /// The panel as the card shows it: the questions, the answer with the
    /// terminal's own line breaks undone, and the footer.
    pub text: String,
    /// The question shown: the last `/btw` line.
    pub question: String,
    /// The answer the panel shows; empty while it is being worked out.
    pub answer: String,
    /// The answer runs on past what the panel shows (`↑/↓ to scroll`).
    pub scrolls: bool,
    /// The keys the footer offers, in its order.
    pub keys: Vec<ClaudeScreensSideQuestionKey>,
}

impl ClaudeScreensSideQuestion {
    /// The phone's copy key: Claude Code's `c` copies to the clipboard of the
    /// computer Herdr runs on.
    pub const COPY_KEY: &str = "copy";
}

/// `label` reads on the phone, `key` is what Herdr sends (`COPY_KEY` is done
/// on the phone), `action` the footer's words.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensSideQuestionKey {
    pub label: String,
    pub key: String,
    pub action: String,
}

/// Where the working line stands, and the top of the box (or of a side
/// question's panel) under it.
struct WorkingLine {
    index: usize,
    top: usize,
}

fn working_line(lines: &[String]) -> Option<WorkingLine> {
    let top = match side_panel_edge(lines) {
        Some(edge) => edge,
        None => {
            let bottom_rule = lines.iter().rposition(|line| is_rule(line))?;
            lines[..bottom_rule]
                .iter()
                .rposition(|line| is_rule(line))?
        }
    };
    // Close over the box; the answer's own lines are further up.
    for index in (top.saturating_sub(8)..top).rev() {
        let trimmed = kt::trim(&lines[index]);
        let Some(mark) = trimmed.chars().next() else {
            continue;
        };
        let Some(ellipsis) = trimmed.find('…') else {
            continue;
        };
        if !ClaudeScreens::SPINNER_MARKS.contains(&mark)
            || kt::byte_to_utf16(trimmed, ellipsis) >= 60
        {
            continue;
        }
        return Some(WorkingLine { index, top });
    }
    None
}

/// A step under way, from the block of lines the screen draws it in.
fn block_step(block: &[String], columns: i32) -> Option<ClaudeScreensStep> {
    let first_under = block
        .iter()
        .position(|line| kt::trim(line).starts_with('⎿'))
        .unwrap_or(block.len());
    let title_lines: Vec<(&str, i32)> = block[..first_under]
        .iter()
        .enumerate()
        .map(|(n, line)| {
            // The dot and its space, or the two columns a later line is in.
            let cut = if n == 0 {
                kt::utf16_len(line).min(2)
            } else {
                line.bytes().take_while(|&byte| byte == b' ').count().min(2)
            };
            (&line[kt::utf16_to_byte(line, cut)..], cut as i32)
        })
        .collect();
    let title = kt::trim(&rejoined(&title_lines, columns).join(" ")).to_string();
    if title.is_empty() {
        return None;
    }
    let under_lines: Vec<(&str, i32)> = block[first_under..]
        .iter()
        .map(|line| {
            let indent = line.bytes().take_while(|&byte| byte == b' ').count();
            (&line[indent..], indent as i32)
        })
        .collect();
    let under = rejoined(&under_lines, columns)
        .into_iter()
        .map(|line| match line.strip_prefix('⎿') {
            Some(rest) => format!("⎿ {}", kt::trim(rest)),
            None => line,
        })
        .collect();
    Some(ClaudeScreensStep { title, under })
}

/// Lines the terminal broke put back together: a line runs on into the
/// next when the next one's first word would not have fit after it. They
/// join with a space, but for a long word cut at the screen's edge, which
/// goes on with none. A line that starts a new `⎿` is its own. Each line
/// comes with the columns left of it.
fn rejoined(lines: &[(&str, i32)], columns: i32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut previous_width: i32 = 0;
    for &(text, indent) in lines {
        let line = text.trim_end_matches(' ');
        let width = indent + ClaudeScreens::display_width(line);
        let word_width = ClaudeScreens::display_width(line.split(' ').next().unwrap_or(line));
        let ran_on =
            !out.is_empty() && !line.starts_with('⎿') && previous_width + 1 + word_width >= columns;
        match out.last_mut() {
            Some(last) if ran_on => {
                let cut = previous_width >= columns
                    && ClaudeScreens::display_width(last.rsplit(' ').next().unwrap_or(last))
                        >= ClaudeScreens::CUT_WORD;
                if !cut {
                    last.push(' ');
                }
                last.push_str(line);
            }
            _ => out.push(line.to_string()),
        }
        previous_width = width;
    }
    out
}

/// Whether a raw screen line starts with the mark of a step under way: a
/// dot (`●`, or `⏺` where Claude Code runs on macOS), or the spaces a
/// blinking dot leaves, in grey.
fn starts_under_way(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut grey = false;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != 0x1B {
            let c = raw.get(at..).and_then(|rest| rest.chars().next());
            return grey && matches!(c, Some('●' | '⏺' | ' '));
        }
        at += 1;
        if at >= bytes.len() || bytes[at] != b'[' {
            return false;
        }
        at += 1;
        let start = at;
        let mut last = None;
        while at < bytes.len() {
            let next = bytes[at];
            at += 1;
            if (0x40..=0x7E).contains(&next) {
                last = Some(next);
                break;
            }
        }
        if last != Some(b'm') {
            continue;
        }
        let codes: Vec<i32> = raw
            .get(start..at - 1)
            .unwrap_or("")
            .split(';')
            .map(|code| kt::to_int_or_null(code).unwrap_or(0))
            .collect();
        let mut index = 0;
        while index < codes.len() {
            match codes[index] {
                0 | 39 | 22 => grey = false,
                // Dim, or bright black.
                2 | 90 => grey = true,
                38 => {
                    if codes.len() - index >= 5 && codes[index + 1] == 2 {
                        let (r, g, b) = (codes[index + 2], codes[index + 3], codes[index + 4]);
                        // Neither the text's own white or black.
                        grey = r == g && g == b && (40..=215).contains(&r);
                        index += 4;
                    } else if codes.len() - index >= 3 && codes[index + 1] == 5 {
                        let n = codes[index + 2];
                        grey = n == 8 || (236..=251).contains(&n);
                        index += 2;
                    }
                }
                30..=37 | 91..=97 => grey = false,
                _ => {}
            }
            index += 1;
        }
    }
    false
}

/// What a call's line shows of its input: an agent's or a fetch's first
/// line, any other call's whole input.
fn title_input<'a>(name: &str, text: &'a str) -> &'a str {
    if [
        "WebFetch",
        "Agent",
        "Task",
        SessionTranscriptScanner::WEB_FETCH_NAME,
    ]
    .contains(&name)
    {
        text.split(['\n', '\r']).next().unwrap_or(text)
    } else {
        text
    }
}

fn squeezed(text: &str) -> String {
    text.chars().filter(|&c| !kt::is_whitespace(c)).collect()
}

/// Kotlin's `contains` on strings, which compares UTF-16 units.
/// Whether a step shows the call that was `given` (both squeezed, in UTF-16
/// units as Kotlin counts them): its first or last 24 units are there, and
/// from them the screen goes on as the call does until the call's input
/// ends, the screen cuts it short (`…`), the step ends, or the screen closes
/// what it shows of it (`)`, ` · `). Calls often start alike, as with a `cd`
/// into the same folder, and Claude Code writes a call to the log only once
/// it has ended: a step that only starts like the log's last call is a later
/// one still running.
fn shows_given(seen: &[u16], given: &[u16]) -> bool {
    const SHOWN: usize = 24;
    let unit = |c: char| c as u16;
    let head = &given[..given.len().min(SHOWN)];
    let foot_start = given.len() - given.len().min(SHOWN);
    let foot = &given[foot_start..];
    let at = |needle: &[u16]| -> Vec<usize> {
        if needle.len() > seen.len() {
            return Vec::new();
        }
        (0..=seen.len() - needle.len())
            .filter(|&start| seen[start..].starts_with(needle))
            .collect()
    };
    for start in at(head) {
        let agree = seen[start..]
            .iter()
            .zip(given)
            .take_while(|(a, b)| a == b)
            .count();
        let next = seen.get(start + agree).copied();
        if agree == given.len()
            || next.is_none_or(|next| [unit('…'), unit(')'), unit('·')].contains(&next))
        {
            return true;
        }
    }
    for start in at(foot) {
        let agree = seen[..start]
            .iter()
            .rev()
            .zip(given[..foot_start].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let before = start.checked_sub(agree + 1).map(|index| seen[index]);
        if agree == foot_start
            || before.is_none_or(|before| [unit('…'), unit('('), unit('$')].contains(&before))
        {
            return true;
        }
    }
    false
}

/// The screen's lines as read, styling and all.
fn screen_lines(screen: &str) -> Vec<&str> {
    screen
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// The indented lines under the call nearest over the working line
/// (`● Agent(Check the docs)` then `⎿  Bash(ls)` …); none when the block
/// over it is not a call.
fn progress(above: usize, lines: &[String]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut at = above;
    while at > 0 && kt::trim(&lines[at - 1]).is_empty() {
        at -= 1;
    }
    while at > 0 && found.len() < 40 {
        let line = &lines[at - 1];
        let trimmed = kt::trim(line);
        if matches!(trimmed.chars().next(), Some('●' | '⏺')) {
            // The call itself shows in the conversation; only what is under it is new.
            if trimmed.contains('(') && !found.is_empty() {
                found.reverse();
                return found;
            }
            return Vec::new();
        }
        if !line.starts_with(' ') || trimmed.is_empty() {
            return Vec::new();
        }
        found.push(trimmed.to_string());
        at -= 1;
    }
    Vec::new()
}

/// `· 2 shells ·` or `1 active shell` in the footer.
fn shell_count(line: &str) -> Option<i32> {
    for part in line.split('·') {
        let words = words(kt::trim(part));
        if words.len() < 2 {
            continue;
        }
        let Some(number) = kt::to_int_or_null(words[0]) else {
            continue;
        };
        let noun = if words.len() >= 3 && words[1] == "active" {
            words[2]
        } else {
            words[1]
        };
        if noun == "shell" || noun == "shells" {
            return Some(number);
        }
    }
    None
}

/// `6s · ↓ 31.2k tokens`: how long, and how much (`^[0-9]+[hms]` or the word
/// "tokens").
fn is_stats(text: &str) -> bool {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    text.contains("tokens")
        || (digits > 0 && matches!(text.as_bytes().get(digits), Some(b'h' | b'm' | b's')))
}

/// `low     medium     high     xhigh      max      Tab to toggle`: the
/// levels first, then the Ultracode hint.
fn is_effort_labels(line: &str) -> bool {
    let levels: Vec<&str> = words(line)
        .into_iter()
        .take_while(|word| AgentStartOptions::EFFORTS.contains(word))
        .collect();
    levels.len() >= 3 && levels[0] == "low" && levels.contains(&"high")
}

static BLANK_RUNS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("\n{3,}").expect("BLANK_RUNS is a valid pattern"));

/// The panel's top edge: a `▔` line with a `/btw` line (or the count of
/// earlier ones) as the first thing under it.
fn side_panel_edge(lines: &[String]) -> Option<usize> {
    let edge = lines.iter().rposition(|line| is_panel_edge(line))?;
    let next = kt::trim(lines[edge + 1..].iter().find(|line| !is_blank(line))?);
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
    let trimmed = kt::trim(line);
    trimmed
        .chars()
        .next()
        .is_some_and(|mark| ClaudeScreens::SPINNER_MARKS.contains(&mark))
        && trimmed.contains('…')
}

/// The `↑` or `↓` the answer's box draws at its right edge when it scrolls.
fn without_scroll_mark(line: &str) -> String {
    let Some(last) = line.chars().next_back() else {
        return line.to_string();
    };
    if last != '↑' && last != '↓' {
        return line.to_string();
    }
    let before = &line[..line.len() - last.len_utf8()];
    if !before.ends_with("  ") && !is_blank(before) {
        return line.to_string();
    }
    before.trim_end_matches(' ').to_string()
}

/// What the terminal could not fit on the line before: the first word, or
/// the first character of wide text, which breaks anywhere.
fn first_unit(line: &str) -> Option<&str> {
    let first = line.chars().next()?;
    if char_width(first) > 1 {
        return Some(&line[..first.len_utf8()]);
    }
    line.split(' ').find(|word| !word.is_empty())
}

/// A list item, a heading, a table row or a fence: a line of its own.
fn starts_own_line(line: &str) -> bool {
    let trimmed = kt::trim(line);
    if ["- ", "* ", "• ", "# ", "> ", "```", "│", "┌", "├", "└", "|"]
        .iter()
        .any(|start| trimmed.starts_with(start))
    {
        return true;
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return false;
    }
    let after = &trimmed[digits..];
    after.starts_with(". ") || after.starts_with(") ")
}

/// Unicode general category Mn (non-spacing marks), as the JDK's
/// `Character.getType` sees them; both use Unicode 16.
static NON_SPACING_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\p{Mn}").expect("NON_SPACING_MARK is a valid pattern"));

/// The columns one code point takes, as `display_width` counts them: none for
/// a non-spacing mark, a zero-width joiner or a variation selector, two for
/// East Asian wide characters and emoji.
fn char_width(c: char) -> i32 {
    let value = c as u32;
    if value == 0x200D || (0xFE00..=0xFE0F).contains(&value) {
        return 0;
    }
    // No non-spacing mark comes before U+0300.
    if value >= 0x300 && NON_SPACING_MARK.is_match(c.encode_utf8(&mut [0; 4])) {
        return 0;
    }
    let wide = matches!(
        value,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1F9FF
            | 0x20000..=0x3FFFD
    );
    if wide { 2 } else { 1 }
}

/// Only spaces, or nothing (not `kt::is_blank`, which takes any whitespace).
fn is_blank(line: &str) -> bool {
    line.bytes().all(|byte| byte == b' ')
}

fn plain_lines(screen: &str) -> Vec<String> {
    screen
        .split('\n')
        .map(|line| {
            line.strip_suffix('\r')
                .unwrap_or(line)
                .replace('\u{A0}', " ")
        })
        .collect()
}

/// Swift's `split(separator: " ")`: the words, without the empty ones
/// between spaces.
fn words(line: &str) -> Vec<&str> {
    line.split(' ').filter(|word| !word.is_empty()).collect()
}

struct NumberedChoice {
    number: i32,
    text: String,
    has_cursor: bool,
}

/// `❯ 2.  Opus 5.5 ✔   For complex work` → (2, "Opus 5.5 ✔   For complex
/// work", cursor).
fn numbered_choice(raw: &str) -> Option<NumberedChoice> {
    let mut line = kt::trim(raw);
    let mut has_cursor = false;
    if let Some(rest) = line.strip_prefix('❯').or_else(|| line.strip_prefix('>')) {
        has_cursor = true;
        line = kt::trim(rest);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || line.as_bytes().get(digits) != Some(&b'.') {
        return None;
    }
    let number = kt::to_int_or_null(&line[..digits])?;
    Some(NumberedChoice {
        number,
        text: kt::trim(&line[digits + 1..]).to_string(),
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
