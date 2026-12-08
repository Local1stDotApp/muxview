//! Switching a running session's permissions, model and effort from the
//! page, with the agent's own keys and pickers as the apps do (the core's
//! `ClaudeLiveSwitch`, `CodexLiveSwitch` and `AgentLiveSwitch`), as the
//! Kotlin server's `Switching.kt` does. These calls write nothing
//! themselves: Claude Code's and Codex's picks hold for the session only,
//! and where Grok Build or the Antigravity CLI saves a switch as its
//! default, the page asks first.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use http::StatusCode;
use muxview_core::json::JsonVal;
use muxview_core::{
    AgentError, AgentKind, AgentLiveChoice, AgentLiveLook, AgentLiveOutcome, AgentLiveStep,
    AgentLiveSwitch, AgentRemote, AgentStartOptions, ClaudeLiveSettings, ClaudeLiveSwitch,
    ClaudeScreens, ClaudeScreensQuestion, ClaudeSwitchOutcome, CodexPickStep, CodexScreensFooter,
    CodexScreensPicker, HerdrAgent, HerdrCLI, HerdrError, Result, kt,
};

use crate::api::{
    Call, WebError, WebResult, WebState, body, denied, handled, io, take_utf16, target,
};
use crate::hosts::{Host, terminal_id};
use crate::http::Reply;
use crate::{obj, views};

/// A picker's step as the page is shown it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Codex(CodexScreensPicker),
    Live(AgentLiveStep),
}

/// A picker step shown to the page, and the titles of the steps before it
/// in the same picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub token: i32,
    pub step: Step,
    pub titles: Vec<String>,
}

/// One switch at a time on each agent, and the picker step each agent
/// shows the page.
#[derive(Default)]
pub struct Switches {
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    steps: Mutex<HashMap<String, Shown>>,
    tokens: AtomicI32,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Switches {
    /// The models Claude Code's `/model` picker lists by name.
    pub const CLAUDE_MODELS: &'static [&'static str] = &["opus", "sonnet", "haiku", "fable"];

    fn key(host: &Host, agent: &HerdrAgent) -> String {
        format!("{}|{}", host.config.id, agent.id())
    }

    /// One switch at a time on an agent: the keys of two must not mix.
    pub async fn one<T>(
        &self,
        host: &Host,
        agent: &HerdrAgent,
        block: impl Future<Output = T>,
    ) -> T {
        let held = lock(&self.locks)
            .entry(Self::key(host, agent))
            .or_default()
            .clone();
        let _turn = held.lock().await;
        block.await
    }

    /// Keeps `step` as what the page shows now, and returns it as the page
    /// reads it.
    pub fn show(
        &self,
        host: &Host,
        agent: &HerdrAgent,
        step: Step,
        titles: Vec<String>,
    ) -> JsonVal {
        let token = self.tokens.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        let shown = Shown {
            token,
            step,
            titles,
        };
        let json = Self::step_json(&shown);
        lock(&self.steps).insert(Self::key(host, agent), shown);
        json
    }

    /// The step the page picks from, while it is the one shown last.
    pub fn shown(&self, host: &Host, agent: &HerdrAgent, token: Option<i32>) -> Option<Shown> {
        lock(&self.steps)
            .get(&Self::key(host, agent))
            .filter(|shown| Some(shown.token) == token)
            .cloned()
    }

    pub fn forget(&self, host: &Host, agent: &HerdrAgent) {
        lock(&self.steps).remove(&Self::key(host, agent));
    }

    /// What can be switched in a running session of `kind`, by the names
    /// the apps use.
    pub fn choices(kind: AgentKind) -> JsonVal {
        match kind {
            AgentKind::Claude => obj! {
                "modes" => AgentStartOptions::MODES,
                "models" => Self::CLAUDE_MODELS,
                "efforts" => AgentStartOptions::EFFORTS,
            },
            AgentKind::Codex => obj! { "modes" => AgentStartOptions::CODEX_MODES },
            AgentKind::Grok | AgentKind::Agy => obj! { "modes" => kind.live_modes() },
        }
    }

    pub fn claude(read: &ClaudeLiveSettings) -> JsonVal {
        obj! {
            "mode" => &read.mode,
            "effort" => read.effort.as_deref(),
            "background" => read.background.count(),
        }
    }

    pub fn codex(read: &CodexScreensFooter) -> JsonVal {
        obj! {
            "model" => &read.model,
            "effort" => read.effort.as_deref(),
            "plan" => read.plan,
        }
    }

    /// A Grok Build's or an Antigravity CLI's look, with the file each
    /// switch makes it save in from here: the page asks before one does.
    pub fn look(kind: AgentKind, read: Option<&AgentLiveLook>) -> JsonVal {
        let mode = read.map(|read| read.mode.as_str());
        let mut modes = muxview_core::json::JsonValObj::new();
        for target in kind.live_modes() {
            let saves = kind.live_mode_saves(mode, target);
            modes.insert(target.to_string(), views::IntoJson::json(saves));
        }
        obj! {
            "mode" => mode,
            "model" => read.map(|read| read.model.as_str()),
            "effort" => read.and_then(|read| read.effort.as_deref()),
            "saves" => obj! {
                "modes" => modes,
                "picker" => kind.live_switch_saves(AgentLiveSwitch::Model),
            },
        }
    }

    /// What the agent's screen shows the session runs; none while a menu or
    /// a question is up. Blocking.
    pub fn settings(
        remote: &AgentRemote,
        agent: &HerdrAgent,
        tries: i32,
    ) -> Result<Option<JsonVal>> {
        Ok(match agent.kind() {
            Some(AgentKind::Claude) => remote
                .live_settings(agent, tries)?
                .map(|read| Self::claude(&read)),
            Some(AgentKind::Codex) => remote
                .codex_footer(agent, tries)?
                .map(|read| Self::codex(&read)),
            Some(kind @ (AgentKind::Grok | AgentKind::Agy)) => {
                Some(Self::look(kind, remote.live_look(agent, tries)?.as_ref()))
            }
            None => None,
        })
    }

    pub fn step_json(shown: &Shown) -> JsonVal {
        match &shown.step {
            Step::Codex(step) => {
                let rows: Vec<JsonVal> = step
                    .rows
                    .iter()
                    .map(|row| {
                        let marks: Vec<&str> = [
                            row.is_current.then_some("(current)"),
                            row.is_default.then_some("(default)"),
                        ]
                        .into_iter()
                        .flatten()
                        .collect();
                        obj! {
                            "label" => &row.label,
                            "detail" => (!row.detail.is_empty()).then_some(row.detail.as_str()),
                            "marks" => marks.as_slice(),
                        }
                    })
                    .collect();
                obj! { "token" => shown.token, "title" => &step.title, "rows" => rows }
            }
            Step::Live(step) => {
                let rows: Vec<JsonVal> = step
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(index, label)| {
                        let current = step.current == i32::try_from(index).ok();
                        let marks: Vec<&str> = if current {
                            vec![step.mark.as_str()]
                        } else {
                            Vec::new()
                        };
                        obj! {
                            "label" => label,
                            "detail" => JsonVal::Null,
                            "marks" => marks.as_slice(),
                        }
                    })
                    .collect();
                obj! {
                    "token" => shown.token,
                    "choice" => choice_name(step.choice),
                    "rows" => rows,
                }
            }
        }
    }

    pub fn question(question: &ClaudeScreensQuestion) -> JsonVal {
        let choices: Vec<JsonVal> = question
            .choices
            .iter()
            .map(|it| obj! { "key" => &it.key, "label" => &it.label })
            .collect();
        obj! {
            "title" => &question.title,
            "message" => &question.message,
            "choices" => choices,
        }
    }

    /// Claude Code takes Bypass permissions only at start: the options and
    /// the command it would be started again with on `session_id`, with the
    /// effort and model the page shows as the session's.
    pub fn bypass_restart(session_id: &str, body: Option<&JsonVal>) -> JsonVal {
        let options = Self::restart_options(body);
        let mut words = vec![AgentKind::Claude.binary_name().to_string()];
        words.extend(HerdrCLI::agent_arguments(
            AgentKind::Claude,
            Some(session_id),
            &options,
            None,
        ));
        obj! {
            "command" => words.join(" "),
            "options" => obj! {
                "mode" => options.mode.as_deref(),
                "effort" => options.effort.as_deref(),
                "model" => options.model.as_deref(),
            },
        }
    }

    pub fn restart_options(body: Option<&JsonVal>) -> AgentStartOptions {
        let field = |key: &str| body.and_then(|body| body.get(key)).map(JsonVal::str);
        AgentStartOptions {
            mode: Some(AgentStartOptions::BYPASS_MODE.to_string()),
            effort: field("effort").filter(|it| AgentStartOptions::EFFORTS.contains(&it.as_str())),
            model: field("model").filter(|it| Self::CLAUDE_MODELS.contains(&it.as_str())),
        }
    }

    /// The session a terminal runs, for a restart on it: the address's id,
    /// or the agent's.
    pub fn session_of(id: &str, agent: &HerdrAgent) -> Option<String> {
        if terminal_id(id).is_none() {
            Some(id.to_lowercase())
        } else {
            agent.session_id.as_ref().map(|it| it.to_lowercase())
        }
    }

    /// One switch, by what it changes (`what`) to `value`. Blocking.
    pub fn switch(
        &self,
        host: &Host,
        id: &str,
        agent: &HerdrAgent,
        what: &str,
        value: &str,
        body: Option<&JsonVal>,
    ) -> Result<JsonVal> {
        let remote = &host.remote;
        let kind = agent
            .kind()
            .ok_or_else(|| menu_missing(AgentKind::Claude))?;
        match kind {
            AgentKind::Claude => match what {
                "mode" => {
                    if !AgentStartOptions::MODES.contains(&value) {
                        return Err(no_choice(kind, value));
                    }
                    if remote.switch_permission_mode(agent, value)? {
                        let settings = remote.live_settings(agent, 12)?;
                        Ok(obj! {
                            "done" => true,
                            "settings" => settings.map(|read| Self::claude(&read)),
                        })
                    } else if value != AgentStartOptions::BYPASS_MODE {
                        Err(no_choice(kind, value))
                    } else {
                        // Not offered in a round of Shift+Tab: Claude Code
                        // was not started with it allowed.
                        let bypass = match Self::session_of(id, agent) {
                            Some(session) => Self::bypass_restart(&session, body),
                            None => obj! { "needsStart" => true },
                        };
                        Ok(obj! { "bypass" => bypass })
                    }
                }
                "model" => {
                    if !Self::CLAUDE_MODELS.contains(&value) {
                        return Err(no_choice(kind, value));
                    }
                    Ok(Self::claude_outcome(&remote.switch_model(agent, value)?))
                }
                "effort" => {
                    if !AgentStartOptions::EFFORTS.contains(&value) {
                        return Err(no_choice(kind, value));
                    }
                    Ok(Self::claude_outcome(&remote.switch_effort(agent, value)?))
                }
                _ => Err(no_choice(kind, what)),
            },
            AgentKind::Codex => match what {
                // Codex's `/permissions`, as at the desk. Full Access asks
                // first, in Codex's words.
                "mode" => {
                    let label = AgentStartOptions::codex_preset_label(value)
                        .ok_or_else(|| no_choice(kind, value))?;
                    let picker = remote.open_codex_picker(agent, "/permissions")?;
                    let Some(row) = picker.index_of(&label) else {
                        let _ = remote.close_codex_picker(agent);
                        return Err(no_choice(kind, &label));
                    };
                    if picker.rows[row as usize].is_current {
                        remote.close_codex_picker(agent)?;
                        Ok(obj! { "done" => true, "settings" => JsonVal::Null })
                    } else {
                        let step = remote.pick_codex_row(agent, &picker, row)?;
                        self.codex_next(host, agent, step, vec![picker.title.clone()])
                    }
                }
                // Shift+Tab: Codex cycles Default and Plan.
                "plan" => {
                    let footer = remote.set_codex_plan(agent, value == "on")?;
                    Ok(obj! { "done" => true, "settings" => Self::codex(&footer) })
                }
                _ => Err(no_choice(kind, what)),
            },
            AgentKind::Grok | AgentKind::Agy => match what {
                "mode" => {
                    if !kind.live_modes().contains(&value) {
                        return Err(no_choice(kind, value));
                    }
                    let look = remote.set_live_mode(agent, value)?;
                    Ok(obj! { "done" => true, "settings" => Self::look(kind, Some(&look)) })
                }
                _ => Err(no_choice(kind, what)),
            },
        }
    }

    /// Opens the agent's `/model` (or, for Grok Build and the Antigravity
    /// CLI, `/effort`). Blocking.
    pub fn open_picker(&self, host: &Host, agent: &HerdrAgent, choice: &str) -> Result<JsonVal> {
        let remote = &host.remote;
        match agent.kind() {
            Some(kind @ AgentKind::Codex) => {
                if choice != "model" {
                    return Err(no_choice(kind, choice));
                }
                let picker = remote.open_codex_picker(agent, "/model")?;
                let titles = vec![picker.title.clone()];
                Ok(obj! { "step" => self.show(host, agent, Step::Codex(picker), titles) })
            }
            Some(AgentKind::Grok | AgentKind::Agy) => {
                let wanted = if choice == "effort" {
                    AgentLiveChoice::Effort
                } else {
                    AgentLiveChoice::Model
                };
                let step = remote.open_live_picker(agent, wanted)?;
                Ok(obj! { "step" => self.show(host, agent, Step::Live(step), Vec::new()) })
            }
            other => Err(no_choice(other.unwrap_or(AgentKind::Claude), choice)),
        }
    }

    /// Picks `row` of the step shown with `token`: the agent's next step,
    /// or done. Blocking.
    pub fn pick(
        &self,
        host: &Host,
        agent: &HerdrAgent,
        token: Option<i32>,
        row: i32,
    ) -> Result<JsonVal> {
        let kind = agent
            .kind()
            .ok_or_else(|| menu_missing(AgentKind::Claude))?;
        // Another step was shown since (another page), or none is: nothing is pressed.
        let shown = self
            .shown(host, agent, token)
            .ok_or_else(|| menu_missing(kind))?;
        let rows = match &shown.step {
            Step::Codex(step) => step.rows.len(),
            Step::Live(step) => step.rows.len(),
        };
        // A row the step doesn't have: nothing is pressed, and the step stays shown.
        if row < 0 || row as usize >= rows {
            return Err(no_choice(kind, &format!("row {row}")));
        }
        self.forget(host, agent);
        let remote = &host.remote;
        match shown.step {
            Step::Codex(step) => {
                let next = remote.pick_codex_row(agent, &step, row)?;
                self.codex_next(host, agent, next, shown.titles)
            }
            Step::Live(step) => match remote.pick_live_row(agent, &step, row)? {
                AgentLiveOutcome::Step { step } => {
                    Ok(obj! { "step" => self.show(host, agent, Step::Live(step), Vec::new()) })
                }
                AgentLiveOutcome::Done { look } => {
                    let look = match look {
                        Some(look) => Some(look),
                        None => remote.live_look(agent, 6)?,
                    };
                    Ok(obj! { "done" => true, "settings" => Self::look(kind, look.as_ref()) })
                }
            },
        }
    }

    /// Closes the picker without a pick, as Esc does at the desk. Blocking.
    pub fn close_picker(&self, host: &Host, agent: &HerdrAgent) -> Result<()> {
        self.forget(host, agent);
        match agent.kind() {
            Some(AgentKind::Codex) => host.remote.close_codex_picker(agent),
            Some(AgentKind::Grok | AgentKind::Agy) => host.remote.close_live_picker(agent),
            _ => Ok(()),
        }
    }

    /// After a pick in a Codex picker: its next step, or done. A step that
    /// comes back to one shown before (Cancel in the Full Access question)
    /// is closed, and nothing changes, as at the desk.
    fn codex_next(
        &self,
        host: &Host,
        agent: &HerdrAgent,
        step: CodexPickStep,
        mut titles: Vec<String>,
    ) -> Result<JsonVal> {
        match step {
            CodexPickStep::Done { footer } => Ok(obj! {
                "done" => true,
                "settings" => footer.as_ref().map(Self::codex),
            }),
            CodexPickStep::Picker { picker } => {
                if titles.contains(&picker.title) {
                    host.remote.close_codex_picker(agent)?;
                    Ok(obj! { "closed" => true })
                } else {
                    titles.push(picker.title.clone());
                    Ok(obj! { "step" => self.show(host, agent, Step::Codex(picker), titles) })
                }
            }
        }
    }

    fn claude_outcome(outcome: &ClaudeSwitchOutcome) -> JsonVal {
        match outcome {
            ClaudeSwitchOutcome::Done { effort } => {
                obj! { "done" => true, "effort" => effort.as_deref() }
            }
            // Claude Code asks before it switches ("Switch model?"); the page
            // asks in its words.
            ClaudeSwitchOutcome::Question { question, effort } => obj! {
                "question" => Self::question(question),
                "effort" => effort.as_deref(),
            },
        }
    }
}

/// Kotlin's `choice.name.lowercase()`.
fn choice_name(choice: AgentLiveChoice) -> &'static str {
    match choice {
        AgentLiveChoice::Model => "model",
        AgentLiveChoice::Window => "window",
        AgentLiveChoice::Effort => "effort",
    }
}

fn no_choice(kind: AgentKind, value: &str) -> AgentError {
    AgentError::Herdr(HerdrError {
        code: ClaudeLiveSwitch::CHOICE_MISSING.to_string(),
        message: format!("{}'s menu has no \"{value}\"", kind.display_name()),
    })
}

fn menu_missing(kind: AgentKind) -> AgentError {
    AgentError::Herdr(HerdrError {
        code: ClaudeLiveSwitch::MENU_MISSING.to_string(),
        message: format!("{} did not show its menu", kind.display_name()),
    })
}

macro_rules! target_or_answer {
    ($state:expr, $call:expr, $mutating:expr) => {{
        if let Some(answer) = denied($state, &$call, $mutating) {
            return answer;
        }
        match target($state, &$call).await {
            Ok(target) => target,
            Err(answer) => return answer,
        }
    }};
}

/// The agent running the session the path names, or `NotRunning`.
async fn running(host: &Arc<Host>, kind: AgentKind, id: &str) -> WebResult<HerdrAgent> {
    let (host, id) = (host.clone(), id.to_string());
    io(move || Ok(host.agent(kind, &id)))
        .await?
        .ok_or(WebError::NotRunning)
}

/// What Continue can start the agent with, for the menu before Continue.
pub async fn choices(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, false);
    let kind = home.kind;
    let codex = io(move || {
        Ok(if kind == AgentKind::Codex || kind == AgentKind::Grok {
            host.remote.codex_models(&home).ok().flatten()
        } else {
            None
        })
    })
    .await;
    handled(
        call,
        codex.map(|codex| {
            let choices = views::start_choices(kind, codex.as_ref());
            Reply::json(StatusCode::OK, &obj! { "choices" => choices })
        }),
    )
}

pub async fn settings(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, false);
    let id = call.param("id");
    let tries = call
        .query
        .get("tries")
        .and_then(kt::to_int_or_null)
        .map_or(1, |tries| tries.clamp(1, 12));
    let kind = home.kind;
    let read = io(move || {
        let agent = host.agent(kind, &id).ok_or(WebError::NotRunning)?;
        Ok(Switches::settings(&host.remote, &agent, tries)?)
    })
    .await;
    handled(
        call,
        read.map(|read| {
            Reply::json(
                StatusCode::OK,
                &obj! { "settings" => read, "choices" => Switches::choices(kind) },
            )
        }),
    )
}

pub async fn switch(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let body = body(&mut call).await;
    let field = |key: &str| {
        body.as_ref()
            .and_then(|body| body.get(key))
            .map(JsonVal::str)
            .unwrap_or_default()
    };
    let (what, value) = (field("what"), field("value"));
    let answer = async {
        let agent = running(&host, home.kind, &id).await?;
        let work = {
            let (switches, host, id, agent) = (
                state.switches.clone(),
                host.clone(),
                id.clone(),
                agent.clone(),
            );
            io(move || Ok(switches.switch(&host, &id, &agent, &what, &value, body.as_ref())?))
        };
        let result = state.switches.one(&host, &agent, work).await?;
        state.streams.wake(&host.config.id, home.kind, &id);
        Ok(result)
    }
    .await;
    handled(
        &call,
        answer.map(|result| Reply::json(StatusCode::OK, &result)),
    )
}

pub async fn answer(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let key = body(&mut call)
        .await
        .and_then(|body| body.get("key").map(JsonVal::str))
        .unwrap_or_default();
    let answer = async {
        let agent = running(&host, home.kind, &id).await?;
        let work = {
            let (host, agent) = (host.clone(), agent.clone());
            io(move || {
                // Only a choice of the question Claude Code shows now.
                let screen = host.remote.screen(&agent)?;
                let question = ClaudeScreens::question(&screen).ok_or(WebError::NoDialog)?;
                if !question.choices.iter().any(|it| it.key == key) {
                    return Err(WebError::NoDialog);
                }
                Ok(host.remote.answer(&agent, &key)?)
            })
        };
        state.switches.one(&host, &agent, work).await?;
        state.streams.wake(&host.config.id, home.kind, &id);
        Ok(())
    }
    .await;
    handled(
        &call,
        answer.map(|()| Reply::json(StatusCode::OK, &obj! { "ok" => true })),
    )
}

pub async fn restart(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let body = body(&mut call).await;
    let answer = async {
        if home.kind != AgentKind::Claude {
            return Err(WebError::NotRunning);
        }
        let agent = running(&host, home.kind, &id).await?;
        let session = Switches::session_of(&id, &agent).ok_or(WebError::NotRunning)?;
        let work = {
            let (host, home, session) = (host.clone(), home.clone(), session.clone());
            let agent = agent.clone();
            io(move || {
                let title = host
                    .remote
                    .session(&home, &session)?
                    .and_then(|it| it.display_title())
                    .unwrap_or_else(|| home.kind.display_name().to_string());
                let label = take_utf16(&title, 24);
                let options = Switches::restart_options(body.as_ref());
                Ok(host.remote.restart(&agent, &session, &options, &label)?)
            })
        };
        let restarted = state.switches.one(&host, &agent, work).await?;
        host.opened(home.kind, &session, &restarted);
        state.streams.wake(&host.config.id, home.kind, &id);
        Ok(restarted)
    }
    .await;
    handled(
        &call,
        answer.map(|restarted| {
            Reply::json(
                StatusCode::OK,
                &obj! { "agent" => views::agent(&restarted) },
            )
        }),
    )
}

pub async fn picker(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let choice = body(&mut call)
        .await
        .and_then(|body| body.get("choice").map(JsonVal::str))
        .unwrap_or_default();
    let answer = async {
        let agent = running(&host, home.kind, &id).await?;
        let work = {
            let (switches, host, agent) = (state.switches.clone(), host.clone(), agent.clone());
            io(move || Ok(switches.open_picker(&host, &agent, &choice)?))
        };
        state.switches.one(&host, &agent, work).await
    }
    .await;
    handled(
        &call,
        answer.map(|result| Reply::json(StatusCode::OK, &result)),
    )
}

pub async fn pick(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let body = body(&mut call).await;
    // Kotlin's `long(-1).toInt()`: the low 32 bits.
    let number = |key: &str| {
        body.as_ref()
            .and_then(|body| body.get(key))
            .map(|it| it.long_or(-1) as i32)
    };
    let (token, row) = (number("token"), number("row").unwrap_or(-1));
    let answer = async {
        let agent = running(&host, home.kind, &id).await?;
        let work = {
            let (switches, host, agent) = (state.switches.clone(), host.clone(), agent.clone());
            io(move || Ok(switches.pick(&host, &agent, token, row)?))
        };
        let result = state.switches.one(&host, &agent, work).await?;
        state.streams.wake(&host.config.id, home.kind, &id);
        Ok(result)
    }
    .await;
    handled(
        &call,
        answer.map(|result| Reply::json(StatusCode::OK, &result)),
    )
}

pub async fn close_picker(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let answer = async {
        let agent = running(&host, home.kind, &id).await?;
        let work = {
            let (switches, host, agent) = (state.switches.clone(), host.clone(), agent.clone());
            io(move || Ok(switches.close_picker(&host, &agent)?))
        };
        state.switches.one(&host, &agent, work).await?;
        state.streams.wake(&host.config.id, home.kind, &id);
        Ok(())
    }
    .await;
    handled(
        call,
        answer.map(|()| Reply::json(StatusCode::OK, &obj! { "ok" => true })),
    )
}
