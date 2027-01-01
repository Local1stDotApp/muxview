use crate::prelude::*;
use std::time::{Duration, Instant};

/// What Herdr (or herdr-core, or Rex) says about the agents on the server.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentLiveState {
    /// At least one Herdr session, core or Rex on the server answered; its
    /// agents, and those of the others.
    Running {
        agents: Vec<HerdrAgent>,
    },
    /// Herdr, core or Rex is installed; none of them has a server running.
    NotRunning,
    NotInstalled,
}

/// The agents on one server: their logs through `exec`, their live side
/// through Herdr, herdr-core or Rex. Every call blocks.
#[derive(Clone)]
pub struct AgentRemote {
    pub host: Arc<dyn AgentHost>,
}

impl AgentRemote {
    /// The lines read back to find a command's output: enough for `/status`
    /// or `/mcp verbose` on a phone-sized terminal.
    pub const COMMAND_READ_LINES: i32 = 400;

    pub fn new(host: Arc<dyn AgentHost>) -> Self {
        AgentRemote { host }
    }

    /// Herdr's default session on this server, the one a plain `herdr` at the
    /// desk uses, or None when Herdr doesn't keep sessions running there.
    pub fn herdr(&self) -> Option<HerdrCLI> {
        self.host
            .uses_herdr()
            .then(|| HerdrCLI::new(HerdrCLI::HERDR_DEFAULT_SESSION))
    }

    /// Whether the agents in Rex's terminals are reached here, where Rex is
    /// installed.
    pub fn rex_allowed(&self) -> bool {
        self.host.uses_rex()
    }

    /// The live features can work here: Herdr keeps sessions running, or
    /// Rex's terminals are looked at. Whether either is installed, the live
    /// state says. `herdr()` is Some exactly when the host uses Herdr, so
    /// these checks ask the host rather than build a `HerdrCLI`.
    pub fn live_allowed(&self) -> bool {
        self.host.uses_herdr() || self.rex_allowed()
    }

    // ---- Transport ----

    /// Runs one command and returns what it printed, bytes that are not
    /// UTF-8 replaced with U+FFFD (`String::from_utf8_lossy`). A transport
    /// that died while the app was away is replaced once.
    pub fn run(&self, command: &str, timeout_seconds: i32) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.run_bytes(command, timeout_seconds)?).into_owned())
    }

    /// `run`, with the bytes as printed.
    pub fn run_bytes(&self, command: &str, timeout_seconds: i32) -> Result<Vec<u8>> {
        self.host.exec(command, i64::from(timeout_seconds) * 1000)
    }

    /// Runs a POSIX `sh` script and returns what it printed, packed with gzip
    /// on the way where the server has it (see `AgentPacked`).
    pub fn run_packed(&self, lines: &[String], timeout_seconds: i32) -> Result<Vec<u8>> {
        AgentPacked::unpack(&self.run_bytes(&AgentPacked::command(lines), timeout_seconds)?)
    }

    // ---- Files ----

    pub fn probe(&self) -> Result<Vec<AgentHome>> {
        Ok(self.probe_server()?.homes)
    }

    /// The agents' folders, and whether Rex is installed.
    pub fn probe_server(&self) -> Result<AgentServer> {
        AgentProbe::parse_server(&self.run(&AgentProbe::command(), 25)?)
            .ok_or_else(|| AgentError::io("The server did not answer the agent check"))
    }

    /// Every session log, newest first, with titles for the first
    /// `first_page` a list shows; the rest are read a page at a time as they
    /// scroll into view. Logs that have not changed since `known` was read
    /// keep what was found in them then.
    pub fn sessions(
        &self,
        home: &AgentHome,
        known: &IndexMap<String, AgentSession>,
        first_page: usize,
    ) -> Result<Vec<AgentSession>> {
        let listing =
            String::from_utf8_lossy(&self.run_packed(&AgentSessionScan::list_script(home), 40)?)
                .into_owned();
        let mut listed = AgentSessionScan::parse_list(&listing, home)
            .ok_or_else(|| AgentError::io("The server did not finish listing sessions"))?;
        listed = AgentSessionScan::carry(known, &listed);
        // Codex's records give every session its folder and name in one go.
        // Without them the list still stands, titled by first prompts.
        if home.kind == AgentKind::Codex {
            let index = self
                .run(&AgentSessionScan::codex_index_command(home), 40)
                .ok()
                .and_then(|output| AgentSessionScan::parse_codex_index(&output));
            if let Some(index) = index {
                listed = AgentSessionScan::apply_codex_index(&index, &listed, home);
            }
        }
        let wanted: Vec<AgentSession> = listed.iter().take(first_page).cloned().collect();
        self.with_details(&listed, &wanted)
    }

    /// One session's log, or None while the agent has not written it yet.
    pub fn session(&self, home: &AgentHome, id: &str) -> Result<Option<AgentSession>> {
        Ok(self
            .sessions_of(home, &[id.to_string()])?
            .into_iter()
            .next())
    }

    /// The sessions with these ids, with their titles: what an app calls the
    /// running agents it lists. One the agent has not written yet is left out.
    pub fn sessions_of(&self, home: &AgentHome, ids: &[String]) -> Result<Vec<AgentSession>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let output = self.run(&AgentSessionScan::find_all_command(home, ids), 12)?;
        let mut found = AgentSessionScan::parse_list(&output, home).unwrap_or_default();
        if home.kind == AgentKind::Codex && !found.is_empty() {
            let known: Vec<String> = found.iter().map(|session| session.id.clone()).collect();
            let index = self
                .run(&AgentSessionScan::codex_name_command(home, &known), 12)
                .ok()
                .and_then(|output| AgentSessionScan::parse_codex_index(&output));
            for session in &mut found {
                let name = index
                    .as_ref()
                    .and_then(|index| index.names.get(&session.id));
                if let Some(name) = name {
                    session.title = Some(name.clone());
                }
            }
        }
        self.with_details(&found, &found)
    }

    /// Fills in titles for `wanted`, e.g. the rows that scrolled into view.
    pub fn with_details(
        &self,
        sessions: &[AgentSession],
        wanted: &[AgentSession],
    ) -> Result<Vec<AgentSession>> {
        let missing: Vec<&AgentSession> = wanted
            .iter()
            .filter(|session| session.needs_details())
            .collect();
        let Some(kind) = missing.first().map(|session| session.agent) else {
            return Ok(sessions.to_vec());
        };
        let paths: Vec<String> = missing
            .iter()
            .map(|session| session.detail_path().to_string())
            .collect();
        let details = AgentSessionScan::parse_details(
            &self.run(&AgentSessionScan::detail_command(&paths, kind), 40)?,
        );
        Ok(AgentSessionScan::apply(&details, sessions))
    }

    // ---- Herdr ----

    /// The agents of every Herdr session running on the server, not only the
    /// location's own: one started at the desk with a plain `herdr` lives in
    /// the default session.
    pub fn live_state(&self) -> Result<AgentLiveState> {
        let herdr = self.host.uses_herdr();
        if !herdr && !self.rex_allowed() {
            return Ok(AgentLiveState::NotInstalled);
        }
        let state = HerdrReply::live_across_sessions(&self.run(
            &HerdrCLI::live_across_sessions(herdr, self.rex_allowed()),
            15,
        )?)?;
        Ok(match state {
            AgentLiveState::Running { agents } => AgentLiveState::Running {
                agents: BlockedMemory::shared().hold(
                    &self.host.id(),
                    self.with_process_sessions(&agents),
                    time::now_millis(),
                ),
            },
            other => other,
        })
    }

    /// Agents Herdr names no session for (their hook is missing), with the
    /// one their process runs, read off the server's files
    /// (`AgentProcessSession`). Herdr is told, as the hook would tell it; it
    /// keeps that in memory, no file is written. herdr-core keeps none and
    /// names each terminal's process, so its agents are looked up by process
    /// and remembered here. Each one is looked up now and then, not on every
    /// poll; a Claude Code's also while Herdr names a session, as without the
    /// hook its `/clear` and `/resume` reach Herdr no other way.
    fn with_process_sessions(&self, listed: &[HerdrAgent]) -> Vec<HerdrAgent> {
        let connection = self.host.id();
        let memory = CoreSessionMemory::shared();
        let moved = PaneSessionMemory::shared();
        let held = ProcessSessionClock::shared().forget(&connection, listed);
        let (by_process, in_panes): (Vec<HerdrAgent>, Vec<HerdrAgent>) = listed
            .iter()
            .chain(&held)
            .cloned()
            .partition(HerdrAgent::known_by_process);
        memory.forget(&connection, &by_process);
        moved.forget(&connection, &in_panes);
        // What Herdr names for each pane, before a move found here replaces it.
        let mut named: HashMap<String, Option<String>> = HashMap::new();
        for agent in listed {
            named
                .entry(agent.id())
                .or_insert_with(|| agent.session_id.as_deref().map(str::to_lowercase));
        }
        let agents: Vec<HerdrAgent> = listed
            .iter()
            .map(|agent| {
                if agent.known_by_process() {
                    if agent.session_id.is_some() {
                        return agent.clone();
                    }
                    return match memory.session(&connection, agent) {
                        Some(session) => agent.running(&session),
                        None => agent.clone(),
                    };
                }
                match moved.look(&connection, agent) {
                    PaneSessionMemoryLook::Herdr => agent.clone(),
                    PaneSessionMemoryLook::Session { id } => agent.running(&id),
                    PaneSessionMemoryLook::Unknown => agent.without_session(),
                }
            })
            .collect();
        let now = time::now_millis();
        // As with Herdr, a session once known stays until the process
        // changes; a `/new` is followed as it is without the hook. A Claude
        // Code, a Grok Build or an Antigravity CLI is asked again now and
        // then: Herdr does not follow their own `/new` without the hook.
        let due: Vec<HerdrAgent> = agents
            .iter()
            .filter(|agent| {
                let Some(kind) = agent.kind() else {
                    return false;
                };
                AgentProcessSession::reads(kind)
                    && (agent.session_id.is_none() || AgentProcessSession::asks_again(kind))
                    && (!agent.known_by_process() || agent.process_id.is_some())
                    && ProcessSessionClock::shared().claim(&connection, &agent.id(), now)
            })
            .cloned()
            .collect();
        let mut found = self.process_sessions(&due);
        found.retain(|id, said| {
            let agent = due.iter().find(|agent| agent.id() == *id);
            agent.is_none_or(|agent| !self.went_back(agent, said))
        });
        if found.is_empty() {
            return agents;
        }
        // Another pane already running that session keeps it: a second
        // process on one log is not something to follow.
        let claimed: HashSet<String> = agents
            .iter()
            .filter(|agent| !found.contains_key(&agent.id()))
            .filter_map(|agent| agent.session_id.as_deref().map(str::to_lowercase))
            .collect();
        agents
            .iter()
            .map(|agent| {
                let (Some(id), Some(kind)) = (found.get(&agent.id()), agent.kind()) else {
                    return agent.clone();
                };
                if claimed.contains(id) {
                    return agent.clone();
                }
                let herdr_names = named.get(&agent.id()).cloned().flatten();
                if agent.known_by_process() {
                    memory.remember(&connection, agent, id);
                } else if let Some(herdr_names) = herdr_names {
                    if herdr_names == *id {
                        moved.drop(&connection, agent);
                        return agent.running(id);
                    }
                    // Moved on with its own /new (or a Claude Code's /resume).
                    // Herdr moves a pane only for a report that says so; Grok
                    // Build's it does not take at all.
                    moved.remember(&connection, agent, Some(herdr_names.as_str()), id);
                    if agent.session_id.as_deref().map(str::to_lowercase).as_ref() != Some(id) {
                        let _ = self.report(agent, kind, id, Some("clear"));
                    }
                } else {
                    let _ = self.report(agent, kind, id, None);
                }
                agent.running(id)
            })
            .collect()
    }

    /// Whether `agent`'s process names `said` only because it opened that
    /// session last, and the agent went back to another it has open. Not once
    /// that one is open no more: a new process runs in the terminal.
    fn went_back(&self, agent: &HerdrAgent, said: &str) -> bool {
        let connection = self.host.id();
        let clock = ProcessSessionClock::shared();
        let Some(went) = clock.passed(&connection, &agent.id(), said) else {
            return false;
        };
        let asked = AgentProcessSession::has_command(agent, &went)
            .and_then(|command| self.run(&command, 12).ok());
        let gone = asked.is_some_and(|output| {
            Self::said(&output, AgentProcessSession::DONE_MARKER)
                && !Self::said(&output, AgentProcessSession::HAS_MARKER)
        });
        if gone {
            clock.pass(&connection, agent, None, &went);
        }
        !gone
    }

    /// The session each of `agents` runs by its process's word
    /// (`AgentProcessSession`), by agent id.
    fn process_sessions(&self, agents: &[HerdrAgent]) -> HashMap<String, String> {
        let (processes, panes): (Vec<HerdrAgent>, Vec<HerdrAgent>) = agents
            .iter()
            .cloned()
            .partition(HerdrAgent::known_by_process);
        let processes: Vec<AgentProcessSessionProcess> = processes
            .iter()
            .filter_map(|agent| {
                Some(AgentProcessSessionProcess {
                    id: agent.id(),
                    kind: agent.kind()?,
                    pid: agent.process_id?,
                })
            })
            .collect();
        let mut commands = Vec::new();
        if !panes.is_empty() {
            commands.push(AgentProcessSession::herdr_command(&panes));
        }
        if !processes.is_empty() {
            commands.push(AgentProcessSession::pid_command(&processes));
        }
        let mut found: HashMap<String, String> = HashMap::new();
        for command in commands {
            if let Ok(output) = self.run(&command, 15) {
                for (id, session) in AgentProcessSession::parse(&output) {
                    found.entry(id).or_insert(session);
                }
            }
        }
        found
    }

    /// After a `/new` typed from the phone into a Grok Build or an
    /// Antigravity CLI: the session its process runs now, once it is another
    /// than `old_session_id`; None until then. Herdr is told, as the hook
    /// would.
    pub fn session_after_new(
        &self,
        agent: &HerdrAgent,
        old_session_id: &str,
    ) -> Result<Option<String>> {
        let Some(kind) = agent.kind() else {
            return Ok(None);
        };
        if !AgentProcessSession::moves_on(kind) {
            return Ok(None);
        }
        let output = if agent.known_by_process() {
            let Some(pid) = agent.process_id else {
                return Ok(None);
            };
            let process = AgentProcessSessionProcess {
                id: agent.id(),
                kind,
                pid,
            };
            self.run(&AgentProcessSession::pid_command(&[process]), 12)?
        } else {
            self.run(
                &AgentProcessSession::herdr_command(std::slice::from_ref(agent)),
                12,
            )?
        };
        let Some(id) = AgentProcessSession::parse(&output)
            .get(&agent.id())
            .cloned()
        else {
            return Ok(None);
        };
        // The one it was in before it went back with `/resume` is not new.
        let clock = ProcessSessionClock::shared();
        if id == old_session_id.to_lowercase()
            || clock.passed(&self.host.id(), &agent.id(), &id).is_some()
        {
            return Ok(None);
        }
        if agent.known_by_process() {
            CoreSessionMemory::shared().remember(&self.host.id(), agent, &id);
        } else {
            PaneSessionMemory::shared().remember(&self.host.id(), agent, None, &id);
            let _ = self.report(agent, kind, &id, Some("clear"));
        }
        Ok(Some(id))
    }

    /// The models Codex or Grok Build lists in `/model`, from the list it
    /// keeps in its folder; None where it has not fetched one.
    pub fn codex_models(&self, home: &AgentHome) -> Result<Option<CodexModelCatalog>> {
        let text =
            String::from_utf8_lossy(&self.run_packed(&CodexModelCatalog::command_lines(home), 30)?)
                .into_owned();
        Ok(CodexModelCatalog::parse(&text))
    }

    /// The commands for the session the agent runs in.
    pub fn cli(&self, agent: &HerdrAgent) -> Result<HerdrCLI> {
        let Some(herdr) = self.herdr() else {
            return Err(Self::not_set_up());
        };
        if agent.known_by_process() {
            return Err(Self::not_set_up());
        }
        Ok(agent.session.as_deref().map_or(herdr, HerdrCLI::new))
    }

    // ---- One agent, in Herdr's TUI, herdr-core or Rex ----

    /// The agent as it is now. A core or Rex agent keeps the session it was
    /// known to run.
    pub fn current(&self, agent: &HerdrAgent) -> Result<HerdrAgent> {
        let Some(runtime) = agent.runtime() else {
            return HerdrReply::agent(&self.run(&self.cli(agent)?.agent_get(agent.target()), 12)?);
        };
        let now = runtime
            .agent(&self.run(&runtime.get(&agent.pane_id), 12)?)?
            .ok_or_else(|| {
                AgentError::herdr(
                    HerdrError::AGENT_GONE,
                    "The agent is no longer running in that terminal",
                )
            })?;
        let known = agent
            .session_id
            .clone()
            .or_else(|| CoreSessionMemory::shared().session(&self.host.id(), &now));
        Ok(match known {
            Some(session) => now.running(&session),
            None => now,
        })
    }

    /// Types `text` into the agent and presses Return.
    pub fn r#type(&self, agent: &HerdrAgent, text: &str) -> Result<()> {
        match agent.runtime() {
            Some(runtime) => runtime.check(&self.run(&runtime.send(&agent.pane_id, text), 30)?),
            None => {
                HerdrReply::check(&self.run(&self.cli(agent)?.prompt(agent.target(), text), 20)?)
            }
        }
    }

    /// The agent's screen; with `ansi`, with its colours where they are kept
    /// (Herdr's TUI and Rex keep them; core does not, see
    /// `AgentScreens::input_box`).
    pub fn read_screen(&self, agent: &HerdrAgent, ansi: bool) -> Result<String> {
        let screen = match agent.runtime() {
            Some(runtime) => {
                runtime.screen(&self.run(&runtime.read(&agent.pane_id, None), 12)?, ansi)?
            }
            None => HerdrReply::screen(self.run(&self.cli(agent)?.read_screen(agent, ansi), 12)?)?,
        };
        Ok(match agent.kind() {
            Some(AgentKind::Claude) => ClaudeBoxEdges::closed(screen),
            _ => screen,
        })
    }

    /// `lines` of the agent's history and its screen; Herdr's TUI and Rex
    /// join the lines they wrapped.
    pub fn read_recent(&self, agent: &HerdrAgent, lines: i32) -> Result<String> {
        if let Some(runtime) = agent.runtime() {
            return runtime.screen(
                &self.run(&runtime.read(&agent.pane_id, Some(lines)), 12)?,
                false,
            );
        }
        let read = self.cli(agent)?.read(
            agent.target(),
            HerdrReadSource::RecentUnwrapped,
            Some(lines),
            false,
        );
        HerdrReply::screen(self.run(&read, 12)?)
    }

    pub fn integration_state(&self, kind: AgentKind) -> Result<Option<HerdrIntegrationState>> {
        Ok(HerdrReply::integration_state(
            &self.run(&HerdrCLI::integration_status(), 12)?,
            kind,
        ))
    }

    pub fn install_integration(&self, kind: AgentKind) -> Result<()> {
        let output = self.run(&HerdrCLI::integration_install(kind), 30)?;
        if !output.contains("xf-ok") {
            let line = text::lines(&output)
                .into_iter()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("");
            return Err(AgentError::io(if line.is_empty() {
                "Herdr could not install the integration"
            } else {
                line
            }));
        }
        Ok(())
    }

    /// Uploads files for a message and returns their paths, in order: to
    /// `/tmp`, or the home folder when the server has no `/tmp`. See
    /// `AgentAttachments`. A file that fails takes the ones before it along.
    pub fn upload(&self, files: &[(String, Vec<u8>)]) -> Result<Vec<String>> {
        with_files(self.host.as_ref(), |remote| {
            let tmp = remote.exists(AgentAttachments::DIRECTORY).unwrap_or(false);
            let directory = if tmp {
                AgentAttachments::DIRECTORY.to_string()
            } else {
                let home = remote.home_directory()?;
                if home == "/" {
                    return Err(AgentError::io(
                        "The server has no /tmp and no home folder to put the file in",
                    ));
                }
                home
            };
            let names: Vec<String> = files.iter().map(|(name, _)| name.clone()).collect();
            let paths = AgentAttachments::plan(&directory, &names, &AgentAttachments::token());
            let mut written: Vec<String> = Vec::new();
            for ((_, bytes), path) in files.iter().zip(&paths) {
                if let Err(error) = remote.create_new(path, bytes, AgentAttachments::FILE_MODE) {
                    for path in written.iter().rev() {
                        let _ = remote.remove(path);
                    }
                    return Err(error);
                }
                written.push(path.clone());
            }
            Ok(written)
        })
    }

    /// Types a message into a running agent. Fails with `agent_blocked` when
    /// the agent is waiting at a dialog; nothing is typed then.
    ///
    /// Herdr types after whatever the agent's input box holds: text typed at
    /// the desk, or the message Claude Code puts back when it is stopped
    /// before it answers. The box is emptied first, so only `text` goes. A
    /// box that will not empty stops the message (`input_not_empty`). A panel
    /// left open in Claude Code (`/btw`, `/workflows`, `/config`) is closed
    /// first: it would take the message's keys.
    pub fn prompt(&self, agent: &HerdrAgent, text: &str) -> Result<()> {
        let _keys = self.keys_of(agent);
        self.empty_input_box(agent)?;
        // A message that ends on an `@` mention gets a space, or the agent's
        // file completion (Claude Code's and Codex's) takes the Enter.
        self.r#type(agent, &ClaudeInputBox::submittable(text))
    }

    /// What the agent's own input box holds; None for an agent whose box
    /// XFiles cannot read, or a screen without the box (a dialog, a menu over
    /// it).
    pub fn input_box(&self, agent: &HerdrAgent) -> Result<Option<ClaudeInputBox>> {
        let Some(kind) = agent.kind() else {
            return Ok(None);
        };
        Ok(AgentScreens::input_box(
            kind,
            &self.ansi_screen(agent)?,
            !agent.screen_has_colours(),
        ))
    }

    /// The next message Claude Code or Grok Build suggests in its empty box,
    /// or None. Only a screen read with its colours tells Claude Code's dim
    /// suggestion from typed text (herdr-core keeps none); Grok says so under
    /// the box.
    pub fn prompt_suggestion(&self, agent: &HerdrAgent) -> Result<Option<String>> {
        if agent.kind() == Some(AgentKind::Grok) {
            return Ok(self.input_box(agent)?.and_then(|shown| shown.suggestion));
        }
        if agent.kind() != Some(AgentKind::Claude) || !agent.screen_has_colours() {
            return Ok(None);
        }
        Ok(ClaudeInputBox::parse(&self.ansi_screen(agent)?).and_then(|shown| shown.suggestion))
    }

    // ---- Completion ----

    /// The commands `/` offers for `home`'s agent working in `cwd`: the CLI's
    /// own, then those its files add (see `AgentCommandFiles`).
    pub fn commands(&self, home: &AgentHome, cwd: Option<&str>) -> Result<Vec<AgentCommand>> {
        let Some(command) = AgentCommandFiles::list_command(home, cwd) else {
            return Ok(AgentCompletion::built_in(home.kind));
        };
        let custom = AgentCommandFiles::parse(&self.run(&command, 20)?, home, cwd)
            .ok_or_else(|| AgentError::io("The server did not finish listing the commands"))?;
        Ok(AgentCompletion::merged(home.kind, &custom))
    }

    /// The paths `@` offers in `cwd` for `query`, the word typed after it
    /// (see `AgentFileSearch`).
    pub fn completion_files(&self, cwd: &str, query: &str) -> Result<Vec<String>> {
        AgentFileSearch::parse(&self.run(&AgentFileSearch::command(cwd, query), 15)?)
            .ok_or_else(|| AgentError::io("The server did not finish listing the files"))
    }

    // ---- Folders for a new session ----

    /// The folders in `path` on the server, for a session in one the agent
    /// has not worked in yet.
    pub fn folders(&self, path: &str) -> Result<Vec<AgentFolder>> {
        AgentFolders::parse(&self.run(&AgentFolders::list_command(path), 15)?, path)
    }

    /// Makes the folder `name` in `parent` and returns its path; one that is
    /// there already is taken as it is.
    pub fn make_folder(&self, parent: &str, name: &str) -> Result<String> {
        let path = AgentFolders::new_path(parent, name)
            .ok_or_else(|| AgentError::other("A folder cannot have that name"))?;
        AgentFolders::parse_made(&self.run(&AgentFolders::make_command(&path), 15)?)?;
        Ok(path)
    }

    /// The agent's screen with its colours where they are kept (Herdr's TUI
    /// and Rex keep them, core does not): they tell a step Claude Code draws
    /// as under way from a call that has ended
    /// (`ClaudeScreens::activity_from_ansi`).
    pub fn ansi_screen(&self, agent: &HerdrAgent) -> Result<String> {
        self.read_screen(agent, true)
    }

    /// Leads Claude Code's screen, `shown`, back to the session's own box from
    /// what the desk left open: a panel, the detailed transcript, the list of
    /// all sessions, the view of one of its agents. That takes every key while
    /// it is up, and Herdr reads it as idle, so a message typed then is lost,
    /// changes a setting, or goes to that agent. Returns the screen after it,
    /// which still shows what would not go.
    pub(crate) fn to_own_box(&self, agent: &HerdrAgent, shown: String) -> Result<String> {
        self.lead_back(agent, shown, ClaudeScreens::way_back)
    }

    /// Takes the steps `step` finds on Claude Code's screen, `shown`, one after
    /// the other, until there is none. Returns the screen after the last.
    pub(crate) fn lead_back(
        &self,
        agent: &HerdrAgent,
        mut shown: String,
        step: impl Fn(&str) -> Option<ClaudeWayBack>,
    ) -> Result<String> {
        let way = |shown: &str| step(&ClaudeInputBox::plain_text(shown));
        let mut left = false;
        // `/config` goes back a step at a time, and so does the way from an
        // agent, over the rows under the box.
        for _ in 0..8 {
            let Some(step) = way(&shown) else {
                break;
            };
            left = true;
            self.press_at(agent, &step.seen, &step.keys, |now| way(now).is_some())?;
            let pressed = Instant::now();
            let next = self.wait_for(agent, ClaudeWayBack::GIVES_UP, true, |after| {
                let moved = way(after).as_ref() != Some(&step)
                    || pressed.elapsed() >= ClaudeWayBack::REDRAW && step.goes_again(&shown, after);
                moved.then(|| after.to_string())
            })?;
            let Some(next) = next else {
                break;
            };
            shown = next;
        }
        // herdr-core and Rex, which may have taken it for a question, turn a
        // message away until they have seen it go.
        if left && (agent.known_by_process() || agent.status == HerdrAgentStatus::Blocked) {
            for _ in 0..10 {
                let now = self.current(agent)?;
                if now.status != HerdrAgentStatus::Blocked {
                    break;
                }
                sleep(150);
            }
        }
        Ok(shown)
    }

    // ---- Keys for what is on the screen ----

    /// What the script of `press_while` prints when it pressed nothing.
    const MOVED_ON: &str = "xf-moved-on";

    /// Presses `keys` for what the screen showed at the last look, which had
    /// the words `seen` on it, unless that is gone; whether they went.
    ///
    /// A look is a round trip old by the time its key lands. A picker may have
    /// been closed at the desk meanwhile, where Left opens another view and
    /// Esc stops the turn, or a permission may have come up, which takes the
    /// key for its answer. So the server looks again, right before it presses
    /// them. Where it finds the words drawn anew, `still_there` tells from
    /// another look from here.
    pub(crate) fn press_at(
        &self,
        agent: &HerdrAgent,
        seen: &str,
        keys: &[String],
        still_there: impl Fn(&str) -> bool,
    ) -> Result<bool> {
        if self.press_while(agent, seen, keys)? {
            return Ok(true);
        }
        let there = still_there(&self.screen(agent)?);
        if there {
            self.send_keys(agent, keys)?;
        }
        Ok(there)
    }

    /// Presses `keys` if the agent's screen has the words `seen` on one of its
    /// lines, looked at and pressed in one go on the server; whether it did.
    fn press_while(&self, agent: &HerdrAgent, seen: &str, keys: &[String]) -> Result<bool> {
        let script = format!(
            "if xf_look | grep -qF -- {}; then xf_press; else echo {}; fi",
            AgentShell::quote(seen),
            Self::MOVED_ON
        );
        let output = self.at_screen(agent, keys, &script, 15)?;
        if output.trim() == Self::MOVED_ON {
            return Ok(false);
        }
        match agent.runtime() {
            Some(runtime) => runtime.check(&output)?,
            None => HerdrReply::check(&output)?,
        }
        Ok(true)
    }

    /// Runs `script` on the server with two functions to use: `xf_look` prints
    /// the agent's screen as plain text, and `xf_press` presses `keys`.
    pub(crate) fn at_screen(
        &self,
        agent: &HerdrAgent,
        keys: &[String],
        script: &str,
        timeout_seconds: i32,
    ) -> Result<String> {
        let (look, press) = match agent.runtime() {
            Some(runtime) => (
                runtime.read_plain(&agent.pane_id),
                runtime.keys(&agent.pane_id, keys),
            ),
            None => {
                let herdr = self.cli(agent)?;
                (
                    herdr.read_screen(agent, false),
                    herdr.send_keys(agent.target(), keys),
                )
            }
        };
        let lines: Vec<String> = [("xf_look", &look), ("xf_press", &press)]
            .into_iter()
            .filter_map(|(name, command)| AgentShell::function(name, command))
            .chain([script.to_string()])
            .collect();
        self.run(&AgentShell::login(&lines), timeout_seconds)
    }

    /// Looks at the agent's screen, with its colours if `ansi`, until `found`
    /// has what it looks for; `None` when it is not there within `time`. The
    /// agent redraws a moment after a key lands.
    ///
    /// Over a slow link the first looks may take longer than that, so there
    /// are three at the least. One that fails is not the end: what stopped half
    /// way would leave a menu up. The third in a row is.
    pub(crate) fn wait_for<T>(
        &self,
        agent: &HerdrAgent,
        time: Duration,
        ansi: bool,
        mut found: impl FnMut(&str) -> Option<T>,
    ) -> Result<Option<T>> {
        let start = Instant::now();
        let mut looks = 0;
        let mut failed = 0;
        loop {
            match self.read_screen(agent, ansi) {
                Ok(screen) => {
                    if let Some(found) = found(&screen) {
                        return Ok(Some(found));
                    }
                    looks += 1;
                    failed = 0;
                }
                Err(error) => {
                    failed += 1;
                    if failed == 3 {
                        return Err(error);
                    }
                }
            }
            if looks >= 3 && start.elapsed() >= time {
                return Ok(None);
            }
            sleep(150);
        }
    }

    /// The agent's screen in its colours, looked at again where a look fails.
    pub(crate) fn look_again(&self, agent: &HerdrAgent) -> Result<String> {
        let shown = self.wait_for(agent, Duration::ZERO, true, |shown| Some(shown.to_string()));
        Ok(shown?.unwrap_or_default())
    }

    /// Whether a Claude Code the multiplexer calls blocked only has a panel
    /// open that Esc closes, as its screen `shown` tells: nothing is asked.
    pub(crate) fn has_panel_open(shown: &str) -> bool {
        ClaudeScreens::esc_closes(&ClaudeInputBox::plain_text(shown))
    }

    /// Whether a blocked Claude Code asks something that a panel left open
    /// hides, which its screen doesn't tell: herdr-core and Rex know it.
    pub(crate) fn asks_behind(&self, agent: &HerdrAgent) -> bool {
        agent.runtime().is_some_and(|runtime| {
            self.run(&runtime.get(&agent.pane_id), 12)
                .is_ok_and(|output| runtime.names_question(&output))
        })
    }

    pub(crate) fn empty_input_box(&self, agent: &HerdrAgent) -> Result<()> {
        let Some(kind) = agent.kind() else {
            return Ok(());
        };
        let blocked = agent.status == HerdrAgentStatus::Blocked;
        if blocked && kind != AgentKind::Claude {
            return Ok(());
        }
        let mut shown = self.look_again(agent)?;
        if blocked && !Self::has_panel_open(&shown) {
            return Ok(());
        }
        let read = |shown: &str| AgentScreens::input_box(kind, shown, !agent.screen_has_colours());
        for attempt in 0..4 {
            if kind == AgentKind::Claude {
                shown = self.to_own_box(agent, shown)?;
            }
            Self::require_free(kind, &shown)?;
            // A box that cannot be read is left as it is, as before.
            let Some(held) = read(&shown).filter(|held| !held.is_empty()) else {
                return Ok(());
            };
            if kind == AgentKind::Claude {
                // On a row under the box, that would take the keys.
                shown = self.lead_back(agent, shown, ClaudeScreens::way_up)?;
                if ClaudeScreens::way_up(&ClaudeInputBox::plain_text(&shown)).is_some() {
                    break;
                }
            }
            // Keys must never land on a dialog that came up since the last
            // look; Herdr's prompt turns a blocked agent away on its own.
            let now = self.current(agent).ok();
            if now.is_some_and(|now| now.status == HerdrAgentStatus::Blocked) {
                return Ok(());
            }
            let keys = if attempt > 0 && kind == AgentKind::Claude {
                held.clearing_keys_again()
            } else {
                held.clearing_keys()
            };
            self.send_keys(agent, &keys)?;
            let cleared = self.wait_for(agent, Duration::from_millis(600), true, |after| {
                (read(after).as_ref() != Some(&held)).then(|| after.to_string())
            })?;
            match cleared {
                Some(after) => shown = after,
                // Read without colours, a hint XFiles does not know looks
                // typed; keys that change nothing found no text to clear.
                // Rex's colours are newer to XFiles than Herdr's: the same
                // holds there.
                None if agent.known_by_process() => return Ok(()),
                None => {}
            }
        }
        Err(AgentError::herdr(
            HerdrError::INPUT_NOT_EMPTY,
            "The agent's input box still holds text",
        ))
    }

    /// Fails while something else than the agent's box would take what is typed
    /// on the screen `shown`: a dialog Herdr reads as idle, for its answer, or
    /// what the desk left open and would not go.
    fn require_free(kind: AgentKind, shown: &str) -> Result<()> {
        let plain = ClaudeInputBox::plain_text(shown);
        let covered = kind == AgentKind::Claude
            && (ClaudeScreens::front(&plain).is_some() || ClaudeScreens::shows_agent(&plain));
        if covered || AgentScreens::idle_dialog(kind, &plain).is_some() {
            return Err(AgentError::herdr(
                HerdrError::AGENT_BLOCKED,
                "The agent is waiting for an answer",
            ));
        }
        Ok(())
    }

    /// Brings the agent's pane to the front before the terminal attaches.
    pub fn focus(&self, agent: &HerdrAgent) -> Result<()> {
        // `herdr-core attach` takes the terminal itself; Rex has no terminal
        // to attach.
        if !self.host.uses_herdr() || agent.known_by_process() {
            return Ok(());
        }
        HerdrReply::check(&self.run(&self.cli(agent)?.focus(agent.target()), 12)?)
    }

    pub fn send_keys(&self, agent: &HerdrAgent, keys: &[String]) -> Result<()> {
        match agent.runtime() {
            Some(runtime) => runtime.check(&self.run(&runtime.keys(&agent.pane_id, keys), 12)?),
            None => {
                HerdrReply::check(&self.run(&self.cli(agent)?.send_keys(agent.target(), keys), 12)?)
            }
        }
    }

    /// Stops the turn under way with the key the agent takes for it at the
    /// desk: Esc, and Ctrl+C for Grok Build, whose Esc never stops a turn and
    /// only shows "Press Ctrl+c to cancel the turn".
    ///
    /// Claude Code's Esc does that only from the session's own box: it closes a
    /// panel the desk left open, leaves the rows under the box, stops one of the
    /// session's agents while that one is in view, and takes vim's keys from
    /// INSERT to NORMAL. So the way leads there first. A question about a
    /// switch, which Esc would answer, stays.
    ///
    /// Grok's Ctrl+C does more than that, so its screen is read first. At
    /// rest it arms Grok's own exit, and a second press quits it: with
    /// nothing running no key goes. Over text left in Grok's box the first
    /// press only clears the box, and a second one stops the turn; it goes
    /// only then, as it would stop the queued message that runs next. While
    /// subagents run, Grok asks whether they stop too: that question is the
    /// person's to answer, as any dialog.
    pub fn stop(&self, agent: &HerdrAgent) -> Result<()> {
        let _keys = self.keys_of(agent);
        if agent.kind() == Some(AgentKind::Claude) {
            let shown = self.look_again(agent)?;
            let shown = self.lead_back(agent, shown, ClaudeScreens::way_to_stop)?;
            if !ClaudeScreens::esc_stops(&ClaudeInputBox::plain_text(&shown)) {
                return Err(AgentError::herdr(
                    ClaudeLiveSwitch::MENU_MISSING,
                    "Claude Code did not go back to the session",
                ));
            }
        }
        if agent.kind() != Some(AgentKind::Grok) {
            return self.send_keys(agent, &["esc".to_string()]);
        }
        let key = ["ctrl+c".to_string()];
        let shown = self.ansi_screen(agent)?;
        if GrokScreens::dialog(&shown).is_some() {
            return Ok(());
        }
        // A long queue or list of subagents can hide the working line; Herdr
        // knows then.
        if GrokScreens::activity(&shown).is_none()
            && self.current(agent)?.status != HerdrAgentStatus::Working
        {
            return Ok(());
        }
        let holds_text = |shown: &str| {
            AgentScreens::input_box(AgentKind::Grok, shown, !agent.screen_has_colours())
                .is_some_and(|held| !held.is_empty())
        };
        let mut held = holds_text(&shown);
        self.send_keys(agent, &key)?;
        // Grok redraws a moment after the key lands; back only then, so the
        // next look finds what came of it.
        for _ in 0..8 {
            sleep(120);
            let Ok(shown) = self.ansi_screen(agent) else {
                continue;
            };
            if GrokScreens::dialog(&shown).is_some() || GrokScreens::activity(&shown).is_none() {
                break;
            }
            if held && !holds_text(&shown) {
                held = false;
                self.send_keys(agent, &key)?;
            }
        }
        Ok(())
    }

    /// The dialog a blocked agent shows, as its terminal draws it. Codex's
    /// question tool ("Question 1/1") opens at its question, without the
    /// message it answers.
    pub fn dialog(&self, agent: &HerdrAgent) -> Result<String> {
        let shown = self.screen(agent)?;
        Ok(match agent.kind() {
            Some(kind) => AgentScreens::dialog(kind, &shown),
            None => AgentScreenText::dialog(&shown, 40),
        })
    }

    /// The dialog a blocked agent shows, as its terminal draws it, and for
    /// Claude Code also sorted for a native card when it sorts cleanly: one
    /// read of the screen for both.
    pub fn dialog_read(&self, agent: &HerdrAgent) -> Result<AgentDialogRead> {
        Ok(Self::dialog_on(agent.kind(), &self.screen(agent)?))
    }

    /// The dialog on a screen, `shown` without its colours, of an agent that
    /// waits at one.
    pub(crate) fn dialog_on(kind: Option<AgentKind>, shown: &str) -> AgentDialogRead {
        AgentDialogRead {
            text: match kind {
                Some(kind) => AgentScreens::dialog(kind, shown),
                None => AgentScreenText::dialog(shown, 40),
            },
            layout: (kind == Some(AgentKind::Claude))
                .then(|| AgentDialogLayout::claude(shown))
                .flatten(),
        }
    }

    /// The agent's screen, without its colours.
    pub fn screen(&self, agent: &HerdrAgent) -> Result<String> {
        self.read_screen(agent, false)
    }

    // ---- What a Codex command printed ----

    /// Codex's conversation as its screen shows it, read before a slash
    /// command goes, so its output can be told from what was there.
    pub fn codex_conversation(&self, agent: &HerdrAgent) -> Result<Option<Vec<String>>> {
        Ok(CodexScreens::conversation(
            &self.read_recent(agent, Self::COMMAND_READ_LINES)?,
        ))
    }

    /// What a slash command sent from here printed (see
    /// `CodexCommandOutput`), once the screen settles. A full-screen view it
    /// opened (`/diff`) is read page by page and closed with `q`, as at the
    /// desk, so the next message reaches Codex's box. None when the command
    /// printed nothing, opened a picker, started a turn, or `cancelled` says
    /// something else was sent since. Clients use a `timeout_ms` of 20 000 and,
    /// unless they cancel, a `cancelled` that always says no.
    pub fn codex_command_output(
        &self,
        agent: &HerdrAgent,
        command: &str,
        before: Option<&[String]>,
        timeout_ms: i64,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<String>> {
        let end = time::now_millis() + timeout_ms;
        let mut last: Option<String> = None;
        while time::now_millis() < end {
            sleep(700);
            if cancelled() {
                return Ok(None);
            }
            let screen = self.read_recent(agent, Self::COMMAND_READ_LINES)?;
            if CodexCommandOutput::page(&screen).is_some() {
                return self.read_codex_view(agent);
            }
            if CodexScreens::dialog(&screen).is_some() || CodexScreens::is_working(&screen) {
                return Ok(None);
            }
            let Some(before) = before else {
                continue;
            };
            let Some(now) = CodexScreens::conversation(&screen) else {
                continue;
            };
            let Some(printed) = CodexCommandOutput::printed(before, &now, command) else {
                continue;
            };
            // Codex prints the block at once; one more read the same says it
            // is all there.
            if last.as_ref() == Some(&printed) {
                return Ok(Some(printed));
            }
            last = Some(printed);
        }
        Ok(last)
    }

    /// Reads Codex's full-screen view to its end, then closes it.
    fn read_codex_view(&self, agent: &HerdrAgent) -> Result<Option<String>> {
        let mut lines: Vec<String> = Vec::new();
        for _ in 0..40 {
            let Some(page) = CodexCommandOutput::page(&self.read_screen(agent, false)?) else {
                break;
            };
            lines = CodexCommandOutput::appending(&page.lines, &lines);
            if page.percent >= 100 || lines.len() as i64 > i64::from(CodexCommandOutput::LINE_LIMIT)
            {
                break;
            }
            // Herdr has no Page Down key: a page of ↓, keeping one line to
            // line them up.
            let downs = vec!["down".to_string(); page.lines.len().saturating_sub(1).max(1)];
            self.send_keys(agent, &downs)?;
            sleep(250);
        }
        // Only onto the view: a `q` in the box would go out with the next
        // message.
        if CodexCommandOutput::page(&self.read_screen(agent, false)?).is_some() {
            self.send_keys(agent, &["q".to_string()])?;
        }
        Ok(CodexCommandOutput::view_text(&lines))
    }

    /// Starts the agent in a new Herdr pane, or returns the pane that already
    /// runs `resume`. The agent may come back blocked: a first run in a
    /// folder asks whether to trust it. `options` go on the new process's
    /// command line; an agent already running keeps the ones it has. Where
    /// Herdr's TUI is not installed, herdr-core's terminal (the Herdr app's)
    /// takes it, and where core is not either, Rex's; where the host keeps no
    /// Herdr, Rex's.
    pub fn start(
        &self,
        kind: AgentKind,
        cwd: &str,
        label: &str,
        resume: Option<&str>,
        prompt: Option<&str>,
        options: &AgentStartOptions,
    ) -> Result<HerdrAgent> {
        if !self.host.uses_herdr() && !self.rex_allowed() {
            return Err(Self::not_set_up());
        }
        // Already running, in this session or another (the desk's): that
        // one, not a second copy.
        let everywhere = match resume.map(|_| self.live_state()) {
            Some(Ok(AgentLiveState::Running { agents })) => agents,
            _ => Vec::new(),
        };
        if let Some(resume) = resume
            && let Some(agent) = everywhere.iter().find(|agent| runs(agent, resume))
        {
            return Ok(agent.clone());
        }
        let new_id = (resume.is_none() && kind.takes_session_id()).then(ids::random_uuid);
        let mut arguments = HerdrCLI::agent_arguments(kind, resume, options, new_id.as_deref());
        if let Some(prompt) = prompt.filter(|prompt| !prompt.is_empty()) {
            // The agent reads a leading dash as an option.
            arguments.push(if prompt.starts_with('-') {
                format!(" {prompt}")
            } else {
                prompt.to_string()
            });
        }
        let known = resume.or(new_id.as_deref());
        let mut name = HerdrCLI::agent_name(&known.map_or_else(ids::random_uuid, str::to_string));
        // The tab the session ran in keeps its name after a /clear typed
        // there and runs the new session now; Herdr would refuse the name.
        if everywhere
            .iter()
            .any(|agent| agent.name.as_deref() == Some(name.as_str()) && agent.session_id.is_some())
        {
            name = HerdrCLI::agent_name(&ids::random_uuid());
        }

        let Some(herdr) = self.herdr() else {
            return self.start_in_rex(kind, cwd, label, &name, &arguments, known);
        };
        let server = self.run(&herdr.start_server(), 30)?;
        if Self::said(&server, HerdrCLI::NOT_INSTALLED_MARKER) {
            if let Some(agent) = self.start_in_core(kind, cwd, &name, &arguments, known)? {
                return Ok(agent);
            }
            if !self.rex_allowed() {
                return Err(AgentError::herdr(
                    HerdrError::NO_REPLY,
                    "Herdr is not installed",
                ));
            }
            return self.start_in_rex(kind, cwd, label, &name, &arguments, known);
        }
        let running: Vec<HerdrAgent> = HerdrReply::agents(&server)?
            .iter()
            .map(|agent| agent.in_session(&herdr.session))
            .collect();
        if let Some(resume) = resume
            && let Some(agent) = running.into_iter().find(|agent| runs(agent, resume))
        {
            return Ok(agent);
        }
        let workspaces = HerdrReply::workspace_ids(&self.run(&herdr.workspace_list(), 12)?)?;
        let pane_id = HerdrReply::root_pane_id(&self.run(
            &herdr.create_pane(workspaces.first().map(String::as_str), cwd, label),
            15,
        )?)?;
        self.start_agent(&herdr, &name, kind, &pane_id, &arguments, known)
    }

    /// Starts the agent in an idle shell pane and returns it. Without the
    /// integration hook Herdr cannot tell which log the pane writes; when
    /// XFiles chose or knows the id (`known`), it says so itself.
    pub fn start_agent(
        &self,
        herdr: &HerdrCLI,
        name: &str,
        kind: AgentKind,
        pane_id: &str,
        arguments: &[String],
        known: Option<&str>,
    ) -> Result<HerdrAgent> {
        let command = herdr.start_agent(name, kind, pane_id, arguments, 45_000);
        let started = |agent: HerdrAgent| -> Result<HerdrAgent> {
            if let (Some(known), Some(id)) = (known, agent.session_id.as_deref())
                && !id.eq_ignore_ascii_case(known)
            {
                // Following it would show another conversation, or none.
                self.close_idle_pane(herdr, pane_id);
                return Err(AgentError::herdr(
                    HerdrError::OTHER_SESSION,
                    format!("Herdr returned the agent of session {id}, not {known}."),
                ));
            }
            let Some(known) = known else {
                return Ok(agent.in_session(&herdr.session));
            };
            if !kind.takes_session_id() || agent.session_id.is_some() {
                return Ok(agent.in_session(&herdr.session));
            }
            let _ = self.run(&herdr.report_session(&agent.pane_id, kind, known, None), 12);
            Ok(agent.in_session(&herdr.session).running(known))
        };
        let mut last_error: Option<AgentError> = None;
        // A new pane's shell needs a moment to reach its prompt.
        for attempt in 0..4 {
            if attempt > 0 {
                sleep(1000);
            }
            let error = match self
                .run(&command, 60)
                .and_then(|output| HerdrReply::agent(&output))
                .and_then(&started)
            {
                Ok(agent) => return Ok(agent),
                Err(error) => error,
            };
            match error.herdr_code() {
                // Stopped at a dialog; the name is kept so it can be answered.
                Some(HerdrError::AGENT_NOT_READY) => {
                    return started(HerdrReply::agent(&self.run(&herdr.agent_get(name), 12)?)?);
                }
                Some(HerdrError::OTHER_SESSION) => return Err(error),
                Some("timeout") => return Err(self.failed_start(herdr, pane_id, error)),
                _ => last_error = Some(error),
            }
        }
        // A start that was reported as failed may still have gone through,
        // in this pane; an agent elsewhere holding the name is not this one.
        let late = self
            .run(&herdr.agent_get(name), 12)
            .and_then(|output| HerdrReply::agent(&output));
        if let Some(agent) = late.ok().filter(|agent| agent.pane_id == pane_id) {
            return started(agent);
        }
        let error = last_error.unwrap_or_else(|| {
            AgentError::herdr(HerdrError::NO_REPLY, "Herdr did not start the agent")
        });
        Err(self.failed_start(herdr, pane_id, error))
    }

    /// A start that failed. The pane's last lines say why (a config error, a
    /// missing login) and go with the error. A pane left at its shell prompt
    /// is closed so a failed start leaves nothing behind; one still running
    /// something is the person's to keep.
    pub fn failed_start(&self, herdr: &HerdrCLI, pane_id: &str, error: AgentError) -> AgentError {
        let screen = self.run(&herdr.pane_read(pane_id), 12).unwrap_or_default();
        self.close_idle_pane(herdr, pane_id);
        with_failure_lines(error, &screen)
    }

    /// Closes the pane if it sits at its shell prompt; one running something
    /// is the person's to keep.
    fn close_idle_pane(&self, herdr: &HerdrCLI, pane_id: &str) {
        let info = self.run(&herdr.pane_process_info(pane_id), 12).ok();
        if info.as_deref().and_then(HerdrReply::shell_idle) == Some(true) {
            let _ = self.run(&herdr.pane_close(pane_id), 12);
        }
    }

    /// The log a Codex started a moment ago in `cwd` writes, if it is there
    /// yet. `born_within_seconds`: the conversation began no more than that
    /// long ago (a `/new` sent from here), on the server's clock.
    pub fn new_codex_session(
        &self,
        home: &AgentHome,
        cwd: &str,
        minutes: i32,
        excluding: &IndexSet<String>,
        born_within_seconds: Option<f64>,
    ) -> Result<Option<String>> {
        let output = self.run(&AgentSessionScan::codex_recent_command(home, minutes), 25)?;
        let Some(index) = AgentSessionScan::parse_codex_index(&output) else {
            return Ok(None);
        };
        let mut born_after: Option<f64> = None;
        if let Some(within) = born_within_seconds {
            // Without the server's time a thread cannot be told apart from an
            // older one.
            let Some(now) = AgentSessionScan::server_now(&output) else {
                return Ok(None);
            };
            // A little slack for the time the command took to arrive.
            born_after = Some(now - within - 5.0);
        }
        Ok(AgentSessionScan::new_codex_session(
            &index, cwd, excluding, born_after,
        ))
    }

    /// The conversation in `cwd` that holds `text`, sent from here a moment
    /// ago, when it is not one of `excluding`: after a `/new` typed at the
    /// desk Herdr goes on naming the conversation before it, and the message
    /// went to the new one.
    pub fn codex_session_holding(
        &self,
        home: &AgentHome,
        text: &str,
        cwd: &str,
        excluding: &IndexSet<String>,
        sent_at_ms: i64,
        minutes: i32,
    ) -> Result<Option<String>> {
        let Some(needle) = CodexNewSession::needle(text) else {
            return Ok(None);
        };
        let output = self.run(
            &CodexNewSession::holding_command(home, &needle, minutes),
            20,
        )?;
        // Only a log line written since the message was sent counts.
        let sent_seconds_ago = (time::now_millis() - sent_at_ms) as f64 / 1000.0;
        Ok(CodexNewSession::parse_holding(
            &output,
            cwd,
            excluding,
            sent_seconds_ago,
        ))
    }

    /// Tells Herdr which session an agent runs, as its hook would; the app
    /// knows it once it found the log. Herdr's own state, no file changes.
    pub fn report(
        &self,
        agent: &HerdrAgent,
        kind: AgentKind,
        session_id: &str,
        start_source: Option<&str>,
    ) -> Result<()> {
        // Core and Rex keep no sessions; XFiles remembers it.
        if agent.known_by_process() {
            CoreSessionMemory::shared().remember(
                &self.host.id(),
                agent,
                &session_id.to_lowercase(),
            );
            return Ok(());
        }
        let report =
            self.cli(agent)?
                .report_session(&agent.pane_id, kind, session_id, start_source);
        HerdrReply::check(&self.run(&report, 12)?)
    }

    // ---- Idle tabs ----

    /// Closes the tabs XFiles opened whose agents have sat idle past their
    /// prompt cache (see `AgentIdleTabs`), at most every few minutes for a
    /// server unless `force`d. Returns the session ids whose tabs closed.
    /// `keep` holds agent or session ids to leave alone, e.g. the one on
    /// screen.
    ///
    /// The same look tells Herdr about a `/new` typed at the desk without its
    /// hook, which left it naming the old session for one of XFiles' own
    /// panes (`follow_clears` does it for every pane).
    pub fn close_idle_tabs(
        &self,
        home: &AgentHome,
        keep: &IndexSet<String>,
        force: bool,
        now_ms: i64,
    ) -> Result<Vec<String>> {
        let clock = format!("{}/{}", self.host.id(), home.kind.raw_value());
        if (!self.host.uses_herdr() && !self.rex_allowed())
            || !IdleTabClock::claim(&clock, now_ms, force, AgentIdleTabs::INTERVAL_MS)
        {
            return Ok(Vec::new());
        }
        let AgentLiveState::Running { agents } = self.live_state()? else {
            return Ok(Vec::new());
        };
        let own = AgentIdleTabs::own(&agents, home.kind);
        if own.is_empty() {
            return Ok(Vec::new());
        }
        let session_ids: Vec<String> = own
            .iter()
            .filter_map(|agent| agent.session_id.clone())
            .collect();
        let Some(logs) = AgentIdleTabs::parse_logs(
            &self.run(&AgentIdleTabs::log_command(home, &session_ids, true), 20)?,
            home.kind,
        ) else {
            return Ok(Vec::new());
        };
        let claimed = claimed_sessions(&agents);
        self.report_moves(&agents, &logs);
        let now_seconds = now_ms / 1000;
        let idle: Vec<HerdrAgent> = AgentIdleTabs::candidates(&agents, keep, home.kind)
            .into_iter()
            .filter(|agent| {
                let Some(id) = agent.session_id.as_deref().map(str::to_lowercase) else {
                    return false;
                };
                let Some(log) = logs.get(&id) else {
                    return false;
                };
                let others = AgentIdleTabs::without(&claimed, &id);
                !keep.contains(&AgentIdleTabs::current(log, &others, false).id)
                    && AgentIdleTabs::is_idle(log, &others, now_seconds)
            })
            .collect();
        if idle.is_empty() {
            return Ok(Vec::new());
        }
        let screens =
            HerdrReply::screen_bottoms(&self.run(&HerdrCLI::screen_bottoms(&idle, 24, true), 20)?);
        let mut closing = AgentIdleTabs::closable(&idle, &logs, &screens, &claimed, now_seconds);
        if home.kind == AgentKind::Claude && !closing.is_empty() {
            let current = |agent: &HerdrAgent| -> Option<String> {
                let id = agent.session_id.as_deref()?.to_lowercase();
                let others = AgentIdleTabs::without(&claimed, &id);
                Some(AgentIdleTabs::current(logs.get(&id)?, &others, false).id)
            };
            let ids: Vec<String> = closing.iter().filter_map(current).collect();
            let told = self.run(&AgentIdleTabs::scheduled_command(home, &ids), 20)?;
            let Some(scheduled) = AgentIdleTabs::parse_scheduled(&told, now_ms) else {
                return Ok(Vec::new());
            };
            closing.retain(|agent| current(agent).is_some_and(|id| !scheduled.contains(&id)));
        }
        if closing.is_empty() {
            return Ok(Vec::new());
        }
        let output = self.run(&HerdrCLI::close_panes(&closing), 20)?;
        let closed: IndexSet<String> = AgentText::lines(&output, true)
            .into_iter()
            .filter(|line| line.starts_with("xf-closed "))
            .map(|line| {
                line.strip_prefix("xf-closed ")
                    .unwrap_or(line)
                    .trim()
                    .to_string()
            })
            .collect();
        // The conversation each pane ran, which after a /new is not the one
        // Herdr named. A Codex's next log is a guess (see
        // `AgentIdleTabs::current`): the one Herdr named.
        Ok(closing
            .iter()
            .filter(|agent| closed.contains(&agent.id()))
            .filter_map(|agent| {
                let id = agent.session_id.as_deref()?.to_lowercase();
                if home.kind != AgentKind::Claude {
                    return Some(id);
                }
                Some(match logs.get(&id) {
                    Some(log) => {
                        AgentIdleTabs::current(log, &AgentIdleTabs::without(&claimed, &id), false)
                            .id
                    }
                    None => id,
                })
            })
            .collect())
    }

    // ---- A /new typed at the desk ----

    /// `agents`, as `live_state` listed them, with the session each Claude
    /// Code pane runs now where a `/new` (or `/clear`) typed at the desk
    /// moved it on: without its hook Herdr goes on naming the session before,
    /// and the one the pane runs would look as if nothing ran it, so Continue
    /// would start a second Claude Code on it. XFiles' own panes and the
    /// desk's alike. Each move is followed through the logs (see
    /// `AgentIdleTabs::current`); Claude Code's record of its process says it
    /// sooner, but a record that is not whole JSON says nothing
    /// (`AgentProcessSession::record_session`). Herdr is told, as the hook
    /// would tell it, and the move is remembered until Herdr names it.
    ///
    /// Where the logs end in one Claude Code has left, the pane went on
    /// elsewhere, with a `/resume` say: the session it took up is the one log
    /// since then whose title is the pane's title (see
    /// `AgentIdleTabs::resumed`), and Herdr is told so. Without one, the pane
    /// comes back with no session rather than one it no longer runs, until
    /// Herdr names another.
    ///
    /// The logs are read at most every few seconds for a server unless
    /// `force`d; in between, `agents` come back as they are.
    pub fn follow_clears(
        &self,
        home: &AgentHome,
        agents: &[HerdrAgent],
        force: bool,
        now_ms: i64,
    ) -> Vec<HerdrAgent> {
        if home.kind != AgentKind::Claude {
            return agents.to_vec();
        }
        let connection = self.host.id();
        // A pane found running a session nothing names comes without one: its
        // logs are read from the session Herdr names for it.
        let mut bases: HashMap<String, String> = HashMap::new();
        for agent in agents {
            if agent.known_by_process()
                || agent.kind() != Some(AgentKind::Claude)
                || agent.session_id.is_some()
                || bases.contains_key(&agent.id())
            {
                continue;
            }
            if let Some(basis) = PaneSessionMemory::shared().unknown_basis(&connection, &agent.id())
            {
                bases.insert(agent.id(), basis);
            }
        }
        let looked: Vec<HerdrAgent> = agents
            .iter()
            .map(|agent| match bases.get(&agent.id()) {
                Some(basis) => agent.running(basis),
                None => agent.clone(),
            })
            .collect();
        let panes = AgentIdleTabs::followed(&looked);
        if panes.is_empty() {
            return agents.to_vec();
        }
        let clock = format!("follow/{connection}/{}", home.path);
        if !IdleTabClock::claim(&clock, now_ms, force, AgentIdleTabs::FOLLOW_INTERVAL_MS) {
            return agents.to_vec();
        }
        let session_ids: Vec<String> = panes
            .iter()
            .filter_map(|agent| agent.session_id.clone())
            .collect();
        let Ok(output) = self.run(&AgentIdleTabs::log_command(home, &session_ids, false), 20)
        else {
            return agents.to_vec();
        };
        let Some(logs) = AgentIdleTabs::parse_logs(&output, AgentKind::Claude) else {
            return agents.to_vec();
        };
        let mut found: IndexMap<String, Option<String>> = IndexMap::new();
        for (id, session) in self.report_moves(&looked, &logs) {
            found.insert(id, Some(session));
        }
        for (id, session) in self.resolve_stranded(&looked, &logs, home) {
            found.insert(id, session);
        }
        // Back on the session Herdr names (taken up again in the same pane).
        for agent in &looked {
            if !bases.contains_key(&agent.id()) || found.contains_key(&agent.id()) {
                continue;
            }
            PaneSessionMemory::shared().drop(&connection, agent);
            found.insert(agent.id(), agent.session_id.clone());
        }
        if found.is_empty() {
            return agents.to_vec();
        }
        agents
            .iter()
            .map(|agent| match found.get(&agent.id()) {
                None => agent.clone(),
                Some(Some(session)) => agent.running(session),
                Some(None) => agent.without_session(),
            })
            .collect()
    }

    /// Tells Herdr about each pane `logs` show moved on with a `/new` it was
    /// not told of, and remembers the move until Herdr names it. By agent id,
    /// the session each runs now.
    fn report_moves(
        &self,
        agents: &[HerdrAgent],
        logs: &IndexMap<String, AgentIdleTabsLog>,
    ) -> IndexMap<String, String> {
        let claimed = claimed_sessions(agents);
        let mut moves: IndexMap<String, String> = IndexMap::new();
        for (agent, session_id) in AgentIdleTabs::moved(agents, logs, &claimed) {
            if !agent.known_by_process() {
                PaneSessionMemory::shared().remember(&self.host.id(), &agent, None, &session_id);
            }
            // Core keeps no sessions: XFiles remembers this one.
            let _ = self.report(&agent, AgentKind::Claude, &session_id, Some("clear"));
            moves.insert(agent.id(), session_id);
        }
        moves
    }

    /// The panes whose logs end in one Claude Code has left
    /// (`AgentIdleTabs::stranded`), by agent id: the session each took up,
    /// where its process or its title tells (Herdr is told, and the move
    /// remembered), else None, remembered until Herdr names another session.
    /// The process may name the very session that was left: one taken up again
    /// in its pane writes to its log only with the next message.
    fn resolve_stranded(
        &self,
        agents: &[HerdrAgent],
        logs: &IndexMap<String, AgentIdleTabsLog>,
        home: &AgentHome,
    ) -> IndexMap<String, Option<String>> {
        let claimed = claimed_sessions(agents);
        let stranded = AgentIdleTabs::stranded(agents, logs, &claimed);
        if stranded.is_empty() {
            return IndexMap::new();
        }
        let panes: Vec<HerdrAgent> = stranded.iter().map(|(agent, _)| agent.clone()).collect();
        let by_process = self.process_sessions(&panes);
        let mut picks: IndexMap<String, String> = IndexMap::new();
        for (agent, end) in &stranded {
            let Some(id) = by_process.get(&agent.id()) else {
                continue;
            };
            // Another pane already running that session keeps it; this one may
            // have gone back to the session before the one it left.
            let own = agent.session_id.as_deref();
            if *id == end.id.to_lowercase()
                || own.is_some_and(|own| own.eq_ignore_ascii_case(id))
                || !claimed.contains(id)
            {
                picks.insert(agent.id(), id.clone());
            }
        }
        // Only a pane whose title says something can be matched.
        let ends: Vec<String> = stranded
            .iter()
            .filter(|(agent, _)| {
                !picks.contains_key(&agent.id()) && agent.session_title().is_some()
            })
            .map(|(_, end)| end.id.clone())
            .collect();
        let candidates = if ends.is_empty() {
            IndexMap::new()
        } else {
            self.run(&AgentIdleTabs::resume_command(home, &ends), 20)
                .ok()
                .and_then(|output| AgentIdleTabs::parse_resumable(&output))
                .unwrap_or_default()
        };
        for (id, session) in AgentIdleTabs::resumed(&stranded, &candidates, &claimed) {
            picks.entry(id).or_insert(session);
        }
        let connection = self.host.id();
        let mut found: IndexMap<String, Option<String>> = IndexMap::new();
        for (agent, _) in &stranded {
            if let Some(id) = picks.get(&agent.id()) {
                if !agent.known_by_process() {
                    PaneSessionMemory::shared().remember(&connection, agent, None, id);
                }
                let _ = self.report(agent, AgentKind::Claude, id, Some("resume"));
                found.insert(agent.id(), Some(id.clone()));
            } else if agent.known_by_process() {
                CoreSessionMemory::shared().drop(&connection, agent);
                found.insert(agent.id(), None);
            } else {
                let Some(named) = agent.session_id.as_deref() else {
                    continue;
                };
                PaneSessionMemory::shared().remember_unknown(&connection, agent, named);
                found.insert(agent.id(), None);
            }
        }
        found
    }

    // ---- New conversation in the same process ----

    /// The session a `/new` (or `/clear`, `/reset`) sent to `agent` a moment
    /// ago started, once there is one: what Herdr reports for the pane when
    /// its hook told it, or else the log Claude Code began next to the old
    /// one. Herdr is told about a log found that way, as the hook would.
    pub fn session_after_clear(
        &self,
        agent: &HerdrAgent,
        old_session_id: &str,
        old_log_path: &str,
        sent_at_ms: i64,
    ) -> Result<Option<String>> {
        let old = old_session_id.to_lowercase();
        let now = if agent.known_by_process() {
            None
        } else {
            self.current(agent).ok()
        };
        if let Some(id) = now
            .and_then(|now| now.session_id)
            .map(|id| id.to_lowercase())
            && id != old
        {
            return Ok(Some(id));
        }
        let elapsed = (time::now_millis() - sent_at_ms) as f64 / 1000.0;
        let mut claimed: IndexSet<String> = IndexSet::new();
        claimed.insert(old);
        if let Ok(AgentLiveState::Running { agents }) = self.live_state() {
            claimed.extend(
                agents
                    .iter()
                    .filter(|other| other.id() != agent.id())
                    .filter_map(|other| other.session_id.as_deref().map(str::to_lowercase)),
            );
        }
        // The conversion to `i32` saturates, and the `+ 2` wraps.
        let minutes = ((elapsed / 60.0) as i32).saturating_add(2);
        let output = self.run(&ClaudeNewSession::find_command(old_log_path, minutes), 12)?;
        let Some(found) = ClaudeNewSession::parse(&output, &claimed, elapsed) else {
            return Ok(None);
        };
        let _ = self.report(agent, AgentKind::Claude, &found, Some("clear"));
        Ok(Some(found))
    }

    // ---- An earlier session in the same process ----

    /// Sends `agent`, which rests in session `old` of `home`, back to session
    /// `id` with its own `/resume`, and waits until it is there. Herdr is
    /// told, as the hook would. Fails with `HerdrError::NOT_RESUMED` when
    /// nothing says so: the CLI refused it, or asks something first.
    pub fn resume_in_place(
        &self,
        agent: &HerdrAgent,
        home: &AgentHome,
        old: Option<&str>,
        id: &str,
    ) -> Result<()> {
        let id = id.to_lowercase();
        let only = std::slice::from_ref(agent);
        // A Claude Code without a record to go by, or one that stopped
        // following it (see `AgentProcessSession::record_session`), is seen
        // to leave its log, unless that one looked left all along: a session
        // taken up again writes only with the next message.
        let watched = old.filter(|old| {
            home.kind == AgentKind::Claude
                && self.process_sessions(only).get(&agent.id()) != Some(&old.to_lowercase())
                && self.left(home, old) == Some(false)
        });
        self.prompt(agent, &AgentResume::message(home.kind, &id))?;
        for _ in 0..Self::RESUME_LOOKS {
            sleep(Self::RESUME_LOOK_MS);
            let there = match AgentProcessSession::has_command(agent, &id) {
                Some(command) => self
                    .run(&command, 12)
                    .is_ok_and(|output| Self::said(&output, AgentProcessSession::HAS_MARKER)),
                None => {
                    self.process_sessions(only).get(&agent.id()) == Some(&id)
                        || watched.is_some_and(|old| self.left(home, old) == Some(true))
                }
            };
            // A process may have had that session open before; its box, empty
            // again, says that the command was taken.
            let taken = || {
                let shown = self.input_box(agent).ok().flatten();
                shown.is_some_and(|shown| shown.is_empty())
            };
            if there && taken() {
                self.note_resumed(agent, home.kind, &id);
                return Ok(());
            }
        }
        Err(AgentError::herdr(
            HerdrError::NOT_RESUMED,
            format!(
                "{} did not go back to that session",
                home.kind.display_name()
            ),
        ))
    }

    /// The Codex of `agents` other than `own` that holds session `id`: Codex
    /// lets no second one write a session, and asks in its terminal instead.
    /// Without Herdr's hook nothing but its process tells.
    pub(crate) fn codex_holder(
        &self,
        agents: &[HerdrAgent],
        own: &HerdrAgent,
        id: &str,
    ) -> Option<HerdrAgent> {
        if own.kind() != Some(AgentKind::Codex) {
            return None;
        }
        let holds = |agent: &&HerdrAgent| {
            agent.kind() == Some(AgentKind::Codex)
                && agent.id() != own.id()
                && AgentProcessSession::has_command(agent, id)
                    .and_then(|command| self.run(&command, 12).ok())
                    .is_some_and(|output| Self::said(&output, AgentProcessSession::HAS_MARKER))
        };
        agents.iter().find(holds).cloned()
    }

    const RESUME_LOOKS: usize = 16;
    const RESUME_LOOK_MS: u64 = 500;

    /// Whether Claude Code has left session `id`'s log; None when that can't
    /// be read.
    fn left(&self, home: &AgentHome, id: &str) -> Option<bool> {
        let command = AgentIdleTabs::log_command(home, &[id.to_string()], false);
        let logs = AgentIdleTabs::parse_logs(&self.run(&command, 12).ok()?, home.kind)?;
        Some(logs.get(&id.to_lowercase())?.file.left)
    }

    /// Remembers that `agent` runs session `id` now, and tells Herdr.
    fn note_resumed(&self, agent: &HerdrAgent, kind: AgentKind, id: &str) {
        let connection = self.host.id();
        if AgentProcessSession::reads(kind) {
            let said = self
                .process_sessions(std::slice::from_ref(agent))
                .remove(&agent.id())
                .filter(|said| said != id);
            ProcessSessionClock::shared().pass(&connection, agent, said.as_deref(), id);
        }
        if !agent.known_by_process() {
            PaneSessionMemory::shared().remember(&connection, agent, None, id);
        }
        // Grok Build's Herdr does not take; the memory holds for it.
        let _ = self.report(agent, kind, id, Some("resume"));
    }

    fn not_set_up() -> AgentError {
        AgentError::herdr(HerdrError::NO_REPLY, "Herdr is not set up")
    }

    // ---- herdr-core and Rex ----

    /// Starts the agent in a new herdr-core terminal: a login shell, as the
    /// Herdr app opens one, with the agent's command typed into it, as Herdr
    /// types it into a pane. Returns once the agent is up, which may be at a
    /// dialog (the folder trust question); None where core is not installed.
    pub fn start_in_core(
        &self,
        kind: AgentKind,
        cwd: &str,
        name: &str,
        arguments: &[String],
        known: Option<&str>,
    ) -> Result<Option<HerdrAgent>> {
        let opened = match self.run(&HerdrCore::open_shell(name, cwd), 30) {
            Ok(output) if Self::said(&output, HerdrCore::MISSING) => return Ok(None),
            Ok(output) => HerdrCore::json_object(&output),
            Err(error) => Err(error),
        };
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) => {
                if error.herdr_code() != Some("name_taken") {
                    return Err(error);
                }
                // XFiles' terminal for this session is still there; its agent
                // quit to the shell, or it would have been found running.
                let output = self.run(&HerdrCore::get(name), 12)?;
                let address = HerdrCore::json_object(&output)
                    .ok()
                    .and_then(|object| {
                        object
                            .get("address")
                            .and_then(Json::as_str)
                            .map(str::to_string)
                    })
                    .unwrap_or_default();
                let shell_only =
                    HerdrCore::terminal_state(&output).is_some_and(|state| state.shell_only);
                if !shell_only || address.is_empty() {
                    return Err(error);
                }
                return self
                    .type_agent(
                        TerminalRuntime::Core,
                        kind,
                        &address,
                        arguments,
                        known,
                        false,
                    )
                    .map(Some);
            }
        };
        let address = opened.get("address").and_then(Json::as_str).unwrap_or("");
        if address.is_empty() {
            return Err(AgentError::herdr(
                HerdrError::NO_REPLY,
                "herdr-core opened no terminal",
            ));
        }
        self.type_agent(TerminalRuntime::Core, kind, address, arguments, known, true)
            .map(Some)
    }

    /// Starts the agent in a new Rex terminal, in a window of its own
    /// labelled `label` in the first Rex session (`Rex::open`): a login
    /// shell, as Rex opens one, with the agent's command typed into it once
    /// it starts. Returns once the agent is up, which may be at a dialog.
    pub fn start_in_rex(
        &self,
        kind: AgentKind,
        cwd: &str,
        label: &str,
        name: &str,
        arguments: &[String],
        known: Option<&str>,
    ) -> Result<HerdrAgent> {
        let line = HerdrCore::command_line(kind, arguments);
        let opened =
            Rex::json_object(&self.run(&Rex::open(name, label, cwd, &format!("{line}\r")), 30)?)?;
        let block = opened.get("block").and_then(Json::as_str).unwrap_or("");
        if block.is_empty() {
            return Err(AgentError::herdr(
                HerdrError::NO_REPLY,
                "Rex opened no terminal",
            ));
        }
        if opened.get("existing").and_then(Json::as_bool) != Some(true) {
            return self.await_agent(TerminalRuntime::Rex, kind, block, known, true, || Ok(()));
        }
        // XFiles' terminal for this session is still there; its agent quit
        // to the shell, or it would have been found running.
        let state = Rex::terminal_state(&self.run(&Rex::get(block), 12)?);
        if !state.is_some_and(|state| state.shell_only) {
            return Err(AgentError::herdr(
                "name_taken",
                format!("Rex’s terminal {name} is running something else."),
            ));
        }
        self.type_agent(TerminalRuntime::Rex, kind, block, arguments, known, false)
    }

    /// Types the agent's command into the shell of terminal `address` and
    /// waits for it to come up (`await_agent`).
    pub fn type_agent(
        &self,
        runtime: TerminalRuntime,
        kind: AgentKind,
        address: &str,
        arguments: &[String],
        known: Option<&str>,
        close_on_failure: bool,
    ) -> Result<HerdrAgent> {
        let line = HerdrCore::command_line(kind, arguments);
        self.await_agent(runtime, kind, address, known, close_on_failure, || {
            runtime.check(&self.run(&runtime.send(address, &line), 40)?)
        })
    }

    /// Waits for the agent typed into terminal `address` to come up, after
    /// `typing` it. A terminal XFiles just opened is closed again when the
    /// agent does not start; its last lines say why. `typing` may do
    /// nothing.
    pub fn await_agent(
        &self,
        runtime: TerminalRuntime,
        kind: AgentKind,
        address: &str,
        known: Option<&str>,
        close_on_failure: bool,
        typing: impl Fn() -> Result<()>,
    ) -> Result<HerdrAgent> {
        let error = match typing().and_then(|()| self.wait_for_agent(runtime, kind, address, known))
        {
            Ok(agent) => return Ok(agent),
            Err(error) => error,
        };
        let screen = self
            .run(&runtime.read(address, None), 12)
            .and_then(|output| runtime.screen(&output, false))
            .unwrap_or_default();
        if close_on_failure {
            let _ = self.run(&runtime.close(address), 20);
        }
        Err(with_failure_lines(error, &screen))
    }

    /// The wait in `await_agent`, once the agent was typed: the part whose
    /// failures `await_agent` dresses with the screen's last lines.
    fn wait_for_agent(
        &self,
        runtime: TerminalRuntime,
        kind: AgentKind,
        address: &str,
        known: Option<&str>,
    ) -> Result<HerdrAgent> {
        let end = time::now_millis() + 45_000;
        let mut seen: Option<HerdrAgent> = None;
        while time::now_millis() < end {
            sleep(500);
            let output = self.run(&runtime.get(address), 12)?;
            if runtime
                .terminal_state(&output)
                .is_some_and(|state| state.finished)
            {
                break;
            }
            if let Some(agent) = runtime.agent(&output)? {
                // Up once it says what it does, or shows its box or a dialog.
                if agent.status != HerdrAgentStatus::Unknown || self.terminal_agent_shows(&agent) {
                    return Ok(self.started(agent, kind, known));
                }
                seen = Some(agent);
            } else if runtime
                .terminal_state(&output)
                .is_some_and(|state| state.shell_only)
                && seen.is_some()
            {
                break;
            }
        }
        match seen {
            Some(agent) => Ok(self.started(agent, kind, known)),
            None => Err(AgentError::herdr("timeout", "The agent did not start")),
        }
    }

    fn started(&self, agent: HerdrAgent, kind: AgentKind, known: Option<&str>) -> HerdrAgent {
        let Some(known) = known.filter(|_| kind.takes_session_id()) else {
            return agent;
        };
        let known = known.to_lowercase();
        CoreSessionMemory::shared().remember(&self.host.id(), &agent, &known);
        agent.running(&known)
    }

    /// An agent that reports nothing (one too old for OSC 7501) is up once
    /// its screen shows its box or a dialog.
    fn terminal_agent_shows(&self, agent: &HerdrAgent) -> bool {
        let Some(kind) = agent.kind() else {
            return false;
        };
        let Ok(screen) = self.screen(agent) else {
            return false;
        };
        AgentScreens::input_box(kind, &screen, true).is_some()
            || AgentScreens::idle_dialog(kind, &screen).is_some()
    }

    /// Ends the agent in its core or Rex terminal with `/exit`, as at the
    /// desk, and starts it again with `arguments`: in the terminal's shell,
    /// or in a new terminal (a new window labelled `label` in Rex) when the
    /// agent was the terminal's own program.
    pub fn restart_in_terminal(
        &self,
        agent: &HerdrAgent,
        kind: AgentKind,
        session_id: &str,
        arguments: &[String],
        cwd: Option<&str>,
        label: &str,
    ) -> Result<HerdrAgent> {
        let Some(runtime) = agent.runtime() else {
            return Err(AgentError::herdr(
                HerdrError::NO_REPLY,
                "Not a terminal agent",
            ));
        };
        self.r#type(agent, "/exit")?;
        let mut shell = false;
        let mut finished = false;
        for attempt in 1..=40 {
            sleep(250);
            if attempt % 4 == 0 && self.stays(agent) {
                return Err(ClaudeLiveSwitch::busy());
            }
            let Ok(output) = self.run(&runtime.get(&agent.pane_id), 12) else {
                continue;
            };
            let Some(state) = runtime.terminal_state(&output) else {
                continue;
            };
            if state.finished {
                finished = true;
                break;
            }
            if state.shell_only {
                shell = true;
                break;
            }
        }
        if shell {
            return self.type_agent(
                runtime,
                kind,
                &agent.pane_id,
                arguments,
                Some(session_id),
                false,
            );
        }
        let folder = agent.cwd.as_deref().or(cwd);
        let Some(folder) = folder.filter(|_| finished) else {
            self.leave_sessions(agent);
            return Err(AgentError::herdr(
                ClaudeLiveSwitch::RESTART_FAILED,
                format!(
                    "{} did not exit, so it was not restarted",
                    kind.display_name()
                ),
            ));
        };
        let name = HerdrCLI::agent_name(session_id);
        match runtime {
            TerminalRuntime::Core => self
                .start_in_core(kind, folder, &name, arguments, Some(session_id))?
                .ok_or_else(|| {
                    AgentError::herdr(HerdrError::NO_REPLY, "herdr-core is not installed")
                }),
            TerminalRuntime::Rex => {
                self.start_in_rex(kind, folder, label, &name, arguments, Some(session_id))
            }
        }
    }

    /// Whether Claude Code asked, on `/exit`, what becomes of its work in the
    /// background ("Background work is running": shells, agents, jobs it is to
    /// run later). It is told to go on then: that is the person's to decide.
    pub(crate) fn stays(&self, agent: &HerdrAgent) -> bool {
        let asks = ClaudeScreens::asks_before_exit;
        self.screen(agent).is_ok_and(|shown| asks(&shown))
            && self
                .press_at(
                    agent,
                    ClaudeScreens::EXIT_QUESTION,
                    &["esc".to_string()],
                    asks,
                )
                .is_ok()
    }

    /// Leads Claude Code back from its list of all sessions, where `/exit` only
    /// goes from one that runs on without its terminal.
    pub(crate) fn leave_sessions(&self, agent: &HerdrAgent) {
        if let Ok(shown) = self.ansi_screen(agent) {
            let _ = self.to_own_box(agent, shown);
        }
    }

    /// Whether `output` has `marker` on a line of its own.
    pub fn said(output: &str, marker: &str) -> bool {
        AgentText::lines(output, true)
            .into_iter()
            .any(|line| AgentText::trim_spaces(line) == marker)
    }
}

/// When each server was last looked over: for idle tabs, or for a `/new`
/// typed at the desk (keyed apart). The times are kept in a
/// synchronized map, `IDLE_TAB_CLOCK_LAST`.
pub struct IdleTabClock;

/// `IdleTabClock`'s last look at each server, by connection id, in ms.
static IDLE_TAB_CLOCK_LAST: LazyLock<Mutex<HashMap<String, i64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

impl IdleTabClock {
    /// Whether it is time for another look at `connection_id` (and notes
    /// that it is taken now): always when `force`d, else once `interval_ms`
    /// passed since the last. The usual interval is
    /// `AgentIdleTabs::INTERVAL_MS`.
    pub fn claim(connection_id: &str, now_ms: i64, force: bool, interval_ms: i64) -> bool {
        // A panic elsewhere while the lock was held leaves the times as they
        // were, still good to read.
        let mut last = IDLE_TAB_CLOCK_LAST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous = last.get(connection_id).copied();
        if !force && previous.is_some_and(|previous| now_ms - previous < interval_ms) {
            return false;
        }
        last.insert(connection_id.to_string(), now_ms);
        true
    }
}

/// Whether `agent` runs session `id`, case aside.
fn runs(agent: &HerdrAgent, id: &str) -> bool {
    agent
        .session_id
        .as_deref()
        .is_some_and(|session| session.to_lowercase() == id.to_lowercase())
}

/// The sessions `agents` run, in lowercase.
fn claimed_sessions(agents: &[HerdrAgent]) -> IndexSet<String> {
    agents
        .iter()
        .filter_map(|agent| agent.session_id.as_deref().map(str::to_lowercase))
        .collect()
}

/// `error` with the last lines of the screen the agent failed on, which say
/// why (a config error, a missing login); only a Herdr error takes them.
fn with_failure_lines(error: AgentError, screen: &str) -> AgentError {
    let said = AgentScreenText::failure_lines(screen, 3);
    match error.as_herdr() {
        Some(herdr) if !said.is_empty() => {
            AgentError::herdr(herdr.code.clone(), format!("{}\n\n{said}", herdr.message))
        }
        _ => error,
    }
}

/// `Thread.sleep`.
fn sleep(millis: u64) {
    std::thread::sleep(Duration::from_millis(millis));
}
