use crate::prelude::*;

/// Tabs XFiles opened in Herdr, closed once the agent in them has sat idle
/// past its prompt cache. Every client sends the same command bytes.
///
/// Every New Session, and every Continue of a session that is not running,
/// opens a tab; nothing else closes them. Claude Code keeps its prompt cache
/// for an hour on a subscription, and compacts a long conversation shortly
/// before the hour is up (its `idleCompaction`). Once a session has sat for
/// the hour, the process holds nothing its log does not, save what it is to
/// run later: closing the tab and resuming later re-reads what continuing in
/// the old process would.
///
/// Only an agent XFiles started (its name starts `xf-`) is closed, and only
/// when it waits at its prompt with an empty box, runs nothing in the
/// background, has no scheduled task to come (see `scheduled_command`), is not
/// the pane in front, and its log has not changed for the hour. A conversation
/// big enough for idle compaction may keep that summary
/// in memory only, and a resume would re-read the whole conversation
/// instead, so it keeps its tab longer.
///
/// Codex asks for a shorter cache (its notes give 30 minutes for current
/// models), holds no summary of its own outside its log, and `codex resume`
/// replays the whole log, so its tabs close after the same hour.
pub struct AgentIdleTabs;

impl AgentIdleTabs {
    /// Claude Code's prompt cache on a subscription.
    pub const IDLE_AFTER_SECONDS: i64 = 60 * 60;

    /// For a conversation that may hold an idle-compaction summary.
    pub const BIG_IDLE_AFTER_SECONDS: i64 = 6 * 60 * 60;

    /// The smallest conversation Claude Code compacts while idle
    /// (`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS` can go no lower; 200k by
    /// default).
    pub const COMPACTABLE_TOKENS: i32 = 100_000;

    /// How often one server is looked over.
    pub const INTERVAL_MS: i64 = 5 * 60 * 1000;

    /// How often a server's Claude Code logs are read for a `/new` typed at
    /// the desk (see `followed`), unless a screen needs it at once.
    pub const FOLLOW_INTERVAL_MS: i64 = 20 * 1000;

    pub const DONE_MARKER: &str = "xf-done";

    /// A terminal of fewer rows may have no room for those of Claude Code's
    /// agents and workflows.
    const ROWS_FOR_WORK: usize = 14;

    /// `xl <file>` prints `xf-left` where Claude Code has left the session
    /// (see `AgentIdleTabsLogFile::left`): the last line is the `cost-state`
    /// it writes as it moves on or quits.
    pub const LEFT_COMMAND: &str = r#"xl() { tail -c 65536 "$1" 2>/dev/null | tail -n 1 | grep -q '^{"type":"cost-state"' && echo xf-left; }"#;

    /// How much of a log's end is searched for its title.
    pub const TITLE_BYTES: i32 = 256 * 1024;

    /// An agent XFiles started: Herdr names it after XFiles' own scheme.
    pub fn is_own(agent: &HerdrAgent) -> bool {
        agent
            .name
            .as_deref()
            .is_some_and(|name| name.starts_with("xf-"))
    }

    /// XFiles' own agents of `kind` with a session: the ones whose logs are
    /// read.
    pub fn own(agents: &[HerdrAgent], kind: AgentKind) -> Vec<HerdrAgent> {
        agents
            .iter()
            .filter(|agent| {
                Self::is_own(agent) && agent.kind() == Some(kind) && agent.session_id.is_some()
            })
            .cloned()
            .collect()
    }

    /// XFiles' own agents of `kind` waiting at their prompt, not in front, and
    /// not in `keep` (agent or session ids): the ones worth a closer look.
    pub fn candidates(
        agents: &[HerdrAgent],
        keep: &IndexSet<String>,
        kind: AgentKind,
    ) -> Vec<HerdrAgent> {
        Self::own(agents, kind)
            .into_iter()
            .filter(|agent| {
                let Some(id) = agent.session_id.as_deref().map(str::to_lowercase) else {
                    return false;
                };
                agent.status.accepts_prompt()
                    && !agent.focused
                    && !keep.contains(&agent.id())
                    && !keep.contains(&id)
            })
            .collect()
    }

    /// The log the pane writes now. A `/new` (or `/clear`) typed at the desk
    /// without Herdr's hook leaves Herdr naming the old log, and that one
    /// stops changing while the person goes on in the new one. Claude Code
    /// writes the old log a last time as it begins the new one, so each step
    /// is a cleared log born when the one before it last changed. A log that
    /// names the session it was cleared from follows that one only. Logs
    /// other agents run (`claimed`) are not followed. A log whose birth the
    /// file system does not keep is followed when it changed later: that can
    /// keep a tab open, never close one. `sure` leaves such guesses out, for
    /// telling Herdr which session a pane runs.
    ///
    /// A Codex writes nothing to the old log as it moves on, and its new log
    /// begins with the new conversation's first message: each step is a log
    /// in the same working folder begun after the one before it last
    /// changed. Another Codex in that folder may pass for one; that, too,
    /// only keeps a tab open.
    pub fn current(
        log: &AgentIdleTabsLog,
        claimed: &IndexSet<String>,
        sure: bool,
    ) -> AgentIdleTabsLogFile {
        let mut current = &log.file;
        let mut used: HashSet<&str> = HashSet::from([current.id.as_str()]);
        loop {
            let previous = current;
            // The first of the earliest: ties keep the first.
            let next = log
                .cleared
                .iter()
                .filter(|it| {
                    !used.contains(it.id.as_str())
                        && !claimed.contains(&it.id)
                        && if log.kind == AgentKind::Codex {
                            Self::begun_after(it, previous)
                        } else {
                            Self::follows(it, previous, sure)
                        }
                })
                .min_by_key(|it| it.born.unwrap_or(it.modified));
            let Some(next) = next else {
                break;
            };
            current = next;
            used.insert(next.id.as_str());
        }
        current.clone()
    }

    fn follows(next: &AgentIdleTabsLogFile, previous: &AgentIdleTabsLogFile, sure: bool) -> bool {
        if let Some(parent) = &next.parent {
            return *parent == previous.id;
        }
        let Some(born) = next.born else {
            return !sure && next.modified >= previous.modified;
        };
        born.abs_diff(previous.modified) <= 10
    }

    fn begun_after(next: &AgentIdleTabsLogFile, previous: &AgentIdleTabsLogFile) -> bool {
        next.born
            .unwrap_or(next.modified)
            .saturating_sub(previous.modified)
            >= -10
    }

    /// Every Claude Code pane with a session, XFiles' own and the desk's: the
    /// ones whose logs are read for a `/new` typed at the desk. Without
    /// Herdr's hook nothing else tells Herdr, and a session it no longer
    /// names would look as if nothing ran it.
    pub fn followed(agents: &[HerdrAgent]) -> Vec<HerdrAgent> {
        agents
            .iter()
            .filter(|agent| agent.kind() == Some(AgentKind::Claude) && agent.session_id.is_some())
            .cloned()
            .collect()
    }

    /// Panes whose conversation moved on with a `/new` Herdr was not told
    /// about, with the session each runs now (see `current`), XFiles' own and
    /// the desk's. Claude Code only: its new log says it began with the
    /// command, and when; Codex's says neither, so a Codex is never reported
    /// as moved on a guess. Nor is a Claude Code: only a step its log or its
    /// birth time ties to the one before counts. A log Claude Code has left
    /// is no pane's (see `stranded`).
    pub fn moved(
        agents: &[HerdrAgent],
        logs: &IndexMap<String, AgentIdleTabsLog>,
        claimed: &IndexSet<String>,
    ) -> Vec<(HerdrAgent, String)> {
        Self::followed(agents)
            .into_iter()
            .filter_map(|agent| {
                let id = agent.session_id.as_deref()?.to_lowercase();
                let log = logs.get(&id)?;
                let now = Self::current(log, &Self::without(claimed, &id), true);
                if now.id == id || now.left {
                    None
                } else {
                    Some((agent, now.id))
                }
            })
            .collect()
    }

    /// Panes whose conversation, followed as `moved` follows it, ends in a
    /// log Claude Code has left (`AgentIdleTabsLogFile::left`), with that log.
    /// The pane runs another session now, one no `/clear` leads to, such as
    /// one it took up with `/resume` (see `resumed`).
    pub fn stranded(
        agents: &[HerdrAgent],
        logs: &IndexMap<String, AgentIdleTabsLog>,
        claimed: &IndexSet<String>,
    ) -> Vec<(HerdrAgent, AgentIdleTabsLogFile)> {
        Self::followed(agents)
            .into_iter()
            .filter_map(|agent| {
                let id = agent.session_id.as_deref()?.to_lowercase();
                let log = logs.get(&id)?;
                let end = Self::current(log, &Self::without(claimed, &id), true);
                end.left.then_some((agent, end))
            })
            .collect()
    }

    /// The sessions the `stranded` panes took up, by agent id. For each pane,
    /// the one log of its `candidates` (changed since it left its own, see
    /// `resume_command`) whose title is the pane's: Claude Code shows the
    /// session's title as its terminal title. No title, a title two logs
    /// share, or a log two panes would take: nothing. Logs other agents run
    /// (`claimed`) are left out.
    pub fn resumed(
        stranded: &[(HerdrAgent, AgentIdleTabsLogFile)],
        candidates: &IndexMap<String, Vec<AgentIdleTabsResumable>>,
        claimed: &IndexSet<String>,
    ) -> IndexMap<String, String> {
        let mut picks: IndexMap<String, String> = IndexMap::new();
        for (agent, end) in stranded {
            let Some(title) = agent.session_title() else {
                continue;
            };
            let matches: Vec<&AgentIdleTabsResumable> = candidates
                .get(&end.id)
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .filter(|it| {
                    it.file.id != end.id
                        && !it.file.left
                        && !claimed.contains(&it.file.id)
                        && it.title.as_deref() == Some(title.as_str())
                })
                .collect();
            if let [only] = matches.as_slice() {
                picks.insert(agent.id(), only.file.id.clone());
            }
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        for value in picks.values() {
            *counts.entry(value.clone()).or_default() += 1;
        }
        picks.retain(|_, value| counts.get(value) == Some(&1));
        picks
    }

    /// Each session's log: `xf-log <id> <birth> <mtime>`, then the newer logs
    /// in its folder a `/clear` began, `xf-sib <id> <birth> <mtime> [<session
    /// it was cleared from>]` each; after every header `xf-left` where Claude
    /// Code has left that log (`AgentIdleTabsLogFile::left`) and, unless
    /// `tokens` is off, the token counts of its last answer
    /// (`"input_tokens":2` …). Claude Code's logs carry large request lines,
    /// so only the tail is read.
    pub fn log_command(home: &AgentHome, session_ids: &[String], tokens: bool) -> String {
        if home.kind == AgentKind::Codex {
            return Self::codex_log_command(home, session_ids);
        }
        if home.kind == AgentKind::Grok || home.kind == AgentKind::Agy {
            return Self::folder_log_command(home, session_ids);
        }
        let mut lines = vec![
            Self::cd_line(home),
            if tokens {
                r#"u() { tail -c 1000000 "$1" 2>/dev/null | grep '"type":"assistant"' | grep '"usage"' | tail -n 1 | grep -o '"\(input_tokens\|cache_read_input_tokens\|cache_creation_input_tokens\)":[0-9]*' | head -n 3; }"#
            } else {
                "u() { :; }"
            }
            .to_string(),
            TIMES_COMMAND.to_string(),
            // The session a /clear began this log from, where it names one.
            r#"p() { head -n 12 "$1" | grep '"type":"derived-from"' | grep -o '"id":"[0-9a-fA-F-]*","via":"clear"' | head -n 1 | cut -d'"' -f4; }"#
                .to_string(),
            Self::LEFT_COMMAND.to_string(),
        ];
        for id in session_ids.iter().filter_map(|raw| log_id(raw)) {
            let glob = home.kind.session_dir_glob();
            lines.push(
                format!(r#"for f in {glob}{id}.jsonl; do [ -f "$f" ] || continue; echo "xf-log {id} $(t "$f")"; xl "$f"; u "$f"; "#)
                    + r#"for g in $(find "${f%/*}" -maxdepth 1 -type f -name '*.jsonl' -newer "$f" 2>/dev/null); do "#
                    + r#"head -n 12 "$g" | grep -q '<command-name>/clear</command-name>' || continue; n=${g##*/}; echo "xf-sib ${n%.jsonl} $(t "$g") $(p "$g")"; xl "$g"; u "$g"; done; "#
                    + "break; done",
            );
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// For each log a pane left (`ends`, see `stranded`): the logs in its
    /// folder changed since, which Claude Code has not left, `xf-res <log it
    /// left> <id> <birth> <mtime>` each, then the last title each gives
    /// (`"customTitle":…`, `"aiTitle":…`). Only the end of each is read:
    /// Claude Code writes the titles again as it takes a session up.
    pub fn resume_command(home: &AgentHome, ends: &[String]) -> String {
        // A JSON string, for `grep -E`.
        let string = r#""(\\.|[^"\\])*""#;
        let bytes = Self::TITLE_BYTES;
        let mut lines = vec![
            Self::cd_line(home),
            TIMES_COMMAND.to_string(),
            Self::LEFT_COMMAND.to_string(),
        ];
        for id in ends.iter().filter_map(|raw| log_id(raw)) {
            let glob = home.kind.session_dir_glob();
            lines.push(
                format!(r#"for f in {glob}{id}.jsonl; do [ -f "$f" ] || continue; "#)
                    + r#"for g in $(find "${f%/*}" -maxdepth 1 -type f -name '*.jsonl' -newer "$f" 2>/dev/null); do "#
                    + &format!(r#"[ -n "$(xl "$g")" ] && continue; n=${{g##*/}}; echo "xf-res {id} ${{n%.jsonl}} $(t "$g")"; "#)
                    + &format!(r#"tail -c {bytes} "$g" 2>/dev/null | LC_ALL=C grep -E -o '"customTitle": ?{string}' | tail -n 1; "#)
                    + &format!(r#"tail -c {bytes} "$g" 2>/dev/null | LC_ALL=C grep -E -o '"aiTitle": ?{string}' | tail -n 1; done; "#)
                    + "break; done",
            );
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// What `resume_command` printed, by the log each pane left; `None` when
    /// it did not finish.
    pub fn parse_resumable(output: &str) -> Option<IndexMap<String, Vec<AgentIdleTabsResumable>>> {
        let mut found: IndexMap<String, Vec<AgentIdleTabsResumable>> = IndexMap::new();
        let mut end: Option<String> = None;
        let mut file: Option<AgentIdleTabsLogFile> = None;
        let mut custom: Option<String> = None;
        let mut ai: Option<String> = None;
        let mut complete = false;
        let close = |found: &mut IndexMap<String, Vec<AgentIdleTabsResumable>>,
                     file: &mut Option<AgentIdleTabsLogFile>,
                     end: &Option<String>,
                     title: Option<String>| {
            let (Some(read), Some(owner)) = (file.as_ref(), end) else {
                return;
            };
            found
                .entry(owner.clone())
                .or_default()
                .push(AgentIdleTabsResumable {
                    file: read.clone(),
                    title,
                });
            *file = None;
        };
        for raw in AgentText::lines(output, true) {
            let line = raw.trim_matches([' ', '\r']);
            if line == Self::DONE_MARKER {
                close(&mut found, &mut file, &end, custom.clone().or(ai.clone()));
                complete = true;
            } else if line.starts_with("xf-res ") {
                close(&mut found, &mut file, &end, custom.clone().or(ai.clone()));
                let parts: Vec<&str> = line.split(' ').collect();
                let modified = parts.get(4).and_then(|it| it.parse::<i64>().ok());
                let Some(modified) = modified.filter(|_| parts.len() == 5) else {
                    continue;
                };
                end = Some(parts[1].to_lowercase());
                file = Some(AgentIdleTabsLogFile {
                    born: parts[3].parse::<i64>().ok().filter(|&born| born > 0),
                    ..AgentIdleTabsLogFile::new(&parts[2].to_lowercase(), modified, None)
                });
                custom = None;
                ai = None;
            } else if file.is_some() {
                match AgentSessionScan::json_value(line, "customTitle") {
                    Some(title) => custom = Some(title),
                    None => {
                        if let Some(title) = AgentSessionScan::json_value(line, "aiTitle") {
                            ai = Some(title);
                        }
                    }
                }
            }
        }
        complete.then_some(found)
    }

    /// Codex's logs (`sessions/<y>/<m>/<d>/rollout-<time>-<id>.jsonl`):
    /// `xf-log <id> <birth> <mtime>` each, then every newer log whose first
    /// line names the same working folder, `xf-sib <file name> <birth>
    /// <mtime>`. No token counts: Codex's tabs all wait the same hour.
    pub fn codex_log_command(home: &AgentHome, session_ids: &[String]) -> String {
        let mut lines = vec![Self::cd_line(home), TIMES_COMMAND.to_string()];
        for id in session_ids.iter().filter_map(|raw| log_id(raw)) {
            let glob = home.kind.session_dir_glob();
            lines.push(
                format!(r#"for f in {glob}rollout-*-{id}.jsonl; do [ -f "$f" ] || continue; echo "xf-log {id} $(t "$f")"; "#)
                    + r#"c=$(head -n 1 "$f" | LC_ALL=C grep -o '"cwd": \{0,1\}"[^"]*"' | head -n 1); [ -n "$c" ] || break; "#
                    + r#"for g in $(find sessions -type f -name 'rollout-*.jsonl' -newer "$f" 2>/dev/null); do "#
                    + r#"head -n 1 "$g" | LC_ALL=C grep -qF "$c" || continue; echo "xf-sib ${g##*/} $(t "$g")"; done; "#
                    + "break; done",
            );
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// Grok's and the Antigravity CLI's logs, each in the session's own
    /// folder: `xf-log <id> <birth> <mtime>`. No token counts and no logs a
    /// `/new` began: their tabs all wait the same hour.
    pub fn folder_log_command(home: &AgentHome, session_ids: &[String]) -> String {
        let mut lines = vec![Self::cd_line(home), TIMES_COMMAND.to_string()];
        for id in session_ids.iter().filter_map(|raw| log_id(raw)) {
            let file = home.kind.session_file_glob();
            let pattern = if home.kind == AgentKind::Grok {
                // A session of Grok Build 1 that Grok Build 2 went on with
                // has both; the newer is the one written.
                format!(
                    "{}{id}/{} sessions/*/{id}/{file}",
                    GrokStore::FOLDERS,
                    GrokStore::LISTED_FILE
                )
            } else {
                format!("brain/{id}/.system_generated/logs/{file}")
            };
            lines.push(format!(
                r#"for f in {pattern}; do [ -f "$f" ] || continue; echo "xf-log {id} $(t "$f")"; break; done"#
            ));
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// What Claude Code's logs `ids` say of tasks it is to run at a time
    /// (CronCreate): `xf-tasks <id>`, then each line of that log that tells of
    /// one made, listed, run, deleted or stopped, or of all there are. They
    /// live in the process, which shows nothing of them at its prompt, and go
    /// on in the log a `/clear` begins, whose first lines name them again. A
    /// wake-up Claude Code sets itself comes within the hour.
    pub fn scheduled_command(home: &AgentHome, ids: &[String]) -> String {
        let told = r#""type":"session_cron_carry"|"subtype":"scheduled_task_fire"|"toolUseResult":\{("id":"[0-9a-f]+"(\}|,"humanSchedule")|"jobs":\[)"#;
        let mut lines = vec![Self::cd_line(home)];
        for id in ids.iter().filter_map(|raw| log_id(raw)) {
            let glob = home.kind.session_dir_glob();
            lines.push(format!(
                r#"for f in {glob}{id}.jsonl; do [ -f "$f" ] || continue; echo "xf-tasks {id}"; LC_ALL=C grep -E '{told}' "$f"; break; done"#
            ));
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// The logs `scheduled_command` read whose Claude Code has a task to come;
    /// `None` when it did not finish.
    pub fn parse_scheduled(output: &str, now_ms: i64) -> Option<IndexSet<String>> {
        let mut logs: Vec<(String, Vec<&str>)> = Vec::new();
        let mut complete = false;
        for raw in AgentText::lines(output, true) {
            let line = raw.trim_matches([' ', '\r']);
            if line == Self::DONE_MARKER {
                complete = true;
            } else if let Some(id) = line.strip_prefix("xf-tasks ") {
                logs.push((id.to_lowercase(), Vec::new()));
            } else if let Some((_, lines)) = logs.last_mut() {
                lines.push(line);
            }
        }
        complete.then(|| {
            logs.into_iter()
                .filter(|(_, lines)| Self::runs_later(lines, now_ms))
                .map(|(id, _)| id)
                .collect()
        })
    }

    /// Whether Claude Code has a scheduled task to come, by the lines of its
    /// log.
    pub fn runs_later<S: AsRef<str>>(lines: impl IntoIterator<Item = S>, now_ms: i64) -> bool {
        const TOLD: [&str; 4] = [
            r#""type":"session_cron_carry""#,
            r#""subtype":"scheduled_task_fire""#,
            r#""toolUseResult":{"id":""#,
            r#""toolUseResult":{"jobs":["#,
        ];
        let mut tasks: IndexMap<String, ScheduledTask> = IndexMap::new();
        for line in lines {
            let line = line.as_ref();
            if TOLD.iter().any(|told| line.contains(told))
                && let Ok(told) = Json::parse(line)
            {
                ScheduledTask::note(&mut tasks, &told);
            }
        }
        tasks
            .values()
            .any(|task| task.until_ms.is_none_or(|until| now_ms < until))
    }

    /// What `log_command` printed, by session id; `None` when it did not
    /// finish.
    pub fn parse_logs(output: &str, kind: AgentKind) -> Option<IndexMap<String, AgentIdleTabsLog>> {
        let mut logs: IndexMap<String, AgentIdleTabsLog> = IndexMap::new();
        let mut owner: Option<String> = None;
        let mut reading = LogReading::default();
        let mut complete = false;
        for raw in AgentText::lines(output, true) {
            let line = raw.trim_matches([' ', '\r']);
            if line == Self::DONE_MARKER {
                reading.close(&mut logs, owner.as_deref(), kind);
                complete = true;
            } else if line.starts_with("xf-log ") || line.starts_with("xf-sib ") {
                reading.close(&mut logs, owner.as_deref(), kind);
                let parts: Vec<&str> = line.split(' ').collect();
                let changed = parts.get(3).and_then(|it| it.parse::<i64>().ok());
                let Some(changed) = changed.filter(|_| parts.len() == 4 || parts.len() == 5) else {
                    continue;
                };
                reading.is_sibling = line.starts_with("xf-sib ");
                if !reading.is_sibling {
                    owner = Some(parts[1].to_string());
                }
                // A Codex sibling comes as its file name.
                reading.id = Some(
                    AgentSessionScan::session_id_of_file(parts[1])
                        .unwrap_or_else(|| parts[1].to_lowercase()),
                );
                reading.born = parts[2].parse::<i64>().ok().filter(|&born| born > 0);
                reading.modified = changed;
                reading.tokens = HashMap::new();
                reading.parent = if parts.len() == 5 && reading.is_sibling {
                    Some(parts[4].to_lowercase())
                } else {
                    None
                };
                reading.left = false;
            } else if line == "xf-left" {
                reading.left = true;
            } else if let Some(colon) = line
                .rfind(':')
                .filter(|_| reading.id.is_some() && line.starts_with('"'))
            {
                // The line starts with a quote, so the colon comes after it.
                let key = line[1..colon].trim_matches('"');
                // The first of each: the totals come before the per-call
                // breakdown.
                if let Ok(value) = line[colon + 1..].parse::<i32>() {
                    reading.tokens.entry(key.to_string()).or_insert(value);
                }
            }
        }
        complete.then_some(logs)
    }

    /// How long a session sits before its tab closes, in seconds.
    pub fn idle_limit(file: &AgentIdleTabsLogFile) -> i64 {
        if file.context_tokens.unwrap_or(0) >= Self::COMPACTABLE_TOKENS {
            Self::BIG_IDLE_AFTER_SECONDS
        } else {
            Self::IDLE_AFTER_SECONDS
        }
    }

    /// Whether the pane's conversation has sat past its limit. `claimed`: the
    /// sessions every other agent runs.
    pub fn is_idle(log: &AgentIdleTabsLog, claimed: &IndexSet<String>, now_seconds: i64) -> bool {
        let file = Self::current(log, claimed, false);
        // A log Claude Code left says nothing of the session the pane runs now.
        if file.left {
            return false;
        }
        now_seconds.saturating_sub(file.modified) >= Self::idle_limit(&file)
    }

    /// The candidates to close now. `screens` are their screens read with
    /// ANSI styling, by agent id: the box must be there and empty (a draft, a
    /// menu or a dialog keeps the tab), with nothing running in the
    /// background. A log that could not be read keeps the tab.
    pub fn closable(
        candidates: &[HerdrAgent],
        logs: &IndexMap<String, AgentIdleTabsLog>,
        screens: &IndexMap<String, String>,
        claimed: &IndexSet<String>,
        now_seconds: i64,
    ) -> Vec<HerdrAgent> {
        candidates
            .iter()
            .filter(|agent| {
                let Some(id) = agent.session_id.as_deref().map(str::to_lowercase) else {
                    return false;
                };
                let Some(log) = logs.get(&id) else {
                    return false;
                };
                if !Self::is_idle(log, &Self::without(claimed, &id), now_seconds) {
                    return false;
                }
                let Some(screen) = screens.get(&agent.id()) else {
                    return false;
                };
                Self::rests_empty(screen, log.kind, !agent.screen_has_colours())
            })
            .cloned()
            .collect()
    }

    /// The agent's box is on screen and empty, and nothing runs in the
    /// background; for Codex also no picker is up (Herdr reads one as idle). A
    /// terminal too low for what stands under Claude Code's box says nothing of
    /// that, so its tab stays.
    pub fn rests_empty(screen: &str, kind: AgentKind, plain_read: bool) -> bool {
        let plain = ClaudeInputBox::plain_text(screen);
        if !AgentScreens::input_box(kind, screen, plain_read).is_some_and(|it| it.is_empty()) {
            return false;
        }
        match kind {
            AgentKind::Claude => {
                let lines: Vec<&str> = plain.lines().collect();
                let under = ClaudeBoxEdges::find(&lines).map(|edges| edges.bottom + 1);
                // A little higher it shows its footer, but no rows: then what
                // Claude Code said last tells. Elsewhere the rows do; those
                // words stay when the work was stopped.
                let low = lines.len() < Self::ROWS_FOR_WORK;
                under.is_some_and(|at| lines[at..].iter().any(|line| !line.trim().is_empty()))
                    && ClaudeScreens::background(screen).is_some_and(|work| work.is_empty())
                    && !(low && ClaudeScreens::waits_for_background(&plain))
            }
            AgentKind::Codex => {
                CodexScreens::background_terminals(&plain) == Some(0)
                    && CodexScreens::dialog(&plain).is_none()
            }
            AgentKind::Grok => {
                GrokScreens::dialog(&plain).is_none() && GrokScreens::activity(&plain).is_none()
            }
            AgentKind::Agy => AgyScreens::activity(&plain).is_none(),
        }
    }

    fn cd_line(home: &AgentHome) -> String {
        format!(
            "cd {} 2>/dev/null || {{ echo {}; exit 0; }}",
            AgentShell::quote(&home.path),
            Self::DONE_MARKER
        )
    }
}

/// `t <file>` prints the file's birth and change times, with GNU's `stat`
/// or the BSD one.
const TIMES_COMMAND: &str = r#"t() { if stat -c %Y . >/dev/null 2>&1; then stat -c '%W %Y' "$1"; else stat -f '%B %m' "$1"; fi; }"#;

/// A session id as the commands put it in a glob: lowercase hex digits and
/// dashes only, so nothing else reaches the shell; `None` when nothing is left.
fn log_id(raw: &str) -> Option<String> {
    let id: String = raw
        .to_lowercase()
        .chars()
        .filter(|&c| c.is_ascii_digit() || ('a'..='f').contains(&c) || c == '-')
        .collect();
    (!id.is_empty()).then_some(id)
}

impl AgentIdleTabs {
    /// `claimed` without `id`.
    pub(crate) fn without(claimed: &IndexSet<String>, id: &str) -> IndexSet<String> {
        let mut rest = claimed.clone();
        rest.shift_remove(id);
        rest
    }
}

/// A task Claude Code is to run at a time, until which it may still do so
/// (Unix milliseconds) where its log says.
struct ScheduledTask {
    once: bool,
    until_ms: Option<i64>,
}

impl ScheduledTask {
    /// From CronCreate's result, a row of CronList's, or one of the list that
    /// Claude Code writes of all: the last of these gives no next time, and a
    /// repeated task ends at an age.
    fn read(told: &Json) -> Option<(String, ScheduledTask)> {
        let id = told.get("id")?.as_str()?.to_string();
        let number = |key: &str| Some(told.get(key)?.as_f64()? as i64);
        let once = told.get("recurring").and_then(Json::as_bool) != Some(true);
        let next = number("nextFireAt");
        let until_ms = if once {
            next
        } else {
            let since = number("createdAt").or(next);
            number("maxAgeMs").and_then(|age| Some(since?.saturating_add(age)))
        };
        Some((id, ScheduledTask { once, until_ms }))
    }

    /// Takes one line of the log into `tasks`.
    fn note(tasks: &mut IndexMap<String, ScheduledTask>, line: &Json) {
        let rows = |list: Option<&Json>| -> Vec<(String, ScheduledTask)> {
            let rows = list.and_then(Json::as_array).into_iter().flatten();
            rows.filter_map(Self::read).collect()
        };
        if let Some(all) = line.get("attachment") {
            *tasks = rows(all.get("tasks")).into_iter().collect();
            tasks.extend(rows(all.get("otherArmed")));
        } else if let Some(result) = line.get("toolUseResult") {
            if result.get("jobs").is_some() {
                *tasks = rows(result.get("jobs")).into_iter().collect();
            } else if let Some((id, task)) = Self::read(result) {
                // CronDelete's gives the id alone.
                if result.get("recurring").is_some() {
                    tasks.insert(id, task);
                } else {
                    tasks.shift_remove(&id);
                }
            }
        } else if let Some(id) = line.get("taskId").and_then(Json::as_str) {
            // It ran.
            if tasks.get(id).is_some_and(|task| task.once) {
                tasks.shift_remove(id);
            }
        }
    }
}

/// The log `AgentIdleTabs::parse_logs` is reading: its header's fields and
/// the token counts that follow it.
#[derive(Default)]
struct LogReading {
    id: Option<String>,
    born: Option<i64>,
    modified: i64,
    tokens: HashMap<String, i32>,
    parent: Option<String>,
    left: bool,
    is_sibling: bool,
}

impl LogReading {
    fn close(
        &mut self,
        logs: &mut IndexMap<String, AgentIdleTabsLog>,
        owner: Option<&str>,
        kind: AgentKind,
    ) {
        let (Some(file_id), Some(owner_id)) = (self.id.clone(), owner) else {
            return;
        };
        let counts: Vec<i32> = [
            "input_tokens",
            "cache_read_input_tokens",
            "cache_creation_input_tokens",
        ]
        .iter()
        .filter_map(|key| self.tokens.get(*key).copied())
        .collect();
        let read = AgentIdleTabsLogFile {
            id: file_id,
            born: self.born,
            modified: self.modified,
            context_tokens: (!counts.is_empty()).then(|| {
                counts
                    .iter()
                    .fold(0i32, |sum, &count| sum.saturating_add(count))
            }),
            parent: self.parent.clone(),
            left: self.left,
        };
        if self.is_sibling {
            if let Some(log) = logs.get_mut(owner_id) {
                log.cleared.push(read);
            }
        } else {
            logs.insert(
                owner_id.to_string(),
                AgentIdleTabsLog {
                    file: read,
                    cleared: Vec::new(),
                    kind,
                },
            );
        }
        self.id = None;
    }
}

/// One log file, as `log_command` read it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentIdleTabsLogFile {
    pub id: String,
    /// When the file was made (Unix seconds); `None` where the file system
    /// does not keep it.
    pub born: Option<i64>,
    pub modified: i64,
    /// What the last answer was given, in tokens: what the next turn sends.
    /// `None` before the first answer.
    pub context_tokens: Option<i32>,
    /// The session a `/clear` began this one from, where the log says: Claude
    /// Code 2.1.330 and later write a `derived-from` line first.
    pub parent: Option<String>,
    /// Claude Code has left this session: the log ends with the `cost-state`
    /// line it writes as it moves to another one (`/clear`, `/resume`) or
    /// quits. One that takes the session up again writes after it.
    pub left: bool,
}

impl AgentIdleTabsLogFile {
    /// A log file with no birth time, no parent, not left.
    pub fn new(id: &str, modified: i64, context_tokens: Option<i32>) -> Self {
        AgentIdleTabsLogFile {
            id: id.to_string(),
            born: None,
            modified,
            context_tokens,
            parent: None,
            left: false,
        }
    }
}

/// A pane's log: the one Herdr names, and the newer logs in its folder that
/// began with a `/clear` (Claude Code), or the newer logs in its working
/// folder (Codex, whose new log names no command).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentIdleTabsLog {
    pub file: AgentIdleTabsLogFile,
    pub cleared: Vec<AgentIdleTabsLogFile>,
    pub kind: AgentKind,
}

impl AgentIdleTabsLog {
    /// A Claude Code log with nothing cleared after it (the defaults).
    pub fn new(file: AgentIdleTabsLogFile) -> Self {
        AgentIdleTabsLog {
            file,
            cleared: Vec::new(),
            kind: AgentKind::Claude,
        }
    }
}

/// A log a pane that left another may have taken up (see `resumed`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentIdleTabsResumable {
    pub file: AgentIdleTabsLogFile,
    /// The session's title as Claude Code shows it: the one given with
    /// `/rename`, else the one it made up.
    pub title: Option<String>,
}
