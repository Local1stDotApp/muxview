use crate::prelude::*;
use std::fmt;
use std::thread::sleep;
use std::time::Duration;

/// What Claude Code's screen shows about the running session.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClaudeLiveSettings {
    pub mode: String,
    /// `None` when Claude Code shows no effort (automatic).
    pub effort: Option<String>,
}

impl ClaudeLiveSettings {
    /// What `screen` shows; `None` without an input box on it (a menu or a
    /// dialog is up), or without a footer that says something of the mode.
    pub fn read(screen: &str) -> Option<ClaudeLiveSettings> {
        ClaudeInputBox::parse(screen)?;
        let mode = ClaudeScreens::permission_mode(screen);
        if mode.is_none() && ClaudeScreens::hides_mode(screen) {
            return None;
        }
        Some(ClaudeLiveSettings {
            // A footer that names no mode is Manual, as versions before
            // 2.1.3xx draw it.
            mode: mode.unwrap_or_else(|| "default".to_string()),
            effort: ClaudeScreens::effort_indicator(screen),
        })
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
/// saves. Every call blocks.
///
/// Errors are `HerdrError`s with these codes, or Herdr's own; the screen puts
/// them in words.
pub struct ClaudeLiveSwitch;

impl ClaudeLiveSwitch {
    /// The models Claude Code's `/model` lists by name.
    pub const MODELS: &[&str] = &["opus", "sonnet", "haiku", "fable"];

    /// Claude Code's menu, or its input box, did not show when expected;
    /// nothing was changed.
    pub const MENU_MISSING: &str = "menu_missing";

    /// The menu has no row for the pick; nothing was changed.
    pub const CHOICE_MISSING: &str = "choice_missing";

    /// Claude Code did not exit for a restart; nothing was started.
    pub const RESTART_FAILED: &str = "restart_failed";

    /// Claude Code works, or waits for work in the background, so it was not
    /// restarted. (At a question a switch fails with
    /// `HerdrError::AGENT_BLOCKED`.)
    pub const AGENT_BUSY: &str = "agent_busy";

    pub(crate) fn busy() -> AgentError {
        AgentError::herdr(Self::AGENT_BUSY, "Claude Code is busy")
    }
}

/// An agent that ended its turn, as its screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentRestingScreen {
    /// Commands or agents it still runs in the background.
    pub background: i32,
    /// It waits at a question Herdr does not see (Codex's pickers).
    pub asking: bool,
}

// The live-switch methods of `AgentRemote`.
impl AgentRemote {
    /// The mode Claude Code's footer shows now; `None` when its input box is
    /// not on screen (a menu or a dialog is up).
    pub fn permission_mode(&self, agent: &HerdrAgent) -> Result<Option<String>> {
        Ok(live_mode(&self.screen(agent)?))
    }

    /// Presses Shift+Tab until the footer shows `mode`. False when a whole
    /// round passes without it: Claude Code offers Bypass only when it was
    /// started with it allowed.
    ///
    /// The keys go out in one script on the server, each once the footer was
    /// seen to name a mode right before it. A key sent from here lands a round
    /// trip after the look it rests on: a plan or an edit that asks meanwhile
    /// takes Shift+Tab as its approval, and on the way from one mode to another
    /// a turn would run for as long in those between, Bypass among them.
    pub fn switch_permission_mode(&self, agent: &HerdrAgent, mode: &str) -> Result<bool> {
        let _keys = self.keys_of(agent);
        self.require_not_blocked(agent)?;
        let shown = self.require_box(agent)?;
        self.lead_back(agent, shown, ClaudeScreens::way_up)?;
        let script = ClaudeScreens::mode_walk(mode);
        let output = self.at_screen(agent, &["shift+tab".to_string()], &script, 45)?;
        let last = AgentText::lines(&output, true).pop().unwrap_or_default();
        match last.strip_prefix(ClaudeScreens::MODE_WALKED).map(str::trim) {
            Some(reached) if !reached.is_empty() => Ok(reached == mode),
            // What Claude Code asks meanwhile has taken the box's place.
            _ => Err(no_box(&self.look_again(agent)?)),
        }
    }

    /// Picks `alias` (`opus`, `sonnet`, `haiku`, `fable`) in Claude Code's
    /// `/model` picker for this session only.
    pub fn switch_model(&self, agent: &HerdrAgent, alias: &str) -> Result<ClaudeSwitchOutcome> {
        self.in_picker(agent, "/model", |menu| {
            let mut picker = menu.shows(OPENS, ClaudeScreens::model_picker, |_| true)?;
            let missing = || choice_missing(format!("\"{alias}\""));
            if !picker.offers_session_only {
                return Err(missing());
            }
            let mut seen: Vec<i32> = Vec::new();
            for _ in 0..20 {
                let at = picker.cursor.ok_or_else(menu_up)?;
                let next = match picker.index_of_model(alias) {
                    // Already the session's model, whatever the log said last.
                    Some(target) if picker.rows[target as usize].is_current => {
                        return Ok(Picked::Before(picker.effort));
                    }
                    Some(target) if target == at => {
                        menu.press(&["s".to_string()])?;
                        return Ok(Picked::Now(picker.effort));
                    }
                    Some(target) => target,
                    None => {
                        // A low window has no room for all the rows: down to the
                        // next one that it keeps out of sight, until none is new.
                        // Under the last comes the first again.
                        let known = seen.len();
                        for row in &picker.rows {
                            if !seen.contains(&row.number) {
                                seen.push(row.number);
                            }
                        }
                        if !picker.is_cut || seen.len() == known {
                            return Err(missing());
                        }
                        picker.rows.len() as i32
                    }
                };
                let before = picker.chosen();
                menu.press(&ClaudeScreens::moves(at, next, "up", "down"))?;
                picker = menu.shows(MOVES, ClaudeScreens::model_picker, |it| {
                    it.chosen() != before
                })?;
            }
            Err(menu_up())
        })
    }

    /// Sets `level` (`low` … `max`) in Claude Code's `/effort` slider for
    /// this session only.
    pub fn switch_effort(&self, agent: &HerdrAgent, level: &str) -> Result<ClaudeSwitchOutcome> {
        self.in_picker(agent, "/effort", |menu| {
            let mut slider = menu
                .opens(ClaudeScreens::effort_slider)?
                .ok_or_else(menu_up)?;
            let target = slider
                .levels
                .iter()
                .position(|it| it == level)
                .filter(|_| slider.offers_session_only)
                .map(|at| at as i32)
                .ok_or_else(|| choice_missing(format!("\"{level}\"")))?;
            let effort = Some(level.to_string());
            if slider.selected == Some(target) {
                return Ok(Picked::Before(effort));
            }
            for _ in 0..3 {
                let before = slider.selected;
                // From automatic (no mark) the slider is walked down to its
                // first level.
                let keys = match before {
                    Some(at) => ClaudeScreens::moves(at, target, "left", "right"),
                    None => vec!["left".to_string(); slider.levels.len()],
                };
                menu.press(&keys)?;
                slider = menu.shows(MOVES, ClaudeScreens::effort_slider, |it| {
                    it.selected != before
                })?;
                if slider.selected == Some(target) {
                    menu.press(&["s".to_string()])?;
                    return Ok(Picked::Now(effort));
                }
            }
            Err(menu_up())
        })
    }

    /// Turns Ultracode on or off with the switch beside Claude Code's
    /// `/effort` slider, for this session only; the effort stays as it was.
    /// A Claude Code without the switch (on a model that can't, or with
    /// workflows turned off) fails with `CHOICE_MISSING`.
    pub fn switch_ultracode(&self, agent: &HerdrAgent, on: bool) -> Result<ClaudeSwitchOutcome> {
        self.in_picker(agent, "/effort", |menu| {
            let slider = menu
                .opens(ClaudeScreens::effort_slider)?
                .ok_or_else(menu_up)?;
            let effort = slider.level().map(str::to_string);
            let missing = || choice_missing("switch for Ultracode");
            let is_on = menu.opens(ClaudeScreens::ultracode_switch)?;
            let is_on = is_on.filter(|_| slider.offers_session_only);
            if is_on.ok_or_else(missing)? == on {
                return Ok(Picked::Before(effort));
            }
            menu.press(&["tab".to_string()])?;
            if menu.shows(MOVES, ClaudeScreens::ultracode_switch, |&it| it == on)? != on {
                return Err(menu_up());
            }
            menu.press(&["s".to_string()])?;
            Ok(Picked::Now(effort))
        })
    }

    /// Answers the question a switch brought up, by the choice's digit.
    /// Claude Code's "No, go back" goes back to the picker it came from; that
    /// is closed without a pick, as Esc does at the desk, so Claude Code is at
    /// its prompt again either way. A question answered at the desk meanwhile
    /// is gone, and nothing is typed.
    pub fn answer(&self, agent: &HerdrAgent, key: &str) -> Result<()> {
        let _keys = self.keys_of(agent);
        let asked = ClaudeScreens::question(&ClaudeInputBox::plain_text(&self.look_again(agent)?))
            .ok_or_else(menu_up)?;
        let still = |shown: &str| ClaudeScreens::question(shown).as_ref() == Some(&asked);
        if !self.press_at(agent, &asked.title, &[key.to_string()], still)? {
            return Err(menu_up());
        }
        // Still closing while the question shows.
        self.wait_for(agent, MOVES, false, |shown| {
            let gone = ClaudeScreens::question(shown).is_none();
            (gone && ClaudeScreens::front(shown).is_some() || has_box(shown)).then_some(())
        })?;
        self.close_picker(agent)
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
        let _keys = self.keys_of(agent);
        // `/exit` would end the turn, and what runs in the background. What the
        // screen doesn't show of that, Claude Code asks about (see `stays`).
        if !self.current(agent)?.status.accepts_prompt() {
            return Err(ClaudeLiveSwitch::busy());
        }
        // The row of an agent that has ended stays while the desk looks at it.
        self.to_own_box(agent, self.look_again(agent)?)?;
        let shown = self.require_empty(agent)?;
        if ClaudeScreens::background(&shown).is_some_and(|work| work.count() > 0) {
            return Err(ClaudeLiveSwitch::busy());
        }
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
        for attempt in 1..=40 {
            sleep(Duration::from_millis(250));
            if attempt % 4 == 0 && self.stays(agent) {
                return Err(ClaudeLiveSwitch::busy());
            }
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
            self.leave_sessions(agent);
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
                // The pane closed with Claude Code (it was the pane's own
                // command): a new one.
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
        let screens =
            HerdrReply::screen_bottoms(&self.run(&HerdrCLI::screen_bottoms(agents, 24, true), 15)?);
        let mut found: IndexMap<String, AgentRestingScreen> = IndexMap::new();
        for agent in agents {
            let id = agent.id();
            let Some(coloured) = screens.get(&id) else {
                continue;
            };
            let screen = &ClaudeInputBox::plain_text(coloured);
            match agent.kind() {
                Some(AgentKind::Claude) => {
                    let Some(work) = ClaudeScreens::background(coloured) else {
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

    /// Opens a picker with its slash command in a Claude Code whose box is
    /// empty, and lets `pick` pick in it. It opens during a turn too, and the
    /// turn goes on (everywhere since 2.1.243). A pick that fails leaves
    /// neither the picker behind, over what the turn may ask next, nor a word
    /// in the box.
    fn in_picker(
        &self,
        agent: &HerdrAgent,
        command: &str,
        pick: impl FnOnce(&mut Menu) -> Result<Picked>,
    ) -> Result<ClaudeSwitchOutcome> {
        let _keys = self.keys_of(agent);
        self.require_not_blocked(agent)?;
        let mut menu = Menu {
            remote: self,
            agent,
            shown: self.require_empty(agent)?,
        };
        let outcome = self
            .r#type(agent, command)
            .and_then(|()| pick(&mut menu))
            .and_then(|picked| match picked {
                Picked::Before(effort) => {
                    self.close_picker(agent)?;
                    Ok(ClaudeSwitchOutcome::Done { effort })
                }
                Picked::Now(effort) => self.after_pick(agent, effort),
            });
        if outcome.is_err() {
            let _ = self.back_out(agent);
            let _ = self.take_back(agent, &[command, "s"]);
        }
        outcome
    }

    /// Leaves the menus of a switch that failed. A question among them, whose
    /// answers a low window may have no room for, takes Esc as "No, go back".
    fn back_out(&self, agent: &HerdrAgent) -> Result<()> {
        let shown = self.look_again(agent)?;
        self.lead_back(agent, shown, |shown| {
            Some(ClaudeWayBack {
                keys: vec!["esc".to_string()],
                seen: ClaudeScreens::words_in_front(shown).filter(|_| Menu::is_up(shown))?,
                drops_draft: false,
            })
        })?;
        Ok(())
    }

    /// Closes the picker of a switch without a pick, if one is up.
    fn close_picker(&self, agent: &HerdrAgent) -> Result<()> {
        let shown = self.look_again(agent)?;
        self.lead_back(agent, shown, |shown| {
            ClaudeScreens::way_out(shown).filter(|_| ClaudeScreens::switch_menu(shown))
        })?;
        Ok(())
    }

    /// Takes what was typed for a picker out of the box, where it went instead.
    fn take_back(&self, agent: &HerdrAgent, typed: &[&str]) -> Result<()> {
        let held = AgentScreens::input_box(
            AgentKind::Claude,
            &self.look_again(agent)?,
            !agent.screen_has_colours(),
        );
        match held.filter(|held| typed.contains(&held.text.trim())) {
            Some(held) => self.send_keys(agent, &held.clearing_keys()),
            None => Ok(()),
        }
    }

    /// Claude Code's screen once its box has the keys; what the desk left open
    /// over it is closed for that. Something typed into the list of sessions is
    /// left alone.
    fn require_box(&self, agent: &HerdrAgent) -> Result<String> {
        let shown = self.look_again(agent)?;
        let shown = self.lead_back(agent, shown, |shown| {
            ClaudeScreens::way_out(shown).filter(|step| !step.drops_draft)
        })?;
        if has_box(&shown) {
            Ok(shown)
        } else {
            Err(no_box(&shown))
        }
    }

    /// `require_box`, with nothing typed in the box: a slash command would join
    /// that. What a client took back from it is cleared, as a message would.
    fn require_empty(&self, agent: &HerdrAgent) -> Result<String> {
        let shown = self.require_box(agent)?;
        let plain = !agent.screen_has_colours();
        let Some(held) = AgentScreens::input_box(AgentKind::Claude, &shown, plain) else {
            return Err(not_empty());
        };
        if held.is_empty() {
            return Ok(shown);
        }
        if !self.is_taken_back(agent, &held) {
            return Err(not_empty());
        }
        self.empty_input_box(agent)?;
        self.require_box(agent)
    }

    fn require_not_blocked(&self, agent: &HerdrAgent) -> Result<()> {
        let now = self.current(agent)?;
        if now.status == HerdrAgentStatus::Blocked
            && !Self::has_panel_open(&self.look_again(agent)?)
        {
            return Err(asking());
        }
        Ok(())
    }

    /// After `s`: the picker closes, or Claude Code asks first.
    fn after_pick(
        &self,
        agent: &HerdrAgent,
        effort: Option<String>,
    ) -> Result<ClaudeSwitchOutcome> {
        let mut last = String::new();
        let question = self.wait_for(agent, PICKS, true, |shown| {
            last = ClaudeInputBox::plain_text(shown);
            let question = ClaudeScreens::question(&last);
            (question.is_some() || has_box(&last)).then_some(question)
        })?;
        if let Some(Some(question)) = question {
            return Ok(ClaudeSwitchOutcome::Question { question, effort });
        }
        // The key came too late for the picker, and is in the box now.
        let missed = ClaudeInputBox::parse(&last).is_some_and(|held| held.text == "s");
        if missed || ClaudeScreens::switch_menu(&last) {
            return Err(menu_up());
        }
        // With the box out of sight, what the turn asks meanwhile (a
        // permission) came up where the picker was.
        Ok(ClaudeSwitchOutcome::Done { effort })
    }
}

/// How long a slash command may take to open its picker, the picker to follow
/// its arrow keys, and Claude Code to close it on a pick, or to ask.
const OPENS: Duration = Duration::from_secs(5);
const MOVES: Duration = Duration::from_secs(2);
const PICKS: Duration = Duration::from_secs(3);

/// What came of a pick in a picker, with the effort the session runs at then.
enum Picked {
    /// The session has it already: no key was pressed for it.
    Before(Option<String>),
    /// `s` was pressed on it.
    Now(Option<String>),
}

/// The picker a switch goes through, as the last look at the agent showed it.
struct Menu<'a> {
    remote: &'a AgentRemote,
    agent: &'a HerdrAgent,
    shown: String,
}

impl Menu<'_> {
    /// Whether the picker is up, moments after it opened: any panel that shows
    /// no more than its middle is taken for it.
    fn is_up(shown: &str) -> bool {
        ClaudeScreens::switch_menu(shown) || ClaudeScreens::shows_a_middle(shown)
    }

    /// Looks until `done` holds for the screen, for `time` at the most.
    fn wait(&mut self, time: Duration, done: impl Fn(&str) -> bool) -> Result<()> {
        self.remote.wait_for(self.agent, time, false, |shown| {
            self.shown = shown.to_string();
            done(shown).then_some(())
        })?;
        Ok(())
    }

    /// What `read` makes of the picker, once `done` holds for it or else after
    /// `time`. Fails when that is nothing: the picker is not there, or not any
    /// more.
    fn shows<T>(
        &mut self,
        time: Duration,
        read: impl Fn(&str) -> Option<T>,
        done: impl Fn(&T) -> bool,
    ) -> Result<T> {
        self.wait(time, |shown| read(shown).is_some_and(|it| done(&it)))?;
        read(&self.shown).ok_or_else(menu_up)
    }

    /// What `read` finds in the picker once it is up. A low window has no room
    /// for all of it: Down brings the rest into sight, a line at a time.
    fn opens<T>(&mut self, read: impl Fn(&str) -> Option<T>) -> Result<Option<T>> {
        self.wait(OPENS, |shown| {
            read(shown).is_some() || ClaudeScreens::part_shown(shown).is_some()
        })?;
        for _ in 0..8 {
            let part = ClaudeScreens::part_shown(&self.shown);
            if read(&self.shown).is_some() || part.is_none() {
                break;
            }
            // By two, and three are in sight at the least.
            self.press(&["down".to_string(), "down".to_string()])?;
            self.wait(MOVES, |shown| ClaudeScreens::part_shown(shown) != part)?;
        }
        Ok(read(&self.shown))
    }

    /// Presses `keys` in the picker, unless it is gone by then: at the box,
    /// Left opens the list of sessions, and `s` is typed.
    fn press(&self, keys: &[String]) -> Result<()> {
        let words = ClaudeScreens::words_in_front(&self.shown);
        let words = words.filter(|_| Self::is_up(&self.shown));
        let words = words.ok_or_else(menu_up)?;
        if self
            .remote
            .press_at(self.agent, &words, keys, Self::is_up)?
        {
            Ok(())
        } else {
            Err(menu_up())
        }
    }
}

fn live_mode(screen: &str) -> Option<String> {
    ClaudeLiveSettings::read(screen).map(|read| read.mode)
}

/// Whether Claude Code's box has the keys on `screen`.
fn has_box(screen: &str) -> bool {
    ClaudeInputBox::parse(screen).is_some()
}

/// Why it has not.
fn no_box(shown: &str) -> AgentError {
    let shown = ClaudeInputBox::plain_text(shown);
    if ClaudeScreens::way_out(&shown).is_some_and(|step| step.drops_draft) {
        not_empty()
    } else if ClaudeScreens::front(&shown) == Some(ClaudeScreensFront::Asks) {
        asking()
    } else {
        menu_up()
    }
}

fn not_empty() -> AgentError {
    AgentError::herdr(
        HerdrError::INPUT_NOT_EMPTY,
        "Claude Code's input box holds text",
    )
}

fn choice_missing(what: impl fmt::Display) -> AgentError {
    AgentError::herdr(
        ClaudeLiveSwitch::CHOICE_MISSING,
        format!("Claude Code's menu has no {what}"),
    )
}

fn asking() -> AgentError {
    AgentError::herdr(
        HerdrError::AGENT_BLOCKED,
        "Claude Code is waiting at a question",
    )
}

fn menu_up() -> AgentError {
    AgentError::herdr(
        ClaudeLiveSwitch::MENU_MISSING,
        "Claude Code did not show its menu",
    )
}
