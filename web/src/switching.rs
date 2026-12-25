//! Switching a running session's permissions, model, effort and Ultracode
//! from the page, with the agent's own keys and pickers as the apps do (the
//! core's `ClaudeLiveSwitch`, `CodexLiveSwitch` and `AgentLiveSwitch`). These
//! calls write nothing themselves: Claude Code's and Codex's picks hold for
//! the session only, and where Grok Build or the Antigravity CLI saves a
//! switch as its default, the page asks first.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use http::StatusCode;
use muxview_core::json::Json;
use muxview_core::{
    AgentError, AgentKind, AgentLiveChoice, AgentLiveOutcome, AgentLiveStep, AgentShell,
    AgentStartOptions, ClaudeLiveSwitch, ClaudeScreens, ClaudeScreensQuestion, ClaudeSwitchOutcome,
    CodexPickStep, CodexScreensPicker, HerdrAgent, HerdrCLI, HerdrError, Result,
};

use crate::api::{
    Call, WebError, WebResult, WebState, body, denied, handled, io, shown_stream, take_utf16,
    target,
};
use crate::hosts::{Host, terminal_id};
use crate::http::Reply;
use crate::streams::SessionStream;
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

/// The picker step each agent shows the page.
#[derive(Default)]
pub struct Switches {
    steps: Mutex<HashMap<String, Shown>>,
    tokens: AtomicI32,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Switches {
    fn key(host: &Host, agent: &HerdrAgent) -> String {
        format!("{}|{}", host.config.id, agent.id())
    }

    /// Keeps `step` as what the page shows now, and returns it as the page
    /// reads it.
    pub fn show(&self, host: &Host, agent: &HerdrAgent, step: Step, titles: Vec<String>) -> Json {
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
    pub fn choices(kind: AgentKind) -> Json {
        match kind {
            AgentKind::Claude => obj! {
                "modes" => AgentStartOptions::MODES,
                "models" => ClaudeLiveSwitch::MODELS,
                "efforts" => AgentStartOptions::EFFORTS,
                "ultracode" => true,
            },
            AgentKind::Codex => obj! { "modes" => AgentStartOptions::CODEX_MODES },
            AgentKind::Grok | AgentKind::Agy => obj! { "modes" => kind.live_modes() },
        }
    }

    pub fn step_json(shown: &Shown) -> Json {
        match &shown.step {
            Step::Codex(step) => {
                let rows: Vec<Json> = step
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
                let rows: Vec<Json> = step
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
                            "detail" => Json::Null,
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

    pub fn question(question: &ClaudeScreensQuestion) -> Json {
        let choices: Vec<Json> = question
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
    /// effort, model and Ultracode the page shows as the session's.
    /// What the page asks before: the command Claude Code is started again
    /// with, as it is typed at the desk, and the options to send back for it.
    pub fn bypass_restart(session_id: &str, options: &AgentStartOptions) -> Json {
        let mut words = vec![AgentKind::Claude.binary_name().to_string()];
        let arguments =
            HerdrCLI::agent_arguments(AgentKind::Claude, Some(session_id), options, None);
        words.extend(arguments.iter().map(|word| typed(word)));
        obj! {
            "command" => words.join(" "),
            "options" => obj! {
                "effort" => options.effort.as_deref(),
                "model" => options.model.as_deref(),
                "ultracode" => options.ultracode,
            },
        }
    }

    pub fn restart_options(body: Option<&Json>) -> AgentStartOptions {
        let field = |key: &str| body.and_then(|body| body.get(key)).map(Json::text);
        AgentStartOptions {
            mode: Some(AgentStartOptions::BYPASS_MODE.to_string()),
            effort: field("effort").filter(|it| AgentStartOptions::EFFORTS.contains(&it.as_str())),
            model: field("model").filter(|it| ClaudeLiveSwitch::MODELS.contains(&it.as_str())),
            ultracode: ultracode_in(body) == Some(true),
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

    /// One switch, by what it changes (`what`) to `value`; `bypass` is what
    /// the session would start again with. Blocking.
    pub fn switch(
        &self,
        host: &Host,
        id: &str,
        agent: &HerdrAgent,
        what: &str,
        value: &str,
        bypass: &AgentStartOptions,
    ) -> Result<Json> {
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
                        Ok(obj! { "done" => true })
                    } else if value != AgentStartOptions::BYPASS_MODE {
                        Err(no_choice(kind, value))
                    } else {
                        // Not offered in a round of Shift+Tab: Claude Code
                        // was not started with it allowed.
                        let bypass = match Self::session_of(id, agent) {
                            Some(session) => Self::bypass_restart(&session, bypass),
                            None => obj! { "needsStart" => true },
                        };
                        Ok(obj! { "bypass" => bypass })
                    }
                }
                "model" => {
                    if !ClaudeLiveSwitch::MODELS.contains(&value) {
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
                // The switch beside the effort's levels. Its new state goes
                // along, for the page to send back with the answer when
                // Claude Code asks first.
                "ultracode" => {
                    let on = match value {
                        "on" => true,
                        "off" => false,
                        _ => return Err(no_choice(kind, value)),
                    };
                    let outcome = Self::claude_outcome(&remote.switch_ultracode(agent, on)?);
                    Ok(views::plus(outcome, obj! { "ultracode" => on }))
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
                        Ok(obj! { "done" => true })
                    } else {
                        let step = remote.pick_codex_row(agent, &picker, row)?;
                        self.codex_next(host, agent, step, vec![picker.title.clone()])
                    }
                }
                // Shift+Tab: Codex cycles Default and Plan.
                "plan" => {
                    remote.set_codex_plan(agent, value == "on")?;
                    Ok(obj! { "done" => true })
                }
                _ => Err(no_choice(kind, what)),
            },
            AgentKind::Grok | AgentKind::Agy => match what {
                "mode" => {
                    if !kind.live_modes().contains(&value) {
                        return Err(no_choice(kind, value));
                    }
                    remote.set_live_mode(agent, value)?;
                    Ok(obj! { "done" => true })
                }
                _ => Err(no_choice(kind, what)),
            },
        }
    }

    /// Opens the agent's `/model` (or, for Grok Build and the Antigravity
    /// CLI, `/effort`). Blocking.
    pub fn open_picker(&self, host: &Host, agent: &HerdrAgent, choice: &str) -> Result<Json> {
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
    ) -> Result<Json> {
        let kind = agent
            .kind()
            .ok_or_else(|| menu_missing(AgentKind::Claude))?;
        // Another step was shown since (another page), or none is: nothing is
        // pressed.
        let shown = self
            .shown(host, agent, token)
            .ok_or_else(|| menu_missing(kind))?;
        let rows = match &shown.step {
            Step::Codex(step) => step.rows.len(),
            Step::Live(step) => step.rows.len(),
        };
        // A row the step doesn't have: nothing is pressed, and the step stays
        // shown.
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
                AgentLiveOutcome::Done => Ok(obj! { "done" => true }),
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
    ) -> Result<Json> {
        match step {
            CodexPickStep::Done => Ok(obj! { "done" => true }),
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

    fn claude_outcome(outcome: &ClaudeSwitchOutcome) -> Json {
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

/// The choice's name, lowercased.
fn choice_name(choice: AgentLiveChoice) -> &'static str {
    match choice {
        AgentLiveChoice::Model => "model",
        AgentLiveChoice::Window => "window",
        AgentLiveChoice::Effort => "effort",
    }
}

/// `word` of a command as a person types it: quoted when the shell would
/// take it apart (`'{"ultracode":true}'`).
fn typed(word: &str) -> String {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.,:/=@%+".contains(letter);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_string()
    } else {
        AgentShell::quote(word)
    }
}

/// Whether Ultracode is on, where `body` says.
fn ultracode_in(body: Option<&Json>) -> Option<bool> {
    body?.get("ultracode")?.as_bool()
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

/// The pages that show a session leave its agent's screen alone while this
/// lives; then they look again, for what the session runs now.
struct HandsOff(Vec<Arc<SessionStream>>);

impl HandsOff {
    fn new(pages: Vec<Arc<SessionStream>>) -> HandsOff {
        for page in &pages {
            page.conversation.set_switching(true);
        }
        HandsOff(pages)
    }

    /// Claude Code's picker said the model just picked runs at `effort`.
    fn picked(&self, effort: Option<&str>) {
        for page in &self.0 {
            page.conversation.picked(effort);
        }
    }

    /// Claude Code's Ultracode was turned on or off.
    fn picked_ultracode(&self, on: Option<bool>) {
        let Some(on) = on else { return };
        for page in &self.0 {
            page.conversation.picked_ultracode(on);
        }
    }
}

impl Drop for HandsOff {
    fn drop(&mut self) {
        for page in &self.0 {
            page.conversation.set_switching(false);
            page.wake.notify_one();
        }
    }
}

/// Runs `work`, a step of a switch, on the agent that runs session `id`: one
/// at a time on an agent, also when the page that asked is gone meanwhile.
async fn drive<T: Send + 'static>(
    state: &WebState,
    host: &Arc<Host>,
    kind: AgentKind,
    id: &str,
    work: impl FnOnce(&Arc<Host>, &HerdrAgent, &HandsOff) -> WebResult<T> + Send + 'static,
) -> WebResult<T> {
    let agent = {
        let (host, id) = (host.clone(), id.to_string());
        io(move || host.agent(kind, &id)?.ok_or(WebError::NotRunning)).await?
    };
    let pages = state.streams.showing(&host.config.id, kind, id);
    let host = host.clone();
    io(move || {
        let _keys = host.remote.keys_of(&agent);
        work(&host, &agent, &HandsOff::new(pages))
    })
    .await
}

fn json_reply(call: &Call, answer: WebResult<Json>) -> Reply {
    handled(
        call,
        answer.map(|result| Reply::json(StatusCode::OK, &result)),
    )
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

/// What the menu of a running session offers to switch. It shows what the
/// session runs too, which the desk may have switched: that is read off the
/// agent's screen, and the pages that show the session look again.
pub async fn settings(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, false);
    let id = call.param("id");
    let kind = home.kind;
    let pages = state.streams.showing(&host.config.id, kind, &id);
    let read = io(move || {
        let agent = host.agent(kind, &id)?.ok_or(WebError::NotRunning)?;
        for page in pages {
            // A read that fails leaves what the pages show.
            if page.conversation.read_screen(&agent).is_ok() {
                page.wake.notify_one();
            }
        }
        Ok(obj! { "choices" => Switches::choices(kind) })
    });
    json_reply(call, read.await)
}

pub async fn switch(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let body = body(&mut call).await;
    let field = |key: &str| {
        body.as_ref()
            .and_then(|body| body.get(key))
            .map(Json::text)
            .unwrap_or_default()
    };
    let (what, value) = (field("what"), field("value"));
    // What it runs now, as the page that asks sees it.
    let page = shown_stream(state, body.as_ref(), &host, home.kind, &id);
    let bypass = page.map_or_else(
        || Switches::restart_options(None),
        |page| page.conversation.bypass_options(),
    );
    let switches = state.switches.clone();
    let session = id.clone();
    let answer = drive(state, &host, home.kind, &id, move |host, agent, pages| {
        let result = switches.switch(host, &session, agent, &what, &value, &bypass)?;
        if result.get("done").is_some() {
            pages.picked(result.get("effort").and_then(Json::as_str));
            pages.picked_ultracode(ultracode_in(Some(&result)));
        }
        Ok(result)
    });
    json_reply(&call, answer.await)
}

/// The page's answer to Claude Code's question before a switch, by the
/// choice's key; `effort` and `ultracode` come with the one that goes ahead.
pub async fn answer(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let body = body(&mut call).await;
    let field = |key: &str| body.as_ref().and_then(|body| body.get(key)).map(Json::text);
    let key = field("key").unwrap_or_default();
    let effort = field("effort").filter(|it| AgentStartOptions::EFFORTS.contains(&it.as_str()));
    let ultracode = ultracode_in(body.as_ref());
    let answer = drive(state, &host, home.kind, &id, move |host, agent, pages| {
        // Only a choice of the question Claude Code shows now.
        let screen = host.remote.screen(agent)?;
        let question = ClaudeScreens::question(&screen).ok_or(WebError::NoDialog)?;
        if !question.choices.iter().any(|it| it.key == key) {
            return Err(WebError::NoDialog);
        }
        host.remote.answer(agent, &key)?;
        pages.picked(effort.as_deref());
        pages.picked_ultracode(ultracode);
        Ok(obj! { "ok" => true })
    });
    json_reply(&call, answer.await)
}

pub async fn restart(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let body = body(&mut call).await;
    if home.kind != AgentKind::Claude {
        return handled(&call, Err(WebError::NotRunning));
    }
    let named = id.clone();
    let answer = drive(state, &host, home.kind, &id, move |host, agent, _| {
        let session = Switches::session_of(&named, agent).ok_or(WebError::NotRunning)?;
        let title = host
            .remote
            .session(&home, &session)?
            .and_then(|it| it.display_title())
            .unwrap_or_else(|| home.kind.display_name().to_string());
        let label = take_utf16(&title, 24);
        let options = Switches::restart_options(body.as_ref());
        let restarted = host.remote.restart(agent, &session, &options, &label)?;
        host.opened(home.kind, &session, &restarted);
        Ok(obj! { "agent" => views::agent(&restarted) })
    });
    json_reply(&call, answer.await)
}

pub async fn picker(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let choice = body(&mut call)
        .await
        .and_then(|body| body.get("choice").map(Json::text))
        .unwrap_or_default();
    let switches = state.switches.clone();
    let answer = drive(state, &host, home.kind, &id, move |host, agent, _| {
        Ok(switches.open_picker(host, agent, &choice)?)
    });
    json_reply(&call, answer.await)
}

pub async fn pick(state: &WebState, mut call: Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let body = body(&mut call).await;
    // -1 when missing; the low 32 bits.
    let number = |key: &str| {
        body.as_ref()
            .and_then(|body| body.get(key))
            .map(|it| it.to_i64().unwrap_or(-1) as i32)
    };
    let (token, row) = (number("token"), number("row").unwrap_or(-1));
    let switches = state.switches.clone();
    let answer = drive(state, &host, home.kind, &id, move |host, agent, _| {
        Ok(switches.pick(host, agent, token, row)?)
    });
    json_reply(&call, answer.await)
}

pub async fn close_picker(state: &WebState, call: &Call) -> Reply {
    let (host, home) = target_or_answer!(state, call, true);
    let id = call.param("id");
    let switches = state.switches.clone();
    let answer = drive(state, &host, home.kind, &id, move |host, agent, _| {
        switches.close_picker(host, agent)?;
        Ok(obj! { "ok" => true })
    });
    json_reply(call, answer.await)
}
