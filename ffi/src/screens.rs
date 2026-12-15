//! What the apps read off an agent's screen and say back to it: the working
//! line, the status lines, a `/btw` side question, a dialog's keys, the input
//! box's text; Codex's command output and new-session words; the search over
//! session logs; and the Herdr, herdr-core and Rex helpers the terminal uses.
//! Pure functions: the apps fetch the screens and logs through the remote.

use muxview_core::{
    AgentDialogLayout, AgentDialogLayoutChoice, AgentKind, AgentLive, AgentLiveLook, AgentLiveStep,
    AgentLiveSwitch, AgentProcessSession, AgentScreenText, AgentScreens, AgentSessionSearch,
    AgentSessionSearchHit, ClaudeInputBox, ClaudeLiveSwitch, ClaudeScreens, ClaudeScreensActivity,
    ClaudeScreensSideQuestion, ClaudeScreensSideQuestionKey, ClaudeScreensStep, CodexCommandOutput,
    CodexNewSession, CodexScreensPicker, HerdrCLI, HerdrCore,
};

use crate::FfiAgentKind;
use crate::remote::FfiAgentSession;

// region The working line, side questions and dialogs

#[uniffi::remote(Record)]
pub struct ClaudeScreensActivity {
    pub verb: String,
    pub elapsed: Option<i32>,
    pub details: Vec<String>,
    pub notes: Vec<String>,
    pub codex: bool,
    pub trailing: Option<String>,
    pub progress: Vec<String>,
    pub steps: Vec<ClaudeScreensStep>,
}

#[uniffi::remote(Record)]
pub struct ClaudeScreensStep {
    pub title: String,
    pub under: Vec<String>,
}

#[uniffi::remote(Record)]
pub struct ClaudeScreensSideQuestion {
    pub text: String,
    pub question: String,
    pub answer: String,
    pub scrolls: bool,
    pub keys: Vec<ClaudeScreensSideQuestionKey>,
}

#[uniffi::remote(Record)]
pub struct ClaudeScreensSideQuestionKey {
    pub label: String,
    pub key: String,
    pub action: String,
}

/// Claude Code's working line in a screen read with its colours.
/// The working line `seconds` after it was read: the verb and its
/// parenthesis ("Processing… (2m 5s · ↓ 9.2k tokens)").
#[uniffi::export]
pub fn claude_activity_line(activity: ClaudeScreensActivity, seconds: i32) -> String {
    activity.line(seconds)
}

/// The working line's parenthesis `seconds` after it was read.
#[uniffi::export]
pub fn claude_activity_parenthetical(
    activity: ClaudeScreensActivity,
    seconds: i32,
) -> Option<String> {
    activity.parenthetical(seconds)
}

/// The line a dialog opens on when it is taller than its card: where its
/// question starts, above the first choice. `None` without a numbered choice.
#[uniffi::export]
pub fn dialog_question_line(dialog: String) -> Option<i32> {
    AgentScreenText::question_line(&dialog)
}

/// The keys the button of `choices[chosen]` sends: its digit, or the arrows
/// from the marked choice to it and Enter, as at the desk.
#[uniffi::export]
pub fn dialog_choice_keys(choices: Vec<AgentDialogLayoutChoice>, chosen: i32) -> Vec<String> {
    let layout = AgentDialogLayout {
        parts: Vec::new(),
        choices,
        footer: None,
    };
    usize::try_from(chosen)
        .ok()
        .and_then(|at| layout.choices.get(at))
        .map(|choice| layout.keys(choice))
        .unwrap_or_default()
}

/// The row Codex's picker marks as current.
#[uniffi::export]
pub fn codex_picker_current(picker: CodexScreensPicker) -> Option<i32> {
    picker.current()
}

/// The row of Codex's picker with `label`, case ignored.
#[uniffi::export]
pub fn codex_picker_index_of(picker: CodexScreensPicker, label: String) -> Option<i32> {
    picker.index_of(&label)
}

#[uniffi::export]
pub fn claude_activity_from_ansi(ansi_screen: String) -> Option<ClaudeScreensActivity> {
    ClaudeScreens::activity_from_ansi(&ansi_screen)
}

/// `/btw why?`: a message that opens the panel instead of a turn.
#[uniffi::export]
pub fn claude_is_side_question(text: String) -> bool {
    ClaudeScreens::is_side_question(&text)
}

/// The `/btw` panel on the screen; null when there is none.
#[uniffi::export]
pub fn claude_side_question(screen: String) -> Option<ClaudeScreensSideQuestion> {
    ClaudeScreens::side_question(&screen)
}

/// The phone's copy key: Claude Code's `c` copies to the clipboard of the
/// computer Herdr runs on.
#[uniffi::export]
pub fn side_question_copy_key() -> String {
    ClaudeScreensSideQuestion::COPY_KEY.to_string()
}

/// The working line of `kind`'s screen.
#[uniffi::export]
pub fn screens_activity(kind: FfiAgentKind, screen: String) -> Option<ClaudeScreensActivity> {
    AgentScreens::activity(kind.into(), &screen)
}

/// The lines under `kind`'s box (mode, model, context); null when the
/// screen shows none.
#[uniffi::export]
pub fn screens_status_lines(kind: FfiAgentKind, screen: String) -> Option<Vec<String>> {
    AgentScreens::status_lines(kind.into(), &screen)
}

/// A dialog `kind` shows while it waits; null when there is none.
#[uniffi::export]
pub fn screens_idle_dialog(kind: FfiAgentKind, screen: String) -> Option<String> {
    AgentScreens::idle_dialog(kind.into(), &screen)
}

/// One key a dialog offers: what the phone shows and what Herdr sends.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiDialogKey {
    pub label: String,
    pub key: String,
}

/// The keys a dialog of `kind` offers, in its order.
#[uniffi::export]
pub fn screens_dialog_keys(kind: FfiAgentKind, dialog: String) -> Vec<FfiDialogKey> {
    AgentScreens::dialog_keys(kind.into(), &dialog)
        .into_iter()
        .map(|(label, key)| FfiDialogKey { label, key })
        .collect()
}

/// The keys Herdr sends for the phone's `key` in a dialog of `kind`.
#[uniffi::export]
pub fn screens_keys_pressed(key: String, kind: FfiAgentKind, dialog: String) -> Vec<String> {
    AgentScreens::keys_pressed(&key, kind.into(), &dialog)
}

/// A screen's text without its colours.
#[uniffi::export]
pub fn input_box_plain_text(screen: String) -> String {
    ClaudeInputBox::plain_text(&screen)
}

// endregion

// region Codex's command output and new sessions

/// Whether `text` is one of the commands whose output Codex shows in its
/// conversation (`/status`, `/mcp`, …).
#[uniffi::export]
pub fn codex_output_is_command(text: String) -> bool {
    CodexCommandOutput::is_command(&text)
}

/// The background commands `/ps` lists; null when the output is not its.
#[uniffi::export]
pub fn codex_output_background_commands(output: String) -> Option<Vec<String>> {
    CodexCommandOutput::background_commands(&output)
}

/// Whether `text` starts a new Codex session (`/new`, `/clear`).
#[uniffi::export]
pub fn codex_new_session_starts(text: String) -> bool {
    CodexNewSession::starts(&text)
}

/// Whether pressing `key` in `dialog` starts Codex over.
#[uniffi::export]
pub fn codex_new_session_starts_fresh(dialog: String, key: String) -> bool {
    CodexNewSession::starts_fresh(&dialog, &key)
}

/// Whether an agent of `kind` moves to a new log of its own when its
/// process carries on (Grok Build, the Antigravity CLI).
#[uniffi::export]
pub fn process_session_moves_on(kind: FfiAgentKind) -> bool {
    AgentProcessSession::moves_on(kind.into())
}

/// Whether `text` starts a new session in such an agent.
#[uniffi::export]
pub fn process_session_starts_new(text: String, kind: FfiAgentKind) -> bool {
    AgentProcessSession::starts_new(&text, kind.into())
}

// endregion

// region Switching a running session

#[uniffi::remote(Enum)]
pub enum AgentLiveSwitch {
    Mode,
    Model,
}

/// What the screen says a Grok Build or an Antigravity CLI runs; null when
/// its box is not on screen.
#[uniffi::export]
pub fn live_look_on(kind: FfiAgentKind, screen: String) -> Option<AgentLiveLook> {
    AgentLive::look(kind.into(), &screen)
}

/// The picker step on the screen, if one of `/model` or `/effort` is up.
#[uniffi::export]
pub fn live_step_on(kind: FfiAgentKind, screen: String) -> Option<AgentLiveStep> {
    AgentLive::step(kind.into(), &screen)
}

/// What a kind of agent does when a running session is switched.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiLiveSwitchInfo {
    /// Switched through the agent's own keys and pickers (Grok Build, the
    /// Antigravity CLI); Claude Code and Codex have their own switches.
    pub switches_live: bool,
    /// The modes Shift+Tab goes through, in its order.
    pub live_modes: Vec<String>,
}

#[uniffi::export]
pub fn live_switch_info(kind: FfiAgentKind) -> FfiLiveSwitchInfo {
    let kind: AgentKind = kind.into();
    FfiLiveSwitchInfo {
        switches_live: kind.switches_live(),
        live_modes: kind
            .live_modes()
            .iter()
            .map(|mode| mode.to_string())
            .collect(),
    }
}

/// The file the agent itself writes when `what` is switched in a running
/// session; null when the switch stays with the session.
#[uniffi::export]
pub fn live_switch_saves(kind: FfiAgentKind, what: AgentLiveSwitch) -> Option<String> {
    AgentKind::from(kind)
        .live_switch_saves(what)
        .map(str::to_string)
}

/// The file the agent writes when its mode goes from `current` to `target`.
#[uniffi::export]
pub fn live_mode_saves(
    kind: FfiAgentKind,
    current: Option<String>,
    target: String,
) -> Option<String> {
    AgentKind::from(kind)
        .live_mode_saves(current.as_deref(), &target)
        .map(str::to_string)
}

/// The codes Claude Code's live switch fails with.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiClaudeSwitchCodes {
    pub menu_missing: String,
    pub choice_missing: String,
    pub restart_failed: String,
}

#[uniffi::export]
pub fn claude_switch_codes() -> FfiClaudeSwitchCodes {
    FfiClaudeSwitchCodes {
        menu_missing: ClaudeLiveSwitch::MENU_MISSING.to_string(),
        choice_missing: ClaudeLiveSwitch::CHOICE_MISSING.to_string(),
        restart_failed: ClaudeLiveSwitch::RESTART_FAILED.to_string(),
    }
}

// endregion

// region Herdr and herdr-core for the terminal

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiHerdrConstants {
    /// The session name a terminal falls back to without one.
    pub default_session_name: String,
    /// Herdr's own default session, the one every device shares.
    pub herdr_default_session: String,
}

#[uniffi::export]
pub fn herdr_constants() -> FfiHerdrConstants {
    FfiHerdrConstants {
        default_session_name: HerdrCLI::DEFAULT_SESSION_NAME.to_string(),
        herdr_default_session: HerdrCLI::HERDR_DEFAULT_SESSION.to_string(),
    }
}

/// `raw` as a session name Herdr takes, `fallback` when nothing is left.
#[uniffi::export]
pub fn herdr_sanitize_session_name(raw: String, fallback: String, max_length: i32) -> String {
    HerdrCLI::sanitize_session_name(&raw, &fallback, max_length)
}

/// The agent's own arguments for a start through Herdr.
#[uniffi::export]
pub fn herdr_agent_arguments(
    kind: FfiAgentKind,
    resume: Option<String>,
    options: muxview_core::AgentStartOptions,
    new_session_id: Option<String>,
) -> Vec<String> {
    HerdrCLI::agent_arguments(
        kind.into(),
        resume.as_deref(),
        &options,
        new_session_id.as_deref(),
    )
}

/// The session the terminal attaches for a herdr-core address.
#[uniffi::export]
pub fn herdr_core_attach_session(address: String) -> String {
    HerdrCore::attach_session(&address)
}

/// The herdr-core address in a terminal session's name; null for another.
#[uniffi::export]
pub fn herdr_core_attach_address(session: Option<String>) -> Option<String> {
    HerdrCore::attach_address(session.as_deref())
}

// endregion

// region Searching session logs

#[uniffi::remote(Record)]
pub struct AgentSessionSearchHit {
    pub path: String,
    pub lines: Vec<String>,
    pub tool_lines: Vec<String>,
    pub snippet: Option<String>,
}

/// Whether `query` is long enough to search the logs for.
#[uniffi::export]
pub fn session_search_is_searchable(query: String) -> bool {
    AgentSessionSearch::is_searchable(&query)
}

/// Whether the session's title or prompts hold `query`.
#[uniffi::export]
pub fn session_search_title_matches(session: FfiAgentSession, query: String) -> bool {
    AgentSessionSearch::title_matches(&session.into(), &query)
}

/// The logs to search, in batches of commands that each stay short enough.
#[uniffi::export]
pub fn session_search_batches(
    sessions: Vec<FfiAgentSession>,
    sizes: Vec<i64>,
    max_files: i32,
) -> Vec<Vec<String>> {
    let sessions: Vec<_> = sessions.into_iter().map(Into::into).collect();
    AgentSessionSearch::batches(&sessions, &sizes, max_files)
}

/// The command that searches `paths` for `query`.
#[uniffi::export]
pub fn session_search_script(query: String, paths: Vec<String>) -> Vec<String> {
    AgentSessionSearch::script(&query, &paths)
}

/// What a search printed: its hits, and whether it reached its end.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiSearchOutput {
    pub hits: Vec<AgentSessionSearchHit>,
    pub complete: bool,
}

#[uniffi::export]
pub fn session_search_parse(output: String) -> FfiSearchOutput {
    let (hits, complete) = AgentSessionSearch::parse(&output);
    FfiSearchOutput { hits, complete }
}

/// The hit's text that holds `query` as the transcript shows it; null when
/// it was only in what the transcript leaves out.
#[uniffi::export]
pub fn session_search_verify(hit: AgentSessionSearchHit, query: String) -> Option<String> {
    AgentSessionSearch::verify(&hit, &query)
}

// endregion
