use crate::prelude::*;
use std::thread::sleep;
use std::time::Duration;

/// What comes after a pick in one of Codex's pickers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CodexPickStep {
    /// Codex shows another step (a model's reasoning levels, "More
    /// reasoning…", the Full Access question, or the list again after Cancel).
    Picker { picker: CodexScreensPicker },
    /// Codex is back at its box. What it runs now is in its log already; its
    /// footer names that up to two seconds later.
    Done,
}

/// Changing a running Codex session from the phone through Codex's own
/// `/model` and `/permissions` pickers and Shift+Tab, as at the desk (see
/// `CodexScreens`). The app shows each step's rows in Codex's words and
/// presses the keys for the row picked. Nothing is written: where Codex's
/// Enter would also save the pick as the default (`enter default`), only `s`
/// (this session only) is pressed, and a step that offers no `s` is left.
/// Every call blocks. The apps' `AgentRemote` extensions call these.
///
/// Errors are `HerdrError`s with `ClaudeLiveSwitch`'s codes (the menu did not
/// show, or has no such row), `HerdrError::AGENT_BLOCKED`,
/// `HerdrError::INPUT_NOT_EMPTY`, or Herdr's own; the screen puts them in
/// Codex's words.
pub struct CodexLiveSwitch;

impl CodexLiveSwitch {
    /// The same step: what the app showed is what Codex still shows.
    pub fn same_step(a: &CodexScreensPicker, b: &CodexScreensPicker) -> bool {
        a.title == b.title
            && a.rows
                .iter()
                .map(|it| &it.label)
                .eq(b.rows.iter().map(|it| &it.label))
    }
}

// The methods on `AgentRemote` in this file.
impl AgentRemote {
    /// Types `command` (`/model`, `/permissions`) into an idle Codex whose
    /// box is empty and returns the picker it opens.
    pub fn open_codex_picker(
        &self,
        agent: &HerdrAgent,
        command: &str,
    ) -> Result<CodexScreensPicker> {
        let _keys = self.keys_of(agent);
        let now = self.current(agent)?;
        if !now.status.accepts_prompt() {
            return Err(AgentError::herdr(
                HerdrError::AGENT_BLOCKED,
                "Codex is busy",
            ));
        }
        let ansi = self.read_screen(agent, true)?;
        // Without colours (herdr-core) its hint reads as text; see
        // `AgentScreens`.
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
        let _keys = self.keys_of(agent);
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
        let next = self.codex_wait(agent, 25, |screen| match CodexScreens::picker(screen) {
            Some(step) => (!CodexLiveSwitch::same_step(&step, &ready))
                .then_some(CodexPickStep::Picker { picker: step }),
            None => CodexScreens::footer(screen).map(|_| CodexPickStep::Done),
        })?;
        match next {
            Some(next) => Ok(next),
            None => {
                let _ = self.close_codex_picker(agent);
                Err(codex_menu_up())
            }
        }
    }

    /// Esc until Codex is back at its box, as at the desk; each Esc goes back
    /// one step.
    pub fn close_codex_picker(&self, agent: &HerdrAgent) -> Result<()> {
        let _keys = self.keys_of(agent);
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
    /// Default and Plan.
    pub fn set_codex_plan(&self, agent: &HerdrAgent, on: bool) -> Result<()> {
        let _keys = self.keys_of(agent);
        let now = self.current(agent)?;
        if now.status == HerdrAgentStatus::Blocked {
            return Err(AgentError::herdr(
                HerdrError::AGENT_BLOCKED,
                "Codex is waiting at a question",
            ));
        }
        let plan = |screen: &str| CodexScreens::footer(screen).map(|footer| footer.plan);
        let mut now = plan(&self.screen(agent)?).ok_or_else(codex_menu_up)?;
        for _ in 0..3 {
            if now == on {
                return Ok(());
            }
            self.send_keys(agent, &["shift+tab".to_string()])?;
            let before = now;
            now = self
                .codex_wait(agent, 25, |screen| plan(screen).filter(|it| *it != before))?
                .ok_or_else(codex_menu_up)?;
        }
        if now == on {
            Ok(())
        } else {
            Err(codex_menu_up())
        }
    }

    // ---- Steps ----

    /// Reads the screen until `parse` finds what it looks for; `None` when it
    /// never does. Codex redraws a moment after a key lands. The usual `tries`
    /// is 10.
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
