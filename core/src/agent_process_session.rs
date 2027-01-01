use crate::prelude::*;

/// Which session a running agent writes, read off its process: the record
/// Claude Code keeps of its running processes
/// (`~/.claude/sessions/<pid>.json`), Grok Build's
/// (`~/.grok/active_sessions.json`), or the conversation the Antigravity CLI
/// holds open (`presence/<id>.lock`).
///
/// It only reads. It stands in for the agent's Herdr integration hook, which a
/// pane started without it lacks, and serves herdr-core, which has no hooks at
/// all. Codex keeps no such record; its log is found by its folder and time.
pub struct AgentProcessSession;

impl AgentProcessSession {
    /// The agents whose process says which session it runs.
    pub fn reads(kind: AgentKind) -> bool {
        kind != AgentKind::Codex
    }

    /// The agents whose own `/new` Herdr does not follow: Herdr goes on
    /// naming the session it first saw for the process, so the process is
    /// asked again now and then. Grok Build keeps the old session open beside
    /// the new one; the Antigravity CLI's `/new` (its `/clear`) holds a new
    /// conversation open in place of the old.
    pub fn moves_on(kind: AgentKind) -> bool {
        kind == AgentKind::Grok || kind == AgentKind::Agy
    }

    /// The agents whose process is asked again now and then while Herdr
    /// names a session: the ones that `moves_on`, and Claude Code, whose
    /// record names the session it runs at once, through `/clear` and
    /// `/resume` alike (2.1.337). Without Herdr's hook nothing else tells of
    /// a `/resume` typed at the desk. A record that is not whole JSON is
    /// never read (see `record_session`); the logs stand in for it
    /// (`AgentRemote::follow_clears`).
    pub fn asks_again(kind: AgentKind) -> bool {
        kind == AgentKind::Claude || AgentProcessSession::moves_on(kind)
    }

    /// Whether a message starts a new session in the same process, as the
    /// agent reads it: the first word is its `/new` (Grok Build 1.0.92), or
    /// `/new` or `/clear` (the Antigravity CLI 1.5.22, one an alias of the
    /// other).
    pub fn starts_new(text: &str, kind: AgentKind) -> bool {
        let commands: &[&str] = match kind {
            AgentKind::Grok => &["/new"],
            AgentKind::Agy => &["/new", "/clear"],
            AgentKind::Claude | AgentKind::Codex => return false,
        };
        // ASCII whitespace only.
        let first = text
            .trim()
            .split([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r'])
            .next()
            .unwrap_or("");
        !first.is_empty() && commands.contains(&first)
    }

    /// `xf_sid <kind> <pid>`: the session id the process runs, or nothing.
    /// Grok Build lists every session a process has open and when it opened
    /// each; one gone back to with `/resume` keeps the time it had, so the
    /// last message typed in each (`prompt_history.jsonl`) counts as well: the
    /// one opened or typed in last is the one it runs. For the
    /// Antigravity CLI the open files are read: `/proc` on Linux, `lsof` on a
    /// Mac. No globs: zsh, a common login shell, stops at one that matches
    /// nothing; and `${p}`, as zsh reads `$p[…]` as a subscript.
    ///
    /// `xf_rec <pid>`: Claude Code's record of the process, whole, on one
    /// line. It is read here rather than searched, so that a record that is
    /// not whole JSON can be told (see `record_session`).
    pub const LOOKUP: &str = concat!(
        r"xf_sid() { k=$1; p=$2; i=; case $k in",
        " ",
        r#"grok) f="$HOME/.grok/active_sessions.json"; [ -f "$f" ] && i=$(tr -d '\n\r' < "$f" | tr '}' '\n' | grep "\"pid\": *${p}[^0-9]" | while IFS= read -r l; do s=$(printf '%s\n' "$l" | grep -o '"session_id": *"[0-9a-fA-F-]*"' | grep -o '[0-9a-fA-F-]\{36\}'); t=$(printf '%s\n' "$l" | grep -o '"opened_at": *"[^"]*"' | cut -d'"' -f4); [ -n "$s" ] || continue; printf '%s %s\n' "$t" "$s"; find "$HOME/.grok/sessions" -name prompt_history.jsonl -exec grep -h -F "\"session_id\":\"$s\"" {} + 2>/dev/null | grep -o '^{"timestamp":"[^"]*"' | cut -d'"' -f4 | sort | tail -n 1 | while IFS= read -r t; do printf '%s %s\n' "$t" "$s"; done; done | sort | tail -n 1 | grep -o '[0-9a-fA-F-]\{36\}$') ;;"#,
        " ",
        r#"agy) if [ -d "/proc/$p/fd" ]; then o=$(ls -l "/proc/$p/fd" 2>/dev/null); else o=$(lsof -p "$p" -Fn 2>/dev/null); fi; i=$(printf '%s\n' "$o" | grep -o 'antigravity-cli/presence/[0-9a-fA-F-]*\.lock' | head -n 1 | grep -o '[0-9a-fA-F-]\{36\}') ;;"#,
        " ",
        r#"esac; [ -n "$i" ] && printf '%s\n' "$i"; };"#,
        " ",
        r#"xf_rec() { f="$HOME/.claude/sessions/$1.json"; [ -f "$f" ] && tr -d '\n\r' < "$f" | head -c 65536; }"#
    );

    pub const MARKER: &str = "xf-ps ";
    pub const RECORD_MARKER: &str = "xf-rec ";
    pub const HAS_MARKER: &str = "xf-has";
    pub const DONE_MARKER: &str = "xf-done";

    /// For Herdr's panes, in one round trip: each pane's foreground processes
    /// (`herdr pane process-info`), and the session the first of them that
    /// has one runs. Prints `xf-ps <agent id> <session id>`, and for a Claude
    /// Code each record its processes have, `xf-rec <agent id> <record>`.
    pub fn herdr_command(agents: &[HerdrAgent]) -> String {
        let mut lines = vec![
            "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }".to_string(),
            AgentProcessSession::LOOKUP.to_string(),
        ];
        for agent in agents {
            let Some(kind) = agent.kind() else {
                continue;
            };
            if !AgentProcessSession::reads(kind) {
                continue;
            }
            let pids = Self::pids_of_pane(agent) + " | ";
            lines.push(if kind == AgentKind::Claude {
                pids + r#"while IFS= read -r p; do r=$(xf_rec "$p"); "#
                    + &format!(
                        r#"[ -n "$r" ] && printf '%s %s\n' {} "$r"; done"#,
                        AgentShell::quote(&format!(
                            "{}{}",
                            AgentProcessSession::RECORD_MARKER,
                            agent.id()
                        ))
                    )
            } else {
                pids + &format!(
                    r#"while IFS= read -r p; do i=$(xf_sid {} "$p"); "#,
                    kind.raw_value()
                ) + &format!(
                    r#"[ -n "$i" ] && {{ echo {} "$i"; break; }}; done"#,
                    AgentShell::quote(&format!("{}{}", AgentProcessSession::MARKER, agent.id()))
                )
            });
        }
        lines.push(format!("echo {}", AgentProcessSession::DONE_MARKER));
        AgentShell::login(&lines)
    }

    /// `xf_has <kind> <pid> <session id>`: whether the process has that
    /// session open. Grok Build lists the sessions each process has open;
    /// Codex and the Antigravity CLI hold a lock named after the one they
    /// write (`thread-writer-locks/<id>.lock`, `presence/<id>.lock`), and a
    /// Codex without such locks its log.
    const HAS: &str = concat!(
        r"xf_has() { k=$1; p=$2; i=$3; case $k in",
        " ",
        r#"grok) f="$HOME/.grok/active_sessions.json"; [ -f "$f" ] && tr -d '\n\r' < "$f" | tr '}' '\n' | grep "\"pid\": *${p}[^0-9]" | grep -q -i -F "$i" ;;"#,
        " ",
        r#"*) if [ -d "/proc/$p/fd" ]; then o=$(ls -l "/proc/$p/fd" 2>/dev/null); else o=$(lsof -p "$p" -Fn 2>/dev/null); fi; printf '%s\n' "$o" | grep -q -i -E "(thread-writer-locks|presence)/${i}\.lock|/rollout-[^/]*${i}[^/]*\.jsonl" ;;"#,
        " ",
        "esac; }"
    );

    /// Whether one of `agent`'s processes has session `id` open: prints
    /// `xf-has` if so, then `xf-done`. Not for a Claude Code, whose record
    /// names the one it runs. A process known by its id may be the launcher
    /// npm installs, whose child is the agent.
    pub fn has_command(agent: &HerdrAgent, id: &str) -> Option<String> {
        let kind = agent.kind().filter(|kind| *kind != AgentKind::Claude)?;
        if !is_session_id(id) {
            return None;
        }
        let pids = if agent.known_by_process() {
            let pid = agent.process_id.filter(|pid| *pid > 0)?;
            format!(
                "{{ echo {pid}; ps -A -o pid=,ppid= 2>/dev/null | awk '$2 == {pid} {{ print $1 }}'; }}"
            )
        } else {
            Self::pids_of_pane(agent)
        };
        Some(AgentShell::login(&[
            Self::HAS.to_string(),
            format!(
                r#"{pids} | while IFS= read -r p; do xf_has {} "$p" {id} && {{ echo {}; break; }}; done"#,
                kind.raw_value(),
                Self::HAS_MARKER
            ),
            format!("echo {}", Self::DONE_MARKER),
        ]))
    }

    /// Prints the ids of the foreground processes of `agent`'s Herdr pane.
    fn pids_of_pane(agent: &HerdrAgent) -> String {
        let cli = HerdrCLI::new(
            agent
                .session
                .as_deref()
                .unwrap_or(HerdrCLI::HERDR_DEFAULT_SESSION),
        );
        let mut words = cli.program();
        words
            .extend(["pane", "process-info", "--pane", agent.pane_id.as_str()].map(str::to_string));
        let info = words
            .iter()
            .map(|word| AgentShell::quote(word))
            .collect::<Vec<_>>()
            .join(" ");
        info + r#" </dev/null 2>/dev/null | grep -o '"pid": *[0-9]*' | grep -o '[0-9]*$'"#
    }

    /// For processes whose ids are known: `xf-ps <id> <session id>` each, or
    /// for a Claude Code `xf-rec <id> <record>`.
    pub fn pid_command(processes: &[AgentProcessSessionProcess]) -> String {
        let mut lines = vec![AgentProcessSession::LOOKUP.to_string()];
        for process in processes {
            if !AgentProcessSession::reads(process.kind) || process.pid <= 0 {
                continue;
            }
            lines.push(if process.kind == AgentKind::Claude {
                format!(
                    r#"r=$(xf_rec {}); [ -n "$r" ] && printf '%s %s\n' {} "$r""#,
                    process.pid,
                    AgentShell::quote(&format!(
                        "{}{}",
                        AgentProcessSession::RECORD_MARKER,
                        process.id
                    ))
                )
            } else {
                format!(
                    r#"i=$(xf_sid {} {}); [ -n "$i" ] && echo {} "$i""#,
                    process.kind.raw_value(),
                    process.pid,
                    AgentShell::quote(&format!("{}{}", AgentProcessSession::MARKER, process.id))
                )
            });
        }
        lines.push(format!("echo {}", AgentProcessSession::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// The session a Claude Code record names, when the record is whole JSON
    /// from an interactive Claude Code; `None` for anything else. Claude Code
    /// merges each change into the record it reads back, so one short write
    /// over a longer record leaves bytes after the JSON, and from then on the
    /// record keeps naming the session it named then (2.1.337).
    pub fn record_session(record: &str) -> Option<String> {
        let whole = Json::parse_whole(record).ok()?;
        let session = whole.get("sessionId")?.as_str()?.to_lowercase();
        if !is_session_id(&session) {
            return None;
        }
        // A Claude Code another one runs for a task keeps a record too.
        if let Some(kind) = whole.get("kind").and_then(Json::as_str)
            && kind != "interactive"
        {
            return None;
        }
        Some(session)
    }

    /// Session ids by agent (or terminal) id, lower-cased. Of a pane's
    /// records, the first one `record_session` reads.
    pub fn parse(output: &str) -> IndexMap<String, String> {
        let mut found = IndexMap::new();
        for raw in AgentText::lines(output, true) {
            let line = AgentText::trim_spaces(raw);
            if let Some(rest) = line.strip_prefix(AgentProcessSession::RECORD_MARKER) {
                let Some(brace) = rest.find(" {") else {
                    continue;
                };
                let id = AgentText::trim_spaces(&rest[..brace]);
                if id.is_empty() || found.contains_key(id) {
                    continue;
                }
                if let Some(session) = AgentProcessSession::record_session(&rest[brace + 1..]) {
                    found.insert(id.to_string(), session);
                }
                continue;
            }
            if !line.starts_with(AgentProcessSession::MARKER) {
                continue;
            }
            let Some(space) = line.rfind(' ') else {
                continue;
            };
            if space < AgentProcessSession::MARKER.len() {
                continue;
            }
            let id = AgentText::trim_spaces(&line[AgentProcessSession::MARKER.len()..space]);
            let session = line[space + 1..].to_lowercase();
            if id.is_empty() || !is_session_id(&session) {
                continue;
            }
            found.insert(id.to_string(), session);
        }
        found
    }
}

/// Thirty-six hex digits and dashes, as a session id is written.
pub(crate) fn is_session_id(text: &str) -> bool {
    text.len() == 36 && text.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The map behind a `Mutex`, also after a thread panicked while holding it:
/// the maps stay consistent between calls.
fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A process whose id is known: herdr-core reports each terminal's foreground
/// process.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentProcessSessionProcess {
    pub id: String,
    pub kind: AgentKind,
    pub pid: i32,
}

/// When each agent without a session was last looked up, so a list that
/// polls Herdr reads the processes now and then, not on every poll.
pub struct ProcessSessionClock {
    /// When each `connection|agent` was last asked, in ms; every method
    /// locks it.
    asked: Mutex<HashMap<String, i64>>,
    /// What `connection|agent`'s process named as the agent went back to
    /// another session it has open (see `pass`).
    passed: Mutex<HashMap<String, ProcessSessionPass>>,
}

struct ProcessSessionPass {
    agent: HerdrAgent,
    said: String,
    went: String,
    /// The last list left the agent out.
    missed: bool,
}

impl ProcessSessionClock {
    /// A process that named no session yet (an Antigravity CLI before its
    /// first message) is asked again after this long.
    pub const RETRY_AFTER_MILLIS: i64 = 20_000;

    pub fn new() -> Self {
        ProcessSessionClock {
            asked: Mutex::new(HashMap::new()),
            passed: Mutex::new(HashMap::new()),
        }
    }

    /// `agent` went back to session `went` with `/resume` while its process
    /// goes on naming `said`: Grok Build notes when it opened each session,
    /// and one it has open already keeps the time it had until something is
    /// typed there. None when the process names the one it went to.
    pub fn pass(&self, connection: &str, agent: &HerdrAgent, said: Option<&str>, went: &str) {
        let key = format!("{connection}|{}", agent.id());
        let mut passed = locked(&self.passed);
        match said {
            Some(said) => passed.insert(
                key,
                ProcessSessionPass {
                    agent: agent.clone(),
                    said: said.to_lowercase(),
                    went: went.to_lowercase(),
                    missed: false,
                },
            ),
            None => passed.remove(&key),
        };
    }

    /// The session `agent` went back to, when `said`, what its process
    /// names, is the one it left for it (see `pass`). A process that names
    /// any other has moved on, and is taken at its word from then on.
    pub fn passed(&self, connection: &str, agent: &str, said: &str) -> Option<String> {
        let mut passed = locked(&self.passed);
        let key = format!("{connection}|{agent}");
        let pass = passed.get(&key)?;
        if pass.said.eq_ignore_ascii_case(said) {
            return Some(pass.went.clone());
        }
        passed.remove(&key);
        None
    }

    /// Drops the agents of `connection` that are gone, and gives the ones
    /// that only the last list left out, as Herdr's does now and then: what
    /// is known of those is kept for one more list.
    pub fn forget(&self, connection: &str, except: &[HerdrAgent]) -> Vec<HerdrAgent> {
        let listed: HashSet<String> = except
            .iter()
            .map(|agent| format!("{connection}|{}", agent.id()))
            .collect();
        let prefix = format!("{connection}|");
        let mut held = Vec::new();
        locked(&self.passed).retain(|key, pass| {
            if !key.starts_with(&prefix) {
                return true;
            }
            let missed = std::mem::replace(&mut pass.missed, !listed.contains(key));
            if pass.missed && !missed {
                held.push(pass.agent.clone());
            }
            !(pass.missed && missed)
        });
        held
    }

    /// The clock every list shares (one per process).
    pub fn shared() -> &'static ProcessSessionClock {
        static SHARED: LazyLock<ProcessSessionClock> = LazyLock::new(ProcessSessionClock::new);
        &SHARED
    }

    /// Whether `agent` on `connection` is due a look at `now_millis`; marks
    /// it asked.
    pub fn claim(&self, connection: &str, agent: &str, now_millis: i64) -> bool {
        let mut asked = locked(&self.asked);
        let key = format!("{connection}|{agent}");
        if let Some(last) = asked.get(&key)
            && now_millis - last < ProcessSessionClock::RETRY_AFTER_MILLIS
        {
            return false;
        }
        asked.insert(key, now_millis);
        true
    }
}

impl Default for ProcessSessionClock {
    fn default() -> Self {
        Self::new()
    }
}

/// The session each herdr-core terminal's agent runs, once found: core keeps
/// none (Herdr keeps what it is told). By location and terminal, for the
/// process it was found in; a new process in the terminal starts over.
pub struct CoreSessionMemory {
    /// By `connection|agent id`; every method locks it.
    known: Mutex<HashMap<String, CoreSessionMemoryEntry>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CoreSessionMemoryEntry {
    pid: Option<i32>,
    session: String,
}

impl CoreSessionMemory {
    pub fn new() -> Self {
        CoreSessionMemory {
            known: Mutex::new(HashMap::new()),
        }
    }

    /// The memory every client shares (one per process).
    pub fn shared() -> &'static CoreSessionMemory {
        static SHARED: LazyLock<CoreSessionMemory> = LazyLock::new(CoreSessionMemory::new);
        &SHARED
    }

    fn key(connection: &str, agent: &HerdrAgent) -> String {
        format!("{connection}|{}", agent.id())
    }

    pub fn session(&self, connection: &str, agent: &HerdrAgent) -> Option<String> {
        let mut known = locked(&self.known);
        let stored = CoreSessionMemory::key(connection, agent);
        let entry = known.get(&stored)?.clone();
        // Found before core named the process (a moment after start): this one.
        if entry.pid.is_none() && agent.process_id.is_some() {
            known.insert(
                stored,
                CoreSessionMemoryEntry {
                    pid: agent.process_id,
                    session: entry.session.clone(),
                },
            );
        }
        if let (Some(pid), Some(process_id)) = (entry.pid, agent.process_id)
            && pid != process_id
        {
            return None;
        }
        Some(entry.session)
    }

    pub fn remember(&self, connection: &str, agent: &HerdrAgent, session: &str) {
        locked(&self.known).insert(
            CoreSessionMemory::key(connection, agent),
            CoreSessionMemoryEntry {
                pid: agent.process_id,
                session: session.to_string(),
            },
        );
    }

    /// The terminal's agent left the session it was known to run, for one
    /// nothing names.
    pub fn drop(&self, connection: &str, agent: &HerdrAgent) {
        locked(&self.known).remove(&CoreSessionMemory::key(connection, agent));
    }

    /// Drops the terminals of `connection` that are gone.
    pub fn forget(&self, connection: &str, except: &[HerdrAgent]) {
        let keep: HashSet<String> = except
            .iter()
            .map(|agent| CoreSessionMemory::key(connection, agent))
            .collect();
        let prefix = format!("{connection}|");
        locked(&self.known).retain(|key, _| !key.starts_with(&prefix) || keep.contains(key));
    }
}

impl Default for CoreSessionMemory {
    fn default() -> Self {
        Self::new()
    }
}

/// The session a Herdr pane's agent moved on to with its own `/new` (or a
/// Claude Code's `/resume`) while Herdr goes on naming the one before (Grok
/// Build takes no report of it; a Claude Code's stays here until Herdr takes
/// the report), or that it left the one Herdr names for one nothing names. By
/// location and pane, for as long as Herdr names the same session as when the
/// move was found; once Herdr names another (it took the report, or the pane
/// runs a new process), Herdr is right again.
pub struct PaneSessionMemory {
    /// By `connection|agent id`; every method locks it.
    known: Mutex<HashMap<String, PaneSessionMemoryEntry>>,
}

/// `named`: what Herdr named when the move was found; None until the next
/// list says. `session` None: the pane left the session Herdr names, and
/// nothing says which one it runs now.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PaneSessionMemoryEntry {
    named: Option<String>,
    session: Option<String>,
}

/// What a pane runs, as far as found here.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PaneSessionMemoryLook {
    /// What Herdr names.
    Herdr,
    Session {
        id: String,
    },
    /// Not what Herdr names, and nothing says what.
    Unknown,
}

impl PaneSessionMemory {
    pub fn new() -> Self {
        PaneSessionMemory {
            known: Mutex::new(HashMap::new()),
        }
    }

    /// The memory every client shares (one per process).
    pub fn shared() -> &'static PaneSessionMemory {
        static SHARED: LazyLock<PaneSessionMemory> = LazyLock::new(PaneSessionMemory::new);
        &SHARED
    }

    fn key(connection: &str, agent: &HerdrAgent) -> String {
        format!("{connection}|{}", agent.id())
    }

    /// What `agent` runs now, Herdr's list as it came.
    pub fn look(&self, connection: &str, agent: &HerdrAgent) -> PaneSessionMemoryLook {
        let mut known = locked(&self.known);
        let stored = PaneSessionMemory::key(connection, agent);
        let Some(entry) = known.get(&stored).cloned() else {
            return PaneSessionMemoryLook::Herdr;
        };
        let named = agent.session_id.as_ref().map(|id| id.to_lowercase());
        let Some(basis) = entry.named else {
            known.insert(
                stored,
                PaneSessionMemoryEntry {
                    named: named.clone(),
                    session: entry.session.clone(),
                },
            );
            return match entry.session {
                Some(session) if Some(&session) != named.as_ref() => {
                    PaneSessionMemoryLook::Session { id: session }
                }
                _ => PaneSessionMemoryLook::Herdr,
            };
        };
        if Some(&basis) != named.as_ref() || entry.session == named {
            known.remove(&stored);
            return PaneSessionMemoryLook::Herdr;
        }
        match entry.session {
            Some(id) => PaneSessionMemoryLook::Session { id },
            None => PaneSessionMemoryLook::Unknown,
        }
    }

    /// The session `agent` runs now, Herdr's list as it came; `None` when
    /// Herdr is right, or when nothing says.
    pub fn session(&self, connection: &str, agent: &HerdrAgent) -> Option<String> {
        match self.look(connection, agent) {
            PaneSessionMemoryLook::Session { id } => Some(id),
            _ => None,
        }
    }

    pub fn remember(
        &self,
        connection: &str,
        agent: &HerdrAgent,
        named: Option<&str>,
        session: &str,
    ) {
        locked(&self.known).insert(
            PaneSessionMemory::key(connection, agent),
            PaneSessionMemoryEntry {
                named: named.map(str::to_lowercase),
                session: Some(session.to_lowercase()),
            },
        );
    }

    /// The pane left `named`, the session Herdr names for it, for one
    /// nothing names: until Herdr names another, it runs no known session.
    pub fn remember_unknown(&self, connection: &str, agent: &HerdrAgent, named: &str) {
        locked(&self.known).insert(
            PaneSessionMemory::key(connection, agent),
            PaneSessionMemoryEntry {
                named: Some(named.to_lowercase()),
                session: None,
            },
        );
    }

    /// For a pane that runs no known session
    /// (`PaneSessionMemoryLook::Unknown`), the session Herdr names for it:
    /// its logs are read from there.
    pub fn unknown_basis(&self, connection: &str, agent_id: &str) -> Option<String> {
        let known = locked(&self.known);
        let entry = known.get(&format!("{connection}|{agent_id}"))?;
        if entry.session.is_none() {
            entry.named.clone()
        } else {
            None
        }
    }

    pub fn drop(&self, connection: &str, agent: &HerdrAgent) {
        locked(&self.known).remove(&PaneSessionMemory::key(connection, agent));
    }

    /// Drops the panes of `connection` that are gone.
    pub fn forget(&self, connection: &str, except: &[HerdrAgent]) {
        let keep: HashSet<String> = except
            .iter()
            .map(|agent| PaneSessionMemory::key(connection, agent))
            .collect();
        let prefix = format!("{connection}|");
        locked(&self.known).retain(|key, _| !key.starts_with(&prefix) || keep.contains(key));
    }
}

impl Default for PaneSessionMemory {
    fn default() -> Self {
        Self::new()
    }
}
