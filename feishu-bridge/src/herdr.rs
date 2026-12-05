//! Herdr through its CLI, the way the agent apps use it (`HerdrCLI` in
//! Swift and Kotlin): `herdr --session <name> …`, one JSON reply each.
//! Written against Herdr 0.9.5 (protocol 22).
//!
//! Commands run from argv, never through a shell, so a message is never
//! read as shell syntax. The one exception is starting a session's server,
//! which goes through the person's login shell: the agents in its panes
//! must find `claude` on the PATH the person has at the desk.

use std::fmt;
use std::future::Future;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use serde_json::Value;

/// What Herdr says an agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Idle,
    Working,
    /// At an approval or question dialog.
    Blocked,
    /// Finished a turn nobody has looked at yet.
    Done,
    Unknown,
}

impl Status {
    fn parse(text: &str) -> Self {
        match text {
            "idle" => Status::Idle,
            "working" => Status::Working,
            "blocked" => Status::Blocked,
            "done" => Status::Done,
            _ => Status::Unknown,
        }
    }

    /// At its prompt, taking a message.
    pub fn accepts_prompt(self) -> bool {
        matches!(self, Status::Idle | Status::Done)
    }
}

/// One agent in a pane, as `herdr agent list` reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Agent {
    pub pane_id: String,
    pub tab_id: Option<String>,
    pub workspace_id: Option<String>,
    pub name: Option<String>,
    /// Herdr's label for it, e.g. `claude`.
    pub agent: Option<String>,
    pub status: Status,
    pub cwd: Option<String>,
    pub title: Option<String>,
    /// The agent's session id: known when the bridge started it with one, or
    /// when the agent's Herdr hook reported it.
    pub session_id: Option<String>,
    pub session_path: Option<String>,
    pub focused: bool,
}

impl Agent {
    /// What `herdr agent …` commands take: the name when there is one.
    pub fn target(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.pane_id)
    }

    /// An agent the XFiles apps or the bridge started: named `xf-…`.
    pub fn is_own(&self) -> bool {
        self.name.as_deref().is_some_and(|n| n.starts_with("xf-"))
    }

    pub fn is_claude(&self) -> bool {
        self.agent.as_deref() == Some("claude")
    }

    fn from_json(raw: &Value) -> Option<Agent> {
        let text = |key: &str| {
            raw[key]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let session = &raw["agent_session"];
        let value = session["value"].as_str().map(str::to_string);
        let (session_id, session_path) = match session["kind"].as_str() {
            Some("path") => (None, value),
            Some(_) => (value, None),
            None => (None, None),
        };
        Some(Agent {
            pane_id: text("pane_id")?,
            tab_id: text("tab_id"),
            workspace_id: text("workspace_id"),
            name: text("name"),
            agent: text("agent"),
            status: Status::parse(raw["agent_status"].as_str().unwrap_or_default()),
            cwd: text("cwd"),
            title: text("terminal_title_stripped").or_else(|| text("title")),
            session_id,
            session_path,
            focused: raw["focused"].as_bool().unwrap_or(false),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub id: String,
    pub label: String,
}

/// An error Herdr answered with, e.g. `server_not_running`, `agent_blocked`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HerdrError {
    pub code: String,
    pub message: String,
}

impl HerdrError {
    pub const AGENT_NOT_READY: &str = "agent_not_ready";
    #[cfg(test)]
    pub const AGENT_NOT_FOUND: &str = "agent_not_found";
}

impl fmt::Display for HerdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "herdr: {} ({})", self.message, self.code)
    }
}

impl std::error::Error for HerdrError {}

/// Runs `herdr` with these arguments and returns what it printed, stderr
/// included (Herdr prints its errors there).
pub trait Runner: Send + Sync {
    fn run(&self, args: Vec<String>) -> impl Future<Output = Result<String>> + Send;
}

/// The real `herdr` on the PATH.
#[derive(Debug, Clone, Copy)]
pub struct Cli;

impl Runner for Cli {
    async fn run(&self, args: Vec<String>) -> Result<String> {
        let output = tokio::process::Command::new("herdr")
            .args(&args)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output()
            .await
            .context("running herdr (is it installed?)")?;
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        Ok(text)
    }
}

/// One Herdr session's commands.
pub struct Herdr<R: Runner = Cli> {
    session: String,
    runner: R,
}

/// Herdr's default session: what a plain `herdr` at the desk attaches.
pub const DEFAULT_SESSION: &str = "default";

impl<R: Runner> Herdr<R> {
    pub fn with_runner(session: &str, runner: R) -> Self {
        Herdr {
            session: session.to_string(),
            runner,
        }
    }

    fn program_args(&self) -> Vec<String> {
        if self.session == DEFAULT_SESSION {
            Vec::new()
        } else {
            vec!["--session".into(), self.session.clone()]
        }
    }

    async fn raw(&self, args: &[&str]) -> Result<String> {
        let mut all = self.program_args();
        all.extend(args.iter().map(|a| a.to_string()));
        self.runner.run(all).await
    }

    async fn call(&self, args: &[&str]) -> Result<Value> {
        reply(&self.raw(args).await?)
    }

    pub async fn agents(&self) -> Result<Vec<Agent>> {
        let result = self.call(&["agent", "list"]).await?;
        Ok(result["agents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Agent::from_json)
            .collect())
    }

    pub async fn agent(&self, target: &str) -> Result<Agent> {
        let result = self.call(&["agent", "get", target]).await?;
        Agent::from_json(&result["agent"])
            .ok_or_else(|| anyhow!("herdr gave no agent for {target}"))
    }

    pub async fn workspaces(&self) -> Result<Vec<Workspace>> {
        let result = self.call(&["workspace", "list"]).await?;
        Ok(result["workspaces"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|w| {
                Some(Workspace {
                    id: w["workspace_id"].as_str()?.to_string(),
                    label: w["label"].as_str().unwrap_or_default().to_string(),
                })
            })
            .collect())
    }

    /// A new workspace in `cwd`; returns it and its first pane.
    pub async fn create_workspace(&self, cwd: &str, label: &str) -> Result<(String, String)> {
        let result = self
            .call(&[
                "workspace",
                "create",
                "--cwd",
                cwd,
                "--label",
                label,
                "--no-focus",
            ])
            .await?;
        let workspace = result["workspace"]["workspace_id"].as_str();
        let pane = result["root_pane"]["pane_id"].as_str();
        match (workspace, pane) {
            (Some(w), Some(p)) => Ok((w.to_string(), p.to_string())),
            _ => Err(anyhow!(
                "herdr made a workspace without saying which: {result}"
            )),
        }
    }

    /// A new tab with a shell in `cwd`; returns the tab and its pane.
    pub async fn create_tab(
        &self,
        workspace: &str,
        cwd: &str,
        label: &str,
    ) -> Result<(String, String)> {
        let args = [
            "tab",
            "create",
            "--workspace",
            workspace,
            "--cwd",
            cwd,
            "--label",
            label,
            "--no-focus",
        ];
        let result = self.call(&args).await?;
        let tab = result["tab"]["tab_id"].as_str();
        let pane = result["root_pane"]["pane_id"].as_str();
        match (tab, pane) {
            (Some(t), Some(p)) => Ok((t.to_string(), p.to_string())),
            _ => Err(anyhow!("herdr made a tab without saying which: {result}")),
        }
    }

    /// Starts Claude Code in an idle shell pane and returns it once it is
    /// ready. An agent that stops at a dialog first (trusting a folder)
    /// comes back blocked rather than as an error.
    pub async fn start_claude(
        &self,
        name: &str,
        pane: &str,
        arguments: &[String],
        timeout_ms: u32,
    ) -> Result<Agent> {
        let timeout = timeout_ms.to_string();
        let mut args = vec![
            "agent",
            "start",
            name,
            "--kind",
            "claude",
            "--pane",
            pane,
            "--timeout",
            &timeout,
        ];
        if !arguments.is_empty() {
            args.push("--");
            args.extend(arguments.iter().map(String::as_str));
        }
        match self.call(&args).await {
            Ok(result) => Agent::from_json(&result["agent"])
                .ok_or_else(|| anyhow!("herdr started no agent: {result}")),
            Err(error) if is_code(&error, HerdrError::AGENT_NOT_READY) => self.agent(name).await,
            Err(error) => Err(error),
        }
    }

    /// Types `text` into the agent and presses Return. Herdr turns a blocked
    /// agent away by itself.
    pub async fn prompt(&self, target: &str, text: &str) -> Result<()> {
        // A leading dash would be read as an option; a space in front is not.
        let safe = if text.starts_with('-') {
            format!(" {text}")
        } else {
            text.to_string()
        };
        self.call(&["agent", "prompt", target, &safe])
            .await
            .map(drop)
    }

    pub async fn send_keys(&self, target: &str, keys: &[&str]) -> Result<()> {
        let mut args = vec!["agent", "send-keys", target];
        args.extend_from_slice(keys);
        self.call(&args).await.map(drop)
    }

    /// The agent's screen as text; with `ansi`, with its colours, which the
    /// input-box reader needs.
    pub async fn screen(&self, target: &str, ansi: bool) -> Result<String> {
        let mut args = vec!["agent", "read", target, "--source", "visible"];
        if ansi {
            args.extend(["--format", "ansi"]);
        }
        let output = self.raw(&args).await?;
        if output.trim_start().starts_with("{\"error\"") || output.contains("\"error\":{") {
            reply(&output)?;
        }
        Ok(output)
    }

    /// What a pane shows, agent or not: a shell where the agent failed to start.
    pub async fn pane_screen(&self, pane: &str) -> Result<String> {
        self.raw(&["pane", "read", pane, "--source", "visible"])
            .await
    }

    /// The process group in a pane's foreground: Claude Code's own pid
    /// while it runs there, the shell's once it has quit or is suspended.
    pub async fn foreground_pid(&self, pane: &str) -> Result<Option<u32>> {
        let result = self.call(&["pane", "process-info", "--pane", pane]).await?;
        Ok(result["process_info"]["foreground_process_group_id"]
            .as_u64()
            .and_then(|pid| u32::try_from(pid).ok()))
    }

    pub async fn close_pane(&self, pane: &str) -> Result<()> {
        self.call(&["pane", "close", pane]).await.map(drop)
    }

    /// Tells Herdr which session a pane runs, as Claude Code's Herdr hook
    /// does. Herdr keeps it in memory; no file is written. It keeps the
    /// report with the highest sequence, which the hook numbers by the clock
    /// in nanoseconds, so this one is numbered the same way.
    ///
    /// Unlike Herdr's other commands, this one prints nothing when it works
    /// (the hook must add nothing to the conversation); only a refusal
    /// prints JSON.
    pub async fn report_session(&self, pane: &str, session_id: &str) -> Result<()> {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let seq = format!("{seconds}999999999");
        let args = [
            "pane",
            "report-agent-session",
            pane,
            "--source",
            "herdr:claude",
            "--agent",
            "claude",
            "--agent-session-id",
            session_id,
            "--seq",
            &seq,
        ];
        quiet_reply(&self.raw(&args).await?)
    }
}

/// The names of the Herdr sessions whose servers run.
pub async fn running_sessions<R: Runner>(runner: &R) -> Result<Vec<String>> {
    let output = runner
        .run(vec!["session".into(), "list".into(), "--json".into()])
        .await?;
    let start = output
        .find('{')
        .ok_or_else(|| anyhow!("herdr session list printed no JSON"))?;
    let list: Value = serde_json::from_str(output[start..].trim()).context("herdr session list")?;
    Ok(list["sessions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["running"].as_bool() == Some(true))
        .filter_map(|s| s["name"].as_str().map(str::to_string))
        .collect())
}

/// The command that starts `session`'s server: through the login shell, so
/// its panes get the PATH and settings the person has at the desk. Under
/// systemd it runs as its own transient unit, so restarting the bridge does
/// not take the server and every agent in it down with it.
pub fn server_command(session: &str, under_systemd: bool) -> (String, Vec<String>) {
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| s.starts_with('/'))
        .unwrap_or_else(|| "/bin/sh".into());
    // The session name is the bridge's own setting, checked to be a plain word.
    let script = format!("exec herdr --session {session} server");
    if under_systemd {
        let unit = format!("--unit=herdr-{session}");
        let args = [
            "--user",
            &unit,
            "--collect",
            "--quiet",
            shell.as_str(),
            "-lc",
            &script,
        ];
        (
            "systemd-run".into(),
            args.iter().map(|a| a.to_string()).collect(),
        )
    } else {
        (shell, vec!["-lc".into(), script])
    }
}

/// A name Herdr takes for an agent (`[a-z][a-z0-9_-]{0,31}`), made from
/// the session id, so a resumed session gets the same name. As the apps'
/// `HerdrCLI.agentName`.
pub fn agent_name(session_id: &str) -> String {
    let clean: String = session_id
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if clean.chars().count() <= 29 {
        return format!("xf-{clean}");
    }
    // Herdr allows 32 characters: the id's start and end both go in, so ids
    // that share a beginning do not name the same agent.
    let tail = &clean[clean.len() - 17..];
    format!("xf-{}{}", &clean[..12], tail)
}

/// Claude Code's own arguments: a new session with the id the bridge chose,
/// or a resumed one. `--resume` keeps the session id, so the log and the
/// topic stay the same.
pub fn claude_arguments(new_session: Option<&str>, resume: Option<&str>) -> Vec<String> {
    match (resume, new_session) {
        (Some(id), _) => vec!["--resume".into(), id.into()],
        (None, Some(id)) => vec!["--session-id".into(), id.into()],
        (None, None) => Vec::new(),
    }
}

pub fn is_code(error: &anyhow::Error, code: &str) -> bool {
    error
        .downcast_ref::<HerdrError>()
        .is_some_and(|e| e.code == code)
}

/// What a command that prints nothing on success said: nothing, or its
/// error.
fn quiet_reply(output: &str) -> Result<()> {
    if output.trim().is_empty() {
        return Ok(());
    }
    reply(output).map(drop)
}

/// The JSON object in Herdr's output, or its error.
fn reply(output: &str) -> Result<Value> {
    for line in output.lines().map(str::trim).filter(|l| l.starts_with('{')) {
        let Ok(object) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(error) = object.get("error") {
            return Err(HerdrError {
                code: error["code"].as_str().unwrap_or("error").to_string(),
                message: error["message"].as_str().unwrap_or_default().to_string(),
            }
            .into());
        }
        if let Some(result) = object.get("result") {
            return Ok(result.clone());
        }
    }
    let snippet: String = output.chars().take(200).collect();
    Err(anyhow!("no reply from herdr: {snippet}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Answers each command with the next canned output and records it.
    #[derive(Default)]
    struct Script {
        replies: Mutex<Vec<String>>,
        calls: Mutex<Vec<Vec<String>>>,
    }

    impl Script {
        fn new(replies: &[&str]) -> Self {
            Script {
                replies: Mutex::new(replies.iter().rev().map(|r| r.to_string()).collect()),
                ..Default::default()
            }
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Runner for &Script {
        async fn run(&self, args: Vec<String>) -> Result<String> {
            self.calls.lock().unwrap().push(args);
            Ok(self.replies.lock().unwrap().pop().unwrap_or_default())
        }
    }

    // Replies as Herdr 0.9.5 printed them.
    const TAB_CREATED: &str = r#"{"id":"cli:tab:create","result":{"root_pane":{"agent_status":"unknown","cwd":"/tmp","focused":false,"pane_id":"w1:p2","tab_id":"w1:t2","workspace_id":"w1"},"tab":{"agent_status":"unknown","focused":false,"label":"t2","number":2,"pane_count":1,"tab_id":"w1:t2","workspace_id":"w1"},"type":"tab_created"}}"#;
    const NOT_FOUND: &str = r#"{"error":{"code":"agent_not_found","message":"agent target nosuch not found"},"id":"cli:agent:prompt"}"#;
    const AGENTS: &str = r#"{"id":"cli:agent:list","result":{"agents":[
        {"pane_id":"w1:p2","tab_id":"w1:t2","workspace_id":"w1","name":"xf-abc","agent":"claude","agent_status":"idle","cwd":"/src","terminal_title_stripped":"Fix the build","agent_session":{"kind":"id","value":"ABC"},"focused":false},
        {"pane_id":"w1:p1","agent":"claude","agent_status":"working","agent_session":{"kind":"path","value":"/x.jsonl"},"focused":true}
    ],"type":"agent_list"}}"#;

    #[tokio::test]
    async fn a_named_session_goes_on_every_command() {
        let script = Script::new(&[TAB_CREATED]);
        let herdr = Herdr::with_runner("flow", &script);
        let (tab, pane) = herdr.create_tab("w1", "/tmp", "t2").await.unwrap();
        assert_eq!((tab.as_str(), pane.as_str()), ("w1:t2", "w1:p2"));
        assert_eq!(
            script.calls()[0][..4],
            ["--session", "flow", "tab", "create"]
        );
    }

    #[tokio::test]
    async fn the_default_session_is_plain_herdr() {
        let script = Script::new(&[r#"{"result":{"agents":[]}}"#]);
        Herdr::with_runner(DEFAULT_SESSION, &script)
            .agents()
            .await
            .unwrap();
        assert_eq!(script.calls()[0], ["agent", "list"]);
    }

    #[tokio::test]
    async fn reads_agents() {
        let script = Script::new(&[&AGENTS.replace('\n', "")]);
        let agents = Herdr::with_runner("flow", &script).agents().await.unwrap();
        assert_eq!(agents.len(), 2);
        let own = &agents[0];
        assert!(own.is_own() && own.is_claude());
        assert_eq!(own.target(), "xf-abc");
        assert_eq!(own.status, Status::Idle);
        assert_eq!(own.session_id.as_deref(), Some("ABC"));
        assert_eq!(own.title.as_deref(), Some("Fix the build"));
        let desk = &agents[1];
        assert!(!desk.is_own());
        assert_eq!(desk.target(), "w1:p1");
        assert_eq!(
            (desk.session_id.as_deref(), desk.session_path.as_deref()),
            (None, Some("/x.jsonl"))
        );
    }

    #[tokio::test]
    async fn a_pane_says_which_process_is_in_front() {
        // As Herdr 0.9.5 answers for a pane running Claude Code.
        let info = r#"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":108414,"foreground_processes":[{"argv":["claude"],"cmdline":"claude","cwd":"/src","name":"claude","pid":108414},{"argv":["node","mcp"],"cmdline":"node mcp","cwd":"/src","name":"node","pid":108906}],"pane_id":"w7:p1","shell_pid":108068},"type":"pane_process_info"}}"#;
        let gone = r#"{"error":{"code":"pane_not_found","message":"pane w9:p9 not found"},"id":"cli:request"}"#;
        let script = Script::new(&[info, gone]);
        let herdr = Herdr::with_runner("flow", &script);
        assert_eq!(herdr.foreground_pid("w7:p1").await.unwrap(), Some(108414));
        assert_eq!(
            script.calls()[0][2..],
            ["pane", "process-info", "--pane", "w7:p1"]
        );
        assert!(herdr.foreground_pid("w9:p9").await.is_err());
    }

    #[tokio::test]
    async fn an_error_reply_is_a_herdr_error() {
        let script = Script::new(&[NOT_FOUND]);
        let error = Herdr::with_runner("flow", &script)
            .prompt("nosuch", "hi")
            .await
            .unwrap_err();
        assert!(is_code(&error, HerdrError::AGENT_NOT_FOUND));
    }

    #[tokio::test]
    async fn a_session_report_prints_nothing_when_it_works() {
        // As Herdr 0.9.5 answers: silence, or a refusal.
        let gone = r#"{"error":{"code":"pane_not_found","message":"pane w9:p9 not found"},"id":"cli:request"}"#;
        let script = Script::new(&["", gone]);
        let herdr = Herdr::with_runner("flow", &script);
        herdr.report_session("w1:p1", "id-1").await.unwrap();
        let error = herdr.report_session("w9:p9", "id-1").await.unwrap_err();
        assert!(is_code(&error, "pane_not_found"));
    }

    #[tokio::test]
    async fn a_leading_dash_is_not_an_option() {
        let script = Script::new(&[r#"{"result":{"type":"agent_prompted"}}"#]);
        Herdr::with_runner("flow", &script)
            .prompt("xf-a", "-v please")
            .await
            .unwrap();
        assert_eq!(script.calls()[0].last().unwrap(), " -v please");
    }

    #[tokio::test]
    async fn a_start_stopped_at_a_dialog_comes_back_blocked() {
        let not_ready = r#"{"error":{"code":"agent_not_ready","message":"stopped at a dialog"}}"#;
        let got = r#"{"result":{"agent":{"pane_id":"w1:p2","name":"xf-a","agent":"claude","agent_status":"blocked"}}}"#;
        let script = Script::new(&[not_ready, got]);
        let herdr = Herdr::with_runner("flow", &script);
        let args = claude_arguments(Some("id-1"), None);
        let agent = herdr
            .start_claude("xf-a", "w1:p2", &args, 45_000)
            .await
            .unwrap();
        assert_eq!(agent.status, Status::Blocked);
        let start = &script.calls()[0];
        assert_eq!(start[start.len() - 3..], ["--", "--session-id", "id-1"]);
        assert_eq!(script.calls()[1][2..], ["agent", "get", "xf-a"]);
    }

    #[tokio::test]
    async fn lists_running_sessions() {
        let list = r#"{"sessions":[{"name":"default","running":true},{"name":"flow","running":true},{"name":"xfiles","running":false}]}"#;
        let script = Script::new(&[list]);
        assert_eq!(
            running_sessions(&&script).await.unwrap(),
            ["default", "flow"]
        );
    }

    #[test]
    fn names_agents_as_the_apps_do() {
        assert_eq!(agent_name("abc-DEF"), "xf-abcdef");
        // A UUID keeps its first 12 and last 17 characters: 32 in all.
        let name = agent_name("0f8e2c1a-4b5d-4e6f-8a9b-0c1d2e3f4a5b");
        assert_eq!(name, "xf-0f8e2c1a4b5df8a9b0c1d2e3f4a5b");
        assert_eq!(name.len(), 32);
    }

    #[test]
    fn resumes_with_the_same_id() {
        assert_eq!(
            claude_arguments(Some("new"), Some("old")),
            ["--resume", "old"]
        );
        assert_eq!(claude_arguments(Some("new"), None), ["--session-id", "new"]);
    }

    #[test]
    fn the_server_starts_in_a_login_shell() {
        let (program, args) = server_command("flow", false);
        assert!(program.starts_with('/'));
        assert_eq!(args, ["-lc", "exec herdr --session flow server"]);
        let (program, args) = server_command("flow", true);
        assert_eq!(program, "systemd-run");
        assert!(args.contains(&"--unit=herdr-flow".to_string()));
        assert_eq!(args.last().unwrap(), "exec herdr --session flow server");
    }
}
