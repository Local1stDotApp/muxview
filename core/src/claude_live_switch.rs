// Port of agent/ClaudeLiveSwitch.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G5

use crate::prelude::*;
use std::thread::sleep;
use std::time::Duration;

/// What Claude Code's screen shows about the running session.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeLiveSettings {
    pub mode: String,
    /// `None` when Claude Code shows no effort (automatic).
    pub effort: Option<String>,
    /// What runs in the background.
    pub background: ClaudeScreensBackground,
}

impl ClaudeLiveSettings {
    /// Settings with Kotlin's default background, nothing running
    /// (`ClaudeScreens.Background.NONE`).
    pub fn new(mode: &str, effort: Option<&str>) -> Self {
        ClaudeLiveSettings {
            mode: mode.to_string(),
            effort: effort.map(str::to_string),
            background: ClaudeScreensBackground {
                shells: 0,
                agents: Vec::new(),
            },
        }
    }
}

/// How a switch through one of Claude Code's pickers ended. `effort` is what
/// the session runs at afterwards, as the picker showed it: a new model comes
/// with its own default.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClaudeSwitchOutcome {
    Done {
        effort: Option<String>,
    },
    /// Claude Code asks before it switches ("Switch model? … full history
    /// gets re-read"). The question is up; `answer` picks a choice.
    Question {
        question: ClaudeScreensQuestion,
        effort: Option<String>,
    },
}

impl ClaudeSwitchOutcome {
    pub fn effort(&self) -> Option<&str> {
        match self {
            ClaudeSwitchOutcome::Done { effort } => effort.as_deref(),
            ClaudeSwitchOutcome::Question { effort, .. } => effort.as_deref(),
        }
    }
}

/// Changing a running Claude Code session from the phone, with the keys a
/// person uses at the desk (see `ClaudeScreens`). Nothing is written: the
/// pickers' `s` key applies a pick to this session only, and Shift+Tab never
/// saves. Every call blocks. Mirrors the `AgentRemote` extension in
/// `ClaudeLiveSwitch.swift` on iOS.
///
/// Errors are `HerdrError`s with these codes, or Herdr's own; the screen puts
/// them in words.
pub struct ClaudeLiveSwitch;

impl ClaudeLiveSwitch {
    /// Claude Code's menu, or its input box, did not show when expected;
    /// nothing was changed.
    pub const MENU_MISSING: &str = "menu_missing";

    /// The menu has no row for the pick; nothing was changed.
    pub const CHOICE_MISSING: &str = "choice_missing";

    /// Claude Code did not exit for a restart; nothing was started.
    pub const RESTART_FAILED: &str = "restart_failed";
}

/// An agent that ended its turn, as its screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentRestingScreen {
    /// Commands or agents it still runs in the background.
    pub background: i32,
    /// It waits at a question Herdr does not see (Codex's pickers).
    pub asking: bool,
}

// Kotlin's extension functions on `AgentRemote` in this file.
impl AgentRemote {
    /// The mode Claude Code's footer shows now; `None` when its input box is
    /// not on screen (a menu or a dialog is up).
    pub fn permission_mode(&self, agent: &HerdrAgent) -> Result<Option<String>> {
        Ok(live_mode(&self.screen(agent)?))
    }

    /// The mode and effort Claude Code shows now, from one read of its
    /// screen; `None` when its input box is not on screen. `tries` reads
    /// again while a menu or a question is still closing (Kotlin's default
    /// is 1).
    pub fn live_settings(
        &self,
        agent: &HerdrAgent,
        tries: i32,
    ) -> Result<Option<ClaudeLiveSettings>> {
        self.wait_for(agent, tries, |screen| {
            live_mode(screen).map(|mode| ClaudeLiveSettings {
                mode,
                effort: ClaudeScreens::effort_indicator(screen),
                background: ClaudeScreens::background(screen)
                    .unwrap_or(ClaudeScreensBackground::NONE),
            })
        })
    }

    /// Presses Shift+Tab until the footer shows `mode`. False when a whole
    /// round passes without it: Claude Code offers Bypass only when it was
    /// started with it allowed.
    pub fn switch_permission_mode(&self, agent: &HerdrAgent, mode: &str) -> Result<bool> {
        self.require_not_blocked(agent)?;
        let mut current = self.permission_mode(agent)?.ok_or_else(menu_up)?;
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..ClaudeScreens::MODE_CYCLE.len() + 1 {
            if current == mode {
                return Ok(true);
            }
            if seen.contains(&current) {
                return Ok(false);
            }
            seen.push(current.clone());
            self.send_keys(agent, &["shift+tab".to_string()])?;
            let before = current.clone();
            current = self
                .wait_for(agent, 10, |screen| {
                    live_mode(screen).filter(|it| *it != before)
                })?
                .ok_or_else(menu_up)?;
        }
        Ok(current == mode)
    }

    /// Picks `alias` (`opus`, `sonnet`, `haiku`, `fable`) in Claude Code's
    /// `/model` picker for this session only.
    pub fn switch_model(&self, agent: &HerdrAgent, alias: &str) -> Result<ClaudeSwitchOutcome> {
        self.open_picker(agent, "/model")?;
        let mut picker = self
            .wait_for(agent, 10, ClaudeScreens::model_picker)?
            .ok_or_else(menu_up)?;
        let target = match picker.index_of_model(alias) {
            Some(target) if picker.offers_session_only => target,
            _ => {
                let _ = self.send_keys(agent, &["esc".to_string()]);
                return Err(AgentError::herdr(
                    ClaudeLiveSwitch::CHOICE_MISSING,
                    format!("Claude Code's menu has no \"{alias}\""),
                ));
            }
        };
        let is_current = usize::try_from(target)
            .ok()
            .and_then(|index| picker.rows.get(index))
            .is_some_and(|row| row.is_current);
        if is_current {
            // Already the session's model, whatever the log said last.
            self.send_keys(agent, &["esc".to_string()])?;
            return Ok(ClaudeSwitchOutcome::Done {
                effort: picker.effort,
            });
        }
        for _ in 0..3 {
            let Some(at) = picker.cursor else {
                break;
            };
            if at == target {
                break;
            }
            self.send_keys(agent, &ClaudeScreens::moves(at, target, "up", "down"))?;
            picker = self
                .wait_for(agent, 10, |screen| {
                    ClaudeScreens::model_picker(screen).filter(|it| it.cursor != Some(at))
                })?
                .unwrap_or(picker);
        }
        if picker.cursor != Some(target) {
            return Err(self.give_up(agent));
        }
        self.send_keys(agent, &["s".to_string()])?;
        self.after_pick(agent, picker.effort.as_deref())
    }

    /// Sets `level` (`low` … `max`) in Claude Code's `/effort` slider for
    /// this session only.
    pub fn switch_effort(&self, agent: &HerdrAgent, level: &str) -> Result<ClaudeSwitchOutcome> {
        self.open_picker(agent, "/effort")?;
        let mut slider = self
            .wait_for(agent, 10, ClaudeScreens::effort_slider)?
            .ok_or_else(menu_up)?;
        let target = match slider.levels.iter().position(|it| it == level) {
            Some(target) if slider.offers_session_only => target as i32,
            _ => {
                let _ = self.send_keys(agent, &["esc".to_string()]);
                return Err(AgentError::herdr(
                    ClaudeLiveSwitch::CHOICE_MISSING,
                    format!("Claude Code's menu has no \"{level}\""),
                ));
            }
        };
        if slider.selected == Some(target) {
            self.send_keys(agent, &["esc".to_string()])?;
            return Ok(ClaudeSwitchOutcome::Done {
                effort: Some(level.to_string()),
            });
        }
        for _ in 0..3 {
            if slider.selected == Some(target) {
                break;
            }
            let before = slider.selected;
            // From automatic (no mark) the slider is walked down to its first level.
            let keys = match before {
                Some(at) => ClaudeScreens::moves(at, target, "left", "right"),
                None => vec!["left".to_string(); slider.levels.len()],
            };
            self.send_keys(agent, &keys)?;
            slider = self
                .wait_for(agent, 10, |screen| {
                    ClaudeScreens::effort_slider(screen).filter(|it| it.selected != before)
                })?
                .unwrap_or(slider);
        }
        if slider.selected != Some(target) {
            return Err(self.give_up(agent));
        }
        self.send_keys(agent, &["s".to_string()])?;
        self.after_pick(agent, Some(level))
    }

    /// Answers the question a switch brought up, by the choice's digit.
    /// Claude Code's "No, go back" goes back to the picker it came from; that
    /// is closed without a pick, as Esc does at the desk, so Claude Code is at
    /// its prompt again either way.
    pub fn answer(&self, agent: &HerdrAgent, key: &str) -> Result<()> {
        self.send_keys(agent, &[key.to_string()])?;
        let back_in_picker = self.wait_for(agent, 10, |screen| {
            if ClaudeScreens::question(screen).is_some() {
                // Still closing.
                None
            } else if ClaudeInputBox::parse(screen).is_some() {
                Some(false)
            } else if ClaudeScreens::model_picker(screen).is_some()
                || ClaudeScreens::effort_slider(screen).is_some()
            {
                Some(true)
            } else {
                None
            }
        })?;
        if back_in_picker == Some(true) {
            self.send_keys(agent, &["esc".to_string()])?;
        }
        Ok(())
    }

    /// Ends Claude Code in its pane with `/exit` and starts it again on the
    /// same session with `options` on its command line: what a person does at
    /// the desk to turn on something Claude Code takes only at start (Bypass
    /// permissions). The conversation carries on.
    pub fn restart(
        &self,
        agent: &HerdrAgent,
        session_id: &str,
        options: &AgentStartOptions,
        label: &str,
    ) -> Result<HerdrAgent> {
        self.require_idle_and_empty(agent)?;
        if agent.known_by_process() {
            let arguments =
                HerdrCLI::agent_arguments(AgentKind::Claude, Some(session_id), options, None);
            return self.restart_in_terminal(
                agent,
                AgentKind::Claude,
                session_id,
                &arguments,
                agent.cwd.as_deref(),
                label,
            );
        }
        let herdr = self.cli(agent)?;
        HerdrReply::check(&self.run(&herdr.prompt(agent.target(), "/exit"), 20)?)?;
        let mut gone = false;
        for _ in 0..40 {
            sleep(Duration::from_millis(250));
            let Ok(agents) = self
                .run(&herdr.agent_list(), 12)
                .and_then(|output| HerdrReply::agents(&output))
            else {
                continue;
            };
            if agents.iter().all(|it| it.pane_id != agent.pane_id) {
                gone = true;
                break;
            }
        }
        if !gone {
            return Err(AgentError::herdr(
                ClaudeLiveSwitch::RESTART_FAILED,
                "Claude Code did not exit, so it was not restarted",
            ));
        }
        let arguments =
            HerdrCLI::agent_arguments(AgentKind::Claude, Some(session_id), options, None);
        let started = self.start_agent(
            &herdr,
            &HerdrCLI::agent_name(session_id),
            AgentKind::Claude,
            &agent.pane_id,
            &arguments,
            Some(session_id),
        );
        match started {
            Ok(started) => Ok(started),
            Err(error) => {
                // The pane closed with Claude Code (it was the pane's own command): a new one.
                let Some(cwd) = agent.cwd.as_deref() else {
                    return Err(error);
                };
                self.start(
                    AgentKind::Claude,
                    cwd,
                    label,
                    Some(session_id),
                    None,
                    options,
                )
            }
        }
    }

    /// What each Claude Code runs in the background, by agent id, from one
    /// read of the bottom of their screens. An agent whose screen shows no
    /// input box (a dialog is up) is left out. Kotlin's `herdr == null` is
    /// `!host.uses_herdr()`.
    pub fn backgrounds(
        &self,
        agents: &[HerdrAgent],
    ) -> Result<IndexMap<String, ClaudeScreensBackground>> {
        if !self.host.uses_herdr() || agents.is_empty() {
            return Ok(IndexMap::new());
        }
        let screens = HerdrReply::screen_bottoms(
            &self.run(&HerdrCLI::screen_bottoms(agents, 24, false), 15)?,
        );
        Ok(screens
            .iter()
            .filter_map(|(id, screen)| ClaudeScreens::background(screen).map(|it| (id.clone(), it)))
            .collect())
    }

    /// What the screens of agents that ended their turn say, in one `exec`,
    /// by agent id: how much each runs in the background, and whether a Codex
    /// waits at a picker Herdr reads as idle. A list shows these.
    pub fn resting_screens(
        &self,
        agents: &[HerdrAgent],
    ) -> Result<IndexMap<String, AgentRestingScreen>> {
        if !self.host.uses_herdr() || agents.is_empty() {
            return Ok(IndexMap::new());
        }
        let screens = HerdrReply::screen_bottoms(
            &self.run(&HerdrCLI::screen_bottoms(agents, 24, false), 15)?,
        );
        let mut found: IndexMap<String, AgentRestingScreen> = IndexMap::new();
        for agent in agents {
            let id = agent.id();
            let Some(screen) = screens.get(&id) else {
                continue;
            };
            match agent.kind() {
                Some(AgentKind::Claude) => {
                    let Some(work) = ClaudeScreens::background(screen) else {
                        continue;
                    };
                    found.insert(
                        id,
                        AgentRestingScreen {
                            background: work.count(),
                            asking: false,
                        },
                    );
                }
                Some(AgentKind::Codex) => {
                    let look = CodexScreens::look(screen);
                    found.insert(
                        id,
                        AgentRestingScreen {
                            background: look.background.unwrap_or(0),
                            asking: look.dialog.is_some(),
                        },
                    );
                }
                // Its trust question, which Herdr reads as idle.
                Some(AgentKind::Grok) => {
                    found.insert(
                        id,
                        AgentRestingScreen {
                            background: 0,
                            asking: GrokScreens::dialog(screen).is_some(),
                        },
                    );
                }
                Some(AgentKind::Agy) | None => continue,
            }
        }
        Ok(found)
    }

    // ---- Steps ----

    /// Types a slash command into an idle Claude Code whose box is empty. A
    /// box with text in it is left alone: the command would join that text.
    fn open_picker(&self, agent: &HerdrAgent, command: &str) -> Result<()> {
        self.require_idle_and_empty(agent)?;
        self.r#type(agent, command)
    }

    fn require_idle_and_empty(&self, agent: &HerdrAgent) -> Result<()> {
        let now = self.current(agent)?;
        if !now.status.accepts_prompt() {
            return Err(AgentError::herdr(
                HerdrError::AGENT_BLOCKED,
                "Claude Code is busy",
            ));
        }
        let input = self.input_box(agent)?.ok_or_else(menu_up)?;
        if !input.is_empty() {
            return Err(AgentError::herdr(
                HerdrError::INPUT_NOT_EMPTY,
                "Claude Code's input box holds text",
            ));
        }
        Ok(())
    }

    fn require_not_blocked(&self, agent: &HerdrAgent) -> Result<()> {
        let now = self.current(agent)?;
        if now.status == HerdrAgentStatus::Blocked {
            return Err(AgentError::herdr(
                HerdrError::AGENT_BLOCKED,
                "Claude Code is waiting at a question",
            ));
        }
        Ok(())
    }

    /// After `s`: the picker closes, or Claude Code asks first.
    fn after_pick(&self, agent: &HerdrAgent, effort: Option<&str>) -> Result<ClaudeSwitchOutcome> {
        let outcome = self.wait_for(agent, 15, |screen| {
            if let Some(question) = ClaudeScreens::question(screen) {
                return Some(ClaudeSwitchOutcome::Question {
                    question,
                    effort: effort.map(str::to_string),
                });
            }
            ClaudeInputBox::parse(screen).map(|_| ClaudeSwitchOutcome::Done {
                effort: effort.map(str::to_string),
            })
        })?;
        outcome.ok_or_else(|| self.give_up(agent))
    }

    /// The picker did not do what was asked: it is closed without a pick.
    /// Kotlin's `giveUp` throws; this returns the error to throw.
    fn give_up(&self, agent: &HerdrAgent) -> AgentError {
        let _ = self.send_keys(agent, &["esc".to_string()]);
        menu_up()
    }

    /// Reads the screen until `parse` finds what it looks for; `None` when it
    /// never does. The agent redraws a moment after a key lands. Kotlin's
    /// `tries` defaults to 10.
    fn wait_for<T>(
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

fn live_mode(screen: &str) -> Option<String> {
    ClaudeInputBox::parse(screen)?;
    // A footer that names no mode is Manual, as versions before 2.1.3xx draw it.
    Some(ClaudeScreens::permission_mode(screen).unwrap_or_else(|| "default".to_string()))
}

fn menu_up() -> AgentError {
    AgentError::herdr(
        ClaudeLiveSwitch::MENU_MISSING,
        "Claude Code did not show its menu",
    )
}
