//! The configured hosts: each one's SSH connection, the agent core on it,
//! and what was read there.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use indexmap::{IndexMap, IndexSet};
use muxview_core::{
    AgentAwaiting, AgentError, AgentHome, AgentHostMemory, AgentKind, AgentLiveMatch,
    AgentLiveState, AgentProject, AgentRemote, AgentRestingScreen, AgentSession, AgentSessionScan,
    HerdrAgent, HerdrIntegrationState, LoginEnvHost, Result, time,
};

use crate::config::HostConfig;
use crate::host_keys::HostKeys;
use crate::known_hosts::KnownHostsFile;
use crate::ssh::{SshHost, SshLogin};

/// How a page names a terminal started here before its session is known.
pub const AGENT_PREFIX: &str = "agent:";

/// The agent id in `agent:<id>`; None for a session id.
pub fn terminal_id(id: &str) -> Option<&str> {
    id.strip_prefix(AGENT_PREFIX)
        .filter(|rest| !rest.is_empty())
}

/// The sessions a list comes with titles for; a page asks for the rest as
/// their rows scroll into view. A screen shows about this many, and each
/// title read is time the whole list waits for.
const FIRST_PAGE: usize = 20;

/// Titles are read by this many commands at once, each with at least
/// `DETAIL_LOGS` logs: a title costs the host a handful of processes (some
/// 35 ms a log on a Mac, whose `tail -c` copies a byte at a time), and one
/// command took forty logs one after another.
const DETAIL_READS: usize = 4;
const DETAIL_LOGS: usize = 5;

/// How long what resting agents' screens said holds for a session list.
const RESTING_LOOK_MS: i64 = 5_000;

/// The running agents a session list shows: `by_session` by the session
/// each runs, `others` (with the id the page opens them by) those whose log
/// is not listed, and `resting` what the screens of those that ended their
/// turn say, by agent id.
#[derive(Debug, Clone, Default)]
pub struct ListLive {
    pub by_session: IndexMap<String, HerdrAgent>,
    pub others: Vec<(String, HerdrAgent)>,
    pub resting: IndexMap<String, AgentRestingScreen>,
}

/// What resting agents' screens said, by agent id, and when it was read.
type RestingLook = (i64, IndexMap<String, AgentRestingScreen>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One configured host: its SSH connection, the agent core on it, and what
/// was read there.
pub struct Host {
    pub config: HostConfig,
    pub ssh: Arc<SshHost>,
    /// The core on `ssh`: its commands for the login shell run with the
    /// login shell's environment, read once (`LoginEnvHost`), not in a login
    /// shell of their own every time a page looks.
    pub remote: AgentRemote,
    /// The agents' folders and when they were read; the lock also keeps
    /// two reads from running at once.
    homes: Mutex<(Option<Vec<AgentHome>>, i64)>,
    listed: Mutex<HashMap<AgentKind, Vec<AgentSession>>>,
    /// What the screens of agents that ended their turn last said, by agent
    /// id, and when they were read.
    resting: Mutex<HashMap<AgentKind, RestingLook>>,
    /// What the pages' conversations on this host remember between looks:
    /// the terminals opened for sessions, the ones waiting for a new log,
    /// when each was started, Herdr's hook, the idle tabs closed.
    pub memory: Arc<AgentHostMemory>,
}

impl Host {
    pub fn new(config: &HostConfig, known_hosts: &Arc<KnownHostsFile>) -> Host {
        let login = match &config.private_key {
            Some(path) => SshLogin::KeyFile {
                user: config.user.clone(),
                path: path.clone(),
                passphrase: config.passphrase.clone(),
            },
            None => SshLogin::Password {
                user: config.user.clone(),
                password: config.password.clone().unwrap_or_default(),
            },
        };
        let host_keys = match &config.host_key {
            Some(fingerprint) => HostKeys::Pinned(fingerprint.clone()),
            None => HostKeys::Known(known_hosts.clone()),
        };
        let ssh = Arc::new(SshHost::new(
            &config.id,
            &config.name,
            &config.address,
            config.port,
            login,
            host_keys,
            config.herdr,
        ));
        let remote = AgentRemote::new(Arc::new(LoginEnvHost::new(ssh.clone())));
        Host {
            config: config.clone(),
            memory: Arc::new(AgentHostMemory::new(remote.clone())),
            remote,
            ssh,
            homes: Mutex::new((None, 0)),
            listed: Mutex::new(HashMap::new()),
            resting: Mutex::new(HashMap::new()),
        }
    }

    pub fn note_started(&self, agent_id: &str) {
        self.memory.note_started(agent_id);
    }

    /// A page started `agent_id` within the last minute.
    pub fn started_recently(&self, agent_id: &str) -> bool {
        self.memory.started_recently(agent_id)
    }

    /// Whether Herdr's hook for `kind` is installed and current, asked again
    /// after a while; None if Herdr didn't say. Blocking.
    pub fn integration(&self, kind: AgentKind) -> Option<HerdrIntegrationState> {
        self.memory.integration(kind)
    }

    /// Runs `herdr integration install` for `kind`: only once the person has
    /// read what it changes and said yes. Blocking.
    pub fn install_integration(&self, kind: AgentKind) -> Result<()> {
        self.memory.install_integration(kind)
    }

    /// Closes the idle tabs that pages and XFiles opened and notes the
    /// sessions they ran. Blocking.
    pub fn close_idle_tabs(
        &self,
        home: &AgentHome,
        keep: &IndexSet<String>,
        force: bool,
    ) -> Result<Vec<String>> {
        let closed = self
            .remote
            .close_idle_tabs(home, keep, force, time::now_millis())?;
        self.memory.note_closed_idle(home.kind, &closed);
        Ok(closed)
    }

    pub fn closed_idle(&self, kind: AgentKind, session: &str) -> bool {
        self.memory.closed_idle(kind, session)
    }

    pub fn forget_closed_idle(&self, kind: AgentKind, session: &str) {
        self.memory.forget_closed_idle(kind, session);
    }

    /// The running agents of `kind` a session list shows, as the apps match
    /// them: by the session each runs (from Herdr's word, a session opened
    /// here, the log's path, or the folder and title), the rest on their
    /// own; with what the screens of those that ended their turn say.
    pub fn list_live(
        &self,
        kind: AgentKind,
        sessions: &[AgentSession],
        agents: &[HerdrAgent],
    ) -> ListLive {
        let mut by_session = self.by_session(kind, agents);
        let claimed: HashSet<String> = by_session.values().map(HerdrAgent::id).collect();
        let free: Vec<HerdrAgent> = agents
            .iter()
            .filter(|agent| agent.kind() == Some(kind) && !claimed.contains(&agent.id()))
            .cloned()
            .collect();
        let matched = AgentLiveMatch::r#match(sessions, &free, kind);
        for (id, agent) in &matched.by_session {
            by_session
                .entry(id.clone())
                .or_insert_with(|| agent.clone());
        }
        let listed: HashSet<String> = sessions
            .iter()
            .map(|session| session.id.to_lowercase())
            .collect();
        // Running, but its log is not listed (a session started a moment
        // ago), or no log is known for it.
        let mut others: Vec<(String, HerdrAgent)> = by_session
            .iter()
            .filter(|(id, _)| !listed.contains(*id))
            .map(|(id, agent)| (id.clone(), agent.clone()))
            .collect();
        others.extend(
            matched
                .unmatched
                .iter()
                .map(|agent| (format!("{AGENT_PREFIX}{}", agent.id()), agent.clone())),
        );
        let mut looked: Vec<HerdrAgent> = by_session.values().cloned().collect();
        looked.extend(matched.unmatched.iter().cloned());
        let resting = self.resting_screens(kind, &looked);
        ListLive {
            by_session,
            others,
            resting,
        }
    }

    /// Herdr calls an agent that ended its turn finished, even while it runs
    /// work in the background, and a Codex waiting at one of its pickers
    /// idle; their screens say. They are read at most every
    /// `RESTING_LOOK_MS`, every other look of a list that looks every 3
    /// seconds, as the apps read them.
    fn resting_screens(
        &self,
        kind: AgentKind,
        agents: &[HerdrAgent],
    ) -> IndexMap<String, AgentRestingScreen> {
        let now = time::now_millis();
        let last = lock(&self.resting).get(&kind).cloned();
        if let Some((at, read)) = &last
            && now - at < RESTING_LOOK_MS
        {
            return read.clone();
        }
        let mut seen = HashSet::new();
        let at_rest: Vec<HerdrAgent> = agents
            .iter()
            .filter(|agent| agent.status.accepts_prompt() && seen.insert(agent.id()))
            .cloned()
            .collect();
        let read = if at_rest.is_empty() {
            IndexMap::new()
        } else {
            match self.remote.resting_screens(&at_rest) {
                Ok(read) => read,
                Err(_) => return last.map(|(_, read)| read).unwrap_or_default(),
            }
        };
        lock(&self.resting).insert(kind, (now, read.clone()));
        read
    }

    /// The agents' folders on the host, looked up again after a minute.
    /// Blocking.
    pub fn homes(&self, fresh: bool) -> Result<Vec<AgentHome>> {
        let mut homes = lock(&self.homes);
        let now = time::now_millis();
        if let (Some(known), at) = &*homes
            && !fresh
            && now - at < 60_000
        {
            return Ok(known.clone());
        }
        let probed = self.remote.probe()?;
        *homes = (Some(probed.clone()), now);
        Ok(probed)
    }

    pub fn home(&self, kind: AgentKind) -> Result<Option<AgentHome>> {
        if let Some(home) = self
            .homes(false)?
            .into_iter()
            .find(|home| home.kind == kind)
        {
            return Ok(Some(home));
        }
        Ok(self.homes(true)?.into_iter().find(|home| home.kind == kind))
    }

    /// Every session, newest first; titles for the first ones, the rest
    /// through `details`. A log that has not changed since it was read keeps
    /// what was found in it, so listing again reads only the logs written
    /// since. Blocking.
    pub fn sessions(&self, home: &AgentHome) -> Result<Vec<AgentSession>> {
        // By path, as the core looks them up. By session id nothing was ever
        // found, and every list read its first forty logs again.
        let known: IndexMap<String, AgentSession> = lock(&self.listed)
            .get(&home.kind)
            .map(|listed| {
                listed
                    .iter()
                    .map(|session| (session.path.clone(), session.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let listed = self.remote.sessions(home, &known, 0)?;
        let first: Vec<AgentSession> = listed.iter().take(FIRST_PAGE).cloned().collect();
        let sessions = self.with_details(listed, &first)?;
        lock(&self.listed).insert(home.kind, sessions.clone());
        Ok(sessions)
    }

    /// `sessions`, with the titles of those of `wanted` that still need
    /// their log read. Blocking.
    fn with_details(
        &self,
        sessions: Vec<AgentSession>,
        wanted: &[AgentSession],
    ) -> Result<Vec<AgentSession>> {
        let unread: Vec<AgentSession> = wanted
            .iter()
            .filter(|session| session.needs_details())
            .cloned()
            .collect();
        if unread.is_empty() {
            return Ok(sessions);
        }
        let share = unread.len().div_ceil(DETAIL_READS).max(DETAIL_LOGS);
        let reads: Vec<Result<Vec<AgentSession>>> = std::thread::scope(|scope| {
            let running: Vec<_> = unread
                .chunks(share)
                .map(|logs| scope.spawn(move || self.remote.with_details(logs, logs)))
                .collect();
            running
                .into_iter()
                .map(|read| {
                    read.join().unwrap_or_else(|_| {
                        Err(AgentError::other("A read of the logs ended early"))
                    })
                })
                .collect()
        });
        let mut read: HashMap<String, AgentSession> = HashMap::new();
        for logs in reads {
            for session in logs? {
                read.insert(session.path.clone(), session);
            }
        }
        Ok(sessions
            .into_iter()
            .map(|session| read.remove(&session.path).unwrap_or(session))
            .collect())
    }

    /// The sessions as last listed, or listed now. Blocking.
    pub fn known(&self, home: &AgentHome) -> Result<Vec<AgentSession>> {
        let listed = lock(&self.listed).get(&home.kind).cloned();
        match listed {
            Some(listed) => Ok(listed),
            None => self.sessions(home),
        }
    }

    /// The folders the agent's sessions ran in, the newest first. As in the
    /// apps, a project's name and folder come from its newest log, read now
    /// where it was not read yet, for the newest `count` of them. Blocking.
    pub fn projects(&self, home: &AgentHome, count: usize) -> Result<Vec<AgentProject>> {
        let projects = AgentSessionScan::projects(&self.sessions(home)?);
        let unread: IndexSet<String> = projects
            .iter()
            .take(count)
            .filter_map(|project| project.sessions.first())
            .filter(|session| session.needs_details())
            .map(|session| session.id.clone())
            .collect();
        if unread.is_empty() {
            return Ok(projects);
        }
        self.details(home, &unread)?;
        Ok(AgentSessionScan::projects(&self.known(home)?))
    }

    /// The sessions named, with their titles read. Blocking.
    pub fn details(&self, home: &AgentHome, ids: &IndexSet<String>) -> Result<Vec<AgentSession>> {
        let all = self.known(home)?;
        let wanted: Vec<AgentSession> = all
            .iter()
            .filter(|session| ids.contains(&session.id))
            .cloned()
            .collect();
        let filled = self.with_details(all, &wanted)?;
        // Into the list as it is now: it may have been read again meanwhile.
        {
            let mut listed = lock(&self.listed);
            let kept = match listed.get(&home.kind) {
                Some(now) => {
                    let read: IndexMap<String, AgentSession> = filled
                        .iter()
                        .map(|session| (session.path.clone(), session.clone()))
                        .collect();
                    AgentSessionScan::carry(&read, now)
                }
                None => filled.clone(),
            };
            listed.insert(home.kind, kept);
        }
        Ok(filled
            .into_iter()
            .filter(|session| ids.contains(&session.id))
            .collect())
    }

    /// The Herdr agents running `kind`, by the session each one runs.
    /// Blocking.
    pub fn live_agents(&self, kind: AgentKind) -> IndexMap<String, HerdrAgent> {
        if !self.config.herdr {
            return IndexMap::new();
        }
        match self.remote.live_state() {
            Ok(AgentLiveState::Running { agents }) => self.by_session(kind, &agents),
            _ => IndexMap::new(),
        }
    }

    /// `agents` of `kind` by the session each one runs, as the pages'
    /// conversations match them (`AgentHostMemory::by_session`), with
    /// Claude Code's folder for the panes a `/new` at the desk moved on.
    /// Blocking.
    pub fn by_session(
        &self,
        kind: AgentKind,
        agents: &[HerdrAgent],
    ) -> IndexMap<String, HerdrAgent> {
        // Without the logs (a host that can't be reached), Herdr's word stands.
        let home = if kind == AgentKind::Claude {
            self.homes(false)
                .ok()
                .and_then(|homes| homes.into_iter().find(|home| home.kind == kind))
        } else {
            None
        };
        // Lists look often: the logs are read when the server's clock says.
        self.memory.by_session(kind, agents, home.as_ref(), false)
    }

    /// Remembers that `agent` was opened here to run `session_id`.
    pub fn opened(&self, kind: AgentKind, session_id: &str, agent: &HerdrAgent) {
        self.memory.opened(kind, session_id, agent);
    }

    /// The terminal opened for `session_id` runs another conversation now.
    pub fn forget_opened(&self, kind: AgentKind, session_id: &str) {
        self.memory.forget_opened(kind, session_id);
    }

    pub fn await_new(&self, agent_id: &str, cleared: Option<&str>, since_ms: i64) {
        self.memory.await_new(agent_id, cleared, since_ms);
    }

    pub fn awaiting(&self, agent_id: &str) -> Option<AgentAwaiting> {
        self.memory.awaiting(agent_id)
    }

    pub fn awaited(&self, agent_id: &str) {
        self.memory.awaited(agent_id);
    }

    /// The agent running `id`: a session id, or `agent:<id>` for a terminal
    /// started here whose log is not known yet. A host that can't say which
    /// agents run is an error, not a session that none of them runs: the
    /// page would advise to continue it. Blocking.
    pub fn agent(&self, kind: AgentKind, id: &str) -> Result<Option<HerdrAgent>> {
        if !self.config.herdr {
            return Ok(None);
        }
        let AgentLiveState::Running { agents } = self.remote.live_state()? else {
            return Ok(None);
        };
        Ok(match terminal_id(id) {
            Some(terminal) => agents.into_iter().find(|agent| agent.id() == terminal),
            None => self
                .by_session(kind, &agents)
                .shift_remove(&id.to_lowercase()),
        })
    }

    /// Whether a session of `home`'s agent can start here: through Herdr,
    /// with the agent on PATH, and Herdr installed (`live` as last read).
    pub fn can_start(&self, home: &AgentHome, live: Option<&AgentLiveState>) -> bool {
        self.config.herdr
            && home.binary_installed
            && live.is_some_and(|live| *live != AgentLiveState::NotInstalled)
    }

    pub fn close(&self) {
        self.ssh.close();
    }
}

/// Every configured host, in the config file's order.
pub struct Hosts {
    by_id: IndexMap<String, Arc<Host>>,
}

impl Hosts {
    pub fn new(configs: &[HostConfig], known_hosts: Arc<KnownHostsFile>) -> Hosts {
        let by_id = configs
            .iter()
            .map(|config| (config.id.clone(), Arc::new(Host::new(config, &known_hosts))))
            .collect();
        Hosts { by_id }
    }

    pub fn all(&self) -> impl Iterator<Item = &Arc<Host>> {
        self.by_id.values()
    }

    pub fn get(&self, id: &str) -> Option<&Arc<Host>> {
        self.by_id.get(id)
    }

    pub fn close(&self) {
        for host in self.by_id.values() {
            host.close();
        }
    }
}
