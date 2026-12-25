//! Herdr through its CLI, the way the agent apps use it: the core's
//! commands (`HerdrCLI`) and readers (`HerdrReply`), run on this computer
//! through the core's `AgentHost`. Written against Herdr 0.9.5 (protocol
//! 22).
//!
//! Every word of a command is quoted for the shell (`AgentShell::quote`),
//! so a message is never read as shell syntax. Commands run with the
//! person's login environment, as at the desk: the agents in Herdr's panes
//! must find `claude` on the PATH the person has there. The core's
//! `LoginEnvHost` reads that environment once rather than start a login
//! shell for each.

use std::fmt;

use anyhow::{Context, Result, anyhow};
use muxview_core::{
    AgentError, AgentHost, AgentIdleTabs, AgentKind, AgentLiveState, AgentShell, AgentStartOptions,
    ClaudeBoxEdges, HerdrAgent, HerdrCLI, HerdrReply, Json, JsonObject,
};

/// How long a command may take, as the apps allow: a read, a typed
/// message, a start (on top of the wait Herdr is given), the list of every
/// session's agents.
const READ_MS: i64 = 12_000;
const PROMPT_MS: i64 = 20_000;
const START_MS: i64 = 30_000;
const LIST_MS: i64 = 20_000;

/// What the bridge asks of an agent Herdr reports.
pub trait AgentExt {
    /// An agent the apps or the bridge started: named `xf-…`.
    fn is_own(&self) -> bool;
    fn is_claude(&self) -> bool;
}

impl AgentExt for HerdrAgent {
    fn is_own(&self) -> bool {
        AgentIdleTabs::is_own(self)
    }

    fn is_claude(&self) -> bool {
        self.kind() == Some(AgentKind::Claude)
    }
}

/// A workspace in a Herdr session, with the label a group's is found by.
#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub id: String,
    pub label: String,
}

/// An error Herdr answered with (`server_not_running`, `agent_blocked`),
/// worded as the bridge says it in a topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HerdrError(pub muxview_core::HerdrError);

impl fmt::Display for HerdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "herdr: {} ({})", self.0.message, self.0.code)
    }
}

impl std::error::Error for HerdrError {}

/// The core's error; Herdr's own as [`HerdrError`].
fn worded(error: AgentError) -> anyhow::Error {
    match error {
        AgentError::Herdr(error) => HerdrError(error).into(),
        other => other.into(),
    }
}

pub fn is_code(error: &anyhow::Error, code: &str) -> bool {
    error
        .downcast_ref::<HerdrError>()
        .is_some_and(|e| e.0.code == code)
}

/// Runs one command on `host`, off the async threads: an `AgentHost`
/// blocks.
pub async fn run<H: AgentHost + Clone + 'static>(
    host: &H,
    command: String,
    timeout_ms: i64,
) -> Result<String> {
    let host = host.clone();
    let output = tokio::task::spawn_blocking(move || host.exec(&command, timeout_ms))
        .await
        .context("running a command")?
        .map_err(worded)?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// The agents in every Herdr session whose server runs (the desk's too),
/// each with its session's name. herdr-core's terminals are left out: the
/// bridge reaches its agents through Herdr's sessions only.
pub async fn all_agents<H: AgentHost + Clone + 'static>(
    host: &H,
) -> Result<Vec<(String, HerdrAgent)>> {
    let output = run(host, HerdrCLI::live_across_sessions(true, false), LIST_MS).await?;
    match HerdrReply::live_across_sessions(&output).map_err(worded)? {
        AgentLiveState::Running { agents } => Ok(agents
            .into_iter()
            .filter(|agent| !agent.known_by_process())
            .filter_map(|agent| Some((agent.session.clone()?, agent)))
            .collect()),
        AgentLiveState::NotRunning => Ok(Vec::new()),
        AgentLiveState::NotInstalled => Err(anyhow!("herdr is not installed")),
    }
}

/// One Herdr session's commands.
pub struct Herdr<H> {
    cli: HerdrCLI,
    host: H,
}

impl<H: AgentHost + Clone + 'static> Herdr<H> {
    /// `session` as named: the config's `herdr_session` (letters, digits,
    /// `-` and `_`), or one Herdr listed. `HerdrCLI::new` would lowercase
    /// it, and so name another session.
    pub fn new(session: &str, host: H) -> Self {
        Herdr {
            cli: HerdrCLI {
                session: session.to_string(),
            },
            host,
        }
    }

    async fn run(&self, command: String, timeout_ms: i64) -> Result<String> {
        run(&self.host, command, timeout_ms).await
    }

    /// The reply's JSON object, or Herdr's error.
    async fn call(&self, command: String, timeout_ms: i64) -> Result<JsonObject> {
        HerdrReply::json_object(&self.run(command, timeout_ms).await?).map_err(worded)
    }

    async fn check(&self, command: String, timeout_ms: i64) -> Result<()> {
        HerdrReply::check(&self.run(command, timeout_ms).await?).map_err(worded)
    }

    pub async fn agents(&self) -> Result<Vec<HerdrAgent>> {
        HerdrReply::agents(&self.run(self.cli.agent_list(), READ_MS).await?).map_err(worded)
    }

    /// Whether the session's server answers. Fails where Herdr is not
    /// installed: no server can start there.
    pub async fn running(&self) -> Result<bool> {
        let output = self.run(self.cli.agent_list(), READ_MS).await?;
        if output
            .lines()
            .any(|line| line.trim() == HerdrCLI::NOT_INSTALLED_MARKER)
        {
            return Err(anyhow!("herdr is not installed"));
        }
        Ok(HerdrReply::agents(&output).is_ok())
    }

    pub async fn agent(&self, target: &str) -> Result<HerdrAgent> {
        HerdrReply::agent(&self.run(self.cli.agent_get(target), READ_MS).await?).map_err(worded)
    }

    pub async fn workspaces(&self) -> Result<Vec<Workspace>> {
        let reply = self.call(self.cli.workspace_list(), READ_MS).await?;
        let workspaces = reply
            .get("result")
            .and_then(Json::as_object)
            .and_then(|result| result.get("workspaces"))
            .and_then(Json::as_array)
            .unwrap_or_default();
        Ok(workspaces
            .iter()
            .filter_map(Json::as_object)
            .filter_map(|workspace| {
                Some(Workspace {
                    id: workspace.get("workspace_id")?.as_str()?.to_string(),
                    label: workspace
                        .get("label")
                        .and_then(Json::as_str)
                        .unwrap_or_default()
                        .to_string(),
                })
            })
            .collect())
    }

    /// A new shell pane in `cwd`: a tab in `workspace`, or a new workspace
    /// labelled `label`. Returns the pane.
    pub async fn create_pane(
        &self,
        workspace: Option<&str>,
        cwd: &str,
        label: &str,
    ) -> Result<String> {
        let output = self
            .run(self.cli.create_pane(workspace, cwd, label), READ_MS)
            .await?;
        HerdrReply::root_pane_id(&output).map_err(worded)
    }

    /// Starts Claude Code in an idle shell pane and returns it once it is
    /// ready. An agent that stops at a dialog first (trusting a folder)
    /// comes back blocked rather than as an error.
    pub async fn start_claude(
        &self,
        name: &str,
        pane: &str,
        arguments: &[String],
        timeout_ms: i32,
    ) -> Result<HerdrAgent> {
        let command = self
            .cli
            .start_agent(name, AgentKind::Claude, pane, arguments, timeout_ms);
        let output = self.run(command, i64::from(timeout_ms) + START_MS).await?;
        match HerdrReply::agent(&output).map_err(worded) {
            Err(error) if is_code(&error, muxview_core::HerdrError::AGENT_NOT_READY) => {
                self.agent(name).await
            }
            started => started,
        }
    }

    /// Types `text` into the agent and presses Return. Herdr turns a blocked
    /// agent away by itself.
    pub async fn prompt(&self, target: &str, text: &str) -> Result<()> {
        self.check(self.cli.prompt(target, text), PROMPT_MS).await
    }

    pub async fn send_keys(&self, target: &str, keys: &[&str]) -> Result<()> {
        let keys: Vec<String> = keys.iter().map(|key| key.to_string()).collect();
        self.check(self.cli.send_keys(target, &keys), READ_MS).await
    }

    /// The agent's screen as text, also while someone at the desk has it
    /// scrolled back; with `ansi`, with its colours, which the input-box
    /// reader needs.
    pub async fn screen(&self, agent: &HerdrAgent, ansi: bool) -> Result<String> {
        let read = self.cli.read_screen(agent, ansi);
        let screen = HerdrReply::screen(self.run(read, READ_MS).await?).map_err(worded)?;
        Ok(ClaudeBoxEdges::closed(screen))
    }

    /// What a pane shows, agent or not: a shell where the agent failed to start.
    pub async fn pane_screen(&self, pane: &str) -> Result<String> {
        self.run(self.cli.pane_read(pane), READ_MS).await
    }

    /// The process group in a pane's foreground: Claude Code's own pid
    /// while it runs there, the shell's once it has quit or is suspended.
    pub async fn foreground_pid(&self, pane: &str) -> Result<Option<u32>> {
        let reply = self.call(self.cli.pane_process_info(pane), READ_MS).await?;
        Ok(reply
            .get("result")
            .and_then(Json::as_object)
            .and_then(|result| result.get("process_info"))
            .and_then(Json::as_object)
            .and_then(|info| info.get("foreground_process_group_id"))
            .and_then(Json::as_f64)
            .filter(|pid| pid.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(pid))
            .map(|pid| pid as u32))
    }

    pub async fn close_pane(&self, pane: &str) -> Result<()> {
        self.check(self.cli.pane_close(pane), READ_MS).await
    }

    /// Tells Herdr which session a pane runs, as Claude Code's Herdr hook
    /// does. Herdr keeps it in memory; no file is written.
    ///
    /// Unlike Herdr's other commands, this one prints nothing when it works
    /// (the hook must add nothing to the conversation); only a refusal
    /// prints JSON.
    pub async fn report_session(&self, pane: &str, session_id: &str) -> Result<()> {
        let report = self
            .cli
            .report_session(pane, AgentKind::Claude, session_id, None);
        let output = self.run(report, READ_MS).await?;
        if output.trim().is_empty() {
            return Ok(());
        }
        HerdrReply::check(&output).map_err(worded)
    }

    /// Starts the session's server, as `HerdrCLI::start_server` does. Under
    /// systemd it runs as a transient unit of its own instead, so
    /// restarting the bridge does not take the server and every agent in
    /// it down with it.
    pub async fn start_server(&self, under_systemd: bool) -> Result<()> {
        let command = if under_systemd {
            systemd_server(&self.cli)
        } else {
            self.cli.start_server()
        };
        self.run(command, START_MS).await.map(drop)
    }
}

/// `systemd-run` with the session's server in the login shell, so its
/// panes get the PATH and settings the person has at the desk. The session
/// name is letters, digits, `-` and `_` (`HerdrCLI::new`): safe unquoted.
fn systemd_server(cli: &HerdrCLI) -> String {
    let server = format!("exec {} server", cli.program().join(" "));
    format!(
        r#"s=${{SHELL:-/bin/sh}}; case $s in /*) ;; *) s=/bin/sh ;; esac; exec systemd-run --user --unit=herdr-{} --collect --quiet "$s" -lc {}"#,
        cli.session,
        AgentShell::quote(&server)
    )
}

/// Claude Code's own arguments: a new session with the id the bridge chose,
/// or a resumed one, and no flags of the bridge's own. `--resume` keeps the
/// session id, so the log and the topic stay the same.
pub fn claude_arguments(
    new_session: Option<&str>,
    resume: Option<&str>,
    options: &AgentStartOptions,
) -> Vec<String> {
    HerdrCLI::agent_arguments(AgentKind::Claude, resume, options, new_session)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Answers each command with the next canned output and records it.
    #[derive(Clone, Default)]
    struct Script(Arc<Lines>);

    #[derive(Default)]
    struct Lines {
        replies: Mutex<Vec<String>>,
        calls: Mutex<Vec<String>>,
    }

    impl Script {
        fn new(replies: &[&str]) -> Self {
            Script(Arc::new(Lines {
                replies: Mutex::new(replies.iter().rev().map(|r| r.to_string()).collect()),
                ..Default::default()
            }))
        }

        fn calls(&self) -> Vec<String> {
            self.0.calls.lock().unwrap().clone()
        }
    }

    impl AgentHost for Script {
        fn id(&self) -> String {
            "script".into()
        }

        fn name(&self) -> String {
            "script".into()
        }

        fn uses_herdr(&self) -> bool {
            true
        }

        fn exec(&self, command: &str, _timeout_millis: i64) -> muxview_core::Result<Vec<u8>> {
            self.0.calls.lock().unwrap().push(command.to_string());
            Ok(self
                .0
                .replies
                .lock()
                .unwrap()
                .pop()
                .unwrap_or_default()
                .into_bytes())
        }

        fn with_files(
            &self,
            _block: &mut dyn FnMut(&dyn muxview_core::AgentHostFiles) -> muxview_core::Result<()>,
        ) -> muxview_core::Result<()> {
            Err(AgentError::other("no files"))
        }
    }

    // Replies as Herdr 0.9.5 printed them.
    const NOT_FOUND: &str = r#"{"error":{"code":"agent_not_found","message":"agent target nosuch not found"},"id":"cli:agent:prompt"}"#;

    #[tokio::test]
    async fn the_core_builds_each_command_for_the_session() {
        let script = Script::new(&[r#"{"result":{"agents":[]}}"#]);
        Herdr::new("flow", script.clone()).agents().await.unwrap();
        assert_eq!(script.calls(), [HerdrCLI::new("flow").agent_list()]);
    }

    #[tokio::test]
    async fn a_pane_says_which_process_is_in_front() {
        // As Herdr 0.9.5 answers for a pane running Claude Code.
        let info = r#"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":108414,"foreground_processes":[{"argv":["claude"],"cmdline":"claude","cwd":"/src","name":"claude","pid":108414},{"argv":["node","mcp"],"cmdline":"node mcp","cwd":"/src","name":"node","pid":108906}],"pane_id":"w7:p1","shell_pid":108068},"type":"pane_process_info"}}"#;
        let gone = r#"{"error":{"code":"pane_not_found","message":"pane w9:p9 not found"},"id":"cli:request"}"#;
        let script = Script::new(&[info, gone]);
        let herdr = Herdr::new("flow", script.clone());
        assert_eq!(herdr.foreground_pid("w7:p1").await.unwrap(), Some(108414));
        assert_eq!(
            script.calls(),
            [HerdrCLI::new("flow").pane_process_info("w7:p1")]
        );
        assert!(herdr.foreground_pid("w9:p9").await.is_err());
    }

    #[tokio::test]
    async fn an_error_reply_is_a_herdr_error() {
        let script = Script::new(&[NOT_FOUND]);
        let error = Herdr::new("flow", script)
            .prompt("nosuch", "hi")
            .await
            .unwrap_err();
        assert!(is_code(&error, "agent_not_found"));
        assert_eq!(
            error.to_string(),
            "herdr: agent target nosuch not found (agent_not_found)"
        );
    }

    #[tokio::test]
    async fn a_session_report_prints_nothing_when_it_works() {
        // As Herdr 0.9.5 answers: silence, or a refusal.
        let gone = r#"{"error":{"code":"pane_not_found","message":"pane w9:p9 not found"},"id":"cli:request"}"#;
        let script = Script::new(&["", gone]);
        let herdr = Herdr::new("flow", script);
        herdr.report_session("w1:p1", "id-1").await.unwrap();
        let error = herdr.report_session("w9:p9", "id-1").await.unwrap_err();
        assert!(is_code(&error, "pane_not_found"));
    }

    #[tokio::test]
    async fn a_start_stopped_at_a_dialog_comes_back_blocked() {
        let not_ready = r#"{"error":{"code":"agent_not_ready","message":"stopped at a dialog"}}"#;
        let got = r#"{"result":{"agent":{"pane_id":"w1:p2","name":"xf-a","agent":"claude","agent_status":"blocked"}}}"#;
        let script = Script::new(&[not_ready, got]);
        let herdr = Herdr::new("flow", script.clone());
        let args = claude_arguments(Some("id-1"), None, &AgentStartOptions::default());
        let agent = herdr
            .start_claude("xf-a", "w1:p2", &args, 45_000)
            .await
            .unwrap();
        assert_eq!(agent.status, muxview_core::HerdrAgentStatus::Blocked);
        let cli = HerdrCLI::new("flow");
        assert_eq!(
            script.calls(),
            [
                cli.start_agent("xf-a", AgentKind::Claude, "w1:p2", &args, 45_000),
                cli.agent_get("xf-a")
            ]
        );
    }

    #[tokio::test]
    async fn lists_the_agents_of_every_running_session() {
        let list = [
            "xf-session default",
            r#"{"id":"cli:agent:list","result":{"agents":[{"pane_id":"w1:p1","agent":"claude","agent_status":"idle"}]}}"#,
            "",
            "xf-session flow",
            r#"{"id":"cli:agent:list","result":{"agents":[{"pane_id":"w2:p1","name":"xf-abc","agent":"claude","agent_status":"working"}]}}"#,
            "",
            "xf-no-hc",
            "xf-no-rex",
            "xf-done",
        ]
        .join("\n");
        let script = Script::new(&[&list]);
        let agents = all_agents(&script).await.unwrap();
        let found: Vec<(&str, &str)> = agents
            .iter()
            .map(|(session, agent)| (session.as_str(), agent.pane_id.as_str()))
            .collect();
        assert_eq!(found, [("default", "w1:p1"), ("flow", "w2:p1")]);
        assert!(agents[1].1.is_own() && agents[1].1.is_claude());
        assert_eq!(
            script.calls(),
            [HerdrCLI::live_across_sessions(true, false)]
        );
    }

    #[test]
    fn resumes_with_the_same_id() {
        let none = AgentStartOptions::default();
        assert_eq!(
            claude_arguments(Some("new"), Some("old"), &none),
            ["--resume", "old"]
        );
        assert_eq!(
            claude_arguments(Some("new"), None, &none),
            ["--session-id", "new"]
        );
    }

    /// Also ahead of `--resume`: Claude Code resumes a session with
    /// Ultracode off unless it is asked for again.
    #[test]
    fn the_configs_model_effort_and_ultracode_go_first() {
        let set = AgentStartOptions {
            mode: None,
            effort: Some("xhigh".into()),
            model: Some("opus".into()),
            ultracode: true,
        };
        let ultracode = r#"{"ultracode":true}"#;
        let first = [
            "--model",
            "opus",
            "--effort",
            "xhigh",
            "--settings",
            ultracode,
        ];
        assert_eq!(
            claude_arguments(None, Some("old"), &set),
            [&first[..], &["--resume", "old"]].concat()
        );
        assert_eq!(
            claude_arguments(Some("new"), None, &set),
            [&first[..], &["--session-id", "new"]].concat()
        );
    }

    #[test]
    fn the_server_starts_in_a_login_shell() {
        let systemd = systemd_server(&HerdrCLI::new("flow"));
        assert!(systemd.contains("exec systemd-run --user --unit=herdr-flow --collect --quiet"));
        assert!(systemd.ends_with(r#""$s" -lc 'exec herdr --session flow server'"#));
    }
}
