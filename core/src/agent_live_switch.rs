// Port of agent/AgentLiveSwitch.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G5

use crate::prelude::*;
use std::thread::sleep;
use std::time::Duration;

/// What a step of an agent's own picker lets the person choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentLiveChoice {
    Model,
    Window,
    Effort,
}

impl AgentLiveChoice {
    pub const ALL: [AgentLiveChoice; 3] = [
        AgentLiveChoice::Model,
        AgentLiveChoice::Window,
        AgentLiveChoice::Effort,
    ];

    /// Kotlin's `name`, which the web server sends lowercased (`"effort"`).
    pub fn name(self) -> &'static str {
        match self {
            AgentLiveChoice::Model => "MODEL",
            AgentLiveChoice::Window => "WINDOW",
            AgentLiveChoice::Effort => "EFFORT",
        }
    }
}

/// One step of a Grok Build or Antigravity CLI picker as the app shows it:
/// what its rows are, and the rows in the agent's words. `current` is the row
/// the agent marks as what the session runs now, `mark` its word for it
/// ("(current)", Grok Build's `/effort` "(active)").
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentLiveStep {
    pub choice: AgentLiveChoice,
    pub rows: Vec<String>,
    pub current: Option<i32>,
    pub mark: String,
}

impl AgentLiveStep {
    /// A step with Kotlin's default mark, "(current)".
    pub fn new(choice: AgentLiveChoice, rows: &[String], current: Option<i32>) -> Self {
        AgentLiveStep {
            choice,
            rows: rows.to_vec(),
            current,
            mark: "(current)".to_string(),
        }
    }

    /// The step a Grok Build or Antigravity CLI picker's rows make, with the
    /// agent's own mark for the current row.
    pub fn of(choice: AgentLiveChoice, rows: &[GrokScreensPickerRow]) -> AgentLiveStep {
        let current = rows.iter().position(GrokScreensPickerRow::is_current);
        AgentLiveStep {
            choice,
            rows: rows.iter().map(|row| row.label.clone()).collect(),
            current: current.map(|index| index as i32),
            mark: current
                .and_then(|index| rows[index].mark.clone())
                .unwrap_or_else(|| "(current)".to_string()),
        }
    }
}

/// What a Grok Build's or an Antigravity CLI's screen says the session runs:
/// its mode (by `--permission-mode`'s names), model and effort.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentLiveLook {
    pub mode: String,
    pub model: String,
    pub effort: Option<String>,
}

/// How a pick in such a step ended: another step, or the agent back at its box.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentLiveOutcome {
    Step { step: AgentLiveStep },
    Done { look: Option<AgentLiveLook> },
}

/// What can be switched in a running session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentLiveSwitch {
    Mode,
    Model,
}

impl AgentLiveSwitch {
    pub const ALL: [AgentLiveSwitch; 2] = [AgentLiveSwitch::Mode, AgentLiveSwitch::Model];
}

// Kotlin's extension properties and functions on `AgentKind` in this file.
impl AgentKind {
    /// Whether a running session's mode, model and effort are switched
    /// through the agent's own keys and pickers here (Claude Code and Codex
    /// have theirs, see `ClaudeLiveSwitch` and `CodexLiveSwitch`).
    pub fn switches_live(self) -> bool {
        self == AgentKind::Grok || self == AgentKind::Agy
    }

    /// The modes Shift+Tab goes through in a running session, in its order.
    /// Grok Build: Always-Approve, Normal, Plan, Auto-review. The Antigravity
    /// CLI: Auto, Plan, its default, Accept edits.
    pub fn live_modes(self) -> &'static [&'static str] {
        match self {
            AgentKind::Grok => &[AgentStartOptions::BYPASS_MODE, "default", "plan", "auto"],
            AgentKind::Agy => &["auto", "plan", "default", "acceptEdits"],
            AgentKind::Claude | AgentKind::Codex => &[],
        }
    }

    /// The file the agent itself writes when a running session's mode or
    /// model is switched, as it does at the desk; `None` when the switch stays
    /// with the session. Grok Build 1.0.92 saves its mode (all but Plan),
    /// model and effort in `config.toml`; the Antigravity CLI 1.5.22 its model
    /// and effort in `settings.json`, never its mode.
    pub fn live_switch_saves(self, what: AgentLiveSwitch) -> Option<&'static str> {
        if self == AgentKind::Grok {
            Some("~/.grok/config.toml")
        } else if self == AgentKind::Agy && what == AgentLiveSwitch::Model {
            Some("~/.gemini/antigravity-cli/settings.json")
        } else {
            None
        }
    }

    /// The file Shift+Tab from `current` to `target` makes the agent save in:
    /// every mode it stops at on the way is saved, but Grok Build's Plan.
    /// `None` when none is; the file when `current` is not known to be one of
    /// them, to be safe.
    pub fn live_mode_saves(self, current: Option<&str>, target: &str) -> Option<&'static str> {
        let file = self.live_switch_saves(AgentLiveSwitch::Mode)?;
        if current == Some(target) {
            return None;
        }
        let modes = self.live_modes();
        let start = current.and_then(|current| modes.iter().position(|mode| *mode == current));
        let Some(start) = start else {
            return Some(file);
        };
        if !modes.contains(&target) {
            return Some(file);
        }
        let mut index = start;
        loop {
            index = (index + 1) % modes.len();
            if modes[index] != "plan" {
                return Some(file);
            }
            if modes[index] == target {
                return None;
            }
        }
    }
}

/// Changing a running Grok Build or Antigravity CLI from the phone with the
/// keys a person uses at the desk: Shift+Tab for the mode, the agent's own
/// `/model` and `/effort` pickers for the model and effort, each step shown in
/// the agent's words. Both save some of these as their defaults, as at the
/// desk (`AgentKind::live_switch_saves`); the app asks before. Every call
/// blocks. Mirrors `AgentLiveSwitch.swift` on iOS.
///
/// Errors are `HerdrError`s with `ClaudeLiveSwitch`'s codes (the menu did not
/// show, or has no such mode), `HerdrError::AGENT_BLOCKED`,
/// `HerdrError::INPUT_NOT_EMPTY`, or Herdr's own; the screen words them.
pub struct AgentLive;

impl AgentLive {
    /// What the screen says the agent runs; `None` when its box is not on
    /// screen.
    pub fn look(kind: AgentKind, screen: &str) -> Option<AgentLiveLook> {
        match kind {
            AgentKind::Grok => GrokScreens::look(screen).map(|it| AgentLiveLook {
                mode: it.mode,
                model: it.model,
                effort: it.effort,
            }),
            AgentKind::Agy => AgyScreens::footer(screen).map(|it| AgentLiveLook {
                mode: it.mode,
                model: it.model,
                effort: it.effort,
            }),
            AgentKind::Claude | AgentKind::Codex => None,
        }
    }

    /// The picker step on the screen, if one of `/model` or `/effort` is up.
    pub fn step(kind: AgentKind, screen: &str) -> Option<AgentLiveStep> {
        match kind {
            AgentKind::Grok => GrokScreens::picker(screen)
                // Not the list of commands that shows while one is typed.
                .filter(|picker| {
                    (picker.command.starts_with("/model") || picker.command.starts_with("/effort"))
                        && !picker.rows.iter().any(|row| row.label.starts_with('/'))
                })
                .map(|picker| AgentLiveStep::of(picker.choice(), &picker.rows)),
            AgentKind::Agy => AgyScreens::model_picker(screen)
                .map(|it| AgentLiveStep::of(AgentLiveChoice::Model, &it.rows))
                .or_else(|| {
                    AgyScreens::effort_slider(screen).map(|it| {
                        AgentLiveStep::new(AgentLiveChoice::Effort, &it.levels, it.selected)
                    })
                }),
            AgentKind::Claude | AgentKind::Codex => None,
        }
    }
}

// Kotlin's extension functions on `AgentRemote` in this file.
impl AgentRemote {
    /// The mode, model and effort the screen shows; `None` while a picker or
    /// a dialog is up. Kotlin's `tries` defaults to 1.
    pub fn live_look(&self, agent: &HerdrAgent, tries: i32) -> Result<Option<AgentLiveLook>> {
        let Some(kind) = agent.kind() else {
            return Ok(None);
        };
        self.live_wait(agent, tries, |screen| AgentLive::look(kind, screen))
    }

    /// Presses Shift+Tab until the screen shows `mode`; fails when a whole
    /// round passes without it.
    pub fn set_live_mode(&self, agent: &HerdrAgent, mode: &str) -> Result<AgentLiveLook> {
        let Some(kind) = agent.kind() else {
            return Err(live_menu_up(agent));
        };
        if self.current(agent)?.status == HerdrAgentStatus::Blocked {
            return Err(live_busy(agent));
        }
        let mut look = self
            .live_look(agent, 1)?
            .ok_or_else(|| live_menu_up(agent))?;
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..kind.live_modes().len().max(4) + 1 {
            if look.mode == mode {
                return Ok(look);
            }
            if seen.contains(&look.mode) {
                return Err(no_such_mode(kind, mode));
            }
            seen.push(look.mode.clone());
            self.send_keys(agent, &["shift+tab".to_string()])?;
            let before = look.mode.clone();
            look = self
                .live_wait(agent, 10, |screen| {
                    AgentLive::look(kind, screen).filter(|it| it.mode != before)
                })?
                .ok_or_else(|| live_menu_up(agent))?;
        }
        if look.mode != mode {
            return Err(no_such_mode(kind, mode));
        }
        Ok(look)
    }

    /// Types `/model` (or `/effort`, for `AgentLiveChoice::Effort`) into an
    /// idle agent whose box is empty and returns the first step of the picker
    /// it opens.
    pub fn open_live_picker(
        &self,
        agent: &HerdrAgent,
        choice: AgentLiveChoice,
    ) -> Result<AgentLiveStep> {
        let Some(kind) = agent.kind().filter(|kind| kind.switches_live()) else {
            return Err(live_menu_up(agent));
        };
        if !self.current(agent)?.status.accepts_prompt() {
            return Err(live_busy(agent));
        }
        let input = self.input_box(agent)?.ok_or_else(|| live_menu_up(agent))?;
        // The command would join what is typed there.
        if !input.is_empty() {
            return Err(AgentError::herdr(
                HerdrError::INPUT_NOT_EMPTY,
                format!("{}'s input box holds text", kind.display_name()),
            ));
        }
        let command = if choice == AgentLiveChoice::Effort {
            "/effort"
        } else {
            "/model"
        };
        self.r#type(agent, command)?;
        match self.live_wait(agent, 15, |screen| AgentLive::step(kind, screen))? {
            Some(step) => Ok(step),
            None => {
                let _ = self.close_live_picker(agent);
                Err(live_menu_up(agent))
            }
        }
    }

    /// Picks `row` of `shown`, the step the app showed. Grok Build goes on to
    /// its next step or switches; in the Antigravity CLI's `/model` a model
    /// only moves the cursor, and its effort slider is the next step.
    pub fn pick_live_row(
        &self,
        agent: &HerdrAgent,
        shown: &AgentLiveStep,
        row: i32,
    ) -> Result<AgentLiveOutcome> {
        if row < 0 || row as usize >= shown.rows.len() {
            return Err(live_menu_up(agent));
        }
        match agent.kind() {
            Some(AgentKind::Grok) => self.pick_grok(agent, shown, row),
            Some(AgentKind::Agy) => self.pick_agy(agent, shown, row),
            _ => Err(live_menu_up(agent)),
        }
    }

    /// Closes the picker without a pick, as at the desk: Esc, and for Grok
    /// Build the command it leaves in its box taken out. Only the app's own
    /// `/model` or `/effort` is, with what Grok wrote after it as its steps
    /// went on (`/model Grok 4.7`): anything else there was typed by the
    /// person.
    pub fn close_live_picker(&self, agent: &HerdrAgent) -> Result<()> {
        let Some(kind) = agent.kind() else {
            return Ok(());
        };
        for _ in 0..4 {
            if AgentLive::step(kind, &self.screen(agent)?).is_none() {
                break;
            }
            self.send_keys(agent, &["esc".to_string()])?;
            sleep(Duration::from_millis(300));
        }
        if kind != AgentKind::Grok {
            return Ok(());
        }
        let Some(input) = self.live_wait(agent, 10, |_| self.input_box(agent).ok().flatten())?
        else {
            return Ok(());
        };
        let left = kt::trim(&input.text);
        if ["/model", "/effort"]
            .iter()
            .any(|it| left == *it || left.starts_with(&format!("{it} ")))
        {
            self.send_keys(agent, &input.clearing_keys())?;
        }
        Ok(())
    }

    // ---- Steps ----

    fn pick_grok(
        &self,
        agent: &HerdrAgent,
        shown: &AgentLiveStep,
        row: i32,
    ) -> Result<AgentLiveOutcome> {
        // A step that changed since it was shown (or is gone) is not picked
        // from; the picker is closed as Cancel would.
        let first = self
            .live_wait(agent, 10, GrokScreens::picker)?
            .filter(|picker| labels(&picker.rows) == shown.rows);
        let Some(mut picker) = first else {
            let _ = self.close_live_picker(agent);
            return Err(live_menu_up(agent));
        };
        for _ in 0..3 {
            let Some(at) = picker.cursor else {
                break;
            };
            if at == row {
                break;
            }
            self.send_keys(agent, &ClaudeScreens::moves(at, row, "up", "down"))?;
            picker = self
                .live_wait(agent, 10, |screen| {
                    GrokScreens::picker(screen).filter(|it| it.cursor != Some(at))
                })?
                .unwrap_or(picker);
        }
        if picker.cursor != Some(row) {
            let _ = self.close_live_picker(agent);
            return Err(live_menu_up(agent));
        }
        self.send_keys(agent, &["enter".to_string()])?;
        let before = picker;
        let next = self.live_wait(agent, 20, |screen| {
            if let Some(step) = GrokScreens::picker(screen) {
                return if step == before {
                    None
                } else {
                    Some(AgentLiveOutcome::Step {
                        step: AgentLiveStep::of(step.choice(), &step.rows),
                    })
                };
            }
            // Back at an empty box: the command ran.
            if GrokScreens::input_box(screen).map(|it| it.is_empty()) != Some(true) {
                return None;
            }
            GrokScreens::look(screen).map(|it| AgentLiveOutcome::Done {
                look: Some(AgentLiveLook {
                    mode: it.mode,
                    model: it.model,
                    effort: it.effort,
                }),
            })
        })?;
        if let Some(next) = next {
            return Ok(next);
        }
        let _ = self.close_live_picker(agent);
        Err(live_menu_up(agent))
    }

    fn pick_agy(
        &self,
        agent: &HerdrAgent,
        shown: &AgentLiveStep,
        row: i32,
    ) -> Result<AgentLiveOutcome> {
        let screen = self.screen(agent)?;
        let models = if shown.choice == AgentLiveChoice::Model {
            AgyScreens::model_picker(&screen)
        } else {
            None
        };
        if let Some(models) = models.filter(|models| labels(&models.rows) == shown.rows) {
            // A model moves the cursor; the slider under the list is then that model's.
            let mut picker = models;
            for _ in 0..3 {
                let Some(at) = picker.cursor else {
                    break;
                };
                if at == row {
                    break;
                }
                self.send_keys(agent, &ClaudeScreens::moves(at, row, "up", "down"))?;
                picker = self
                    .live_wait(agent, 10, |s| {
                        AgyScreens::model_picker(s).filter(|it| it.cursor != Some(at))
                    })?
                    .unwrap_or(picker);
            }
            let slider = match picker.slider {
                Some(slider) if picker.cursor == Some(row) => slider,
                _ => {
                    let _ = self.close_live_picker(agent);
                    return Err(live_menu_up(agent));
                }
            };
            return Ok(AgentLiveOutcome::Step {
                step: AgentLiveStep::new(AgentLiveChoice::Effort, &slider.levels, slider.selected),
            });
        }
        // The effort: in `/model` under the model picked, or `/effort`'s own slider.
        fn slider(s: &str) -> Option<AgyScreensEffortSlider> {
            AgyScreens::model_picker(s)
                .and_then(|it| it.slider)
                .or_else(|| AgyScreens::effort_slider(s))
        }
        let first = slider(&screen)
            .filter(|it| shown.choice == AgentLiveChoice::Effort && it.levels == shown.rows);
        let Some(mut now) = first else {
            let _ = self.close_live_picker(agent);
            return Err(live_menu_up(agent));
        };
        for _ in 0..3 {
            let Some(at) = now.selected else {
                break;
            };
            if at == row {
                break;
            }
            self.send_keys(agent, &ClaudeScreens::moves(at, row, "left", "right"))?;
            now = self
                .live_wait(agent, 10, |s| {
                    slider(s).filter(|it| it.selected != Some(at))
                })?
                .unwrap_or(now);
        }
        if now.selected != Some(row) {
            let _ = self.close_live_picker(agent);
            return Err(live_menu_up(agent));
        }
        self.send_keys(agent, &["enter".to_string()])?;
        let look = self.live_wait(agent, 20, AgyScreens::footer)?;
        Ok(AgentLiveOutcome::Done {
            look: look.map(|it| AgentLiveLook {
                mode: it.mode,
                model: it.model,
                effort: it.effort,
            }),
        })
    }

    /// Reads the screen until `parse` finds what it looks for; `None` when it
    /// never does. The agent redraws a moment after a key lands. Kotlin's
    /// `tries` defaults to 10.
    fn live_wait<T>(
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

/// The labels of a picker's rows, to compare with what the app showed.
fn labels(rows: &[GrokScreensPickerRow]) -> Vec<String> {
    rows.iter().map(|row| row.label.clone()).collect()
}

fn no_such_mode(kind: AgentKind, mode: &str) -> AgentError {
    AgentError::herdr(
        ClaudeLiveSwitch::CHOICE_MISSING,
        format!("{} has no \"{mode}\" mode", kind.display_name()),
    )
}

fn live_menu_up(agent: &HerdrAgent) -> AgentError {
    let name = agent.kind().map_or("The agent", AgentKind::display_name);
    AgentError::herdr(
        ClaudeLiveSwitch::MENU_MISSING,
        format!("{name} did not show its menu"),
    )
}

fn live_busy(agent: &HerdrAgent) -> AgentError {
    let name = agent.kind().map_or("The agent", AgentKind::display_name);
    AgentError::herdr(HerdrError::AGENT_BLOCKED, format!("{name} is busy"))
}
