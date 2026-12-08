// Port of agent/CodexLiveSwitch.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G5

use crate::prelude::*;
use std::thread::sleep;
use std::time::Duration;

/// What comes after a pick in one of Codex's pickers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CodexPickStep {
    /// Codex shows another step (a model's reasoning levels, "More
    /// reasoning…", the Full Access question, or the list again after Cancel).
    Picker { picker: CodexScreensPicker },
    /// Codex is back at its box; its footer as it reads now.
    Done { footer: Option<CodexScreensFooter> },
}

/// Changing a running Codex session from the phone through Codex's own
/// `/model` and `/permissions` pickers and Shift+Tab, as at the desk (see
/// `CodexScreens`). The app shows each step's rows in Codex's words and
/// presses the keys for the row picked. Nothing is written: where Codex's
/// Enter would also save the pick as the default (`enter default`), only `s`
/// (this session only) is pressed, and a step that offers no `s` is left.
/// Every call blocks. Mirrors the `AgentRemote` extension in
/// `CodexLiveSwitch.swift` on iOS.
///
/// Errors are `HerdrError`s with `ClaudeLiveSwitch`'s codes (the menu did not
/// show, or has no such row), `HerdrError::AGENT_BLOCKED`,
/// `HerdrError::INPUT_NOT_EMPTY`, or Herdr's own; the screen puts them in
/// Codex's words.
pub struct CodexLiveSwitch;

impl CodexLiveSwitch {
    /// Whether the footer names the level and model just picked. Codex's
    /// default level may read as "default".
    pub fn footer_shows(
        footer: &CodexScreensFooter,
        effort: Option<&str>,
        model: Option<&str>,
        is_default: bool,
    ) -> bool {
        if let Some(model) = model {
            if !kt::equals_ignore_case(&footer.model, model) {
                return false;
            }
        }
        let Some(effort) = effort else {
            return true;
        };
        footer.effort.as_deref() == Some(effort) || (footer.effort.is_none() && is_default)
    }

    /// The same step: what the app showed is what Codex still shows.
    pub fn same_step(a: &CodexScreensPicker, b: &CodexScreensPicker) -> bool {
        a.title == b.title
            && a.rows
                .iter()
                .map(|it| &it.label)
                .eq(b.rows.iter().map(|it| &it.label))
    }
}

// Kotlin's extension functions on `AgentRemote` in this file.
impl AgentRemote {
    /// Codex's footer now; `None` while its box is not on screen. `tries`
    /// reads again while a picker is still closing (Kotlin's default is 1).
    pub fn codex_footer(
        &self,
        agent: &HerdrAgent,
        tries: i32,
    ) -> Result<Option<CodexScreensFooter>> {
        self.codex_wait(agent, tries, CodexScreens::footer)
    }

    /// One look at a resting Codex's screen: a picker or question it waits at
    /// though Herdr reads it as idle, what it runs in the background, and its
    /// footer.
    pub fn codex_screen(&self, agent: &HerdrAgent) -> Result<CodexScreensLook> {
        Ok(CodexScreens::look(&self.screen(agent)?))
    }

    /// Types `command` (`/model`, `/permissions`) into an idle Codex whose
    /// box is empty and returns the picker it opens.
    pub fn open_codex_picker(
        &self,
        agent: &HerdrAgent,
        command: &str,
    ) -> Result<CodexScreensPicker> {
        let now = self.current(agent)?;
        if !now.status.accepts_prompt() {
            return Err(AgentError::herdr(
                HerdrError::AGENT_BLOCKED,
                "Codex is busy",
            ));
        }
        let ansi = self.read_screen(agent, true)?;
        // Without colours (herdr-core) its hint reads as text; see `AgentScreens`.
        let read = if !agent.screen_has_colours() {
            AgentScreens::input_box(AgentKind::Codex, &ansi, true).map(|it| it.is_empty())
        } else {
            CodexScreens::input_is_empty(&ansi)
        };
        let empty = read.ok_or_else(codex_menu_up)?;
        // The command would join what is typed there.
        if !empty {
            return Err(AgentError::herdr(
                HerdrError::INPUT_NOT_EMPTY,
                "Codex's input box holds text",
            ));
        }
        self.r#type(agent, command)?;
        self.codex_wait(agent, 15, CodexScreens::picker)?
            .ok_or_else(codex_menu_up)
    }

    /// Picks `row` of `shown`, the step the app showed: `s` where Codex
    /// offers it, else Enter. Returns what Codex shows next.
    pub fn pick_codex_row(
        &self,
        agent: &HerdrAgent,
        shown: &CodexScreensPicker,
        row: i32,
    ) -> Result<CodexPickStep> {
        let first = self.codex_wait(agent, 10, CodexScreens::picker)?;
        let in_range = usize::try_from(row).is_ok_and(|index| index < shown.rows.len());
        let Some(first) =
            first.filter(|first| CodexLiveSwitch::same_step(first, shown) && in_range)
        else {
            return Err(codex_menu_up());
        };
        let mut picker = first;
        for _ in 0..3 {
            let Some(at) = picker.cursor else {
                break;
            };
            if at == row {
                break;
            }
            self.send_keys(agent, &CodexScreens::moves(at, row))?;
            picker = self
                .codex_wait(agent, 10, |screen| {
                    CodexScreens::picker(screen).filter(|it| it.cursor != Some(at))
                })?
                .unwrap_or(picker);
        }
        let ready = picker;
        if ready.cursor != Some(row) {
            let _ = self.close_codex_picker(agent);
            return Err(codex_menu_up());
        }
        // The keys line as it reads with the cursor on the row. "More
        // reasoning…" opens the higher levels and saves nothing; on a level,
        // Enter would save it in config.toml, so only `s` is pressed.
        let key = if ready.more_row() == Some(row) {
            "enter"
        } else if ready.offers_session_only {
            "s"
        } else if ready.enter_saves_default {
            let _ = self.close_codex_picker(agent);
            return Err(AgentError::herdr(
                ClaudeLiveSwitch::CHOICE_MISSING,
                format!(
                    "Codex's menu has no \"{}\" for this session only",
                    shown.rows[row as usize].label
                ),
            ));
        } else {
            "enter"
        };
        self.send_keys(agent, &[key.to_string()])?;
        // A level picked with `s`: Codex is back at its box a moment before
        // its footer names the new level (and model), so the footer is read
        // until it does.
        let picked = if key == "s" {
            ready.levels().get(&row).cloned()
        } else {
            None
        };
        let picked_model = if key == "s" {
            ready.reasoning_model()
        } else {
            None
        };
        let picked_default = ready.rows.get(row as usize).is_some_and(|it| it.is_default);
        let mut last_footer: Option<CodexScreensFooter> = None;
        // Up to about 5 s: Codex 0.173 shows a new effort big in the footer's
        // place (`M A X`) for about 2.5 s first.
        let next = self.codex_wait(agent, 25, |screen| {
            if let Some(step) = CodexScreens::picker(screen) {
                return if CodexLiveSwitch::same_step(&step, &ready) {
                    None
                } else {
                    Some(CodexPickStep::Picker { picker: step })
                };
            }
            let footer = CodexScreens::footer(screen)?;
            last_footer = Some(footer.clone());
            if CodexLiveSwitch::footer_shows(
                &footer,
                picked.as_deref(),
                picked_model.as_deref(),
                picked_default,
            ) {
                Some(CodexPickStep::Done {
                    footer: Some(footer),
                })
            } else {
                None
            }
        })?;
        if let Some(next) = next {
            return Ok(next);
        }
        // The box is back but its footer still reads otherwise: what it says.
        if let Some(footer) = last_footer {
            return Ok(CodexPickStep::Done {
                footer: Some(footer),
            });
        }
        let _ = self.close_codex_picker(agent);
        Err(codex_menu_up())
    }

    /// Esc until Codex is back at its box, as at the desk; each Esc goes back
    /// one step.
    pub fn close_codex_picker(&self, agent: &HerdrAgent) -> Result<()> {
        for _ in 0..4 {
            // A question drawn over the conversation leaves the box under it.
            if CodexScreens::picker(&self.screen(agent)?).is_none() {
                return Ok(());
            }
            self.send_keys(agent, &["esc".to_string()])?;
            sleep(Duration::from_millis(300));
        }
        Ok(())
    }

    /// Shift+Tab until the footer shows Plan mode `on` (or off). Codex cycles
    /// Default and Plan. Returns the footer as it reads then.
    pub fn set_codex_plan(&self, agent: &HerdrAgent, on: bool) -> Result<CodexScreensFooter> {
        let now = self.current(agent)?;
        if now.status == HerdrAgentStatus::Blocked {
            return Err(AgentError::herdr(
                HerdrError::AGENT_BLOCKED,
                "Codex is waiting at a question",
            ));
        }
        let mut footer = self.codex_footer(agent, 1)?.ok_or_else(codex_menu_up)?;
        for _ in 0..3 {
            if footer.plan == on {
                return Ok(footer);
            }
            self.send_keys(agent, &["shift+tab".to_string()])?;
            let before = footer.plan;
            let flipped = self
                .codex_wait(agent, 25, |screen| {
                    CodexScreens::footer(screen).filter(|it| it.plan != before)
                })?
                .ok_or_else(codex_menu_up)?;
            footer = self.codex_settled(agent, flipped)?;
        }
        if footer.plan != on {
            return Err(codex_menu_up());
        }
        Ok(footer)
    }

    // ---- Steps ----

    /// The footer once Codex has redrawn it. Codex 0.169 keeps a model and
    /// effort for each of Default and Plan mode: as Plan mode ends, the footer
    /// first loses its "Plan mode" with Plan's effort still in it, slides
    /// away, and comes back with Default's ("Model changed to gpt-6-luna max
    /// for Default mode."). Read until three reads in a row agree, `first`
    /// being the first of them. Codex 0.173 shows the new effort big in the
    /// footer's place for about 2.5 s on the way.
    fn codex_settled(
        &self,
        agent: &HerdrAgent,
        first: CodexScreensFooter,
    ) -> Result<CodexScreensFooter> {
        let mut last = Some(first.clone());
        let mut same = 1;
        for _ in 0..25 {
            sleep(Duration::from_millis(200));
            let now = CodexScreens::footer(&self.screen(agent)?);
            same = if now.is_some() && now == last {
                same + 1
            } else {
                1
            };
            last = now;
            if same >= 3 {
                if let Some(now) = &last {
                    return Ok(now.clone());
                }
            }
        }
        Ok(last.unwrap_or(first))
    }

    /// Reads the screen until `parse` finds what it looks for; `None` when it
    /// never does. Codex redraws a moment after a key lands. Kotlin's `tries`
    /// defaults to 10.
    fn codex_wait<T>(
        &self,
        agent: &HerdrAgent,
        tries: i32,
        mut parse: impl FnMut(&str) -> Option<T>,
    ) -> Result<Option<T>> {
        for attempt in 0..tries {
            if attempt > 0 {
                sleep(Duration::from_millis(200));
            }
            if let Some(found) = parse(&self.screen(agent)?) {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }
}

fn codex_menu_up() -> AgentError {
    AgentError::herdr(
        ClaudeLiveSwitch::MENU_MISSING,
        "Codex did not show its menu",
    )
}
