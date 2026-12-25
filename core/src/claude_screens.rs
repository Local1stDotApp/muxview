use std::time::Duration;

use crate::prelude::*;

/// Claude Code's own screens for changing a running session, read off its
/// terminal: the permission mode in its footer, the `/model` picker, the
/// `/effort` slider, and the question it may ask before a switch.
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
    /// cycle only when Claude Code started with
    /// `--dangerously-skip-permissions` or
    /// `--allow-dangerously-skip-permissions`.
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

    /// What the footer says in the mode's place while the desk is on a row of
    /// the background work, types a shell command, or was asked to press
    /// Ctrl+C again.
    const FOOTERS_WITHOUT_MODE: &[&str] = &[
        "to select",
        "to view",
        "for shell mode",
        "again to exit",
        "again to clear",
    ];

    /// The marks before a background agent's row.
    const AGENT_MARKS: &[char] = &['◯', '○', '◉', '●', '◐', '◑', '◒', '◓', '⏺', '✓', '✗'];

    /// The cells of a workflow's bar, those done and those to come. Claude
    /// Code draws the latter two where the terminal says it is Ghostty, as
    /// herdr-core's does.
    const BAR_DONE: &[char] = &['▰', '█'];
    const BAR_TO_COME: &[char] = &['▱', '░'];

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
        let bottom = match ClaudeBoxEdges::find(&lines) {
            Some(edges) => edges.bottom,
            None => lines.iter().rposition(|line| is_rule(line))?,
        };
        for line in &lines[bottom + 1..] {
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

    /// What the script of `mode_walk` prints before the mode it ended at.
    pub(crate) const MODE_WALKED: &str = "xf-mode ";

    /// A script for `AgentRemote::at_screen` that has `xf_press` press
    /// Shift+Tab until the footer names `mode`, and prints the one it ended at:
    /// another one after a whole round, or none once the box is gone, as a
    /// dialog came up.
    pub(crate) fn mode_walk(mode: &str) -> String {
        [
            format!(
                "xf_mode() {{ xf_look | awk {}; }}",
                AgentShell::quote(&Self::mode_reader())
            ),
            "xf_now=$(xf_mode); xf_seen=' '".to_string(),
            format!(
                r#"while [ -n "$xf_now" ] && [ "$xf_now" != {} ]"#,
                AgentShell::quote(mode)
            ),
            r#"do case $xf_seen in *" $xf_now "*) break ;; esac"#.to_string(),
            r#"xf_seen="$xf_seen$xf_now "; xf_was=$xf_now; xf_now=; xf_n=0"#.to_string(),
            "xf_press >/dev/null".to_string(),
            "while [ $xf_n -lt 15 ]; do xf_n=$((xf_n+1)); sleep 0.1; xf_now=$(xf_mode)".to_string(),
            r#"case $xf_now in "$xf_was") xf_now= ;; ?*) break ;; esac; done; done"#.to_string(),
            format!(r#"echo "{}$xf_now""#, Self::MODE_WALKED),
        ]
        .join("; ")
    }

    /// An awk program that prints the mode on a screen's plain text as
    /// `ClaudeLiveSettings::read` finds it: named in the footer, under the
    /// lowest box, unless something stands over that. Nothing without a box or a
    /// footer, or where that keeps the mode to itself (`m` is `-` then).
    fn mode_reader() -> String {
        let says = |words: &str| format!(r#"index(s, "{words}")"#);
        let named = Self::FOOTER_MODES
            .iter()
            .map(|(words, mode)| format!(r#"if ({}) m = "{mode}"; else "#, says(words)))
            .collect::<String>();
        let elsewhere = ["to confirm", "to cancel", "to reply", "to create"];
        let hides = Self::FOOTERS_WITHOUT_MODE
            .iter()
            .chain(&elsewhere)
            .map(|words| says(words))
            .collect::<Vec<_>>()
            .join(" || ");
        [
            r#"{ sub(/[ \r]+$/, ""); s = tolower($0) } "#.to_string(),
            // A panel in the box's place, or a Claude Code started again.
            format!(
                "/^(▔|{})/ {{ box = open = first = 0; next }} ",
                ClaudeBoxEdges::START_MARK
            ),
            // An edge ends what stands over it. That is the box if its first
            // line has the prompt; or a panel, all of it two columns in, which
            // covers the box under it.
            r#"/^─/ || / ─$/ { if (first) { box = !panel; m = ""; under = 0 }; "#.to_string(),
            r#"panel = rule && said && !left; rule = /^(─)+$/; more = /↑ [0-9]+ more/; "#
                .to_string(),
            "open = 1; said = left = first = n = 0; next } ".to_string(),
            r#"++n == 1 { first = open && (more || /^(❯|!|>)/) } "#.to_string(),
            r#"$0 != "" { said = 1; if (box) under = 1; if (!/^  /) left = 1 } "#.to_string(),
            format!(r#"box && (m == "" || m == "-") {{ {named}"#),
            format!(r#"if (!/^ *(❯|●|⏺|◯|○) / && ({hides})) m = "-" }} "#),
            r#"END { if (under && m != "-") print (m == "" ? "default" : m) }"#.to_string(),
        ]
        .concat()
    }

    /// Whether the footer says something else in the mode's place, so that
    /// naming none doesn't make it Manual, or is not there: a window of some
    /// eight lines has no room for it.
    pub fn hides_mode(screen: &str) -> bool {
        let lines = plain_lines(screen);
        let footer = ClaudeBoxEdges::find(&lines).map_or(lines.len(), |edges| edges.bottom + 1);
        let mut footer = lines[footer..]
            .iter()
            .filter(|line| !is_blank(line))
            .peekable();
        footer.peek().is_none()
            || footer.map(|line| line.trim()).any(|line| {
                // Not in the words of a row of the background work.
                !line.starts_with(Self::AGENT_MARKS)
                    && !line.starts_with('❯')
                    && Self::FOOTERS_WITHOUT_MODE
                        .iter()
                        .any(|words| line.to_lowercase().contains(words))
            })
    }

    /// The effort Claude Code shows by its input box; None when it shows none
    /// (automatic effort, a model without one, or an answer has run at it).
    pub fn effort_indicator(screen: &str) -> Option<String> {
        let lines = plain_lines(screen);
        let edges = ClaudeBoxEdges::find(&lines)?;
        if let Some(effort) = pick_notice(&lines, edges).and_then(|pick| pick.effort) {
            return effort;
        }
        effort_hint(&lines, edges)?
            .split(" · ")
            .filter_map(|part| words(part).last().copied())
            .filter(|word| AgentStartOptions::EFFORTS.contains(word))
            .last()
            .map(str::to_string)
    }

    /// The model Claude Code says over its box that it was switched to just
    /// now, for some seconds: "Set model to Sonnet 5.6 for this session only".
    /// It says so there when that happens during a turn, and nowhere else.
    pub fn switched_model(screen: &str) -> Option<String> {
        let lines = plain_lines(screen);
        pick_notice(&lines, ClaudeBoxEdges::find(&lines)?)?.model
    }

    /// Whether Ultracode is on; None when the screen doesn't say.
    ///
    /// Claude Code writes `ultracode` into its box's top edge for as long as
    /// it is on, except where the session's name takes that place, or the
    /// session has a colour of its own (`/color`), which leaves the edge bare.
    /// Then only the effort's hint tells, and that goes with the next answer.
    /// The colours show with a screen read with `--format ansi`.
    pub fn ultracode(screen: &str) -> Option<bool> {
        let lines = plain_lines(&ClaudeInputBox::plain_text(screen));
        let edges = ClaudeBoxEdges::find(&lines)?;
        if let Some(on) = pick_notice(&lines, edges).and_then(|pick| pick.ultracode) {
            return Some(on);
        }
        let hint = effort_hint(&lines, edges);
        if hint.is_some_and(|hint| hint.split(" · ").any(|part| part == "ultracode")) {
            return Some(true);
        }
        let top = &lines[edges.top];
        match ClaudeBoxEdges::label(top) {
            Some("ultracode") => Some(true),
            _ if hint.is_some() => Some(false),
            None if AgentScreenText::is_rule_line(top) => {
                let drawn = screen_lines(screen).get(edges.top).copied();
                let coloured = drawn.and_then(|edge| first_mark(edge, &[]));
                let own = matches!(coloured, Some((_, Hue::Red | Hue::Green | Hue::Other)));
                (!own).then_some(false)
            }
            _ => None,
        }
    }

    // ---- Background work ----

    /// None when the screen has no input box (a menu or a dialog is up).
    ///
    /// ```text
    ///   ⏵⏵ bypass permissions on · 9 background tasks · ↓ to manage
    ///
    ///   ● main
    ///   ◯ general-purpose      Check the docs         6s · ↓ 31.2k tokens
    ///   ↓ 5 more
    ///   ◯ audit-release-notes  ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▱▱▱  8/9 · 49m06s · ↓ 2.2m tokens
    /// ```
    ///
    /// Work that ended keeps its row for about half a minute. An agent's says
    /// so in words, a workflow's only by the colour of its mark, which shows
    /// with a screen read with `--format ansi`. One whose agent the desk has in
    /// view stays after its end, and doesn't say so: it is left out.
    pub fn background(screen: &str) -> Option<ClaudeScreensBackground> {
        let raw = screen_lines(screen);
        let lines = plain_lines(&ClaudeInputBox::plain_text(screen));
        let under = ClaudeBoxEdges::find(&lines)?.bottom + 1;
        let mut work = ClaudeScreensBackground::NONE;
        let mut tasks = None;
        for line in lines[under..].iter().map(|line| line.trim()) {
            if let Some(count) = footer_commands(line) {
                work.shells = count;
            }
            // A narrow terminal may leave only the number, at the footer's end.
            let bare = || footer_parts(line).last()?.parse().ok();
            tasks = tasks
                .or(footer_count(line, "background task"))
                .or_else(|| bare().filter(|_| work.shells == 0 && line.contains(" · ")));
        }
        let rows = task_rows(&lines, under);
        let ended_in_view = shows_an_agent(&lines)
            && working_line(&lines).is_none()
            && !lines[under..rows]
                .iter()
                .flat_map(|line| footer_parts(line))
                .any(|part| part.starts_with("esc to stop"));
        let mut main = false;
        for (at, line) in lines.iter().enumerate().skip(rows) {
            // The desk may have gone down to a row, which marks it.
            let line = line.trim().trim_start_matches("❯ ");
            if let Some(count) = rows_out_of_sight(line) {
                // The list of commands, which may stand here too, ends alike.
                if main || !work.agents.is_empty() {
                    work.more_agents += count;
                }
                continue;
            }
            let Some((name, row)) = task_row(line) else {
                continue;
            };
            if !main && is_main_row(name, row) {
                main = true;
                work.more_agents += rows_out_of_sight(row).unwrap_or(0);
                continue;
            }
            if let Some(mut workflow) = workflow_row(name, row) {
                workflow.state = workflow_state(raw.get(at).copied().unwrap_or(""));
                work.workflows.push(workflow);
                continue;
            }
            if ended_in_view && !line.starts_with(['◯', '○']) {
                continue;
            }
            let (activity, stats) = agent_row(row);
            work.agents.push(ClaudeScreensBackgroundAgent {
                name: name.to_string(),
                activity: activity.to_string(),
                stats: stats.to_string(),
            });
        }
        if let Some(tasks) = tasks {
            // Work of more than one kind is counted together, and only while
            // a command is among it; those have no row of their own.
            let rest = tasks - work.count();
            // One marked as failed may have ended, and so may one whose bar is
            // full on a terminal without colours.
            let over = |it: &&ClaudeScreensBackgroundWorkflow| match it.state {
                ClaudeScreensWorkflowState::Failed => true,
                ClaudeScreensWorkflowState::Running => it.percent == 100,
                ClaudeScreensWorkflowState::Completed => false,
            };
            let ended = work.workflows.iter().filter(over).count() as i32;
            work.shells = rest.max(1);
            work.more_shells = (rest + ended - work.shells).max(0);
        }
        Some(work)
    }

    /// Whether Claude Code is at its prompt while agents or workflows it
    /// started go on in the background: their rows show under its box, and
    /// nothing says that a turn runs. Or the last thing it said is `✻ Waiting
    /// for 1 dynamic workflow to finish`: a low window has no room for the
    /// rows, and then only this tells of them. It says so once, and not again
    /// after a command in the background ended, a turn that was stopped, or a
    /// note (`∷ Workflow "…" saved its finished agents' results`). The words
    /// stay when the work is stopped at the desk.
    pub fn waits_for_background(screen: &str) -> bool {
        let lines = plain_lines(screen);
        if Self::at_prompt(screen) && lists_running_work(&lines) {
            return true;
        }
        // Past the notices at the right, over the box.
        let last = box_or_panel(&lines).and_then(|top| {
            let over = &lines[..top];
            over.iter()
                .rposition(|line| !is_blank(line) && !is_notice(line))
        });
        let Some(last) = last else {
            return false;
        };
        let said = lines[..=last]
            .split(|line| is_blank(line))
            // The slash commands run since, each with what it printed.
            .rfind(|block| block.first().is_some_and(|line| !line.starts_with("❯ /")));
        // A turn's working line may start alike: `✻ Waiting for API response ·
        // will retry in 4m 15s`, `✢ Waiting for the beans to sprout…`.
        said.is_some_and(|block| {
            let words = block[0].trim_start_matches(Self::SPINNER_MARKS);
            let said = block.join(" ");
            words.len() < block[0].len()
                && words.starts_with(" Waiting for ")
                && self::words(&said).join(" ").contains(" to finish")
                && !said.contains('…')
        })
    }

    /// Whether Claude Code's box has the keys and nothing says that a turn
    /// runs: no working line over the box, and no `esc to interrupt` in the
    /// footer (`esc to inter…` on a narrow terminal). A turn may still run
    /// where `hides_turn`.
    pub fn at_prompt(screen: &str) -> bool {
        let lines = plain_lines(screen);
        ClaudeBoxEdges::find(&lines).is_some_and(|edges| {
            working_line(&lines).is_none()
                && !lines[edges.bottom + 1..]
                    .iter()
                    .any(|line| line.contains("esc to inter"))
        })
    }

    /// Whether the signs of a turn may be out of sight, so that a screen
    /// without them says nothing. The desk types a command or a mention: the
    /// list of what may go there covers the working line, and the footer says
    /// less. It has scrolled the conversation up. Or it looks at one of the
    /// session's agents, whose own signs these are then.
    pub fn hides_turn(screen: &str) -> bool {
        let lines = plain_lines(screen);
        let Some(edges) = ClaudeBoxEdges::find(&lines) else {
            return false;
        };
        let typed = lines[edges.top + 1..edges.bottom].join(" ");
        let typed = typed
            .trim_start_matches(ClaudeBoxEdges::PROMPT_MARKS)
            .trim();
        let over = &lines[edges.top.saturating_sub(3)..edges.top];
        typed.starts_with('/')
            || typed.contains('@')
            || over
                .iter()
                .any(|line| line.contains("Jump to bottom") || line.contains(" new message"))
            || shows_an_agent(&lines)
    }

    /// What the footer of the detailed transcript (Ctrl+O) says of the session
    /// under it: `working · Showing detailed transcript`, `dialog waiting ·
    /// Showing detailed transcript`, or neither at rest, also while agents run
    /// on. Herdr keeps to its last word meanwhile. None while it isn't open.
    pub fn under_transcript(screen: &str) -> Option<HerdrAgentStatus> {
        let panel = FrontPanel::on(screen)?;
        let (before, _) = panel.keys.split_at(names_transcript(&panel.keys)?);
        Some(match before.trim_end_matches([' ', '·']) {
            "" => HerdrAgentStatus::Idle,
            "dialog waiting" => HerdrAgentStatus::Blocked,
            _ => HerdrAgentStatus::Working,
        })
    }

    // ---- Working line ----

    /// None when the screen shows no working line (or no input box), or one
    /// of the session's agents, whose working line it is then. A side
    /// question's panel takes the box's place, and the working line stays
    /// over it while the turn goes on.
    pub fn activity(screen: &str) -> Option<ClaudeScreensActivity> {
        let lines = plain_lines(screen);
        let found = working_line(&lines).filter(|_| !shows_an_agent(&lines))?;
        let index = found.index;
        let (verb, after) = lines[index].trim().split_at(found.verb);
        let mut elapsed: Option<i32> = None;
        let mut details: Vec<String> = Vec::new();
        let after = after.trim();
        match after.rfind(')') {
            Some(close) if after.starts_with('(') && close > 0 => {
                for part in after[1..close]
                    .split(" · ")
                    .map(str::trim)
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
            .map(|line| line.trim())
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
    /// plain reading finds under the nearest call
    /// (`ClaudeScreensActivity::progress`).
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
                    .any(|line| line.trim().starts_with('⎿') && line.contains("Queued"));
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

    /// What Claude Code shows around its input box besides the box: the
    /// notices over it on the right ("Update available · …", the effort), the
    /// label in its top edge (`ultracode`, the session's name), and everything
    /// under it (a status line, the footer, the agents in the background).
    /// None when the box is not on screen, and none of it where there is nothing
    /// under the box, as in a low window.
    pub fn status_lines(screen: &str) -> Option<Vec<String>> {
        let lines = plain_lines(screen);
        let edges = ClaudeBoxEdges::find(&lines)?;
        let mut over = Vec::new();
        for line in lines[..edges.top].iter().rev() {
            if !is_notice(line) {
                break;
            }
            over.insert(0, line.trim().to_string());
        }
        let label = ClaudeBoxEdges::label(&lines[edges.top]);
        over.extend(label.map(str::to_string));
        let under: Vec<String> = lines[edges.bottom + 1..]
            .iter()
            .map(|line| line.trim_end_matches(' '))
            .filter(|line| !line.trim().is_empty())
            .map(str::to_string)
            .collect();
        if under.is_empty() {
            return Some(Vec::new());
        }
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
            let value = word[..word.len() - 1].parse::<i32>().ok()?;
            total = total.saturating_add(value.saturating_mul(scale));
        }
        Some(total)
    }

    // ---- Model picker ----

    pub fn model_picker(screen: &str) -> Option<ClaudeScreensModelPicker> {
        let panel = FrontPanel::on(screen).filter(FrontPanel::is_model_picker)?;
        let mut rows = Vec::new();
        let mut cursor = None;
        let mut effort = None;
        let mut is_cut = panel.goes_on;
        for line in &panel.lines {
            if let Some(marker) = line.find(" effort")
                && line.contains("←/→")
            {
                let word = words(&line[..marker])
                    .last()
                    .map(|word| word.to_lowercase())
                    .unwrap_or_default();
                if AgentStartOptions::EFFORTS.contains(&word.as_str()) {
                    effort = Some(word);
                }
            }
            let Some(choice) = numbered_choice(line) else {
                is_cut |= rows_out_of_sight(line).is_some();
                continue;
            };
            // A name that wraps on a narrow terminal leaves a gap before the ✔.
            let is_current = choice.text.contains('✔');
            let mut label = choice.text.as_str();
            if let Some(gap) = label.find("  ") {
                label = &label[..gap];
            }
            let label = label.replace('✔', "").trim().to_string();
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
            offers_session_only: panel.goes_on || offers_session_only(&panel.lines),
            effort,
            is_cut,
        })
    }

    // ---- Effort slider ----

    /// The slider `/effort` opens, or None. A terminal under some 45 columns
    /// has no room for the levels in a row, and shows only the chosen one:
    ///
    /// ```text
    ///   Effort
    ///
    ///                 ‹ high ›
    ///   Ultracode: dynamic workflows on eve…
    ///
    ///              Ultracode  on
    ///              tab to toggle
    /// ```
    pub fn effort_slider(screen: &str) -> Option<ClaudeScreensEffortSlider> {
        let panel = FrontPanel::on(screen).filter(FrontPanel::is_effort_picker)?;
        let lines = &panel.lines;
        let (at, levels, selected) = match lines.iter().rposition(|line| is_effort_labels(line)) {
            Some(at) => {
                let (levels, selected) = effort_track(lines, at);
                (at, levels, selected)
            }
            None => {
                let (at, level) =
                    (0..lines.len()).find_map(|at| Some((at, single_effort(&lines[at])?)))?;
                let levels = AgentStartOptions::EFFORTS.iter();
                let levels = levels.map(|level| level.to_string()).collect();
                (at, levels, Some(level))
            }
        };
        Some(ClaudeScreensEffortSlider {
            levels,
            selected,
            offers_session_only: panel.goes_on || offers_session_only(&lines[at..]),
            ultracode: lines.iter().find_map(|line| ultracode_row(line)),
        })
    }

    /// Whether the switch for Ultracode in the picker `/effort` opens is on. It
    /// stands beside the levels, or under them, where a low window may have
    /// room for only one of the two. None with no switch in sight.
    pub(crate) fn ultracode_switch(screen: &str) -> Option<bool> {
        let panel = FrontPanel::on(screen).filter(FrontPanel::is_effort_picker)?;
        panel.lines.iter().find_map(|line| ultracode_row(line))
    }

    /// The part of a panel that a low window shows, if the panel goes on below
    /// it.
    pub(crate) fn part_shown(screen: &str) -> Option<String> {
        let panel = FrontPanel::on(screen).filter(|panel| panel.goes_on)?;
        Some(panel.lines.join("\n"))
    }

    /// Whether a low window shows only the middle of a panel, which may be
    /// nothing that tells one panel from another (the three lines `/effort`
    /// has to say of `max`).
    pub(crate) fn shows_a_middle(screen: &str) -> bool {
        FrontPanel::on(screen)
            .is_some_and(|panel| panel.is_slash && !panel.has_title && panel.goes_on)
    }

    // ---- Confirmation ----

    /// Whether one of the pickers a switch goes through is up, or the question
    /// Claude Code asks before it switches; as much of them as the terminal has
    /// room for.
    pub fn switch_menu(screen: &str) -> bool {
        FrontPanel::on(screen).is_some_and(|panel| {
            panel.is_model_picker() || panel.is_effort_picker() || panel.asks_to_switch()
        })
    }

    /// The question before a switch, at the bottom of the screen: a line
    /// ending in "?" under the panel's top edge, what it says, then two or
    /// more numbered answers. None too where a low window has no room for them.
    pub fn question(screen: &str) -> Option<ClaudeScreensQuestion> {
        let panel = FrontPanel::on(screen).filter(FrontPanel::asks_to_switch)?;
        let title = panel.title();
        let mut message: Vec<&str> = Vec::new();
        let mut choices = Vec::new();
        for line in panel.lines[1..].iter().map(|line| line.trim()) {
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
        let text = BLANK_RUNS.replace_all(&joined, "\n\n").trim().to_string();
        Some(ClaudeScreensQuestion {
            title: title.to_string(),
            message: text,
            choices,
        })
    }

    /// The title of what Claude Code asks on `/exit` while something would end
    /// with it.
    pub(crate) const EXIT_QUESTION: &str = "Background work is running";

    /// Whether it asks that.
    pub(crate) fn asks_before_exit(screen: &str) -> bool {
        FrontPanel::on(screen)
            .is_some_and(|panel| panel.has_title && panel.title() == Self::EXIT_QUESTION)
    }

    // ---- A question at its start ----

    /// What Claude Code asks before its box first shows, where Herdr reads it
    /// as idle: "Make auto mode your default permission mode?" (2.1.354),
    /// a list without numbers over `enter to confirm · esc to decline`, or
    /// which of a project's new MCP servers it may use, over `space to select ·
    /// esc to reject all`. A message typed then would answer it and be lost.
    /// None when nothing is asked.
    ///
    /// ```text
    ///   Make auto mode your default permission mode?
    ///
    ///   ❯ Yes, set auto mode as my default permission mode
    ///     No, keep manual mode
    ///
    ///   enter to confirm · esc to decline
    /// ```
    pub fn start_question(screen: &str) -> Option<String> {
        let dialog = AgentScreenText::dialog(screen, 40);
        let shown: Vec<&str> = dialog
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        // A narrow terminal wraps the keys.
        let keys = shown.iter().rposition(|line| {
            let line = line.to_lowercase();
            line.starts_with("enter to confirm") || line.starts_with("space to select")
        })?;
        let asks =
            shown.len() - keys <= 3 && shown[..keys].iter().any(|line| line.starts_with("❯ "));
        asks.then_some(dialog)
    }

    /// What has the keys instead of the input box, as a message typed then
    /// would go into it: Herdr reads most of it as idle, or as working during a
    /// turn. None while the box has them, and on a screen that doesn't say.
    pub fn front(screen: &str) -> Option<ClaudeScreensFront> {
        use ClaudeScreensFront::{Asks, Closes};
        if Self::esc_closes(screen) {
            return Some(Closes);
        }
        let panel = FrontPanel::on(screen)?;
        let esc = panel.esc();
        let answers = esc.is_some_and(|does| !does.starts_with("inter"));
        let asks = !panel.has_title || panel.title().ends_with('?');
        if answers || panel.is_slash && asks {
            return Some(Asks);
        }
        // One whose end is out of sight.
        panel.is_slash.then_some(Closes)
    }

    /// Whether what has the keys names Esc as the key that closes it, or is a
    /// picker, the detailed transcript or the `/btw` panel: then it asks
    /// nothing, whatever the multiplexer reads it as. herdr-core and Rex go by
    /// Claude Code's own word, and it calls itself waiting once its work in the
    /// background reports back while such a panel is open.
    pub fn esc_closes(screen: &str) -> bool {
        in_front(screen).is_some_and(|lines| only_closes(&lines))
    }

    /// The next step out of what the desk left open over the box, where Esc
    /// only closes that (see `front`). None once the box has the keys, and
    /// where something asks.
    pub(crate) fn way_out(screen: &str) -> Option<ClaudeWayBack> {
        if Self::front(screen) != Some(ClaudeScreensFront::Closes) {
            return None;
        }
        let lines = in_front(screen)?;
        // Esc leaves the list of sessions once its own box is empty.
        let drops_draft = ClaudeBoxEdges::is_session_list(&lines)
            && !lines
                .iter()
                .any(|line| line.contains(ClaudeBoxEdges::NEW_SESSION_HINT));
        Some(ClaudeWayBack {
            keys: vec!["esc".to_string(); if drops_draft { 2 } else { 1 }],
            seen: Self::words_in_front(screen)?,
            drops_draft,
        })
    }

    /// The next step back to the session's own box: the way out of what stands
    /// over it, and from one of the session's agents, whose conversation the
    /// desk has in view. Esc is no way back from there: it stops that agent,
    /// and a message typed there goes to it. The rows under the footer list the
    /// session's own conversation (`main`) before the agents; Down leads from
    /// the box to them.
    ///
    /// ```text
    /// ─────────────────────────────────────────────── @seed-check ─
    /// ❯ Message @seed-check…
    /// ──────────────────────────────────────────────────────────────
    ///   ⏵⏵ auto mode on (shift+tab to cycle) · esc to stop · ↓ to manage
    ///
    ///   ◯ main
    ///   ● seed-check  Check the seeds            12s · ↑ 1.0k tokens
    /// ```
    pub fn way_back(screen: &str) -> Option<ClaudeWayBack> {
        if let Some(out) = Self::way_out(screen) {
            return Some(out);
        }
        let lines = plain_lines(screen);
        let under = ClaudeBoxEdges::find(&lines)?.bottom + 1;
        let rows = task_rows(&lines, under);
        let main = (rows..lines.len()).find(|&at| is_other_main_row(&lines[at]))?;
        let chosen = (main..lines.len()).find(|&at| lines[at].starts_with('❯'));
        let (keys, seen) = match chosen {
            // The first Down may only get as far as the count in the footer.
            None => (
                vec!["down".to_string()],
                chosen_under(&lines, under).unwrap_or("◯ main"),
            ),
            Some(at) if at == main => (vec!["enter".to_string()], "❯ ◯ main"),
            Some(at) => {
                let (_, more) = lines[main].split_once("main").unwrap_or_default();
                let hidden = rows_out_of_sight(more).unwrap_or(0) as usize;
                (vec!["up".to_string(); at - main + hidden], "◯ main")
            }
        };
        Some(ClaudeWayBack {
            keys,
            seen: seen.to_string(),
            drops_draft: false,
        })
    }

    /// Whether the desk has one of the session's agents in view, whose box
    /// takes what is typed.
    pub fn shows_agent(screen: &str) -> bool {
        shows_an_agent(&plain_lines(screen))
    }

    /// The way up from the rows under the box, or from the count of the work in
    /// the footer before them, where the desk has gone down to one. The footer
    /// keeps the mode to itself then, and Esc only leaves them, whatever runs.
    /// None while the box has the keys, or something over it.
    pub fn way_up(screen: &str) -> Option<ClaudeWayBack> {
        let lines = plain_lines(screen);
        let under = ClaudeBoxEdges::find(&lines)?.bottom + 1;
        Some(ClaudeWayBack {
            keys: vec!["esc".to_string()],
            seen: chosen_under(&lines, under)?.to_string(),
            drops_draft: false,
        })
    }

    /// The next step to where Esc stops the turn: `way_back`, `way_up`, then
    /// out of what the box itself takes an Esc for. That is the files it lists
    /// for an `@`, the shortcuts under it (`?`), and, with vim's keys, any mode
    /// but NORMAL.
    pub fn way_to_stop(screen: &str) -> Option<ClaudeWayBack> {
        let way = Self::way_back(screen).or_else(|| Self::way_up(screen));
        way.or_else(|| {
            let lines = plain_lines(screen);
            Some(ClaudeWayBack {
                keys: vec!["esc".to_string()],
                seen: taken_from_stop(&lines)?.to_string(),
                drops_draft: false,
            })
        })
    }

    /// Whether Esc on this screen stops the turn, and nothing else: nothing is
    /// left of the way there, and no switch waits for its answer, which Esc
    /// would give.
    pub fn esc_stops(screen: &str) -> bool {
        Self::way_to_stop(screen).is_none()
            && !FrontPanel::on(screen).is_some_and(|panel| panel.asks_to_switch())
    }

    /// The last words of what has the keys instead of the session's own box, a
    /// panel's keys mostly. None while the box has them.
    pub(crate) fn words_in_front(screen: &str) -> Option<String> {
        let lines = in_front(screen)?;
        let says = |line: &&String| line.chars().any(char::is_alphabetic);
        let last = lines.iter().rfind(says)?;
        Some(last.trim().to_string())
    }

    // ---- Side question ----

    /// `/btw why?`: a message that opens the panel instead of a turn.
    pub fn is_side_question(text: &str) -> bool {
        let trimmed = text.trim();
        trimmed == "/btw" || trimmed.starts_with("/btw ") || trimmed.starts_with("/btw\n")
    }

    /// What the first lines of a `/btw` panel say: a side question, or how
    /// many came before it (`(+3 earlier /btw)`).
    pub(crate) fn is_side_head(line: &str) -> bool {
        line == "/btw" || line.starts_with("/btw ") || is_earlier_count(line)
    }

    /// Whether a line is the `/btw` panel's keys.
    pub(crate) fn is_side_footer(line: &str) -> bool {
        let lowered = line.to_lowercase();
        lowered.contains("esc to close") || lowered.contains("forking…")
    }

    pub fn side_question(screen: &str) -> Option<ClaudeScreensSideQuestion> {
        let lines = in_front(screen)?;
        let panel = SidePanel::in_front(&lines)?;
        let columns = panel.columns;
        let mut body: &[String] = &lines[panel.head..];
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
            let trimmed = body[index].trim();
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
        // A narrow terminal wraps the keys.
        for wrapped in 1..=rest.len().min(4) {
            let keys = rest[rest.len() - wrapped..].iter();
            let keys = keys.map(|line| line.trim()).collect::<Vec<_>>().join(" ");
            if Self::is_side_footer(&keys) {
                footer = Some(keys);
                rest.truncate(rest.len() - wrapped);
                break;
            }
        }
        let mut answer_lines: Vec<String> = rest
            .iter()
            .map(|line| without_scroll_mark(line, columns))
            .collect();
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

        // Claude Code adds "· " and a notice after the hints; only hints name
        // keys.
        let hints: Vec<&str> = footer
            .as_deref()
            .map(|footer| {
                footer
                    .split(" · ")
                    .map(str::trim)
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
        // Esc always closes it, whatever the footer shows meanwhile
        // ("Forking…").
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
            question: question[4..].trim().to_string(),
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
        let width = columns - indent - 1;
        let indent = usize::try_from(indent).unwrap_or(0);
        let mut out: Vec<String> = Vec::new();
        let mut previous_width: i32 = 0;
        for raw in lines {
            let spaces = raw.bytes().take_while(|&byte| byte == b' ').count();
            let line = &raw[indent.min(spaces)..];
            let trimmed_end = line.trim_end_matches(' ');
            let next = Self::next_unit_width(trimmed_end);
            if let (Some(last), Some(next)) = (out.last_mut(), next)
                && !is_blank(last)
                && !trimmed_end.is_empty()
                && !starts_own_line(trimmed_end)
                && !last.contains('│')
                && !trimmed_end.starts_with(' ')
                && previous_width + next > width
            {
                // Wide text breaks between characters, with no space to
                // put back.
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
            out.push(trimmed_end.to_string());
            previous_width = Self::display_width(trimmed_end);
        }
        out.join("\n")
    }

    /// The columns that the start of `line` would have taken on the line before
    /// it: its first word after a space, or its first character where that is a
    /// wide one, which may break anywhere.
    pub(crate) fn next_unit_width(line: &str) -> Option<i32> {
        let unit = first_unit(line)?;
        let width = Self::display_width(unit);
        let wide = width > 1 && unit.chars().count() == 1;
        Some(width + i32::from(!wide))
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
/// (`◯ general-purpose  Run sleep 120      6s · ↓ 31.2k tokens`) and per
/// workflow.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensBackground {
    /// Shell commands, a monitor's among them.
    pub shells: i32,
    /// How many more of those there are if the workflows that may have ended
    /// have: the footer then no longer counts them, and their rows stay for a
    /// moment. The log settles it.
    pub more_shells: i32,
    /// The agents, those that failed or were stopped a moment ago with them.
    pub agents: Vec<ClaudeScreensBackgroundAgent>,
    /// Agents the list keeps out of sight: `↓ 7 more`.
    pub more_agents: i32,
    /// The workflows, those that ended a moment ago with them.
    pub workflows: Vec<ClaudeScreensBackgroundWorkflow>,
}

impl ClaudeScreensBackground {
    pub const NONE: ClaudeScreensBackground = ClaudeScreensBackground {
        shells: 0,
        more_shells: 0,
        agents: Vec::new(),
        more_agents: 0,
        workflows: Vec::new(),
    };

    /// How many are under way. A workflow marked as failed counts: it may go
    /// on, and its row is gone soon after it ends.
    pub fn count(&self) -> i32 {
        let agents = self.agents.iter().filter(|it| !it.has_ended());
        let workflows = self.workflows.iter();
        let workflows = workflows.filter(|it| it.state != ClaudeScreensWorkflowState::Completed);
        self.shells + agents.count() as i32 + self.more_agents + workflows.count() as i32
    }

    /// Whether the screen lists nothing at all, not even work that ended a
    /// moment ago.
    pub fn is_empty(&self) -> bool {
        self.count() == 0 && self.agents.is_empty() && self.workflows.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensBackgroundAgent {
    /// The agent's type, as Claude Code names it (`general-purpose`).
    pub name: String,
    /// What it is doing, in its own words; may be empty.
    pub activity: String,
    /// How long it has run and at what cost, as much as the terminal has room
    /// for: `33m 25s · ↓ 31.2k tokens`, `stopped · 4s`, or nothing.
    pub stats: String,
}

impl ClaudeScreensBackgroundAgent {
    /// It failed or was stopped, which its row says in place of a time. One
    /// that finished has no row any more.
    pub fn has_ended(&self) -> bool {
        self.stats.starts_with(|c: char| c.is_ascii_lowercase())
    }
}

/// A workflow: many agents run by one script, which Claude Code lists as one
/// row with how far it has got
/// (`◯ audit-release-notes  ▰▰▰▰▱  8/9 · 49m06s · ↓ 2.2m tokens`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensBackgroundWorkflow {
    pub name: String,
    pub state: ClaudeScreensWorkflowState,
    /// How far its bar goes, 0 to 100: the agents that are done, of those the
    /// script has lined up so far.
    pub percent: i32,
    /// What its row says after the bar, as much as the terminal has room for:
    /// `8/9 · 49m06s · ↓ 2.2m tokens`, `49m06s · ↓ 2.2m`, or nothing.
    pub stats: String,
}

/// How a workflow stands, by the colour of its row's mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClaudeScreensWorkflowState {
    Running,
    Completed,
    /// It failed or was stopped, or an agent of it failed and it goes on:
    /// Claude Code marks all three alike.
    Failed,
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
    /// The required fields; the rest take their usual values (empty or off).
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
    /// (0 unless a client asks for another).
    pub fn line(&self, seconds: i32) -> String {
        match self.parenthetical(seconds) {
            Some(parenthetical) => format!("{} {parenthetical}", self.verb),
            None => self.verb.clone(),
        }
    }

    /// `(25m 9s · ↓ 105.6k tokens)`, `seconds` later than it was read
    /// (0 unless a client asks for another).
    pub fn parenthetical(&self, seconds: i32) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(elapsed) = self.elapsed {
            let shown = elapsed.saturating_add(seconds.max(0));
            parts.push(if self.codex {
                CodexScreens::elapsed(shown)
            } else {
                SessionTranscriptScanner::duration(f64::from(shown) * 1000.0)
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
    /// A low window may keep some of the rows out of sight, over these
    /// (`↑ 2 more`) or under them.
    pub is_cut: bool,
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

    /// The number of the row the cursor is on.
    pub fn chosen(&self) -> Option<i32> {
        let row = self.rows.get(usize::try_from(self.cursor?).ok()?);
        row.map(|row| row.number)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensModelPickerRow {
    pub number: i32,
    /// The name column ("Opus 5.5", "Default (recommended)").
    pub label: String,
    pub is_current: bool,
}

/// The `/effort` slider: the levels in a row, with `▲` above the chosen one,
/// and the switch for Ultracode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeScreensEffortSlider {
    pub levels: Vec<String>,
    /// Index into `levels`; None while the effort is automatic (no `▲`).
    pub selected: Option<i32>,
    pub offers_session_only: bool,
    /// Whether Ultracode is on; None where Claude Code has no switch for it (a
    /// model that can't, such as Haiku 4.5, workflows turned off, an older
    /// version).
    pub ultracode: Option<bool>,
}

impl ClaudeScreensEffortSlider {
    /// The chosen level's name.
    pub fn level(&self) -> Option<&str> {
        let at = usize::try_from(self.selected?).ok()?;
        self.levels.get(at).map(String::as_str)
    }
}

/// A step back to the session's own box (see `ClaudeScreens::way_back`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeWayBack {
    pub keys: Vec<String>,
    /// Words of the screen that the keys are for.
    pub seen: String,
    /// It throws away what somebody typed at the desk, but did not send.
    pub drops_draft: bool,
}

impl ClaudeWayBack {
    /// How long Claude Code may take to draw what a step's keys do.
    pub const REDRAW: Duration = Duration::from_millis(1200);

    /// How long a step waits for that before it is given up.
    pub const GIVES_UP: Duration = Duration::from_secs(6);

    /// Whether the keys may go once more for a step that the screen still asks
    /// for after `REDRAW`: `before` is the screen they went to, `after` the one
    /// now. A busy Claude Code may not have read an Esc yet. It would then read
    /// two, and the second stops the turn. So another goes only where the panel
    /// says something new, as one does that goes back to a panel like it.
    pub fn goes_again(&self, before: &str, after: &str) -> bool {
        !self.keys.iter().any(|key| key == "esc") || panel_letters(before) != panel_letters(after)
    }
}

/// What has the keys on Claude Code's screen instead of its input box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClaudeScreensFront {
    /// A panel a slash command opened (`/workflows`, `/config`), a picker, the
    /// detailed transcript or the list of all sessions: Esc closes it, or goes
    /// back a step in it, and answers nothing.
    Closes,
    /// Something Claude Code waits for an answer to, which Esc would give.
    Asks,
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
/// Checked against Claude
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
    /// Where its verb ends, in the line without the spaces around it.
    verb: usize,
}

/// What Claude Code's working line says, without a verb, while it sends a
/// request again or gets no answer: `✻ 500 … · retrying in 8s · attempt 5/10`,
/// `✻ Waiting for API response · will retry in 4m 15s · check your network`.
const STALLED: [&str; 3] = [" · retrying", " · will retry in ", " · next try in "];

/// What the detailed transcript's footer says of itself, in lower case.
const TRANSCRIPT: &str = "showing detailed transcript";

fn working_line(lines: &[String]) -> Option<WorkingLine> {
    let top = box_or_panel(lines)?;
    // Close over the box; the answer's own lines are further up. Or over a
    // long list drawn under it, as the first line at the left edge.
    let mut listed = true;
    for index in (0..top).rev() {
        let indented = is_blank(&lines[index]) || lines[index].starts_with(' ');
        if index + 8 < top {
            if !listed {
                break;
            }
            if indented {
                continue;
            }
        }
        listed &= indented;
        // At the left edge: what an answer, a tool's output or a menu has
        // there is set further in.
        if lines[index].starts_with(ClaudeScreens::SPINNER_MARKS) {
            let line = lines[index].trim();
            let verb = if STALLED.iter().any(|words| line.contains(words)) {
                line.len()
            } else {
                // Without a verb it says how the last turn ended: `✻ Baked for
                // 8s`. One further up is what is left of an earlier turn.
                line.find('…')? + '…'.len_utf8()
            };
            return Some(WorkingLine { index, top, verb });
        }
    }
    None
}

/// Whether the rows under the box list agents or workflows, with the main
/// conversation in view: while the desk looks at an agent's, the screen tells
/// of that one alone.
fn lists_running_work(lines: &[String]) -> bool {
    let work = ClaudeScreens::background(&lines.join("\n"));
    !shows_an_agent(lines)
        && work.is_some_and(|work| {
            work.more_agents > 0 || !work.agents.is_empty() || !work.workflows.is_empty()
        })
}

/// Whether the desk has the conversation of one of the session's agents in
/// view (Enter on its row under the box) instead of the session's own. A low
/// window has no room for the rows; there the hint in its empty box tells.
fn shows_an_agent(lines: &[String]) -> bool {
    let Some(edges) = ClaudeBoxEdges::find(lines) else {
        return false;
    };
    let rows = &lines[task_rows(lines, edges.bottom + 1)..];
    let hint = |line: &String| ClaudeInputBox::is_agent_hint(line.trim_start_matches(['❯', ' ']));
    rows.iter().any(|line| is_other_main_row(line)) || hint(&lines[edges.top + 1])
}

/// `◯ main`: the row of the session's own conversation while another one is in
/// view; `● main` while it is itself.
fn is_other_main_row(line: &str) -> bool {
    let line = line.trim().trim_start_matches("❯ ");
    let row = task_row(line).filter(|_| line.starts_with(['◯', '○']));
    row.is_some_and(|(name, row)| is_main_row(name, row))
}

/// A step under way, from the block of lines the screen draws it in.
fn block_step(block: &[String], columns: i32) -> Option<ClaudeScreensStep> {
    let first_under = block
        .iter()
        .position(|line| line.trim().starts_with('⎿'))
        .unwrap_or(block.len());
    let title_lines: Vec<(&str, i32)> = block[..first_under]
        .iter()
        .enumerate()
        .map(|(n, line)| {
            // The dot and its space, or the two columns a later line is in.
            let cut = if n == 0 {
                text::utf16_len(line).min(2)
            } else {
                line.bytes().take_while(|&byte| byte == b' ').count().min(2)
            };
            (&line[text::utf16_to_byte(line, cut)..], cut as i32)
        })
        .collect();
    let title = rejoined(&title_lines, columns).join(" ").trim().to_string();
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
            Some(rest) => format!("⎿ {}", rest.trim()),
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
    matches!(first_mark(raw, &[]), Some(('●' | '⏺' | ' ', Hue::Grey)))
}

/// How a workflow's raw row says it stands: its mark is grey while it runs,
/// green when it is done (blue in the themes for colour blindness), and red
/// when something in it failed. On the row the desk is on (`❯`) the mark of
/// one that runs has the colour of that, a blue.
fn workflow_state(raw: &str) -> ClaudeScreensWorkflowState {
    let mark = first_mark(raw, &[' ', '❯']);
    let chosen = matches!(first_mark(raw, &[' ']), Some(('❯', _)));
    match mark {
        Some((_, Hue::Red)) => ClaudeScreensWorkflowState::Failed,
        Some((_, Hue::Green)) => ClaudeScreensWorkflowState::Completed,
        Some((_, Hue::Other)) if !chosen => ClaudeScreensWorkflowState::Completed,
        _ => ClaudeScreensWorkflowState::Running,
    }
}

/// The colour a character is drawn in, as far as it tells what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hue {
    /// The text's own white or black.
    Plain,
    Grey,
    Red,
    Green,
    Other,
}

impl Hue {
    /// By one of the terminal's own eight colours.
    fn named(colour: i32) -> Hue {
        match colour {
            1 => Hue::Red,
            2 => Hue::Green,
            3..=6 => Hue::Other,
            _ => Hue::Plain,
        }
    }

    fn mixed(r: i32, g: i32, b: i32) -> Hue {
        if r == g && g == b {
            // Neither the text's own white or black.
            if (40..=215).contains(&r) {
                Hue::Grey
            } else {
                Hue::Plain
            }
        } else if r > g.max(b) + 40 {
            Hue::Red
        } else if g > r.max(b) + 40 {
            Hue::Green
        } else {
            Hue::Other
        }
    }

    /// By a colour of the 256: the terminal's own, a cube, then greys.
    fn indexed(n: i32) -> Hue {
        match n {
            8 => Hue::Grey,
            0..=15 => Hue::named(n % 8),
            16..=231 => {
                let level = |part: i32| part % 6 * 51;
                let n = n - 16;
                match Hue::mixed(level(n / 36), level(n / 6), level(n)) {
                    Hue::Grey => Hue::Plain,
                    hue => hue,
                }
            }
            236..=251 => Hue::Grey,
            _ => Hue::Plain,
        }
    }
}

/// The first character of a raw screen line that is none of `skipped`, and
/// its colour.
fn first_mark(raw: &str, skipped: &[char]) -> Option<(char, Hue)> {
    let mut hue = Hue::Plain;
    let mut rest = raw;
    loop {
        let mark = rest.chars().next()?;
        rest = &rest[mark.len_utf8()..];
        if mark != '\u{1B}' {
            if skipped.contains(&mark) {
                continue;
            }
            return Some((mark, hue));
        }
        rest = rest.strip_prefix('[')?;
        let end = rest.find(|c: char| ('\u{40}'..='\u{7E}').contains(&c))?;
        let (codes, last) = rest.split_at(end);
        rest = &last[1..];
        if !last.starts_with('m') {
            continue;
        }
        let codes: Vec<i32> = codes
            .split(';')
            .map(|code| code.parse::<i32>().unwrap_or(0))
            .collect();
        let mut codes = &codes[..];
        while let [code, after @ ..] = codes {
            codes = after;
            match *code {
                0 | 39 | 22 => hue = Hue::Plain,
                // Dim, or bright black.
                2 | 90 => hue = Hue::Grey,
                30..=37 => hue = Hue::named(code - 30),
                91..=97 => hue = Hue::named(code - 90),
                38 => match *after {
                    [2, r, g, b, ref after @ ..] => {
                        hue = Hue::mixed(r, g, b);
                        codes = after;
                    }
                    [5, n, ref after @ ..] => {
                        hue = Hue::indexed(n);
                        codes = after;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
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
    while at > 0 && lines[at - 1].trim().is_empty() {
        at -= 1;
    }
    while at > 0 && found.len() < 40 {
        let line = &lines[at - 1];
        let trimmed = line.trim();
        if matches!(trimmed.chars().next(), Some('●' | '⏺')) {
            // The call itself shows in the conversation; only what is under
            // it is new.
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

/// The commands the footer counts: `· 2 shells ·`, `1 active shell`,
/// `2 shells, 1 monitor`.
fn footer_commands(line: &str) -> Option<i32> {
    footer_parts(line).find_map(|part| {
        let mut kinds = part.split(", ");
        let first = kinds.next()?;
        let first = counted_noun(first, "shell").or_else(|| counted_noun(first, "monitor"))?;
        // A narrow terminal may leave only the number.
        let rest = kinds.filter_map(|kind| kind.split(' ').next()?.parse::<i32>().ok());
        Some(first + rest.sum::<i32>())
    })
}

/// `3 background tasks` in the footer: the number before a `noun`.
fn footer_count(line: &str, noun: &str) -> Option<i32> {
    footer_parts(line).find_map(|part| counted_noun(part, noun))
}

/// What the footer says, one thing at a time: set off by `·`, or by a gap from
/// what stands at its right end (the effort, a pick just made), where Claude
/// Code draws without the terminal's alternate screen.
fn footer_parts(line: &str) -> impl Iterator<Item = &str> {
    line.split("  ")
        .flat_map(|side| side.split('·'))
        .map(str::trim)
}

/// `2 shells` → 2 for "shell". A narrow terminal may cut the noun
/// (`14 background`).
fn counted_noun(said: &str, noun: &str) -> Option<i32> {
    let (number, said) = said.split_once(' ')?;
    let number = number.parse::<i32>().ok()?;
    let said = said.trim_start().trim_end_matches('…').trim_end();
    let said = said.strip_prefix("active ").unwrap_or(said);
    let cut = said.len() >= 2 && noun.starts_with(said);
    (cut || said.strip_suffix('s') == Some(noun)).then_some(number)
}

/// Where the footer of the detailed transcript, in lower case, names it. A
/// narrow terminal cuts that: `dialog waiting · showing detailed transcr…`.
fn names_transcript(keys: &str) -> Option<usize> {
    let cut = || {
        keys.match_indices('…').find_map(|(end, _)| {
            let start = keys[..end].rfind("showing")?;
            TRANSCRIPT.starts_with(&keys[start..end]).then_some(start)
        })
    };
    keys.find(TRANSCRIPT).or_else(cut)
}

/// Where the list of the work starts: after the blank line under the footer.
/// What a person's own status line draws comes before it, and so does the
/// effort (`◐ medium · /effort`) where it has a line to itself.
fn task_rows(lines: &[String], under: usize) -> usize {
    (under..lines.len())
        .find(|&at| is_blank(&lines[at]))
        .unwrap_or(lines.len())
}

/// What the desk has gone down to under the box, in words that stay: a row up
/// to its name (`❯ ◯ seed-check`), or what the footer says of the count of the
/// work once that is chosen (`· 2 shells · enter to view tasks`).
fn chosen_under(lines: &[String], under: usize) -> Option<&str> {
    let rows = task_rows(lines, under);
    if let Some(row) = lines[rows..].iter().find(|line| line.starts_with('❯')) {
        let (name, _) = task_row(row.trim_start_matches("❯ "))?;
        return row.find(name).map(|at| &row[..at + name.len()]);
    }
    let hint = "enter to view";
    lines[under..rows]
        .iter()
        .flat_map(|line| footer_parts(line))
        .find(|part| match part.strip_suffix('…') {
            // Cut on a narrow terminal, but not so far that it may be Esc's.
            Some(cut) => cut.len() > 1 && hint.starts_with(&cut[..cut.len().min(hint.len())]),
            None => part.starts_with(hint),
        })
}

/// What the session's own box takes an Esc for before the turn does, in words
/// that stay (see `ClaudeScreens::way_to_stop`).
fn taken_from_stop(lines: &[String]) -> Option<&str> {
    let edges = ClaudeBoxEdges::find(lines)?;
    let under = lines.get(edges.bottom + 1).map(|line| line.trim());
    // `-- INSERT -- ⏵⏵ auto mode on`: the footer names no other key for it.
    let vim = under.filter(|line| line.starts_with("-- "));
    let vim = vim.and_then(|line| Some(&line[..3 + line[3..].find(" --")? + 3]));
    let help = under.and_then(|line| line.starts_with(SHORTCUTS).then_some(SHORTCUTS));
    // Over the box, or under it in the classic renderer.
    let mentions = lines[edges.top..edges.bottom]
        .iter()
        .any(|line| line.contains('@'));
    let beside = [edges.top.checked_sub(1), Some(edges.bottom + 1)];
    let listed = beside.into_iter().flatten().find_map(|at| {
        let row = lines.get(at)?.strip_prefix("    ")?;
        row.starts_with(LISTED_MARKS).then(|| row.trim())
    });
    vim.or(help).or(listed.filter(|_| mentions))
}

/// The first of the shortcuts `?` shows in the footer's place.
const SHORTCUTS: &str = "! for shell mode";

/// What the rows listed for an `@` start with: files, resources, agents.
const LISTED_MARKS: [char; 3] = ['+', '◇', '*'];

/// The words of what stands in the box's place, without what changes by itself:
/// times, counts and spinners.
fn panel_letters(screen: &str) -> Option<String> {
    let lines = in_front(screen)?;
    let from = box_or_panel(&lines).unwrap_or(0);
    let letters = lines[from..].iter().flat_map(|line| line.chars());
    Some(letters.filter(|it| it.is_alphabetic()).collect())
}

/// `↓ 7 more`: how many rows the list keeps out of sight there.
fn rows_out_of_sight(line: &str) -> Option<i32> {
    match words(line)[..] {
        ["↓" | "↑", count, "more"] => count.parse().ok(),
        _ => None,
    }
}

/// A row of the list under the footer, by the name after its mark and what
/// comes after that. The name is set off by two spaces or more; on a narrow
/// terminal with no room for more than an agent's stats, by one.
fn task_row(line: &str) -> Option<(&str, &str)> {
    let row = line.strip_prefix(ClaudeScreens::AGENT_MARKS)?;
    let row = row.strip_prefix(' ')?.trim();
    let (name, row) = row.split_once("  ").unwrap_or_else(|| agent_row(row));
    (!name.is_empty()).then_some((name, row.trim_start()))
}

/// Whether a row, the first of its name, is the main conversation's: `● main`,
/// at the most with a count behind it (`↓ 7 more`). A workflow may be called
/// that too, and has a bar.
fn is_main_row(name: &str, row: &str) -> bool {
    name == "main" && (row.is_empty() || rows_out_of_sight(row).is_some())
}

/// What an agent does, and how long it has at what cost. The two stand at the
/// row's ends, and on a narrow terminal a single space keeps them apart:
/// `Review the notes for… 15s · ↑ 1.0k tokens`.
fn agent_row(row: &str) -> (&str, &str) {
    let starts = row.match_indices(' ').map(|(at, _)| at + 1);
    let stats = std::iter::once(0)
        .chain(starts)
        .find(|&at| AGENT_STATS.is_match(&row[at..]));
    let (activity, stats) = row.split_at(stats.unwrap_or(row.len()));
    let activity = activity.trim_end();
    (if activity == "…" { "" } else { activity }, stats)
}

/// `15s · ↑ 1.0k tokens`, `33m 25s`, `stopped · 4s · ↑ 1.0k tokens`.
static AGENT_STATS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[a-z]+ · )?[0-9]+[dhms](?: ?[0-9]+[hms])*(?: · .*)?$")
        .expect("AGENT_STATS is a valid pattern")
});

/// A workflow's row: a bar, then as much of `8/9 · 49m06s · ↓ 2.2m tokens` as
/// the terminal has room for. `None` for another kind of row.
fn workflow_row(name: &str, row: &str) -> Option<ClaudeScreensBackgroundWorkflow> {
    let is_done = |cell: char| ClaudeScreens::BAR_DONE.contains(&cell);
    let after =
        row.trim_start_matches(|cell| is_done(cell) || ClaudeScreens::BAR_TO_COME.contains(&cell));
    let bar = &row[..row.len() - after.len()];
    if bar.is_empty() {
        return None;
    }
    let stats = after.trim();
    let counted = stats.split(" · ").next().and_then(|count| {
        let (done, total) = count.split_once('/')?;
        Some((done.parse::<i64>().ok()?, total.parse::<i64>().ok()?))
    });
    let (done, total) = counted.unwrap_or_else(|| {
        let filled = bar.chars().filter(|&cell| is_done(cell)).count();
        (filled as i64, bar.chars().count() as i64)
    });
    Some(ClaudeScreensBackgroundWorkflow {
        name: name.to_string(),
        state: ClaudeScreensWorkflowState::Running,
        percent: (done * 100 / total.max(1)).clamp(0, 100) as i32,
        stats: stats.to_string(),
    })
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

/// The levels in the row `at`, and which of them the mark over it is on.
fn effort_track(lines: &[String], at: usize) -> (Vec<String>, Option<i32>) {
    // Each level and the column it starts at, in UTF-16 units.
    let labels: Vec<u16> = lines[at].encode_utf16().collect();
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
    let mark = at.checked_sub(1).and_then(|above| {
        let line = &lines[above];
        line.find('▲').map(|at| text::byte_to_utf16(line, at))
    });
    // The level whose middle is nearest the mark.
    let selected = mark.and_then(|mark| {
        levels
            .iter()
            .enumerate()
            .map(|(index, (name, start))| {
                let middle = *start as f64 + (text::utf16_len(name) as f64 - 1.0) / 2.0;
                (index, (middle - mark as f64).abs())
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index as i32)
    });
    (levels.into_iter().map(|(name, _)| name).collect(), selected)
}

/// `‹ high ›`, the chosen level alone: its place among all of them. The
/// first and the last have one arrow (`low ›`, `‹ max`).
fn single_effort(line: &str) -> Option<i32> {
    let line = line.trim();
    let level = line.trim_start_matches('‹').trim_end_matches('›');
    if level.len() == line.len() {
        return None;
    }
    let level = level.trim();
    let at = AgentStartOptions::EFFORTS.iter();
    at.copied()
        .position(|known| known == level)
        .map(|at| at as i32)
}

/// `Ultracode  off`, at the end of its line: whether the switch is on.
fn ultracode_row(line: &str) -> Option<bool> {
    let (_, state) = line.rsplit_once("Ultracode ")?;
    match state.trim() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// Whether a picker's footer has a key that applies the pick to this session
/// alone. A narrow terminal wraps it.
fn offers_session_only(lines: &[String]) -> bool {
    let footer: Vec<&str> = lines.iter().flat_map(|line| words(line)).collect();
    footer
        .windows(3)
        .any(|said| said == ["this", "session", "only"])
}

/// What Claude Code says by its box about the effort, up to its own command:
/// `◐ medium · ultracode` of `◐ medium · ultracode · /effort`. Picked during a
/// turn, it "may wait for your next message" instead. It is on the
/// line over the box or in the box's top edge, or, where Claude Code draws
/// without the terminal's alternate screen, at the footer's right end.
fn effort_hint(lines: &[String], edges: ClaudeBoxEdges) -> Option<&str> {
    let over = (edges.top.saturating_sub(2)..=edges.top).rev();
    let ends = [" · /effort", " · /model, /effort", " · may wait for "];
    over.chain(edges.bottom + 1..lines.len())
        .find_map(|at| ends.iter().find_map(|end| lines[at].split_once(end)))
        .map(|(hint, _)| hint)
}

/// What Claude Code says of a pick made during a turn, on the line over its box,
/// or, where it draws without the terminal's alternate screen, at the footer's
/// right end or under it.
fn pick_notice(lines: &[String], edges: ClaudeBoxEdges) -> Option<ClaudePick> {
    let over = edges.top.checked_sub(1).into_iter();
    over.chain(edges.bottom + 1..lines.len())
        .filter_map(|at| lines[at].strip_prefix("  "))
        .flat_map(|line| line.split("  "))
        .find_map(|said| ClaudePick::shown(said.trim()))
}

static BLANK_RUNS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("\n{3,}").expect("BLANK_RUNS is a valid pattern"));

/// What stands on the screen instead of Claude Code's box: what is under the
/// last edge at the left. What the conversation says over that edge is not the
/// panel's, whatever it talks about. In a window too low for it the edge is out
/// of sight, where Claude Code draws without the terminal's alternate screen,
/// and the whole screen is the panel's.
struct FrontPanel {
    /// From its title on, or from what is in sight on; never empty.
    lines: Vec<String>,
    /// The keys it takes, in lower case: they stand at its end, over more than
    /// one line on a narrow terminal, and over what is left of a named
    /// session's box.
    keys: String,
    /// Whether its title is in sight.
    has_title: bool,
    /// Whether it has the edge (`▔`) of what a slash command opens.
    is_slash: bool,
    /// Whether it goes on below what a low window shows of it. Claude Code marks
    /// that with a `↓` at the right end of the last line, but not when no more
    /// than two lines are out of sight: those are its keys, Esc the last.
    goes_on: bool,
}

impl FrontPanel {
    /// The one on a screen; None while Claude Code's box has the keys.
    fn on(screen: &str) -> Option<FrontPanel> {
        Self::read(&in_front(screen)?)
    }

    fn read(lines: &[String]) -> Option<FrontPanel> {
        let edge = last_edge(lines);
        let under = &lines[edge.map_or(0, |edge| edge + 1)..];
        let wide = |line: &String| ClaudeScreens::display_width(line.trim_end_matches(' '));
        let columns = match edge {
            Some(edge) => wide(&lines[edge]),
            None => under.iter().map(wide).max().unwrap_or(0),
        };
        let marked = |line: Option<&String>, mark| {
            line.is_some_and(|line| {
                line.ends_with(mark) && without_scroll_mark(line, columns) != *line
            })
        };
        let last = under.iter().rfind(|line| !is_blank(line));
        let is_scrolled = marked(under.first(), '↑');
        let has_more = marked(last, '↓');
        let lines_shown: Vec<String> = under
            .iter()
            .map(|line| without_scroll_mark(line, columns))
            .collect();
        let title = lines_shown.iter().position(|line| !is_blank(line))?;
        let shown: Vec<&str> = lines_shown[title..]
            .iter()
            .map(|line| line.trim())
            .filter(|line| !line.is_empty())
            .collect();
        let keys = shown[shown.len().saturating_sub(4)..].join(" ");
        let keys = keys.to_lowercase();
        Some(FrontPanel {
            has_title: edge.is_some() && !is_scrolled,
            is_slash: edge.is_some_and(|edge| is_panel_edge(&lines[edge])),
            goes_on: has_more || !keys.contains("esc to "),
            lines: lines_shown[title..].to_vec(),
            keys,
        })
    }

    fn title(&self) -> &str {
        self.lines[0].trim()
    }

    /// Whether it is what Claude Code asks before a switch, and not what it
    /// asks for a turn: "Exit plan mode?", or, where it draws without the
    /// terminal's alternate screen and every edge is a plain rule, "Run a
    /// dynamic workflow?".
    fn asks_to_switch(&self) -> bool {
        let title = self.title();
        let names_one = title.starts_with("Switch ") || title.starts_with("Change ");
        self.has_title && names_one && title.ends_with('?')
    }

    fn is_model_picker(&self) -> bool {
        self.is_picker("Select model")
    }

    fn is_effort_picker(&self) -> bool {
        self.is_picker("Effort")
            || !self.has_title
                && self.lines.iter().any(|line| {
                    single_effort(line).is_some()
                        || is_effort_labels(line)
                        || ultracode_row(line).is_some()
                        || line.trim() == "tab to toggle"
                })
    }

    /// Whether it is the picker of that title. With the title out of sight,
    /// one is known by the key no question has.
    fn is_picker(&self, title: &str) -> bool {
        if self.has_title {
            self.title() == title
        } else {
            offers_session_only(&self.lines)
        }
    }

    /// What Esc does here, in Claude Code's words: `close`, `cancel`. The last
    /// that is said of it, as what a dialog asks about may name the key too.
    fn esc(&self) -> Option<&str> {
        self.keys.rsplit_once("esc to ").map(|(_, does)| does)
    }
}

/// The panel of a side question, `/btw`.
struct SidePanel {
    /// The line its `/btw` is on, or the count of earlier ones.
    head: usize,
    /// How wide it is.
    columns: i32,
}

impl SidePanel {
    /// The one in `lines`, which are those of a screen where something else
    /// than Claude Code's box has the keys (`in_front`): it takes the box's
    /// place, so one over a free box is one the conversation talks about.
    /// Under a `▔` edge, or with none where Claude Code draws without the
    /// terminal's alternate screen.
    fn in_front(lines: &[String]) -> Option<SidePanel> {
        let columns = |line: &String| text::utf16_len(line) as i32;
        if let Some(head) = ClaudeBoxEdges::bare_side_panel(lines) {
            return Some(SidePanel {
                head,
                columns: lines.iter().map(columns).max().unwrap_or(0),
            });
        }
        let edge = lines.iter().rposition(|line| is_panel_edge(line))?;
        let head = lines[edge + 1..].iter().position(|line| !is_blank(line))? + edge + 1;
        ClaudeScreens::is_side_head(lines[head].trim()).then(|| SidePanel {
            head,
            columns: columns(&lines[edge]),
        })
    }
}

/// The last edge at the left of a screen where something else than Claude
/// Code's box has the keys: that one's top edge.
fn last_edge(lines: &[String]) -> Option<usize> {
    let is_edge = |line: &String| is_panel_edge(line) || line.starts_with('─') && is_rule(line);
    lines.iter().rposition(is_edge)
}

/// The top edge of Claude Code's input box, or of the picker that takes its
/// place or stands over it, which opens during a turn too.
fn box_or_panel(lines: &[String]) -> Option<usize> {
    if let Some((edge, _)) = ClaudeBoxEdges::covered(lines) {
        return Some(edge);
    }
    ClaudeBoxEdges::find(lines)
        .map(|edges| edges.top)
        .or_else(|| lines.iter().rposition(|line| is_panel_edge(line)))
        // A workflow's own view has a plain edge, as a dialog does.
        .or_else(|| last_edge(lines).filter(|_| only_closes(lines)))
}

/// Whether Esc only closes what `lines` show in the place of Claude Code's box
/// (see `ClaudeScreens::esc_closes`).
fn only_closes(lines: &[String]) -> bool {
    if ClaudeBoxEdges::is_session_list(lines) || SidePanel::in_front(lines).is_some() {
        return true;
    }
    let Some(panel) = FrontPanel::read(lines) else {
        return false;
    };
    let closes = ["close", "go back", "clear"];
    let esc = panel.esc();
    esc.is_some_and(|does| closes.iter().any(|key| does.starts_with(key)))
        || names_transcript(&panel.keys).is_some()
        || panel.is_model_picker()
        || panel.is_effort_picker()
        // Its history search, on Ctrl+R.
        || panel.title().starts_with("Search prompts")
}

/// The lines of a screen where something else than Claude Code's box has the
/// keys, down to that box if it is still under it. None while the box has them:
/// a picker further up is one the conversation talks about.
fn in_front(screen: &str) -> Option<Vec<String>> {
    let mut lines = plain_lines(screen);
    if let Some((_, under)) = ClaudeBoxEdges::covered(&lines) {
        lines.truncate(under);
    } else if ClaudeBoxEdges::find(&lines).is_some() {
        return None;
    }
    Some(lines)
}

/// `(+3 earlier /btw)`.
fn is_earlier_count(line: &str) -> bool {
    line.starts_with("(+") && line.ends_with(" earlier /btw)")
}

/// `✳ Answering…`, a spinner mark and a word.
fn is_working(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed
        .chars()
        .next()
        .is_some_and(|mark| ClaudeScreens::SPINNER_MARKS.contains(&mark))
        && trimmed.contains('…')
}

/// The line without the `↑` or `↓` that a panel of so many `columns` draws at
/// its right edge where it goes on out of sight. Text that fills its line
/// leaves one space before that.
fn without_scroll_mark(line: &str, columns: i32) -> String {
    let Some(before) = line.strip_suffix(['↑', '↓']) else {
        return line.to_string();
    };
    let at_edge = before.ends_with(' ') && ClaudeScreens::display_width(line) >= columns;
    if !before.ends_with("  ") && !is_blank(before) && !at_edge {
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
    let trimmed = line.trim();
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

/// The columns one code point takes, as `display_width` counts them: none for
/// a non-spacing mark, a zero-width joiner or a variation selector, two for
/// East Asian wide characters and emoji.
fn char_width(c: char) -> i32 {
    let value = c as u32;
    if value == 0x200D || (0xFE00..=0xFE0F).contains(&value) {
        return 0;
    }
    // No non-spacing mark comes before U+0300.
    if value >= 0x300 && in_ranges(NON_SPACING_MARKS, value) {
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

/// A notice Claude Code sets at the right, over its box ("Update available
/// · …", the effort). One about a pick may be as wide as the terminal.
fn is_notice(line: &str) -> bool {
    let indent = line.bytes().take_while(|&byte| byte == b' ').count();
    let at_right = indent >= 20 && indent < line.len();
    at_right || indent >= 2 && ClaudePick::shown(line.trim()).is_some()
}

/// Only spaces, or nothing.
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

/// The words, without the empty ones between spaces.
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
    let mut line = raw.trim();
    let mut has_cursor = false;
    if let Some(rest) = line.strip_prefix('❯').or_else(|| line.strip_prefix('>')) {
        has_cursor = true;
        line = rest.trim();
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || line.as_bytes().get(digits) != Some(&b'.') {
        return None;
    }
    let number = line[..digits].parse::<i32>().ok()?;
    Some(NumberedChoice {
        number,
        text: line[digits + 1..].trim().to_string(),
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

/// The top edge Claude Code draws over a picker or a question. What it says by
/// its box is set into it meanwhile: "▔▔▔ Kept model as Opus 5.6 ▔". A line too
/// long for the terminal leaves only the last mark of the edge:
/// " Set effort level to xhigh (saved as your … ▔".
pub(crate) fn is_panel_edge(line: &str) -> bool {
    // One the conversation quotes is set further in.
    if line.starts_with("  ") {
        return false;
    }
    let line = line.trim_end_matches(' ');
    let whole = line.chars().filter(|&c| c == '▔').count() >= 20;
    let starts = line.starts_with(['▔', ' ']);
    whole || starts && line.ends_with(" ▔") && ClaudeScreens::display_width(line) >= 20
}
