use crate::prelude::*;

/// One session log in an agent's home folder.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentSession {
    /// The agent's session id: the uuid in the log's file name.
    pub id: String,
    pub agent: AgentKind,
    /// Absolute path of the log on the server; for a session kept in several
    /// files, the newest one.
    pub path: String,
    /// When the log last changed, in seconds since 1970 as `stat` prints them.
    pub mtime: f64,
    pub size: i64,
    /// The agent's own title for the session: Claude Code writes it into the
    /// log, Codex keeps it in its thread index (`session_index.jsonl`).
    pub title: Option<String>,
    /// What the person last asked; stands in for a missing title.
    pub last_prompt: Option<String>,
    /// What the person asked first; stands in for a missing Codex title.
    pub first_prompt: Option<String>,
    /// The folder the session ran in.
    pub cwd: Option<String>,
    /// The log itself has been read for the fields above. Until it changes, a
    /// list read again takes them over instead of asking the server.
    pub details_loaded: bool,
    /// The session's earlier files, oldest first. Codex's desktop app starts
    /// a new file each time it opens a thread again
    /// (`rollout-<time>-<id>_<file id>.jsonl`), and only the new turns go in
    /// it.
    pub earlier_parts: Vec<String>,
}

impl AgentSession {
    /// Foundation's `Date.distantPast` (1 January 0001), for a time nobody
    /// knows.
    pub const DISTANT_PAST: f64 = -62_135_769_600.0;

    /// A session whose log has not been read for details (its details unset).
    pub fn new(
        id: impl Into<String>,
        agent: AgentKind,
        path: impl Into<String>,
        mtime: f64,
        size: i64,
    ) -> Self {
        AgentSession {
            id: id.into(),
            agent,
            path: path.into(),
            mtime,
            size,
            title: None,
            last_prompt: None,
            first_prompt: None,
            cwd: None,
            details_loaded: false,
            earlier_parts: Vec::new(),
        }
    }

    /// Every file of the session, oldest first: read in this order, they are
    /// the whole conversation.
    pub fn parts(&self) -> Vec<String> {
        let mut parts = self.earlier_parts.clone();
        parts.push(self.path.clone());
        parts
    }

    /// The file a list reads for the session's details. The first prompt is
    /// at the top of the session's first file; Claude Code's title and last
    /// prompt are at the end of its only one.
    pub fn detail_path(&self) -> &str {
        self.earlier_parts.first().unwrap_or(&self.path)
    }

    /// Whether the session belongs to a project. Codex files its logs by the
    /// day they started and the Antigravity CLI by conversation, so without
    /// the working folder there is no project. Grok Build 1 names the folder
    /// of a working folder's sessions after it; Grok Build 2 keeps all
    /// sessions together.
    /// The folder that holds the log. Claude Code keeps one per project.
    pub fn folder(&self) -> String {
        AgentPath::deleting_last_component(&self.path)
    }

    /// Groups sessions into projects: the working folder when known, else the
    /// log's own folder (Claude Code names it after the working folder; Grok
    /// names the folder of a working folder's sessions after it).
    pub fn project_key(&self) -> String {
        match self.agent {
            AgentKind::Claude => self.folder(),
            AgentKind::Grok => self
                .cwd
                .clone()
                .unwrap_or_else(|| AgentPath::deleting_last_component(&self.folder())),
            AgentKind::Codex | AgentKind::Agy => self.cwd.clone().unwrap_or_else(|| self.folder()),
        }
    }

    pub fn has_project(&self) -> bool {
        self.agent == AgentKind::Claude
            || (self.agent == AgentKind::Grok && !GrokStore::holds(&self.path))
            || self.cwd.is_some()
    }

    /// Whether a list still has to read the log: a Codex session that Codex
    /// named, with its folder known, needs nothing more from it. Grok and the
    /// Antigravity CLI keep their titles beside the log.
    pub fn needs_details(&self) -> bool {
        !self.details_loaded
            && (self.agent != AgentKind::Codex || self.title.is_none() || self.cwd.is_none())
    }

    /// The first line of the title or prompt, short enough for a list row.
    pub fn display_title(&self) -> Option<String> {
        for candidate in [&self.title, &self.last_prompt, &self.first_prompt] {
            let Some(candidate) = candidate else {
                continue;
            };
            // Codex's apps put the files, open tabs or review guidelines that
            // came with a message above what was typed.
            let text = if self.agent == AgentKind::Codex {
                CodexUserText::request(candidate)
            } else {
                candidate.clone()
            };
            let line = AgentText::lines(&text, true)
                .into_iter()
                .map(AgentText::trim_spaces)
                .find(|line| !line.is_empty());
            if let Some(line) = line {
                return Some(AgentText::prefix(line, 120).to_string());
            }
        }
        None
    }
}

/// A working folder and the sessions that ran in it.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentProject {
    pub key: String,
    /// The working folder on the server, when a session's log named it.
    pub cwd: Option<String>,
    pub name: String,
    pub sessions: Vec<AgentSession>,
}

impl AgentProject {
    pub fn id(&self) -> &str {
        &self.key
    }

    pub fn latest(&self) -> f64 {
        self.sessions
            .first()
            .map(|session| session.mtime)
            .unwrap_or(AgentSession::DISTANT_PAST)
    }
}

/// Finds session logs with two `exec` calls instead of reading the logs over
/// SFTP: logs run to tens of megabytes, and a list needs one line from each.
pub struct AgentSessionScan;

impl AgentSessionScan {
    pub const DONE_MARKER: &str = "xf-done";

    /// The id, the tag, two length bytes and a URI up to 1 KB.
    pub const WORKSPACE_BYTES: i32 = 36 + 1 + 2 + 1024;

    /// Codex's own scanner looks this far for the first prompt.
    pub const CODEX_HEAD_LINES: i32 = 210;

    /// On 60 real logs a 64 KB tail found every title a 2 MB tail found.
    pub const TAIL_BYTES: i32 = 256 * 1024;

    /// The thread index gains a line each time Codex names a thread; its
    /// newest lines are enough for the sessions a list shows.
    pub const CODEX_NAME_LINES: i32 = 4000;
    pub const NAMES_MARKER: &str = "xf-names";

    /// A JSON string as `grep -E` finds it: quotes around escapes and other
    /// characters.
    const STRING: &str = r#""(\\.|[^"\\])*""#;

    /// Lists every log with its modification time and size. `stat` has no
    /// portable format flag, so GNU and BSD are both spelled out. Plain `sh`:
    /// a zsh login shell ends the script when a glob matches nothing, as in a
    /// Codex folder that has no sessions yet.
    ///
    /// One `stat` takes all the logs: `xargs` splits a list longer than the
    /// server takes in one command. Grok and the Antigravity CLI keep each
    /// session in a folder of its own, and a `stat` for each folder took
    /// seconds for a thousand sessions on a Mac, against a tenth of a
    /// second for one `stat`.
    pub fn list_command(home: &AgentHome) -> String {
        AgentShell::posix(&Self::list_script(home))
    }

    /// [`AgentSessionScan::list_command`]'s lines, for packed runs: a server
    /// with thousands of sessions lists a few hundred kilobytes, a tenth of
    /// that packed.
    pub fn list_script(home: &AgentHome) -> Vec<String> {
        let mut files = format!(
            "{}{}",
            home.kind.session_dir_glob(),
            home.kind.session_file_glob()
        );
        if home.kind == AgentKind::Grok {
            files = format!("{files} {}", GrokStore::listed_glob());
        }
        vec![
            Self::cd_line(home),
            format!(
                r#"if stat -c %Y . >/dev/null 2>&1; then printf '%s\0' {files} | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '%s\0' {files} | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi"#
            ),
            format!("echo {}", Self::DONE_MARKER),
        ]
    }

    /// Looks for one session's log, e.g. one that started a moment ago.
    /// Prints the same lines as [`AgentSessionScan::list_command`]; for
    /// Codex, one per file.
    pub fn find_command(home: &AgentHome, session_id: &str) -> String {
        Self::find_all_command(home, &[session_id.to_string()])
    }

    /// [`AgentSessionScan::find_command`] for several sessions at once.
    pub fn find_all_command(home: &AgentHome, session_ids: &[String]) -> String {
        let ids: Vec<String> = session_ids.iter().map(|id| Self::safe_id(id)).collect();
        let glob = home.kind.session_dir_glob();
        let files: Vec<String> = ids
            .iter()
            .map(|id| match home.kind {
                AgentKind::Claude => format!("{glob}{id}.jsonl"),
                AgentKind::Codex => {
                    format!("{glob}rollout-*-{id}.jsonl {glob}rollout-*-{id}_*.jsonl")
                }
                AgentKind::Grok => format!(
                    "sessions/*/{id}/{} {}{id}/{}",
                    home.kind.session_file_glob(),
                    GrokStore::FOLDERS,
                    GrokStore::LISTED_FILE,
                ),
                AgentKind::Agy => format!(
                    "brain/{id}/.system_generated/logs/{}",
                    home.kind.session_file_glob()
                ),
            })
            .collect();
        let files = files.join(" ");
        let mut lines = vec![
            Self::cd_line(home),
            format!(
                r#"if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" {files} 2>/dev/null; else stat -f "xf-s %m %z %N" {files} 2>/dev/null; fi"#
            ),
        ];
        if home.kind == AgentKind::Grok {
            // Asked for by its id, it is one Grok's screen opened, or is
            // about to.
            lines.extend(ids.iter().map(|id| {
                format!(
                    "echo 'xf-s 0 0 {}{id}/{}'",
                    GrokStore::FOLDERS,
                    GrokStore::OPENED_FILE
                )
            }));
        }
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// `cd` into the agent's folder, or end the script as one that found
    /// nothing.
    fn cd_line(home: &AgentHome) -> String {
        format!(
            "cd {} 2>/dev/null || {{ echo {}; exit 0; }}",
            AgentShell::quote(&home.path),
            Self::DONE_MARKER
        )
    }

    /// Only the ASCII letters, digits and dashes of a session id, so it can
    /// go into a glob or a quoted word as it is.
    fn safe_id(session_id: &str) -> String {
        AgentText::characters(session_id)
            .into_iter()
            .filter(|character| AgentText::is_ascii_alphanumeric(character) || *character == "-")
            .collect()
    }

    /// Newest first, one entry per session. None when the listing did not
    /// finish.
    pub fn parse_list(output: &str, home: &AgentHome) -> Option<Vec<AgentSession>> {
        let mut sessions = Vec::new();
        // The sessions of Grok Build 2 its screen opened: the others are its
        // subagents'.
        let mut opened: HashSet<String> = HashSet::new();
        let mut complete = false;
        for raw in AgentText::lines(output, true) {
            let line = raw.trim_matches(['\r', ' ']);
            if line == Self::DONE_MARKER {
                complete = true;
                continue;
            }
            let Some(rest) = line.strip_prefix("xf-s ") else {
                continue;
            };
            let parts = Self::fields(rest, 2);
            if parts.len() != 3 {
                continue;
            }
            let Some(seconds) = Self::seconds(&parts[0]) else {
                continue;
            };
            let Some(size) = Self::size(&parts[1]) else {
                continue;
            };
            let relative = &parts[2];
            if home.kind == AgentKind::Grok
                && let Some(id) = GrokStore::opened(relative)
            {
                opened.insert(id);
                continue;
            }
            let Some(id) = Self::session_id(relative, home.kind) else {
                continue;
            };
            let mut cwd = None;
            if home.kind == AgentKind::Grok {
                let folders: Vec<&str> = relative
                    .split('/')
                    .filter(|part| !part.is_empty())
                    .collect();
                if folders.len() >= 3 {
                    cwd = Self::grok_folder(folders[folders.len() - 3]);
                }
            }
            sessions.push(AgentSession {
                cwd,
                ..AgentSession::new(
                    id,
                    home.kind,
                    AgentPath::appending(&home.path, relative),
                    seconds,
                    size,
                )
            });
        }
        if !complete {
            return None;
        }
        sessions.retain(|session| !GrokStore::holds(&session.path) || opened.contains(&session.id));
        let mut joined = if home.kind == AgentKind::Codex {
            Self::joining_parts(&sessions)
        } else {
            Self::one_per_id(&sessions)
        };
        joined.sort_by(|a, b| b.mtime.total_cmp(&a.mtime).then_with(|| b.id.cmp(&a.id)));
        Some(joined)
    }

    /// One entry per Claude Code session. A session continued from another
    /// folder can leave a log with the same id in a second project folder;
    /// the list keeps the newest one that holds anything (two rows of one
    /// session also broke the list, whose rows are keyed by session).
    pub fn one_per_id(files: &[AgentSession]) -> Vec<AgentSession> {
        let mut groups: IndexMap<&str, Vec<&AgentSession>> = IndexMap::new();
        for file in files {
            groups.entry(file.id.as_str()).or_default().push(file);
        }
        let order = |a: &AgentSession, b: &AgentSession| {
            (a.size > 0)
                .cmp(&(b.size > 0))
                .then_with(|| a.mtime.total_cmp(&b.mtime))
                .then_with(|| a.path.cmp(&b.path))
        };
        groups
            .into_values()
            .filter_map(|group| {
                // Ties keep the first.
                let mut best = *group.first()?;
                for &file in &group[1..] {
                    if order(best, file).is_lt() {
                        best = file;
                    }
                }
                Some(best.clone())
            })
            .collect()
    }

    /// One session per Codex thread: its files in the order their names give
    /// (the time each began), the newest as the session's own log.
    pub fn joining_parts(files: &[AgentSession]) -> Vec<AgentSession> {
        let mut by_id: IndexMap<&str, Vec<&AgentSession>> = IndexMap::new();
        for file in files {
            by_id.entry(file.id.as_str()).or_default().push(file);
        }
        by_id
            .into_iter()
            .filter_map(|(id, mut parts)| {
                parts.sort_by(|a, b| {
                    AgentPath::last_component(&a.path)
                        .cmp(&AgentPath::last_component(&b.path))
                        .then_with(|| a.path.cmp(&b.path))
                });
                let newest = *parts.last()?;
                if parts.len() == 1 {
                    return Some(newest.clone());
                }
                let mtime = parts
                    .iter()
                    .map(|part| part.mtime)
                    .reduce(f64::max)
                    .unwrap_or(newest.mtime);
                Some(AgentSession {
                    earlier_parts: parts[..parts.len() - 1]
                        .iter()
                        .map(|part| part.path.clone())
                        .collect(),
                    ..AgentSession::new(id, newest.agent, newest.path.clone(), mtime, newest.size)
                })
            })
            .collect()
    }

    /// The session a log belongs to, from its path under the agent's folder:
    /// its file name for Claude Code and Codex; for Grok
    /// (`sessions/<folder>/<uuid>/chat_history.jsonl`, or
    /// `agent-host/sessions/<uuid>/meta.json`) and the Antigravity
    /// CLI (`brain/<uuid>/.system_generated/logs/transcript_full.jsonl`), the
    /// session's folder. A Grok subagent's session (it works in a folder Grok
    /// makes for it, `~/.grok/worktrees/…/subagent-…`) is the work of the
    /// session that started it, and Grok lists it under that one.
    pub fn session_id(relative_path: &str, kind: AgentKind) -> Option<String> {
        let parts: Vec<&str> = relative_path
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        match kind {
            AgentKind::Claude | AgentKind::Codex => {
                Self::session_id_of_file(parts.last().copied().unwrap_or(relative_path))
            }
            AgentKind::Grok => {
                if let Some(id) = GrokStore::id(relative_path) {
                    return Some(id);
                }
                if parts.len() < 3 || parts[parts.len() - 1] != kind.session_file_glob() {
                    return None;
                }
                let folder = Self::grok_folder(parts[parts.len() - 3]);
                if folder.is_some_and(|folder| Self::is_grok_subagent_folder(&folder)) {
                    return None;
                }
                Self::uuid(parts[parts.len() - 2])
            }
            AgentKind::Agy => {
                let at = parts.iter().position(|&part| part == "brain")?;
                Self::uuid(parts.get(at + 1)?)
            }
        }
    }

    pub fn uuid(text: &str) -> Option<String> {
        is_uuid(text).then(|| text.to_lowercase())
    }

    /// The working folder Grok names a folder of sessions after: the path,
    /// percent-encoded (`%2FUsers%2Fdev%2Fapp`).
    pub fn grok_folder(encoded: &str) -> Option<String> {
        AgentPath::percent_decoded(encoded).filter(|path| path.starts_with('/'))
    }

    pub fn is_grok_subagent_folder(path: &str) -> bool {
        path.contains("/.grok/worktrees/")
            && AgentPath::last_component(path).starts_with("subagent-")
    }

    /// `<uuid>.jsonl` for Claude Code, `rollout-<time>-<uuid>.jsonl` for
    /// Codex (`rollout-<time>-<uuid>_<uuid>.jsonl` for a later file of the
    /// same thread; the first uuid is the thread's). Subagent logs
    /// (`agent-….jsonl`) are not sessions of their own.
    pub fn session_id_of_file(file_name: &str) -> Option<String> {
        let mut stem = AgentPath::deleting_extension(file_name);
        if stem.starts_with("rollout-")
            && let Some(mark) = stem.rfind('_')
        {
            stem.truncate(mark);
        }
        // A uuid is ASCII, so its 36 characters are the stem's last 36 bytes.
        let tail = stem.get(stem.len().checked_sub(36)?..)?;
        if !is_uuid(tail) {
            return None;
        }
        if stem.len() == 36 || stem.starts_with("rollout-") {
            Some(tail.to_lowercase())
        } else {
            None
        }
    }

    /// Pulls the title, the last prompt and the working folder out of each
    /// log with `grep`, so the server reads the files and sends back a line.
    ///
    /// The agent writes the title and the last prompt again after every
    /// turn, so they are looked for in the end of the file only: a full pass
    /// over 40 logs (670 MB) took 16 s with BSD grep, the tails about one.
    /// The working folder is in the first lines, and `-m 1` stops there.
    /// `kind` is Claude unless a client says otherwise.
    pub fn detail_command(paths: &[String], kind: AgentKind) -> String {
        let files = paths
            .iter()
            .map(|path| AgentShell::quote(path))
            .collect::<Vec<_>>()
            .join(" ");
        let string = Self::STRING;
        let tail = Self::TAIL_BYTES;
        let title = match kind {
            AgentKind::Grok | AgentKind::Agy => {
                return Self::outside_log_detail_command(&files, kind);
            }
            // Claude Code repeats its title and the last prompt after each
            // turn. One pass per key: after a few short turns the last lines
            // are all prompts, and a shared `tail` would drop the title.
            AgentKind::Claude => {
                format!(
                    r#"; tail -c {tail} "$f" 2>/dev/null | LC_ALL=C grep -E -o '"aiTitle": ?{string}' | tail -n 1 | cut -c1-600"#
                ) + &format!(
                    r#"; tail -c {tail} "$f" 2>/dev/null | LC_ALL=C grep -E -o '"lastPrompt": ?{string}' | tail -n 1 | cut -c1-600"#
                )
            }
            // Codex keeps its titles outside the log (see
            // `codex_index_command`); this is for a thread it has not named.
            // The first thing typed is near the top, as `user_message` in
            // older logs and as a `UserMessage` item in newer ones; the lines
            // before it hold the model's instructions. Codex's apps put
            // attached files or review guidelines above the request, so that
            // part goes before `cut`.
            AgentKind::Codex => {
                let legacy = r#"user_message",("client_id":"[^"]*",)?"message""#;
                let item =
                    r#"UserMessage",("[A-Za-z_]+":"[^"]*",)*"content":\[\{"type":"text","text""#;
                let head = Self::CODEX_HEAD_LINES;
                format!(
                    r#"; head -n {head} "$f" 2>/dev/null | LC_ALL=C grep -E -o -m 1 '"type":"({legacy}|{item}): ?{string}'"#
                ) + r#" | sed -E -e 's/^.*"(message|text)": ?"/"firstPrompt":"/' -e 's/^"firstPrompt":".*## My request( for Codex)?:( |\\n)*/"firstPrompt":"/' | cut -c1-600"#
            }
        };
        AgentShell::login(&[
            format!(r#"for f in {files}; do echo "xf-f $f""#)
                + &title
                + &format!(
                    r#"; LC_ALL=C grep -E -o -m 1 '"cwd": ?{string}' "$f" 2>/dev/null | cut -c1-1200"#
                )
                + "; done",
            format!("echo {}", Self::DONE_MARKER),
        ])
    }

    /// Grok keeps a session's title and working folder in `summary.json`
    /// beside its log; the first thing typed is the first `<user_query>` in
    /// the log, after the context Grok sends ahead of it. Grok Build 2 keeps
    /// both in the `meta.json` a session is listed by, and what was typed,
    /// for a session it has not named yet, in the folder's
    /// `prompt_history.jsonl`.
    ///
    /// The Antigravity CLI keeps a conversation's title in
    /// `annotations/<id>.pbtxt` (`title:"…"`), and its working folder only in
    /// the conversation's SQLite database, as a protobuf record: the
    /// conversation's id, then the folder's `file://` URI as a string field
    /// (tag `:`, a length, the URI). The record is found with `grep -a` and
    /// sent as hex (`xf-ws`), so no `sqlite3` is needed on the server; before
    /// SQLite folds its journal in, the record is in the `-wal` file.
    ///
    /// Plain `sh`: only `grep`, `sed`, `od` and parameter expansion.
    fn outside_log_detail_command(files: &str, kind: AgentKind) -> String {
        let string = Self::STRING;
        let body = if kind == AgentKind::Grok {
            r#"d=${f%/*}; case $f in */agent-host/sessions/*/"#.to_string()
                + GrokStore::LISTED_FILE
                + &format!(
                    r#") t=$(LC_ALL=C grep -E -o -m 1 '"title": ?{string}' "$f" 2>/dev/null | head -n 1 | sed -E 's/^"title": ?/"aiTitle":/' | cut -c1-600)"#
                )
                + r#"; if [ -n "$t" ]; then printf '%s\n' "$t"; else i=${d##*/}; LC_ALL=C grep -h -F "\"session_id\":\"$i\"" "${d%/agent-host/*}"/sessions/*/prompt_history.jsonl 2>/dev/null | head -n 1"#
                + &format!(
                    r#" | LC_ALL=C grep -E -o '"prompt": ?{string}' | head -n 1 | sed -E 's/^"prompt": ?/"firstPrompt":/' | cut -c1-600; fi"#
                )
                + &format!(
                    r#"; LC_ALL=C grep -E -o -m 1 '"workspacePaths": ?\[{string}' "$f" 2>/dev/null | head -n 1 | sed -E 's/^"workspacePaths": ?\[/"cwd":/' | cut -c1-1200;; *) :"#
                )
                + &format!(
                    r#"; LC_ALL=C grep -E -o -m 1 '"session_summary": ?{string}' "$d/summary.json" 2>/dev/null | head -n 1 | sed -E 's/^"session_summary": ?/"aiTitle":/' | cut -c1-600"#
                )
                + &format!(
                    r#"; LC_ALL=C grep -E -o -m 1 '"cwd": ?{string}' "$d/summary.json" 2>/dev/null | head -n 1 | cut -c1-1200"#
                )
                + r#"; LC_ALL=C grep -E -o -m 1 '"text": ?"<user_query>(\\.|[^"\\])*"' "$f" 2>/dev/null | head -n 1 | sed -E 's/^"text": ?"<user_query>(\\n)?/"firstPrompt":"/' | cut -c1-600;; esac"#
        } else {
            r#"h=${f%/brain/*}; i=${f%/.system_generated/*}; i=${i##*/}"#.to_string()
                + r#"; head -c 2000 "$h/annotations/$i.pbtxt" 2>/dev/null | sed -n 's/^title: *"/xf-title "/p' | head -n 1 | cut -c1-600; echo"#
                + r#"; LC_ALL=C grep -E -o -m 1 '"content": ?"<USER_REQUEST>(\\.|[^"\\])*"' "$f" 2>/dev/null | head -n 1 | sed -E 's/^"content": ?"<USER_REQUEST>(\\n)?/"firstPrompt":"/' | cut -c1-600"#
                + &format!(
                    r#"; for x in "$h/conversations/$i.db" "$h/conversations/$i.db-wal"; do w=$(LC_ALL=C grep -a -o -m 1 "$i:..*" "$x" 2>/dev/null | head -c {} | od -An -tx1 | tr -d ' \n'); [ -n "$w" ] && {{ echo "xf-ws $w"; break; }}; done"#,
                    Self::WORKSPACE_BYTES
                )
        };
        AgentShell::posix(&[
            format!(r#"for f in {files}; do echo "xf-f $f"; {body}; done"#),
            format!("echo {}", Self::DONE_MARKER),
        ])
    }

    /// Details by log path. Without the end marker the last log's lines may
    /// be missing, so that log is left for another read.
    pub fn parse_details(output: &str) -> IndexMap<String, AgentSessionScanDetail> {
        let mut details: IndexMap<String, AgentSessionScanDetail> = IndexMap::new();
        let mut current: Option<String> = None;
        let mut complete = false;
        for raw in AgentText::lines(output, true) {
            let line = raw.trim_matches('\r');
            if line == Self::DONE_MARKER {
                complete = true;
                continue;
            }
            if let Some(path) = line.strip_prefix("xf-f ") {
                current = Some(path.to_string());
                details.insert(path.to_string(), AgentSessionScanDetail::default());
                continue;
            }
            let Some(path) = current.as_deref() else {
                continue;
            };
            let Some(detail) = details.get(path).cloned() else {
                continue;
            };
            if let Some(quoted) = line.strip_prefix("xf-title ") {
                // The Antigravity CLI's title, a protobuf text-format string.
                if let Some(title) = AgyRecords::text_format_string(quoted) {
                    details.insert(
                        path.to_string(),
                        AgentSessionScanDetail {
                            title: Some(title),
                            ..detail
                        },
                    );
                }
                continue;
            }
            if let Some(hex) = line.strip_prefix("xf-ws ") {
                if detail.cwd.is_none()
                    && let Some(cwd) = AgyRecords::workspace(hex, path)
                {
                    details.insert(
                        path.to_string(),
                        AgentSessionScanDetail {
                            cwd: Some(cwd),
                            ..detail
                        },
                    );
                }
                continue;
            }
            let updated = if let Some(title) = Self::json_value(line, "aiTitle") {
                AgentSessionScanDetail {
                    title: Some(title),
                    ..detail
                }
            } else if let Some(prompt) = Self::json_value(line, "lastPrompt") {
                AgentSessionScanDetail {
                    last_prompt: Some(prompt),
                    ..detail
                }
            } else if let Some(prompt) = Self::json_value(line, "firstPrompt") {
                AgentSessionScanDetail {
                    first_prompt: Some(Self::request_only(&prompt)),
                    ..detail
                }
            } else if let Some(cwd) = Self::json_value(line, "cwd").filter(|_| detail.cwd.is_none())
            {
                // One log line can name the folder more than once; the first
                // is the session's.
                AgentSessionScanDetail {
                    cwd: Some(cwd),
                    ..detail
                }
            } else {
                detail
            };
            details.insert(path.to_string(), updated);
        }
        if !complete && let Some(path) = current {
            details.shift_remove(&path);
        }
        details
    }

    /// A first prompt Grok or the Antigravity CLI wrapped in a tag, without
    /// the closing tag and what followed it (the CLI's notes for the model).
    pub fn request_only(value: &str) -> String {
        let mut text = value;
        for tag in ["</user_query>", "</USER_REQUEST>"] {
            if let Some(end) = text.find(tag) {
                text = &text[..end];
            }
        }
        text.trim().to_string()
    }

    /// Details are keyed by the file they were read from,
    /// [`AgentSession::detail_path`].
    pub fn apply(
        details: &IndexMap<String, AgentSessionScanDetail>,
        to: &[AgentSession],
    ) -> Vec<AgentSession> {
        fn filled(value: &Option<String>, otherwise: &Option<String>) -> Option<String> {
            value
                .clone()
                .filter(|value| !value.is_empty())
                .or_else(|| otherwise.clone())
        }
        to.iter()
            .map(|session| {
                let Some(detail) = details.get(session.detail_path()) else {
                    return session.clone();
                };
                AgentSession {
                    details_loaded: true,
                    title: filled(&detail.title, &session.title),
                    last_prompt: filled(&detail.last_prompt, &session.last_prompt),
                    first_prompt: filled(&detail.first_prompt, &session.first_prompt),
                    cwd: filled(&detail.cwd, &session.cwd),
                    ..session.clone()
                }
            })
            .collect()
    }

    /// Takes over what an earlier read found in logs that have not changed
    /// since, so reading the list again asks the server only about the rest.
    pub fn carry(
        known: &IndexMap<String, AgentSession>,
        into: &[AgentSession],
    ) -> Vec<AgentSession> {
        if known.is_empty() {
            return into.to_vec();
        }
        into.iter()
            .map(|session| {
                let Some(old) = known.get(&session.path) else {
                    return session.clone();
                };
                if !old.details_loaded || old.mtime != session.mtime || old.size != session.size {
                    return session.clone();
                }
                AgentSession {
                    // A Codex title is not in the log; Codex's index is read
                    // every time.
                    title: if session.agent != AgentKind::Codex {
                        old.title.clone()
                    } else {
                        session.title.clone()
                    },
                    last_prompt: old.last_prompt.clone(),
                    first_prompt: old.first_prompt.clone(),
                    cwd: old.cwd.clone(),
                    details_loaded: true,
                    ..session.clone()
                }
            })
            .collect()
    }

    // Codex's own records

    /// The whole index in one `exec`. `head` labels each log's line with
    /// `==> path <==`, and the extra `/dev/null` keeps the label when `find`
    /// hands it a single log.
    pub fn codex_index_command(home: &AgentHome) -> String {
        let string = Self::STRING;
        AgentShell::posix(&[
            Self::cd_line(home),
            format!(
                r#"find sessions -type f -name 'rollout-*.jsonl' -exec head -n 1 /dev/null {{}} + 2>/dev/null | LC_ALL=C grep -E -o '^==> .* <==$|"cwd": ?{string}|"source": ?\{{"subagent"' | cut -c1-1200"#
            ),
            format!("echo {}", Self::NAMES_MARKER),
            format!(
                "tail -n {} session_index.jsonl 2>/dev/null | cut -c1-1000",
                Self::CODEX_NAME_LINES
            ),
            format!("echo {}", Self::DONE_MARKER),
        ])
    }

    /// First lines of the Codex logs changed in the last `minutes`, in the
    /// format of [`AgentSessionScan::codex_index_command`] without its names.
    /// Finds the log of a Codex started a moment ago: it takes no session id
    /// at start, and without Herdr's hook nothing reports one.
    pub fn codex_recent_command(home: &AgentHome, minutes: i32) -> String {
        let string = Self::STRING;
        AgentShell::posix(&[
            Self::cd_line(home),
            r#"echo "xf-now $(date +%s)""#.to_string(),
            format!(
                r#"find sessions -type f -name 'rollout-*.jsonl' -mmin -{} -exec head -n 1 /dev/null {{}} + 2>/dev/null | LC_ALL=C grep -E -o '^==> .* <==$|"cwd": ?{string}|"source": ?\{{"subagent"' | cut -c1-1200"#,
                minutes.max(1)
            ),
            format!("echo {}", Self::DONE_MARKER),
        ])
    }

    /// The session a Codex started a moment ago in `cwd` writes: the newest
    /// such log (its name starts with its start time) that is not a
    /// subagent's and not one another agent is known to run. `born_after` is
    /// None unless a client sets it.
    pub fn new_codex_session(
        index: &AgentSessionScanCodexIndex,
        cwd: &str,
        excluding: &IndexSet<String>,
        born_after: Option<f64>,
    ) -> Option<String> {
        let wanted = without_trailing_slash(cwd);
        let mut newest: Option<(&str, String)> = None;
        for (path, log_cwd) in &index.cwd {
            if without_trailing_slash(log_cwd) != wanted || index.subagents.contains(path) {
                continue;
            }
            let name = AgentPath::name(path);
            let Some(id) = Self::session_id_of_file(name) else {
                continue;
            };
            if excluding.contains(&id) {
                continue;
            }
            // `born_after` (server time): a thread begun earlier is not the
            // one; a `/new` makes its thread when it is typed, and its log at
            // the first message. A thread whose id carries no time is not
            // ruled out.
            let born = CodexNewSession::start_time(&id);
            if let (Some(after), Some(born)) = (born_after, born)
                && born < after
            {
                continue;
            }
            // Ties keep the first.
            if newest.as_ref().is_none_or(|(best, _)| *best < name) {
                newest = Some((name, id));
            }
        }
        newest.map(|(_, id)| id)
    }

    /// The server time [`AgentSessionScan::codex_recent_command`] printed
    /// first (`xf-now <seconds>`).
    pub fn server_now(output: &str) -> Option<f64> {
        let line = AgentText::lines(output, true)
            .into_iter()
            .find(|line| line.starts_with("xf-now "))?;
        line.strip_prefix("xf-now ")
            .unwrap_or(line)
            .trim()
            .parse::<f64>()
            .ok()
    }

    /// The names Codex gave these threads, e.g. one that started a moment
    /// ago. Prints the same lines as the names part of
    /// [`AgentSessionScan::codex_index_command`].
    pub fn codex_name_command(home: &AgentHome, session_ids: &[String]) -> String {
        let mut lines = vec![Self::cd_line(home), format!("echo {}", Self::NAMES_MARKER)];
        lines.extend(session_ids.iter().map(|id| {
            format!(
                "grep -F {} session_index.jsonl 2>/dev/null | tail -n 1 | cut -c1-1000",
                AgentShell::quote(&format!("\"{}\"", Self::safe_id(id)))
            )
        }));
        lines.push(format!("echo {}", Self::DONE_MARKER));
        AgentShell::posix(&lines)
    }

    /// None when the output did not reach the end marker.
    pub fn parse_codex_index(output: &str) -> Option<AgentSessionScanCodexIndex> {
        let mut cwd: IndexMap<String, String> = IndexMap::new();
        let mut subagents: IndexSet<String> = IndexSet::new();
        let mut names: IndexMap<String, String> = IndexMap::new();
        let mut current: Option<String> = None;
        let mut in_names = false;
        let mut complete = false;
        for raw in AgentText::lines(output, true) {
            let line = raw.trim_matches('\r');
            if line == Self::DONE_MARKER {
                complete = true;
                continue;
            }
            if line == Self::NAMES_MARKER {
                in_names = true;
                continue;
            }
            if in_names {
                // `{"id":…,"thread_name":…,"updated_at":…}`; a later line
                // renames.
                let Ok(Json::Object(obj)) = Json::parse(line) else {
                    continue;
                };
                let Some(id) = obj
                    .get("id")
                    .and_then(Json::as_str)
                    .map(str::to_lowercase)
                    .filter(|id| !id.is_empty())
                else {
                    continue;
                };
                let name = obj
                    .get("thread_name")
                    .and_then(Json::as_str)
                    .map_or("", |name| name.trim_matches(AgentText::is_space_or_newline));
                if name.is_empty() {
                    names.shift_remove(&id);
                } else {
                    names.insert(id, name.to_string());
                }
                continue;
            }
            if line.len() > 8 && line.starts_with("==> ") && line.ends_with(" <==") {
                let path = &line[4..line.len() - 4];
                current = (path != "/dev/null").then(|| path.to_string());
                continue;
            }
            let Some(path) = current.as_ref() else {
                continue;
            };
            if line.starts_with("\"source\"") {
                subagents.insert(path.clone());
            } else if !cwd.contains_key(path) {
                // The session's own folder comes first in its record.
                if let Some(value) = Self::json_value(line, "cwd").filter(|value| !value.is_empty())
                {
                    cwd.insert(path.clone(), value);
                }
            }
        }
        complete.then_some(AgentSessionScanCodexIndex {
            cwd,
            subagents,
            names,
        })
    }

    /// Working folders and names from Codex's records; subagents' logs leave
    /// the list, as Codex itself lists them under the session they worked
    /// for.
    pub fn apply_codex_index(
        index: &AgentSessionScanCodexIndex,
        to: &[AgentSession],
        home: &AgentHome,
    ) -> Vec<AgentSession> {
        let prefix = if home.path.ends_with('/') {
            home.path.clone()
        } else {
            format!("{}/", home.path)
        };
        to.iter()
            .filter_map(|session| {
                let relative = session.path.strip_prefix(&prefix).unwrap_or(&session.path);
                if index.subagents.contains(relative) {
                    return None;
                }
                Some(AgentSession {
                    cwd: index
                        .cwd
                        .get(relative)
                        .cloned()
                        .or_else(|| session.cwd.clone()),
                    title: index
                        .names
                        .get(&session.id)
                        .cloned()
                        .or_else(|| session.title.clone()),
                    ..session.clone()
                })
            })
            .collect()
    }

    /// Decodes `"key":"value"`. `cut` may have ended the value mid-string, so
    /// a broken tail is dropped until what is left decodes.
    pub fn json_value(line: &str, key: &str) -> Option<String> {
        let rest = line.strip_prefix(&format!("\"{key}\":"))?;
        // Claude Code writes compact JSON; another writer may put a space
        // after the colon.
        let mut literal = AgentText::trim_spaces(rest);
        if !literal.starts_with('"') {
            return None;
        }
        if let Some(value) = Self::decode(literal) {
            return Some(value);
        }
        // `cut` counts bytes in a C locale and can split a character.
        while let Some(shorter) = literal.strip_suffix('\u{FFFD}') {
            literal = shorter;
        }
        // Cut short: close the string, backing off over a split escape.
        for _ in 0..8 {
            let shorter = AgentText::drop_last(literal);
            if shorter.is_empty() {
                continue;
            }
            if let Some(value) = Self::decode(&format!("{literal}\"")) {
                return Some(format!("{value}…"));
            }
            literal = shorter;
        }
        None
    }

    fn decode(literal: &str) -> Option<String> {
        let parsed = Json::parse(&format!("[{literal}]")).ok()?;
        let items = parsed.as_array()?;
        if items.iter().any(|item| item.as_str().is_none()) {
            return None;
        }
        let value = items.first()?.as_str()?;
        // Foundation refuses half of a surrogate pair (an escape `cut`
        // split). The JSON reader turns one into U+FFFD, so the literal
        // itself is looked at.
        if Self::has_lone_surrogate(literal) {
            return None;
        }
        Some(value.to_string())
    }

    /// Whether the JSON string `literal` starts with holds half of a
    /// surrogate pair, read as the JSON reader reads it: `\u` and four
    /// characters for one UTF-16 unit.
    fn has_lone_surrogate(literal: &str) -> bool {
        let mut units: Vec<u16> = Vec::new();
        let mut chars = literal.chars().skip(1);
        let mut buffer = [0u16; 2];
        while let Some(ch) = chars.next() {
            match ch {
                '"' => break,
                '\\' => match chars.next() {
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        match json::hex_unit(&hex) {
                            Some(unit) => units.push(unit),
                            None => return false,
                        }
                    }
                    Some(escaped) => units.extend_from_slice(escaped.encode_utf16(&mut buffer)),
                    None => break,
                },
                _ => units.extend_from_slice(ch.encode_utf16(&mut buffer)),
            }
        }
        char::decode_utf16(units).any(|unit| unit.is_err())
    }

    /// Splits at spaces, at most `max_splits` times: empty fields are skipped,
    /// and after the last split the rest is kept whole, spaces included (a
    /// file name may hold them).
    fn fields(text: &str, max_splits: usize) -> Vec<String> {
        let bytes = text.as_bytes();
        let mut result = Vec::new();
        let mut start = 0;
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] != b' ' {
                index += 1;
                continue;
            }
            let appended = index > start;
            if appended {
                result.push(text[start..index].to_string());
            }
            index += 1;
            start = index;
            if appended && result.len() == max_splits {
                break;
            }
        }
        if start < bytes.len() {
            result.push(text[start..].to_string());
        }
        result
    }

    /// Only what `stat` prints; `1d` or ` 1` are not taken.
    fn seconds(text: &str) -> Option<f64> {
        // Rust also reads "inf" and "nan".
        text.parse().ok().filter(|_| !text.contains(['n', 'N']))
    }

    fn size(text: &str) -> Option<i64> {
        text.parse().ok()
    }

    // Projects

    /// Sessions by project, newest project first. A Codex session whose
    /// working folder is not known is in none: its log's folder is a day.
    pub fn projects(sessions: &[AgentSession]) -> Vec<AgentProject> {
        let mut groups: IndexMap<String, Vec<AgentSession>> = IndexMap::new();
        for session in sessions {
            if !session.has_project() {
                continue;
            }
            groups
                .entry(session.project_key())
                .or_default()
                .push(session.clone());
        }
        groups
            .into_iter()
            .map(|(key, members)| {
                let cwd = members.iter().find_map(|member| member.cwd.clone());
                AgentProject {
                    name: Self::project_name(cwd.as_deref(), &key),
                    key,
                    cwd,
                    sessions: members,
                }
            })
            .collect()
    }

    /// The working folder's name. Claude Code's folder name is the path with
    /// every separator turned into a dash, which cannot be turned back, so
    /// without a known path the whole encoded name is shown.
    pub fn project_name(cwd: Option<&str>, key: &str) -> String {
        if let Some(cwd) = cwd.filter(|cwd| !cwd.is_empty()) {
            let name = AgentPath::last_component(cwd);
            return if name.is_empty() {
                cwd.to_string()
            } else {
                name
            };
        }
        let folder = AgentPath::last_component(key);
        match folder.strip_prefix('-') {
            Some(rest) => rest.to_string(),
            None => folder,
        }
    }
}

/// Hex digits in groups of 8, 4, 4, 4 and 12, with dashes between them.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// A folder as Codex records it, without one trailing slash.
fn without_trailing_slash(path: &str) -> &str {
    if path.len() > 1 {
        path.strip_suffix('/').unwrap_or(path)
    } else {
        path
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AgentSessionScanDetail {
    pub title: Option<String>,
    pub last_prompt: Option<String>,
    pub first_prompt: Option<String>,
    pub cwd: Option<String>,
}

/// What Codex records about its sessions besides the logs' names. Its logs
/// sit in a folder per day, so the folder says nothing about the project:
/// each log's first line, the session's own record, names the working folder
/// and says whether a subagent wrote the log. The names Codex shows for its
/// threads are in its thread index.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentSessionScanCodexIndex {
    /// Working folder by log path, relative to the home folder.
    pub cwd: IndexMap<String, String>,
    /// Logs written by subagents, by relative path. They are work done inside
    /// another session, and Codex shows them under that one.
    pub subagents: IndexSet<String>,
    /// Thread names by session id.
    pub names: IndexMap<String, String>,
}

/// Joins the logs with what Herdr says is running right now.
pub struct AgentLiveMatch;

impl AgentLiveMatch {
    pub fn r#match(
        sessions: &[AgentSession],
        agents: &[HerdrAgent],
        kind: AgentKind,
    ) -> AgentLiveMatchResult {
        let rows = sessions.iter().map(|session| AgentLiveMatchRow {
            id: &session.id,
            cwd: session.cwd.as_deref(),
            title: session.title.as_deref(),
        });
        Self::of(rows, agents, kind)
    }

    /// The same, from only what it compares.
    pub fn of<'a>(
        sessions: impl Iterator<Item = AgentLiveMatchRow<'a>>,
        agents: &[HerdrAgent],
        kind: AgentKind,
    ) -> AgentLiveMatchResult {
        let mut by_session: IndexMap<String, HerdrAgent> = IndexMap::new();
        let mut unmatched = Vec::new();
        let mut known: IndexMap<&str, AgentLiveMatchRow> = IndexMap::new();
        for session in sessions {
            known.entry(session.id).or_insert(session);
        }
        for agent in agents {
            if agent.kind() != Some(kind) {
                continue;
            }
            if let Some(session_id) = &agent.session_id {
                // The log may not be listed yet (a session started seconds
                // ago); the id is still the truth.
                by_session.insert(session_id.to_lowercase(), agent.clone());
                continue;
            }
            let path_id = agent.session_path.as_deref().and_then(|path| {
                AgentSessionScan::session_id_of_file(&AgentPath::last_component(path))
            });
            if let Some(path_id) = path_id {
                by_session.insert(path_id, agent.clone());
                continue;
            }
            // No integration hook: Herdr knows the folder and the title only.
            // Claude Code shows the session title as its terminal title, so
            // folder plus title picks out one log; anything less is a guess.
            let candidates: Vec<&str> = known
                .values()
                .filter(|session| {
                    !by_session.contains_key(session.id)
                        && agent.cwd.is_some()
                        && session.cwd == agent.cwd.as_deref()
                        && agent.title.is_some()
                        && session.title == agent.title.as_deref()
                })
                .map(|session| session.id)
                .collect();
            if let [only] = candidates[..] {
                by_session.insert(only.to_string(), agent.clone());
            } else {
                unmatched.push(agent.clone());
            }
        }
        AgentLiveMatchResult {
            by_session,
            unmatched,
        }
    }
}

/// What telling a running agent's log apart needs of a session.
#[derive(Debug, Clone, Copy)]
pub struct AgentLiveMatchRow<'a> {
    pub id: &'a str,
    pub cwd: Option<&'a str>,
    pub title: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentLiveMatchResult {
    /// Running agents by the id of the session they are in.
    pub by_session: IndexMap<String, HerdrAgent>,
    /// Running agents whose log could not be told apart.
    pub unmatched: Vec<HerdrAgent>,
}

/// The few path methods the agent code leans on, `/` only, as on a server.
/// Like them, the results have no doubled or trailing slashes.
pub struct AgentPath;

impl AgentPath {
    /// What follows the last `/`, as written; all of a path without one.
    pub fn name(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
    }

    pub fn last_component(path: &str) -> String {
        let clean = Self::standardized(path);
        if clean == "/" {
            return clean;
        }
        match clean.rfind('/') {
            Some(slash) => clean[slash + 1..].to_string(),
            None => clean,
        }
    }

    pub fn deleting_last_component(path: &str) -> String {
        let clean = Self::standardized(path);
        match clean.rfind('/') {
            Some(slash) => Self::standardized(&clean[..=slash]),
            None => String::new(),
        }
    }

    /// A leading dot is a hidden file's name, not the start of an extension,
    /// and Foundation takes neither nothing nor text with a space for one.
    pub fn deleting_extension(path: &str) -> String {
        let clean = Self::standardized(path);
        let Some(dot) = clean.rfind('.') else {
            return clean;
        };
        let name_start = clean.rfind('/').map_or(0, |slash| slash + 1);
        let is_extension = dot > name_start && dot < clean.len() - 1 && !clean[dot..].contains(' ');
        if is_extension {
            clean[..dot].to_string()
        } else {
            clean
        }
    }

    /// Foundation's `removingPercentEncoding`: None for a `%` without two hex
    /// digits, or bytes that are not UTF-8.
    pub fn percent_decoded(text: &str) -> Option<String> {
        if !text.contains('%') {
            return Some(text.to_string());
        }
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] == b'%' {
                if at + 2 >= bytes.len() {
                    return None;
                }
                let high = Self::hex_digit(bytes[at + 1] as char);
                let low = Self::hex_digit(bytes[at + 2] as char);
                if high < 0 || low < 0 {
                    return None;
                }
                out.push(((high << 4) | low) as u8);
                at += 3;
            } else {
                out.push(bytes[at]);
                at += 1;
            }
        }
        String::from_utf8(out).ok()
    }

    /// An ASCII hex digit's value; -1 for anything else.
    pub fn hex_digit(char: char) -> i32 {
        match char {
            '0'..='9' => char as i32 - '0' as i32,
            'a'..='f' => char as i32 - 'a' as i32 + 10,
            'A'..='F' => char as i32 - 'A' as i32 + 10,
            _ => -1,
        }
    }

    pub fn appending(path: &str, component: &str) -> String {
        if path.is_empty() {
            Self::standardized(component)
        } else if component.is_empty() {
            Self::standardized(path)
        } else {
            Self::standardized(&format!("{path}/{component}"))
        }
    }

    pub(crate) fn standardized(path: &str) -> String {
        let mut single = String::with_capacity(path.len());
        for ch in path.chars() {
            if ch == '/' && single.ends_with('/') {
                continue;
            }
            single.push(ch);
        }
        if single.len() > 1 && single.ends_with('/') {
            single.pop();
        }
        single
    }
}
