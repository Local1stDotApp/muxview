//! The remote: what the apps do on a server through Herdr, herdr-core or
//! Rex, and in the agents' logs there. The app hands the core its host
//! (`FfiAgentHost`), which is a name, two switches and a command runner.
//! Every call blocks, as the host's commands do.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use muxview_core::{
    AgentCommand, AgentDialogLayout, AgentDialogLayoutChoice, AgentDialogLayoutCodeLine,
    AgentDialogLayoutPart, AgentDialogRead, AgentError, AgentHost, AgentHostFiles, AgentLiveChoice,
    AgentLiveLook, AgentLiveOutcome, AgentLiveState, AgentLiveStep, AgentRemote,
    AgentRestingScreen, AgentServer, AgentSession, AgentStartOptions, ClaudeInputBox,
    ClaudeLiveSettings, ClaudeScreensBackground, ClaudeScreensBackgroundAgent,
    ClaudeScreensQuestion, ClaudeScreensQuestionChoice, ClaudeSwitchOutcome, CodexModelCatalog,
    CodexPickStep, CodexScreensFooter, CodexScreensLook, CodexScreensPicker, CodexScreensPickerRow,
    HerdrAgent, HerdrAgentStatus, HerdrIntegrationState,
};

use crate::FfiAgentKind;
use crate::error::FfiError;
use crate::settings::FfiAgentHome;

type FfiResult<T> = std::result::Result<T, FfiError>;

// region The host

/// The server as the app reaches it. `exec` runs one POSIX `sh` command and
/// returns what it printed on stdout; it blocks, and a connection that died
/// while the app was away is replaced once.
#[uniffi::export(with_foreign)]
pub trait FfiAgentHost: Send + Sync {
    /// A stable key for what the app keeps about this server between calls.
    fn id(&self) -> String;
    /// The server's name as the person knows it, for titles.
    fn name(&self) -> String;
    /// Whether Herdr keeps sessions running here.
    fn uses_herdr(&self) -> bool;
    /// Whether the agents in Rex's terminals are reached here.
    fn uses_rex(&self) -> bool;
    fn exec(&self, command: String, timeout_millis: i64) -> FfiResult<Vec<u8>>;
}

/// Asked between the reads of a wait: true stops it.
#[uniffi::export(with_foreign)]
pub trait FfiCancelled: Send + Sync {
    fn cancelled(&self) -> bool;
}

pub(crate) struct Host(pub(crate) Arc<dyn FfiAgentHost>);

impl AgentHost for Host {
    fn id(&self) -> String {
        self.0.id()
    }

    fn name(&self) -> String {
        self.0.name()
    }

    fn uses_herdr(&self) -> bool {
        self.0.uses_herdr()
    }

    fn uses_rex(&self) -> bool {
        self.0.uses_rex()
    }

    fn exec(&self, command: &str, timeout_millis: i64) -> muxview_core::Result<Vec<u8>> {
        self.0
            .exec(command.to_string(), timeout_millis)
            .map_err(Into::into)
    }

    /// The apps upload attachments themselves, through their own file
    /// transports; nothing they call here reaches the server's files.
    fn with_files(
        &self,
        _block: &mut dyn FnMut(&dyn AgentHostFiles) -> muxview_core::Result<()>,
    ) -> muxview_core::Result<()> {
        Err(AgentError::Other(
            "The apps write the server's files themselves".to_string(),
        ))
    }
}

// endregion

// region Records

#[uniffi::remote(Enum)]
pub enum HerdrAgentStatus {
    Idle,
    Working,
    Blocked,
    Done,
    Unknown,
}

#[uniffi::remote(Record)]
pub struct HerdrAgent {
    pub pane_id: String,
    pub name: Option<String>,
    pub agent: Option<String>,
    pub status: HerdrAgentStatus,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub session_id: Option<String>,
    pub session_path: Option<String>,
    pub session: Option<String>,
    pub tab_id: Option<String>,
    pub focused: bool,
    pub process_id: Option<i32>,
}

#[uniffi::remote(Enum)]
pub enum AgentLiveState {
    Running { agents: Vec<HerdrAgent> },
    NotRunning,
    NotInstalled,
}

#[uniffi::remote(Enum)]
pub enum HerdrIntegrationState {
    NotInstalled,
    Current,
    Outdated,
}

#[uniffi::remote(Record)]
pub struct ClaudeInputBox {
    pub text: String,
    pub lines: i32,
    pub suggestion: Option<String>,
}

#[uniffi::remote(Record)]
pub struct AgentDialogRead {
    pub text: String,
    pub layout: Option<AgentDialogLayout>,
}

#[uniffi::remote(Record)]
pub struct AgentDialogLayout {
    pub parts: Vec<AgentDialogLayoutPart>,
    pub choices: Vec<AgentDialogLayoutChoice>,
    pub footer: Option<String>,
}

#[uniffi::remote(Record)]
pub struct AgentDialogLayoutChoice {
    pub key: Option<String>,
    pub label: String,
    pub note: Option<String>,
    pub hint: Option<String>,
    pub detail: Option<String>,
    pub marked: bool,
    pub checked: Option<bool>,
    pub set_apart: bool,
    pub position: i32,
}

#[uniffi::remote(Enum)]
pub enum AgentDialogLayoutPart {
    Tabs {
        text: String,
    },
    Title {
        text: String,
        note: Option<String>,
    },
    Text {
        text: String,
    },
    Code {
        lines: Vec<AgentDialogLayoutCodeLine>,
    },
    Question {
        text: String,
    },
}

#[uniffi::remote(Enum)]
pub enum AgentDialogLayoutCodeLine {
    Plain { text: String },
    Added { text: String },
    Removed { text: String },
}

#[uniffi::remote(Record)]
pub struct ClaudeScreensQuestion {
    pub title: String,
    pub message: String,
    pub choices: Vec<ClaudeScreensQuestionChoice>,
}

#[uniffi::remote(Record)]
pub struct ClaudeScreensQuestionChoice {
    pub key: String,
    pub label: String,
}

#[uniffi::remote(Enum)]
pub enum ClaudeSwitchOutcome {
    Done {
        effort: Option<String>,
    },
    Question {
        question: ClaudeScreensQuestion,
        effort: Option<String>,
    },
}

#[uniffi::remote(Record)]
pub struct ClaudeScreensBackground {
    pub shells: i32,
    pub agents: Vec<ClaudeScreensBackgroundAgent>,
}

#[uniffi::remote(Record)]
pub struct ClaudeScreensBackgroundAgent {
    pub name: String,
    pub activity: String,
    pub elapsed: Option<String>,
}

#[uniffi::remote(Record)]
pub struct ClaudeLiveSettings {
    pub mode: String,
    pub effort: Option<String>,
    pub background: ClaudeScreensBackground,
}

#[uniffi::remote(Record)]
pub struct AgentRestingScreen {
    pub background: i32,
    pub asking: bool,
}

#[uniffi::remote(Record)]
pub struct AgentLiveLook {
    pub mode: String,
    pub model: String,
    pub effort: Option<String>,
}

#[uniffi::remote(Enum)]
pub enum AgentLiveChoice {
    Model,
    Window,
    Effort,
}

#[uniffi::remote(Record)]
pub struct AgentLiveStep {
    pub choice: AgentLiveChoice,
    pub rows: Vec<String>,
    pub current: Option<i32>,
    pub mark: String,
}

#[uniffi::remote(Enum)]
pub enum AgentLiveOutcome {
    Step { step: AgentLiveStep },
    Done { look: Option<AgentLiveLook> },
}

#[uniffi::remote(Record)]
pub struct CodexScreensFooter {
    pub model: String,
    pub effort: Option<String>,
    pub plan: bool,
}

#[uniffi::remote(Record)]
pub struct CodexScreensPicker {
    pub title: String,
    pub rows: Vec<CodexScreensPickerRow>,
    pub cursor: Option<i32>,
    pub offers_session_only: bool,
    pub enter_saves_default: bool,
}

#[uniffi::remote(Record)]
pub struct CodexScreensPickerRow {
    pub number: i32,
    pub label: String,
    pub detail: String,
    pub is_current: bool,
    pub is_default: bool,
}

#[uniffi::remote(Record)]
pub struct CodexScreensLook {
    pub dialog: Option<String>,
    pub background: Option<i32>,
    pub footer: Option<CodexScreensFooter>,
}

#[uniffi::remote(Enum)]
pub enum CodexPickStep {
    Picker { picker: CodexScreensPicker },
    Done { footer: Option<CodexScreensFooter> },
}

/// One session log as the lists show it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FfiAgentSession {
    pub id: String,
    pub agent: FfiAgentKind,
    pub path: String,
    /// Seconds since 1970.
    pub mtime: f64,
    pub size: i64,
    pub title: Option<String>,
    pub last_prompt: Option<String>,
    pub first_prompt: Option<String>,
    pub cwd: Option<String>,
    pub details_loaded: bool,
    pub earlier_parts: Vec<String>,
}

impl From<FfiAgentSession> for AgentSession {
    fn from(session: FfiAgentSession) -> Self {
        AgentSession {
            id: session.id,
            agent: session.agent.into(),
            path: session.path,
            mtime: session.mtime,
            size: session.size,
            title: session.title,
            last_prompt: session.last_prompt,
            first_prompt: session.first_prompt,
            cwd: session.cwd,
            details_loaded: session.details_loaded,
            earlier_parts: session.earlier_parts,
        }
    }
}

impl From<AgentSession> for FfiAgentSession {
    fn from(session: AgentSession) -> Self {
        FfiAgentSession {
            id: session.id,
            agent: session.agent.into(),
            path: session.path,
            mtime: session.mtime,
            size: session.size,
            title: session.title,
            last_prompt: session.last_prompt,
            first_prompt: session.first_prompt,
            cwd: session.cwd,
            details_loaded: session.details_loaded,
            earlier_parts: session.earlier_parts,
        }
    }
}

/// What a server has: the agents' homes, and whether Rex is installed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiAgentServer {
    pub homes: Vec<FfiAgentHome>,
    pub rex: bool,
}

impl From<AgentServer> for FfiAgentServer {
    fn from(server: AgentServer) -> Self {
        FfiAgentServer {
            homes: server.homes.iter().map(FfiAgentHome::from).collect(),
            rex: server.rex,
        }
    }
}

fn sessions(list: Vec<AgentSession>) -> Vec<FfiAgentSession> {
    list.into_iter().map(Into::into).collect()
}

fn core_sessions(list: Vec<FfiAgentSession>) -> Vec<AgentSession> {
    list.into_iter().map(Into::into).collect()
}

// endregion

// region The remote

#[derive(uniffi::Object)]
pub struct FfiAgentRemote {
    remote: AgentRemote,
}

#[uniffi::export]
impl FfiAgentRemote {
    #[uniffi::constructor]
    pub fn new(host: Arc<dyn FfiAgentHost>) -> Arc<Self> {
        Arc::new(FfiAgentRemote {
            remote: AgentRemote::new(Arc::new(Host(host))),
        })
    }

    // Transport

    /// Runs one command and returns what it printed, as text.
    pub fn run(&self, command: String, timeout_seconds: i32) -> FfiResult<String> {
        Ok(self.remote.run(&command, timeout_seconds)?)
    }

    pub fn run_bytes(&self, command: String, timeout_seconds: i32) -> FfiResult<Vec<u8>> {
        Ok(self.remote.run_bytes(&command, timeout_seconds)?)
    }

    /// Runs a script whose output comes back gzipped, and unpacks it.
    pub fn run_packed(&self, lines: Vec<String>, timeout_seconds: i32) -> FfiResult<Vec<u8>> {
        Ok(self.remote.run_packed(&lines, timeout_seconds)?)
    }

    // The server and its sessions

    pub fn probe_server(&self) -> FfiResult<FfiAgentServer> {
        Ok(self.remote.probe_server()?.into())
    }

    /// The home's sessions, newest first; `known` (by log path) carries the
    /// details read before over to logs that did not change.
    pub fn sessions(
        &self,
        home: FfiAgentHome,
        known: HashMap<String, FfiAgentSession>,
        first_page: i32,
    ) -> FfiResult<Vec<FfiAgentSession>> {
        let known: IndexMap<String, AgentSession> = known
            .into_iter()
            .map(|(path, session)| (path, session.into()))
            .collect();
        Ok(sessions(self.remote.sessions(
            &home.into(),
            &known,
            first_page,
        )?))
    }

    pub fn session(&self, home: FfiAgentHome, id: String) -> FfiResult<Option<FfiAgentSession>> {
        Ok(self.remote.session(&home.into(), &id)?.map(Into::into))
    }

    /// `sessions` with the details of `wanted` read.
    pub fn with_details(
        &self,
        sessions_now: Vec<FfiAgentSession>,
        wanted: Vec<FfiAgentSession>,
    ) -> FfiResult<Vec<FfiAgentSession>> {
        Ok(sessions(self.remote.with_details(
            &core_sessions(sessions_now),
            &core_sessions(wanted),
        )?))
    }

    pub fn live_state(&self) -> FfiResult<AgentLiveState> {
        Ok(self.remote.live_state()?)
    }

    pub fn session_after_new(
        &self,
        agent: HerdrAgent,
        old_session_id: String,
    ) -> FfiResult<Option<String>> {
        Ok(self.remote.session_after_new(&agent, &old_session_id)?)
    }

    pub fn codex_models(&self, home: FfiAgentHome) -> FfiResult<Option<CodexModelCatalog>> {
        Ok(self.remote.codex_models(&home.into())?)
    }

    pub fn integration_state(
        &self,
        kind: FfiAgentKind,
    ) -> FfiResult<Option<HerdrIntegrationState>> {
        Ok(self.remote.integration_state(kind.into())?)
    }

    pub fn install_integration(&self, kind: FfiAgentKind) -> FfiResult<()> {
        Ok(self.remote.install_integration(kind.into())?)
    }

    // A running agent

    pub fn prompt(&self, agent: HerdrAgent, text: String) -> FfiResult<()> {
        Ok(self.remote.prompt(&agent, &text)?)
    }

    pub fn input_box(&self, agent: HerdrAgent) -> FfiResult<Option<ClaudeInputBox>> {
        Ok(self.remote.input_box(&agent)?)
    }

    pub fn prompt_suggestion(&self, agent: HerdrAgent) -> FfiResult<Option<String>> {
        Ok(self.remote.prompt_suggestion(&agent)?)
    }

    pub fn commands(
        &self,
        home: FfiAgentHome,
        cwd: Option<String>,
    ) -> FfiResult<Vec<AgentCommand>> {
        Ok(self.remote.commands(&home.into(), cwd.as_deref())?)
    }

    pub fn completion_files(&self, cwd: String, query: String) -> FfiResult<Vec<String>> {
        Ok(self.remote.completion_files(&cwd, &query)?)
    }

    pub fn ansi_screen(&self, agent: HerdrAgent) -> FfiResult<String> {
        Ok(self.remote.ansi_screen(&agent)?)
    }

    pub fn focus(&self, agent: HerdrAgent) -> FfiResult<()> {
        Ok(self.remote.focus(&agent)?)
    }

    pub fn send_keys(&self, agent: HerdrAgent, keys: Vec<String>) -> FfiResult<()> {
        Ok(self.remote.send_keys(&agent, &keys)?)
    }

    pub fn dialog(&self, agent: HerdrAgent) -> FfiResult<String> {
        Ok(self.remote.dialog(&agent)?)
    }

    pub fn dialog_read(&self, agent: HerdrAgent) -> FfiResult<AgentDialogRead> {
        Ok(self.remote.dialog_read(&agent)?)
    }

    /// `lines` of the agent's history and its screen; Herdr's TUI and Rex
    /// join the lines they wrapped.
    pub fn read_recent(&self, agent: HerdrAgent, lines: i32) -> FfiResult<String> {
        Ok(self.remote.read_recent(&agent, lines)?)
    }

    pub fn screen(&self, agent: HerdrAgent) -> FfiResult<String> {
        Ok(self.remote.screen(&agent)?)
    }

    pub fn codex_conversation(&self, agent: HerdrAgent) -> FfiResult<Option<Vec<String>>> {
        Ok(self.remote.codex_conversation(&agent)?)
    }

    /// Sends a command Codex answers in its conversation and waits for the
    /// answer; null when none came before the timeout or `cancelled`.
    pub fn codex_command_output(
        &self,
        agent: HerdrAgent,
        command: String,
        before: Option<Vec<String>>,
        timeout_ms: i64,
        cancelled: Arc<dyn FfiCancelled>,
    ) -> FfiResult<Option<String>> {
        Ok(self.remote.codex_command_output(
            &agent,
            &command,
            before.as_deref(),
            timeout_ms,
            || cancelled.cancelled(),
        )?)
    }

    // Starting and following sessions

    pub fn start(
        &self,
        kind: FfiAgentKind,
        cwd: String,
        label: String,
        resume: Option<String>,
        prompt: Option<String>,
        options: AgentStartOptions,
    ) -> FfiResult<HerdrAgent> {
        Ok(self.remote.start(
            kind.into(),
            &cwd,
            &label,
            resume.as_deref(),
            prompt.as_deref(),
            &options,
        )?)
    }

    /// Starts the agent in a herdr-core terminal of its own, as New Session
    /// does where only core runs agents; null where core is not installed.
    pub fn start_in_core(
        &self,
        kind: FfiAgentKind,
        cwd: String,
        name: String,
        arguments: Vec<String>,
        known: Option<String>,
    ) -> FfiResult<Option<HerdrAgent>> {
        Ok(self
            .remote
            .start_in_core(kind.into(), &cwd, &name, &arguments, known.as_deref())?)
    }

    pub fn new_codex_session(
        &self,
        home: FfiAgentHome,
        cwd: String,
        minutes: i32,
        excluding: Vec<String>,
        born_within_seconds: Option<f64>,
    ) -> FfiResult<Option<String>> {
        let excluding: IndexSet<String> = excluding.into_iter().collect();
        Ok(self.remote.new_codex_session(
            &home.into(),
            &cwd,
            minutes,
            &excluding,
            born_within_seconds,
        )?)
    }

    pub fn codex_session_holding(
        &self,
        home: FfiAgentHome,
        text: String,
        cwd: String,
        excluding: Vec<String>,
        sent_at_ms: i64,
        minutes: i32,
    ) -> FfiResult<Option<String>> {
        let excluding: IndexSet<String> = excluding.into_iter().collect();
        Ok(self.remote.codex_session_holding(
            &home.into(),
            &text,
            &cwd,
            &excluding,
            sent_at_ms,
            minutes,
        )?)
    }

    pub fn report(
        &self,
        agent: HerdrAgent,
        kind: FfiAgentKind,
        session_id: String,
        start_source: Option<String>,
    ) -> FfiResult<()> {
        Ok(self
            .remote
            .report(&agent, kind.into(), &session_id, start_source.as_deref())?)
    }

    pub fn close_idle_tabs(
        &self,
        home: FfiAgentHome,
        keep: Vec<String>,
        force: bool,
        now_ms: i64,
    ) -> FfiResult<Vec<String>> {
        let keep: IndexSet<String> = keep.into_iter().collect();
        Ok(self
            .remote
            .close_idle_tabs(&home.into(), &keep, force, now_ms)?)
    }

    pub fn follow_clears(
        &self,
        home: FfiAgentHome,
        agents: Vec<HerdrAgent>,
        force: bool,
        now_ms: i64,
    ) -> Vec<HerdrAgent> {
        self.remote
            .follow_clears(&home.into(), &agents, force, now_ms)
    }

    pub fn session_after_clear(
        &self,
        agent: HerdrAgent,
        old_session_id: String,
        old_log_path: String,
        sent_at_ms: i64,
    ) -> FfiResult<Option<String>> {
        Ok(self
            .remote
            .session_after_clear(&agent, &old_session_id, &old_log_path, sent_at_ms)?)
    }

    // Switching a running session

    pub fn switch_permission_mode(&self, agent: HerdrAgent, mode: String) -> FfiResult<bool> {
        Ok(self.remote.switch_permission_mode(&agent, &mode)?)
    }

    pub fn switch_model(&self, agent: HerdrAgent, alias: String) -> FfiResult<ClaudeSwitchOutcome> {
        Ok(self.remote.switch_model(&agent, &alias)?)
    }

    pub fn switch_effort(
        &self,
        agent: HerdrAgent,
        level: String,
    ) -> FfiResult<ClaudeSwitchOutcome> {
        Ok(self.remote.switch_effort(&agent, &level)?)
    }

    pub fn live_settings(
        &self,
        agent: HerdrAgent,
        tries: i32,
    ) -> FfiResult<Option<ClaudeLiveSettings>> {
        Ok(self.remote.live_settings(&agent, tries)?)
    }

    /// The resting screens of `agents`, by pane id.
    pub fn resting_screens(
        &self,
        agents: Vec<HerdrAgent>,
    ) -> FfiResult<HashMap<String, AgentRestingScreen>> {
        Ok(self.remote.resting_screens(&agents)?.into_iter().collect())
    }

    pub fn answer(&self, agent: HerdrAgent, key: String) -> FfiResult<()> {
        Ok(self.remote.answer(&agent, &key)?)
    }

    pub fn restart(
        &self,
        agent: HerdrAgent,
        session_id: String,
        options: AgentStartOptions,
        label: String,
    ) -> FfiResult<HerdrAgent> {
        Ok(self.remote.restart(&agent, &session_id, &options, &label)?)
    }

    pub fn live_look(&self, agent: HerdrAgent, tries: i32) -> FfiResult<Option<AgentLiveLook>> {
        Ok(self.remote.live_look(&agent, tries)?)
    }

    pub fn set_live_mode(&self, agent: HerdrAgent, mode: String) -> FfiResult<AgentLiveLook> {
        Ok(self.remote.set_live_mode(&agent, &mode)?)
    }

    pub fn open_live_picker(
        &self,
        agent: HerdrAgent,
        choice: AgentLiveChoice,
    ) -> FfiResult<AgentLiveStep> {
        Ok(self.remote.open_live_picker(&agent, choice)?)
    }

    pub fn pick_live_row(
        &self,
        agent: HerdrAgent,
        shown: AgentLiveStep,
        row: i32,
    ) -> FfiResult<AgentLiveOutcome> {
        Ok(self.remote.pick_live_row(&agent, &shown, row)?)
    }

    pub fn close_live_picker(&self, agent: HerdrAgent) -> FfiResult<()> {
        Ok(self.remote.close_live_picker(&agent)?)
    }

    pub fn codex_footer(
        &self,
        agent: HerdrAgent,
        tries: i32,
    ) -> FfiResult<Option<CodexScreensFooter>> {
        Ok(self.remote.codex_footer(&agent, tries)?)
    }

    pub fn codex_screen(&self, agent: HerdrAgent) -> FfiResult<CodexScreensLook> {
        Ok(self.remote.codex_screen(&agent)?)
    }

    pub fn open_codex_picker(
        &self,
        agent: HerdrAgent,
        command: String,
    ) -> FfiResult<CodexScreensPicker> {
        Ok(self.remote.open_codex_picker(&agent, &command)?)
    }

    pub fn pick_codex_row(
        &self,
        agent: HerdrAgent,
        shown: CodexScreensPicker,
        row: i32,
    ) -> FfiResult<CodexPickStep> {
        Ok(self.remote.pick_codex_row(&agent, &shown, row)?)
    }

    pub fn close_codex_picker(&self, agent: HerdrAgent) -> FfiResult<()> {
        Ok(self.remote.close_codex_picker(&agent)?)
    }

    pub fn set_codex_plan(&self, agent: HerdrAgent, on: bool) -> FfiResult<CodexScreensFooter> {
        Ok(self.remote.set_codex_plan(&agent, on)?)
    }
}

// endregion
