// Port of agent/HerdrCLI.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G4

use crate::prelude::*;

/// What Herdr says an agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HerdrAgentStatus {
    Idle,
    Working,
    /// Waiting at an approval or question dialog.
    Blocked,
    /// Finished a turn nobody has looked at yet.
    Done,
    Unknown,
}

impl HerdrAgentStatus {
    pub const ALL: [HerdrAgentStatus; 5] = [
        HerdrAgentStatus::Idle,
        HerdrAgentStatus::Working,
        HerdrAgentStatus::Blocked,
        HerdrAgentStatus::Done,
        HerdrAgentStatus::Unknown,
    ];

    pub fn raw_value(self) -> &'static str {
        match self {
            HerdrAgentStatus::Idle => "idle",
            HerdrAgentStatus::Working => "working",
            HerdrAgentStatus::Blocked => "blocked",
            HerdrAgentStatus::Done => "done",
            HerdrAgentStatus::Unknown => "unknown",
        }
    }

    pub fn from_raw(raw: &str) -> Option<HerdrAgentStatus> {
        HerdrAgentStatus::ALL
            .into_iter()
            .find(|status| status.raw_value() == raw)
    }

    /// The agent is at its prompt and takes a message.
    pub fn accepts_prompt(self) -> bool {
        self == HerdrAgentStatus::Idle || self == HerdrAgentStatus::Done
    }
}

/// One agent in a Herdr pane, as `herdr agent list` reports it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HerdrAgent {
    pub pane_id: String,
    pub name: Option<String>,
    /// Herdr's label for the agent, e.g. `claude`.
    pub agent: Option<String>,
    pub status: HerdrAgentStatus,
    pub cwd: Option<String>,
    /// The agent's own terminal title; Claude Code puts the session title there.
    pub title: Option<String>,
    /// The agent's session id. Present only when the agent's Herdr integration
    /// hook is installed; without it Herdr sees the screen but not the session.
    pub session_id: Option<String>,
    pub session_path: Option<String>,
    /// The Herdr session the agent runs in: the location's own, the server's
    /// default one (a plain `herdr` at the desk), or another named one.
    pub session: Option<String>,
    /// The tab the pane sits in.
    pub tab_id: Option<String>,
    /// The pane Herdr has in front: the one an attached terminal shows.
    pub focused: bool,
    /// The agent's process, where the multiplexer says (herdr-core does).
    pub process_id: Option<i32>,
}

impl HerdrAgent {
    /// An agent in `pane_id` with every other field at its Kotlin default.
    pub fn new(pane_id: &str) -> Self {
        HerdrAgent {
            pane_id: pane_id.to_string(),
            name: None,
            agent: None,
            status: HerdrAgentStatus::Unknown,
            cwd: None,
            title: None,
            session_id: None,
            session_path: None,
            session: None,
            tab_id: None,
            focused: false,
            process_id: None,
        }
    }

    /// Pane ids repeat from one Herdr session to the next; the session tells them apart.
    pub fn id(&self) -> String {
        match &self.session {
            Some(session) => format!("{session}/{}", self.pane_id),
            None => self.pane_id.clone(),
        }
    }

    /// A terminal of herdr-core rather than a pane of Herdr's TUI.
    pub fn is_core(&self) -> bool {
        self.session.as_deref() == Some(HerdrCore::SESSION)
    }

    /// A terminal of Rex rather than a pane of Herdr's TUI.
    pub fn is_rex(&self) -> bool {
        self.session.as_deref() == Some(Rex::SESSION)
    }

    /// A terminal of herdr-core or Rex, which keep no session for it: its
    /// agent is known by what it reports and by its process, and no hook tells
    /// of it.
    pub fn known_by_process(&self) -> bool {
        self.is_core() || self.is_rex()
    }

    /// Whether its screen is read with its colours, which tell a hint from
    /// what was typed: Herdr's TUI and Rex keep them, herdr-core does not.
    pub fn screen_has_colours(&self) -> bool {
        !self.is_core()
    }

    /// Whether a terminal can show it: one attaches to its Herdr session or its
    /// core terminal. Rex has no command that does.
    pub fn can_open_terminal(&self) -> bool {
        !self.is_rex()
    }

    pub fn runtime(&self) -> Option<TerminalRuntime> {
        if self.is_core() {
            Some(TerminalRuntime::Core)
        } else if self.is_rex() {
            Some(TerminalRuntime::Rex)
        } else {
            None
        }
    }

    /// What the SSH terminal attaches to show this agent: its Herdr session,
    /// or its core terminal (`HerdrCore::attach_session`); nothing for a Rex
    /// terminal.
    pub fn terminal_session(&self) -> Option<String> {
        if self.is_core() {
            Some(HerdrCore::attach_session(&self.pane_id))
        } else if self.is_rex() {
            None
        } else {
            self.session.clone()
        }
    }

    /// What `herdr agent …` commands take: the name when there is one.
    pub fn target(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.pane_id)
    }

    pub fn kind(&self) -> Option<AgentKind> {
        self.agent.as_deref().and_then(AgentKind::from_raw)
    }

    /// The same agent, as found in `session`.
    pub fn in_session(&self, session: &str) -> HerdrAgent {
        HerdrAgent {
            session: Some(session.to_string()),
            ..self.clone()
        }
    }

    /// The same agent, running `session_id` now: Herdr was told, or its hook
    /// said so.
    pub fn running(&self, session_id: &str) -> HerdrAgent {
        HerdrAgent {
            session_id: Some(session_id.to_string()),
            session_path: None,
            ..self.clone()
        }
    }

    /// The same agent with no session: one whose pane moved on to a
    /// conversation that has no log yet (Codex after `/new`).
    pub fn without_session(&self) -> HerdrAgent {
        HerdrAgent {
            session_id: None,
            session_path: None,
            ..self.clone()
        }
    }

    /// The same agent in another state: a Codex waiting at a picker Herdr
    /// reads as idle is shown as waiting.
    pub fn with_status(&self, status: HerdrAgentStatus) -> HerdrAgent {
        HerdrAgent {
            status,
            ..self.clone()
        }
    }

    /// The pane's title when it says something about the session. Until the
    /// agent names its session the title is only the command ("claude").
    pub fn session_title(&self) -> Option<String> {
        let title = AgentText::trim_spaces(self.title.as_deref()?);
        if title.is_empty() {
            return None;
        }
        let generic = AgentKind::ALL.iter().any(|kind| {
            [kind.display_name(), kind.binary_name(), kind.speaker_name()]
                .iter()
                .any(|name| kt::equals_ignore_case(name, title))
        });
        (!generic).then(|| title.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HerdrIntegrationState {
    NotInstalled,
    Current,
    Outdated,
}

impl HerdrIntegrationState {
    pub const ALL: [HerdrIntegrationState; 3] = [
        HerdrIntegrationState::NotInstalled,
        HerdrIntegrationState::Current,
        HerdrIntegrationState::Outdated,
    ];
}

/// The screen text `herdr agent read` returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HerdrReadSource {
    Visible,
    Recent,
    RecentUnwrapped,
}

impl HerdrReadSource {
    pub const ALL: [HerdrReadSource; 3] = [
        HerdrReadSource::Visible,
        HerdrReadSource::Recent,
        HerdrReadSource::RecentUnwrapped,
    ];

    pub fn raw_value(self) -> &'static str {
        match self {
            HerdrReadSource::Visible => "visible",
            HerdrReadSource::Recent => "recent",
            HerdrReadSource::RecentUnwrapped => "recent-unwrapped",
        }
    }

    pub fn from_raw(raw: &str) -> Option<HerdrReadSource> {
        HerdrReadSource::ALL
            .into_iter()
            .find(|source| source.raw_value() == raw)
    }
}

/// Commands for one Herdr session, each a complete SSH `exec` payload.
///
/// Herdr 0.9.5 (protocol 22). Every command runs without a TTY and prints one
/// JSON object; errors go to stderr, which is folded into stdout here so one
/// parser reads both.
///
/// Kotlin's constructor takes the raw session name (default
/// `HERDR_DEFAULT_SESSION`) and sanitizes it; the owner ports that as
/// `HerdrCLI::new`. Equality is by `session`, as in Kotlin.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HerdrCLI {
    /// The session's name, as `sanitize_session_name` leaves it.
    pub session: String,
}

impl HerdrCLI {
    /// `SshTerminalRecovery.defaultSessionName` on iOS: the session tmux and
    /// Zellij attach unless the location names another. Not Herdr's.
    pub const DEFAULT_SESSION_NAME: &str = "xfiles";

    /// The session a plain `herdr` attaches (`HerdrCLI.defaultSession` on
    /// iOS). XFiles uses it too, so the desk, the phone and the agent apps
    /// all see the same workspaces and agents.
    pub const HERDR_DEFAULT_SESSION: &str = "default";

    const NEEDS_HERDR: &str = "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }";

    pub const DONE_MARKER: &str = "xf-done";

    /// What the commands print where `herdr` is not installed.
    pub const NOT_INSTALLED_MARKER: &str = "xf-no-herdr";

    /// `herdr` for the default session, as at the desk; `herdr --session <name>`
    /// for another one an agent runs in.
    pub fn program(&self) -> Vec<String> {
        if self.session == HerdrCLI::HERDR_DEFAULT_SESSION {
            vec!["herdr".to_string()]
        } else {
            vec![
                "herdr".to_string(),
                "--session".to_string(),
                self.session.clone(),
            ]
        }
    }

    /// Commands for the Herdr session `session` names, sanitized: Kotlin's
    /// constructor (its default, `HERDR_DEFAULT_SESSION`, is `Default`).
    pub fn new(session: &str) -> Self {
        HerdrCLI {
            session: HerdrCLI::sanitize_session_name(session, HerdrCLI::HERDR_DEFAULT_SESSION, 32),
        }
    }

    fn run(&self, arguments: &[&str]) -> String {
        let mut words = self.program();
        words.extend(arguments.iter().map(|argument| argument.to_string()));
        AgentShell::login(&[HerdrCLI::NEEDS_HERDR.to_string(), quoted(&words) + " 2>&1"])
    }

    pub fn agent_list(&self) -> String {
        self.run(&["agent", "list"])
    }

    pub fn agent_get(&self, target: &str) -> String {
        self.run(&["agent", "get", target])
    }

    /// Types `text` into the agent and presses Return.
    pub fn prompt(&self, target: &str, text: &str) -> String {
        // A leading dash would be read as an option; a space in front is not.
        let safe = if text.starts_with('-') {
            format!(" {text}")
        } else {
            text.to_string()
        };
        self.run(&["agent", "prompt", target, &safe])
    }

    pub fn send_keys(&self, target: &str, keys: &[String]) -> String {
        let mut arguments = vec!["agent", "send-keys", target];
        arguments.extend(keys.iter().map(String::as_str));
        self.run(&arguments)
    }

    /// What a pane shows, agent or not: a shell where the agent quit at once.
    pub fn pane_read(&self, pane_id: &str) -> String {
        self.run(&["pane", "read", pane_id, "--source", "visible"])
    }

    /// Which processes hold the pane's terminal; see `HerdrReply::shell_idle`.
    pub fn pane_process_info(&self, pane_id: &str) -> String {
        self.run(&["pane", "process-info", "--pane", pane_id])
    }

    /// Closes a pane XFiles opened for an agent that never came up.
    pub fn pane_close(&self, pane_id: &str) -> String {
        self.run(&["pane", "close", pane_id])
    }

    /// Plain text, not JSON; with `ansi`, with the screen's colours and
    /// styles.
    pub fn read(
        &self,
        target: &str,
        source: HerdrReadSource,
        lines: Option<i32>,
        ansi: bool,
    ) -> String {
        let lines = lines.map(|lines| lines.to_string());
        let mut arguments = vec!["agent", "read", target, "--source", source.raw_value()];
        if let Some(lines) = &lines {
            arguments.extend(["--lines", lines.as_str()]);
        }
        if ansi {
            arguments.extend(["--format", "ansi"]);
        }
        self.run(&arguments)
    }

    /// Brings the agent's pane to the front, so the terminal opens on it.
    pub fn focus(&self, target: &str) -> String {
        self.run(&["agent", "focus", target])
    }

    pub fn workspace_list(&self) -> String {
        self.run(&["workspace", "list"])
    }

    /// A new shell pane in `cwd`: a tab in `workspace_id`, or a first
    /// workspace.
    pub fn create_pane(&self, workspace_id: Option<&str>, cwd: &str, label: &str) -> String {
        if let Some(workspace_id) = workspace_id {
            return self.run(&[
                "tab",
                "create",
                "--workspace",
                workspace_id,
                "--cwd",
                cwd,
                "--label",
                label,
                "--no-focus",
            ]);
        }
        self.run(&[
            "workspace",
            "create",
            "--cwd",
            cwd,
            "--label",
            label,
            "--no-focus",
        ])
    }

    /// Starts an agent in an idle shell pane. Returns once it is ready, or
    /// with `agent_not_ready` when it stops at a dialog first.
    pub fn start_agent(
        &self,
        name: &str,
        kind: AgentKind,
        pane_id: &str,
        arguments: &[String],
        timeout_ms: i32,
    ) -> String {
        let timeout = timeout_ms.to_string();
        let mut words = vec![
            "agent",
            "start",
            name,
            "--kind",
            kind.herdr_kind(),
            "--pane",
            pane_id,
            "--timeout",
            &timeout,
        ];
        if !arguments.is_empty() {
            words.push("--");
            words.extend(arguments.iter().map(String::as_str));
        }
        self.run(&words)
    }

    /// Tells Herdr which session a pane runs, as Claude Code's integration
    /// hook does at startup. Herdr keeps it in memory; no file is written.
    /// Herdr takes it only from the hook's own source name.
    ///
    /// Herdr 0.9.5 keeps the report with the highest sequence number, as the
    /// hook sends them (its time in nanoseconds), so the server's clock
    /// numbers this one too. Once a pane has a session, Herdr moves it to
    /// another only for a report that says how that one started:
    /// `start_source` "clear" after a `/new`, as the hook says it.
    pub fn report_session(
        &self,
        pane_id: &str,
        kind: AgentKind,
        session_id: &str,
        start_source: Option<&str>,
    ) -> String {
        let mut words = self.program();
        words.extend(
            [
                "pane",
                "report-agent-session",
                pane_id,
                "--source",
                kind.herdr_source(),
                "--agent",
                kind.herdr_kind(),
                "--agent-session-id",
                session_id,
            ]
            .map(str::to_string),
        );
        if let Some(start_source) = start_source {
            words.extend([
                "--session-start-source".to_string(),
                start_source.to_string(),
            ]);
        }
        AgentShell::login(&[
            HerdrCLI::NEEDS_HERDR.to_string(),
            quoted(&words) + r#" --seq "$(date +%s)999999999" 2>&1"#,
        ])
    }

    /// Starts the session's server without a terminal attached, and waits
    /// until it answers. A server already running is left alone.
    pub fn start_server(&self) -> String {
        // The session name is letters, digits, `-` and `_`: safe unquoted.
        let herdr = self.program().join(" ");
        AgentShell::login(&[
            HerdrCLI::NEEDS_HERDR.to_string(),
            // Not nohup: on a Mac it refuses to run without a terminal ("can't
            // detach from console"), as over this exec channel. An ignored
            // hangup survives the exec, and the login closing.
            format!(
                r#"{herdr} agent list >/dev/null 2>&1 || {{ (trap "" HUP; exec {herdr} server </dev/null >/dev/null 2>&1) & }}"#
            ),
            format!(
                "i=0; while [ $i -lt 20 ]; do {herdr} agent list >/dev/null 2>&1 && break; i=$((i+1)); sleep 0.25; done"
            ),
            format!("{herdr} agent list 2>&1"),
        ])
    }

    /// `agent list` for every Herdr session running on the server, each after
    /// an `xf-session <name>` line. The default session, the one XFiles and
    /// a plain `herdr` use, is asked first even when it is not running;
    /// others (one an older XFiles started as `xfiles`, say) still have
    /// agents to show. Then herdr-core's terminals (the Herdr app's), after
    /// an `xf-core` line (`HerdrCore::list_lines`), and Rex's, after an
    /// `xf-rex` line (`Rex::list_lines`); each where it is installed.
    /// Without `herdr`, neither Herdr nor core is asked; without `rex`, Rex
    /// is not.
    pub fn live_across_sessions(herdr: bool, rex: bool) -> String {
        let own = HerdrCLI::HERDR_DEFAULT_SESSION;
        // Session names are letters, digits, `_` and `-`; the JSON is one line.
        let running = r#"herdr session list --json 2>/dev/null | tr '{' '\n' | grep -E '"running": ?true' | sed -n 's/.*"name": \{0,1\}"\([A-Za-z0-9_-]*\)".*/\1/p'"#;
        let mut lines = if herdr {
            let mut lines = vec![
                // A `while read` loop: zsh, a common login shell, does not split `$names`.
                format!(
                    r#"if command -v herdr >/dev/null 2>&1; then {{ echo {own}; {running}; }} | awk '!seen[$0]++' | while IFS= read -r n; do "#
                ) + &format!(
                    r#"echo "xf-session $n"; if [ "$n" = default ]; then herdr agent list </dev/null 2>&1; else herdr --session "$n" agent list </dev/null 2>&1; fi; echo; done; else echo {}; fi"#,
                    HerdrCLI::NOT_INSTALLED_MARKER
                ),
            ];
            lines.extend(HerdrCore::list_lines());
            lines
        } else {
            vec![
                format!("echo {}", HerdrCLI::NOT_INSTALLED_MARKER),
                format!("echo {}", HerdrCore::MISSING),
            ]
        };
        if rex {
            lines.extend(Rex::list_lines());
        } else {
            lines.push(format!("echo {}", Rex::MISSING));
        }
        lines.push(format!("echo {}", HerdrCLI::DONE_MARKER));
        AgentShell::login(&lines)
    }

    /// The bottom of each agent's screen, each after an `xf-screen <id>`
    /// line: Claude Code's footer and the background work listed under it.
    /// One command for the lot, so a list of sessions costs one round trip.
    pub fn screen_bottoms(agents: &[HerdrAgent], lines: i32, ansi: bool) -> String {
        let mut script = Vec::new();
        if agents.iter().any(|agent| !agent.known_by_process()) {
            script.push(HerdrCLI::NEEDS_HERDR.to_string());
        }
        if agents.iter().any(HerdrAgent::is_core) {
            script.push(HerdrCore::RESOLVE.to_string());
        }
        if agents.iter().any(HerdrAgent::is_rex) {
            script.push(Rex::RESOLVE.to_string());
        }
        for agent in agents {
            let marker = format!(
                "echo {}; ",
                AgentShell::quote(&format!("xf-screen {}", agent.id()))
            );
            if agent.is_core() {
                // Core keeps no colours for a reader, and its screen is tall.
                script.push(format!(
                    r#"{marker}[ -n "$hc" ] && "$hc" read {} </dev/null 2>&1 | tail -n {lines}"#,
                    AgentShell::quote(&agent.pane_id)
                ));
                continue;
            }
            if agent.is_rex() {
                // A capture holds the scrollback too, and ends with a line break.
                let format = if ansi { " --format vt" } else { "" };
                script.push(format!(
                    r#"{marker}[ -n "$rx" ] && REX_AUTOSTART=0 "$rx" capture -b {}{format} </dev/null 2>/dev/null | tail -n {lines} | tr -d '\r'"#,
                    AgentShell::quote(&agent.pane_id)
                ));
                continue;
            }
            let cli = HerdrCLI::new(
                agent
                    .session
                    .as_deref()
                    .unwrap_or(HerdrCLI::HERDR_DEFAULT_SESSION),
            );
            let mut words = cli.program();
            words.extend(
                [
                    "agent",
                    "read",
                    agent.target(),
                    "--source",
                    "visible",
                    "--lines",
                ]
                .map(str::to_string),
            );
            words.push(lines.to_string());
            if ansi {
                words.extend(["--format".to_string(), "ansi".to_string()]);
            }
            // An ANSI read ends without a line break; the next marker needs its own line.
            script.push(format!(
                "{marker}{} </dev/null 2>&1{}",
                quoted(&words),
                if ansi { "; echo" } else { "" }
            ));
        }
        script.push(format!("echo {}", HerdrCLI::DONE_MARKER));
        AgentShell::login(&script)
    }

    /// Closes the panes of agents XFiles started and no longer needs, each
    /// in its own session, one `xf-closed <id>` line for each that went. A
    /// tab with no other pane goes with its pane, a Rex window with its
    /// terminal.
    pub fn close_panes(agents: &[HerdrAgent]) -> String {
        let mut script = Vec::new();
        if agents.iter().any(|agent| !agent.known_by_process()) {
            script.push(HerdrCLI::NEEDS_HERDR.to_string());
        }
        if agents.iter().any(HerdrAgent::is_core) {
            script.push(HerdrCore::RESOLVE.to_string());
        }
        if agents.iter().any(HerdrAgent::is_rex) {
            script.push(Rex::RESOLVE.to_string());
            script.push(Rex::CALL.to_string());
        }
        for agent in agents {
            let closed = format!(
                "echo {}",
                AgentShell::quote(&format!("xf-closed {}", agent.id()))
            );
            if agent.is_core() {
                script.push(format!(
                    "{} && {closed}",
                    HerdrCore::close_line(&agent.pane_id)
                ));
                continue;
            }
            if agent.is_rex() {
                script.push(format!(
                    r#"[ -n "$rx" ] && {} && {closed}"#,
                    Rex::close_line(&agent.pane_id)
                ));
                continue;
            }
            let cli = HerdrCLI::new(
                agent
                    .session
                    .as_deref()
                    .unwrap_or(HerdrCLI::HERDR_DEFAULT_SESSION),
            );
            let mut words = cli.program();
            words.extend(["pane", "close", agent.pane_id.as_str()].map(str::to_string));
            script.push(format!(
                "{} </dev/null >/dev/null 2>&1 && {closed}",
                quoted(&words)
            ));
        }
        script.push(format!("echo {}", HerdrCLI::DONE_MARKER));
        AgentShell::login(&script)
    }

    /// Text, one line per integration: `claude: current (v11) (/path)`.
    pub fn integration_status() -> String {
        AgentShell::login(&[HerdrCLI::NEEDS_HERDR, "herdr integration status 2>&1"])
    }

    /// Installs the hook that tells Herdr which session a pane is running.
    /// It writes into the agent's own folder and does nothing outside Herdr.
    pub fn integration_install(kind: AgentKind) -> String {
        AgentShell::login(&[
            HerdrCLI::NEEDS_HERDR.to_string(),
            format!(
                "herdr integration install {} 2>&1 && echo xf-ok",
                kind.herdr_kind()
            ),
        ])
    }

    /// The agent's own arguments, before a first prompt: Codex resumes with a
    /// subcommand (`codex resume <id>`), the Antigravity CLI with
    /// `--conversation`, Claude Code and Grok with options in front.
    pub fn agent_arguments(
        kind: AgentKind,
        resume: Option<&str>,
        options: &AgentStartOptions,
        new_session_id: Option<&str>,
    ) -> Vec<String> {
        let mut words = options.arguments(kind, None);
        match resume {
            // Claude Code and Grok take the id of a new session from the
            // caller, so its log is known before the agent writes it.
            None => {
                if let Some(new_session_id) = new_session_id.filter(|_| kind.takes_session_id()) {
                    words.extend(["--session-id".to_string(), new_session_id.to_string()]);
                }
                words
            }
            Some(resume) if kind == AgentKind::Codex => {
                let mut resumed = vec!["resume".to_string(), resume.to_string()];
                resumed.append(&mut words);
                resumed
            }
            Some(resume) if kind == AgentKind::Agy => {
                words.extend(["--conversation".to_string(), resume.to_string()]);
                words
            }
            Some(resume) => {
                words.extend(["--resume".to_string(), resume.to_string()]);
                words
            }
        }
    }

    /// A name Herdr accepts for an agent: `[a-z][a-z0-9_-]{0,31}`, unique
    /// among live agents. Built from the session id so a resume finds it
    /// again.
    pub fn agent_name(session_id: &str) -> String {
        let lower = session_id.to_lowercase();
        let clean: Vec<&str> = AgentText::characters(&lower)
            .into_iter()
            .filter(|character| AgentText::is_ascii_alphanumeric(character))
            .collect();
        // Herdr allows 32 characters. The id's start and end both go in, so
        // ids that share a beginning (made by another tool, or by hand) do
        // not name the same agent.
        if clean.len() <= 29 {
            return format!("xf-{}", clean.concat());
        }
        format!(
            "xf-{}{}",
            clean[..12].concat(),
            clean[clean.len() - 17..].concat()
        )
    }

    /// `HerdrCLI.sanitizeSessionName` on iOS
    /// (`apple/Sources/MuxviewCore/Agents/HerdrCLI.swift`): lowercase
    /// letters, digits, `-` and `_` only, so the name is safe unquoted in a
    /// shell command.
    pub fn sanitize_session_name(raw: &str, fallback: &str, max_length: i32) -> String {
        let lower = raw.to_lowercase();
        // Java's `Character.isAlphabetic` and its three number categories are
        // Rust's `is_alphabetic` and `is_numeric`.
        let mut collapsed: String = AgentText::characters(&lower)
            .into_iter()
            .filter(|character| {
                character
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_alphabetic() || first.is_numeric())
                    || *character == "-"
                    || *character == "_"
            })
            .collect();
        while collapsed.contains("--") {
            collapsed = collapsed.replace("--", "-");
        }
        let collapsed = collapsed.trim_matches(['-', '_']);
        if collapsed.is_empty() {
            return fallback.to_string();
        }
        AgentText::prefix(collapsed, max_length.max(1) as usize).to_string()
    }
}

impl Default for HerdrCLI {
    /// Herdr's default session, as a plain `herdr` at the desk uses.
    fn default() -> Self {
        HerdrCLI::new(HerdrCLI::HERDR_DEFAULT_SESSION)
    }
}

/// Reads what the commands in `HerdrCLI` print.
pub struct HerdrReply;

impl HerdrReply {
    /// The JSON object in the output (`object(_:)` in the Swift original; the
    /// word is reserved in Kotlin). A login shell may print a banner first,
    /// so every line is tried. Fails with Herdr's error for an error reply.
    pub fn json_object(output: &str) -> Result<JsonValObj> {
        let mut saw_missing = false;
        for raw in AgentText::lines(output, true) {
            let line = AgentText::trim_spaces(raw);
            if line == "xf-no-herdr" {
                saw_missing = true;
            }
            if !line.starts_with('{') {
                continue;
            }
            let Some(reply) = parse_object(line) else {
                continue;
            };
            if let Some(error) = reply.get("error").and_then(JsonVal::as_obj) {
                return Err(AgentError::herdr(
                    string(error.get("code")).unwrap_or("error"),
                    string(error.get("message")).unwrap_or(""),
                ));
            }
            if reply.get("result").is_some() {
                return Ok(reply);
            }
        }
        Err(AgentError::herdr(
            HerdrError::NO_REPLY,
            if saw_missing {
                "herdr is not installed"
            } else {
                "no reply from herdr"
            },
        ))
    }

    /// What `HerdrCLI::live_across_sessions` printed: the agents of every
    /// session that answered, each tagged with its session, and those of
    /// herdr-core and Rex. Not installed only where none of Herdr, core and
    /// Rex is.
    pub fn live_across_sessions(output: &str) -> Result<AgentLiveState> {
        let mut blocks: Vec<(String, Vec<&str>)> = Vec::new();
        let mut complete = false;
        let mut herdr_missing = false;
        let mut core_missing = false;
        let mut rex_missing = false;
        let mut rex_said = false;
        for raw in AgentText::lines(output, false) {
            let line = AgentText::trim_spaces(raw);
            if line == HerdrCLI::NOT_INSTALLED_MARKER {
                herdr_missing = true;
            } else if line == HerdrCore::MISSING {
                core_missing = true;
            } else if line == HerdrCore::STOPPED {
                // Core is installed and not running: nothing to read.
            } else if line == Rex::MISSING {
                rex_missing = true;
            } else if line == Rex::STOPPED {
                rex_said = true;
            } else if line == HerdrCLI::DONE_MARKER {
                complete = true;
            } else if line == HerdrCore::LIST_MARKER {
                blocks.push((HerdrCore::SESSION.to_string(), Vec::new()));
            } else if line == Rex::LIST_MARKER {
                rex_said = true;
                blocks.push((Rex::SESSION.to_string(), Vec::new()));
            } else if let Some(session) = line.strip_prefix("xf-session ") {
                blocks.push((session.to_string(), Vec::new()));
            } else if let Some((_, text)) = blocks.last_mut() {
                text.push(raw);
            }
        }
        // A script that says nothing of Rex asked no Rex.
        if !rex_said {
            rex_missing = true;
        }
        // An older script stops at a missing Herdr.
        if herdr_missing && ((core_missing && rex_missing) || !complete) {
            return Ok(AgentLiveState::NotInstalled);
        }
        if !complete {
            return Err(AgentError::herdr(
                HerdrError::NO_REPLY,
                "no reply from herdr",
            ));
        }
        let mut agents = Vec::new();
        let mut answered = false;
        let mut failure: Option<AgentError> = None;
        for (session, text) in blocks {
            let text = text.join("\n");
            if session == HerdrCore::SESSION {
                // A reply that is not herdr-core's counts as no core.
                match HerdrCore::agents(&text) {
                    Ok(found) => {
                        agents.extend(found);
                        answered = true;
                    }
                    Err(_) => core_missing = true,
                }
                continue;
            }
            if session == Rex::SESSION {
                // Nor does one that is not Rex's count as Rex.
                match Rex::agents(&text) {
                    Ok(found) => {
                        agents.extend(found);
                        answered = true;
                    }
                    Err(_) => rex_missing = true,
                }
                continue;
            }
            match HerdrReply::agents(&text) {
                Ok(found) => {
                    agents.extend(found.iter().map(|agent| agent.in_session(&session)));
                    answered = true;
                }
                Err(error) => {
                    if error.herdr_code() == Some(HerdrError::SERVER_NOT_RUNNING) {
                        continue;
                    }
                    failure.get_or_insert(error);
                }
            }
        }
        if answered {
            return Ok(AgentLiveState::Running { agents });
        }
        if herdr_missing && core_missing && rex_missing {
            return Ok(AgentLiveState::NotInstalled);
        }
        if let Some(failure) = failure {
            if failure.herdr_code() != Some(HerdrError::NO_REPLY) {
                return Err(failure);
            }
        }
        Ok(AgentLiveState::NotRunning)
    }

    /// What `HerdrCLI::screen_bottoms` printed, by agent id. An agent whose
    /// read failed is left out.
    pub fn screen_bottoms(output: &str) -> IndexMap<String, String> {
        let mut screens = IndexMap::new();
        let mut current: Option<String> = None;
        let mut text: Vec<&str> = Vec::new();
        let close = |current: &Option<String>,
                     text: &mut Vec<&str>,
                     screens: &mut IndexMap<String, String>| {
            if let Some(id) = current {
                if !text
                    .iter()
                    .any(|line| line.starts_with("{\"") && line.contains("\"error\""))
                {
                    screens.insert(id.clone(), text.join("\n"));
                }
            }
            text.clear();
        };
        for raw in AgentText::lines(output, false) {
            if let Some(id) = raw.strip_prefix("xf-screen ") {
                close(&current, &mut text, &mut screens);
                current = Some(id.to_string());
            } else if raw == HerdrCLI::DONE_MARKER {
                close(&current, &mut text, &mut screens);
                current = None;
            } else if current.is_some() {
                text.push(raw);
            }
        }
        screens
    }

    pub fn agents(output: &str) -> Result<Vec<HerdrAgent>> {
        let result = HerdrReply::result(output)?;
        Ok(objects(result.get("agents"))
            .into_iter()
            .filter_map(HerdrReply::agent_from)
            .collect())
    }

    /// The agent in a `get`, `prompt`, `start` or `wait` reply.
    pub fn agent(output: &str) -> Result<HerdrAgent> {
        let result = HerdrReply::result(output)?;
        result
            .get("agent")
            .and_then(JsonVal::as_obj)
            .and_then(HerdrReply::agent_from)
            .ok_or_else(|| AgentError::herdr(HerdrError::NO_REPLY, "no agent in reply"))
    }

    /// The pane a `workspace create` or `tab create` reply made.
    pub fn root_pane_id(output: &str) -> Result<String> {
        let result = HerdrReply::result(output)?;
        result
            .get("root_pane")
            .and_then(JsonVal::as_obj)
            .and_then(|pane| string(pane.get("pane_id")))
            .map(str::to_string)
            .ok_or_else(|| AgentError::herdr(HerdrError::NO_REPLY, "no pane in reply"))
    }

    pub fn workspace_ids(output: &str) -> Result<Vec<String>> {
        let result = HerdrReply::result(output)?;
        Ok(objects(result.get("workspaces"))
            .into_iter()
            .filter_map(|workspace| string(workspace.get("workspace_id")).map(str::to_string))
            .collect())
    }

    /// True when only the pane's shell holds its terminal: whatever was
    /// started in it has exited. `None` when the output is not a process
    /// report.
    pub fn shell_idle(output: &str) -> Option<bool> {
        let reply = HerdrReply::json_object(output).ok()?;
        let info = reply
            .get("result")
            .and_then(JsonVal::as_obj)?
            .get("process_info")
            .and_then(JsonVal::as_obj)?;
        let shell = info.get("shell_pid").and_then(JsonVal::as_num)?;
        let group = info
            .get("foreground_process_group_id")
            .and_then(JsonVal::as_num)?;
        Some(group == shell)
    }

    /// Fails when the reply is an error; otherwise the command went through.
    pub fn check(output: &str) -> Result<()> {
        HerdrReply::json_object(output).map(|_| ())
    }

    pub fn integration_state(output: &str, kind: AgentKind) -> Option<HerdrIntegrationState> {
        let prefix = format!("{}: ", kind.herdr_kind());
        for raw in AgentText::lines(output, true) {
            let line = AgentText::trim_spaces(raw);
            let Some(rest) = line.strip_prefix(&prefix) else {
                continue;
            };
            if rest.starts_with("not installed") {
                return Some(HerdrIntegrationState::NotInstalled);
            }
            if rest.starts_with("current") {
                return Some(HerdrIntegrationState::Current);
            }
            if rest.starts_with("outdated") {
                return Some(HerdrIntegrationState::Outdated);
            }
        }
        None
    }

    fn result(output: &str) -> Result<JsonValObj> {
        Ok(HerdrReply::json_object(output)?
            .swap_remove("result")
            .and_then(JsonVal::into_obj)
            .unwrap_or_default())
    }

    fn agent_from(raw: &JsonValObj) -> Option<HerdrAgent> {
        let pane_id = string(raw.get("pane_id"))?;
        let mut session_id = None;
        let mut session_path = None;
        let session = raw.get("agent_session").and_then(JsonVal::as_obj);
        if let Some(session) = session {
            if let Some(value) = string(session.get("value")) {
                if string(session.get("kind")) == Some("path") {
                    session_path = Some(value.to_string());
                } else {
                    session_id = Some(value.to_string());
                }
            }
        }
        Some(HerdrAgent {
            name: string(raw.get("name")).map(str::to_string),
            agent: string(raw.get("agent")).map(str::to_string),
            status: HerdrAgentStatus::from_raw(string(raw.get("agent_status")).unwrap_or(""))
                .unwrap_or(HerdrAgentStatus::Unknown),
            cwd: string(raw.get("cwd")).map(str::to_string),
            title: string(raw.get("terminal_title_stripped"))
                .or_else(|| string(raw.get("title")))
                .map(str::to_string),
            session_id,
            session_path,
            tab_id: string(raw.get("tab_id")).map(str::to_string),
            focused: raw
                .get("focused")
                .and_then(JsonVal::as_bool)
                .unwrap_or(false),
            ..HerdrAgent::new(pane_id)
        })
    }
}

/// The part of an agent's screen that asks the person something.
pub struct AgentScreenText;

impl AgentScreenText {
    /// The marks a dashed separator line is drawn with.
    const SEPARATOR_MARKS: &[char] = &['╌', '╍', '┄', '┅', '┈', '┉', '─', '━', '═', '-', '·'];

    /// The dialog a blocked agent is waiting on: what follows the last
    /// full-width rule on its screen, the same region Herdr reads to decide
    /// the agent is blocked. Falls back to the last lines of the screen.
    /// Claude Code's questions draw a rule inside their list of choices
    /// ("6. Chat about this" sits under one), so a list that goes on below a
    /// rule starts at the rule above it.
    pub fn dialog(from_screen: &str, max_lines: i32) -> String {
        // Dashed separators inside the dialog (around a diff, say) wrap into
        // several lines of dots on a phone; the text reads fine without them.
        let lines = AgentScreenText::dialog_lines(from_screen)
            .into_iter()
            .map(|line| {
                if AgentScreenText::is_separator(&line) {
                    String::new()
                } else {
                    line
                }
            });
        // Blank runs waste a phone screen; keep one.
        let mut kept: Vec<String> = Vec::new();
        for line in lines {
            if line.is_empty() && kept.last().is_none_or(String::is_empty) {
                continue;
            }
            kept.push(line);
        }
        let max_lines = max_lines.max(0) as usize;
        if kept.len() > max_lines {
            kept.drain(..kept.len() - max_lines);
        }
        kept.join("\n")
    }

    /// The dialog's lines as the screen has them, separators included, for
    /// `dialog` and `AgentDialogLayout`.
    pub fn dialog_lines(from_screen: &str) -> Vec<String> {
        AgentScreenText::dialog_region(from_screen).lines
    }

    pub fn dialog_region(from_screen: &str) -> AgentScreenTextDialogRegion {
        let mut lines: Vec<&str> = AgentText::lines(from_screen, false)
            .into_iter()
            .map(|line| line.trim_end_matches(AgentText::is_whitespace))
            .collect();
        while lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        // Indices are signed, as in the Kotlin: -1 is "no rule".
        let last_rule = |lines: &[&str]| -> isize {
            lines
                .iter()
                .rposition(|line| AgentScreenText::is_rule(line))
                .map_or(-1, |at| at as isize)
        };
        let mut rule = last_rule(&lines);
        while rule >= 0 {
            let Some(next) = lines[rule as usize + 1..]
                .iter()
                .find(|line| !AgentText::trim_spaces(line).is_empty())
            else {
                break;
            };
            let Some(number) = AgentScreenText::choice_number(next) else {
                break;
            };
            if number <= 1 {
                break;
            }
            // No rule above: the screen's last lines, as with no rule at all.
            rule = last_rule(&lines[..rule as usize]);
        }
        if rule < 0 {
            // Codex draws no rule above its question; it starts at Codex's own
            // last line ("• Running curl …"), not at the top of the screen.
            let first = lines
                .iter()
                .position(|line| AgentScreenText::choice_number(line) == Some(1));
            if let Some(first) = first.filter(|&first| first > 0) {
                rule = lines[..first]
                    .iter()
                    .rposition(|line| AgentText::trim_spaces(line).starts_with("• "))
                    .map_or(-1, |at| at as isize)
                    - 1;
            }
            if rule < -1 {
                rule = -1;
            }
        }
        let mut after_rule = false;
        if rule >= 0 && (rule as usize) + 1 < lines.len() {
            after_rule = AgentScreenText::is_rule(lines[rule as usize]);
            lines.drain(..=rule as usize);
        }
        AgentScreenTextDialogRegion {
            lines: lines.into_iter().map(str::to_string).collect(),
            after_rule,
        }
    }

    /// How wide the screen's rules are: the terminal's width, near enough to
    /// tell a line it wrapped from one that ended. `None` with no rule.
    pub fn rule_width(of_screen: &str) -> Option<i32> {
        AgentText::lines(of_screen, true)
            .into_iter()
            .map(|line| line.trim_end_matches(AgentText::is_whitespace))
            .filter(|line| AgentScreenText::is_rule(line))
            .map(|line| AgentText::characters(line).len() as i32)
            .max()
    }

    /// A full-width rule (`────`), as opposed to a dashed separator.
    pub fn is_rule_line(line: &str) -> bool {
        AgentScreenText::is_rule(line)
    }

    /// A separator line of any kind: a rule or dashes.
    pub fn is_separator_line(line: &str) -> bool {
        AgentScreenText::is_separator(line)
    }

    /// The last lines a pane shows after a start that failed, without the
    /// shell prompt it came back to: usually the agent's own error.
    pub fn failure_lines(screen: &str, count: i32) -> String {
        static PROMPT: LazyLock<Regex> =
            LazyLock::new(|| Regex::new("[%$#>] ?$").expect("a valid pattern"));
        let mut lines: Vec<&str> = AgentText::lines(screen, true)
            .into_iter()
            .map(|line| line.trim_end_matches(AgentText::is_whitespace))
            .filter(|line| !AgentText::trim_spaces(line).is_empty())
            .collect();
        if lines.last().is_some_and(|last| PROMPT.is_match(last)) {
            lines.pop();
        }
        let count = count.max(0) as usize;
        lines[lines.len().saturating_sub(count)..].join("\n")
    }

    /// Digits the dialog offers as numbered choices (`❯ 1. Yes`, `2. No`).
    pub fn choice_keys(dialog: &str) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for raw in AgentText::lines(dialog, true) {
            let Some(number) = AgentScreenText::choice_number(raw) else {
                continue;
            };
            if number >= 10 {
                continue;
            }
            let key = number.to_string();
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    }

    /// The numbered choice the dialog's marker is on (`› 2. No`); `None` when
    /// none is marked.
    pub fn marked_choice(dialog: &str) -> Option<i32> {
        AgentText::lines(dialog, true).into_iter().find_map(|raw| {
            let line = AgentText::trim_spaces(raw);
            if !(line.starts_with('❯') || line.starts_with('›') || line.starts_with('>')) {
                return None;
            }
            AgentScreenText::choice_number(raw)
        })
    }

    /// The line a dialog opens on when it is taller than its card: where its
    /// question starts, above the first choice (`❯ 1. Yes`). An edit's
    /// question sits under the whole diff; read from the top, the question
    /// and its choices were out of sight. Up to four lines of the question
    /// show; `None` when there is no numbered choice.
    pub fn question_line(dialog: &str) -> Option<i32> {
        let lines: Vec<&str> = dialog.split('\n').collect();
        let first = lines
            .iter()
            .position(|line| AgentScreenText::choice_number(line) == Some(1))?;
        let blank = |index: usize| AgentText::trim_spaces(lines[index]).is_empty();
        let Some(last) = (0..first).rev().find(|&index| !blank(index)) else {
            return Some(first as i32);
        };
        let mut start = last;
        while start > 0 && !blank(start - 1) && last - (start - 1) < 4 {
            start -= 1;
        }
        Some(start as i32)
    }

    /// The number of a choice line (`❯ 2. No`, `  6. Chat about this`).
    fn choice_number(raw: &str) -> Option<i32> {
        let mut line = AgentText::trim_spaces(raw);
        // Claude Code marks the selected choice with ❯, Codex with ›.
        if let Some(marker) = line.chars().next().filter(|c| matches!(c, '❯' | '›' | '>')) {
            line = AgentText::trim_spaces(&line[marker.len_utf8()..]);
        }
        let end = line
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(line.len());
        if end == 0 || !line[end..].starts_with('.') {
            return None;
        }
        line[..end].parse().ok()
    }

    fn is_rule(line: &str) -> bool {
        let trimmed = AgentText::trim_spaces(line);
        trimmed.chars().count() >= 20 && trimmed.chars().all(|c| c == '─')
    }

    fn is_separator(line: &str) -> bool {
        let trimmed = AgentText::trim_spaces(line);
        trimmed.chars().count() >= 20
            && trimmed
                .chars()
                .all(|c| AgentScreenText::SEPARATOR_MARKS.contains(&c))
    }
}

/// The dialog's lines, and whether they start under a rule: false when the
/// dialog's top has scrolled off the screen.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentScreenTextDialogRegion {
    pub lines: Vec<String>,
    pub after_rule: bool,
}

/// Each word as one quoted `sh` word, joined by spaces.
fn quoted(words: &[String]) -> String {
    words
        .iter()
        .map(|word| AgentShell::quote(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The line as a JSON object; `None` for a line that is not JSON: the codec
/// fails on whatever it tripped over, and such a line is only a banner.
fn parse_object(line: &str) -> Option<JsonValObj> {
    Json::parse(line).ok().and_then(JsonVal::into_obj)
}

/// Swift's `as? String`: a string and nothing coerced into one.
fn string(value: Option<&JsonVal>) -> Option<&str> {
    value.and_then(JsonVal::as_str)
}

/// Swift's `as? [[String: Any]] ?? []`: one element of another type voids
/// the list.
fn objects(value: Option<&JsonVal>) -> Vec<&JsonValObj> {
    let Some(items) = value.and_then(JsonVal::as_arr) else {
        return Vec::new();
    };
    items
        .iter()
        .map(JsonVal::as_obj)
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}
