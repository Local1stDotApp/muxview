use crate::prelude::*;

/// Grok Build 2 keeps each conversation in a SQLite database of its own,
/// `agent-host/sessions/<id>/session.sqlite`, in place of the
/// `chat_history.jsonl` of Grok Build 1 (Grok 2 moves an older session over
/// when it is opened, under the same id). Beside it `meta.json` names the
/// session, its folder and its title; that is the file a list knows the
/// session by, as it is written anew after every turn.
///
/// The database holds blobs under their SHA-256, and only ever gains some, so
/// its row numbers serve as a log's offsets do: a first look reads the newest
/// rows, the next ones only what came since, and scrolling up what is before
/// (`GrokStoreLog`). What the conversation is made of says the newest root
/// blob, a protobuf record that names the turns; a turn names its message and
/// its steps. Checked with Grok Build 2.0.25.
pub struct GrokStore;

impl GrokStore {
    /// The folder of each session, from Grok's own.
    pub const FOLDERS: &str = "agent-host/sessions/";

    pub const LISTED_FILE: &str = "meta.json";

    /// Written by Grok's screen for each session it opens. A subagent's
    /// session has none; Grok lists that one under the session that started
    /// it.
    pub const OPENED_FILE: &str = "grok-last-active-at";

    /// The longest blob read whole; of a longer one, its start.
    const BLOB_BYTES: i32 = 256 * 1024;

    /// A tool's step holds the files it changed, whole. What the transcript
    /// needs of it, the call's id, is at one end or the other.
    const STEP_HEAD: i32 = 2048;
    const STEP_TAIL: i32 = 256;

    /// Whether `path` is a session of Grok Build 2, as a list knows it.
    pub fn holds(path: &str) -> bool {
        Self::id(path).is_some()
    }

    /// The session's id, from the path of its `meta.json` or of another file
    /// beside it.
    pub fn id(path: &str) -> Option<String> {
        let at = path.rfind(Self::FOLDERS)?;
        if at > 0 && !path[..at].ends_with('/') {
            return None;
        }
        let mut rest = path[at + Self::FOLDERS.len()..].split('/');
        let id = AgentSessionScan::uuid(rest.next()?)?;
        (rest.next()? == Self::LISTED_FILE && rest.next().is_none()).then_some(id)
    }

    /// The files a list asks for, from Grok's folder.
    pub fn listed_glob() -> String {
        format!(
            "{0}*/{1} {0}*/{2}",
            Self::FOLDERS,
            Self::LISTED_FILE,
            Self::OPENED_FILE
        )
    }

    /// The session's id, for a line of the list that only says Grok's screen
    /// opened it.
    pub fn opened(relative_path: &str) -> Option<String> {
        let rest = relative_path.strip_prefix(Self::FOLDERS)?;
        let (id, file) = rest.split_once('/')?;
        (file == Self::OPENED_FILE).then(|| AgentSessionScan::uuid(id))?
    }

    fn database(path: &str) -> String {
        format!(
            "{}/session.sqlite",
            AgentPath::deleting_last_component(path)
        )
    }

    // ---- Reading the database ----

    /// `xf_sql <database> <query>`: prints the first column of what the query
    /// finds, a row a line, and changes nothing. A server may have no
    /// `sqlite3`; most then have Python, and Grok brings a Node of its own.
    /// While Grok runs, its journal (`-wal`) is read along; without one the
    /// file is opened as one that never changes, as SQLite would otherwise
    /// want to write files of its own next to it. `xf-no-sqlite` without any
    /// of the three.
    pub fn shell() -> String {
        const PYTHON: &str = "import sqlite3,sys\nfor r in sqlite3.connect(sys.argv[1],uri=True).execute(sys.argv[2]): print(r[0])";
        const NODE: &str = r#"const s=require("node:sqlite"),d=new s.DatabaseSync(process.argv[1],{readOnly:true});for(const r of d.prepare(process.argv[2]).iterate())console.log(Object.values(r)[0])"#;
        [
            r#"xf_sql() { u=$(printf '%s' "$1" | sed -e 's/%/%25/g' -e 's/?/%3f/g' -e 's/#/%23/g');"#,
            r#" if [ -e "$1-wal" ]; then u="file:$u?mode=ro"; else u="file:$u?immutable=1"; fi;"#,
            r#" if command -v sqlite3 >/dev/null 2>&1; then sqlite3 -batch -init /dev/null -noheader -list -cmd '.timeout 2000' "$u" "$2" 2>/dev/null </dev/null;"#,
            r#" elif command -v python3 >/dev/null 2>&1; then python3 -I -c "#,
            &AgentShell::quote(PYTHON),
            r#" "$u" "$2" 2>/dev/null;"#,
            r#" else for n in "${1%/agent-host/*}"/runtime/*/node/bin/node; do [ -x "$n" ] && break; done; [ -x "$n" ] || { echo xf-no-sqlite; return; }; "$n" --no-warnings -e "#,
            &AgentShell::quote(NODE),
            r#" "$u" "$2" 2>/dev/null; fi; }"#,
        ]
        .concat()
    }

    /// The root blob's name, from the record Grok keeps of the session.
    const ROOT: &str = concat!(
        r#"(select case when instr(cast(value as text),'"latestRootBlobIdHex":"')>0 "#,
        r#"then substr(cast(value as text),instr(cast(value as text),'"latestRootBlobIdHex":"')+23,64) "#,
        r#"else '' end from ItemTable where key='agentHost:sessionManifest')"#
    );

    /// The blobs a transcript is made of, newest first, as
    /// `xf-b <row> <name> <flags> <hex>`, then `xf-all`. Of what the database
    /// holds these are left out: the roots before the newest one (one is
    /// written at every step), a turn as it was before its newest step, and
    /// the messages as the model gets them, but for the tools' calls and
    /// results. Whatever this leaves out by mistake is asked for by name
    /// (`GrokStoreAsk::Named`).
    ///
    /// Flag `e` marks a tool's result that is an error; `c` a step cut in the
    /// middle. The copy of a result that Grok keeps for its own screen is not
    /// sent, so such a message ends early (`GrokStoreLog::message`).
    fn blobs(range: &str) -> String {
        let blob = |text: &str| format!("cast('{text}' as blob)");
        let error = blob(r#""isError":true"#);
        let copy = blob(r#","experimental_content":["#);
        let call = blob(r#""type":"tool-call""#);
        let result = blob(r#""type":"tool-result""#);
        let role = blob(r#"{"role":""#);
        let (limit, head, tail) = (Self::BLOB_BYTES, Self::STEP_HEAD, Self::STEP_TAIL);
        // A turn: a message whose first field, a blob's name, follows the
        // header (`o`), and then a step's name, the request or the message's
        // id. A sentence of 32 letters has a time there instead.
        [
            "with b as (select rowid r, substr(key,14) k, value v,",
            " case when substr(value,2,1)<x'80' then 3 when substr(value,3,1)<x'80' then 4 else 5 end o",
            " from cursorDiskKV where substr(key,1,13)='agentKv:blob:' and ",
            range,
            "), t as (select *, (substr(v,1,1)=x'0A' and substr(v,o,2)=x'0A20'",
            " and substr(v,o+34,1) in (x'12',x'1A',x'52')) z from b)",
            " select * from (select 'xf-b '||r||' '||k||' '||",
            &format!("case when substr(v,1,9)={role} and instr(v,{error})>0 then 'e' "),
            &format!("when substr(v,1,1)=x'12' and length(v)>{limit} then 'c' else '-' end||' '||"),
            &format!("case when substr(v,1,1)=x'12' and length(v)>{limit}"),
            &format!(" then hex(substr(v,1,{head}))||hex(substr(v,-{tail}))"),
            &format!(" when substr(v,1,9)={role} and instr(v,{copy})>0"),
            &format!(" then hex(substr(v,1,min({limit},instr(v,{copy})-1)))"),
            &format!(" else hex(substr(v,1,{limit})) end"),
            " from t where (substr(v,1,1) in (x'0A',x'12',x'1A')",
            &format!(" or (substr(v,1,9)={role} and (instr(v,{call})>0 or instr(v,{result})>0)))"),
            " and not (substr(v,1,2)=x'0A20' and substr(v,35,2)=x'0A20')",
            " and (not z or r in (select max(r) from t where z group by substr(v,o+2,32)))",
            " order by r desc limit -1) union all select 'xf-all'",
        ]
        .concat()
    }

    /// The script for `AgentRemote::run_packed` that answers `ask` for the
    /// session at `path`. `xf-missing` where there is no database,
    /// `xf-no-sqlite` where nothing on the server reads one; else the lines
    /// of the queries, as many of them as fit in `bytes`, and `xf-end`.
    pub fn script(path: &str, ask: &GrokStoreAsk, bytes: Option<i64>) -> Vec<String> {
        let root = Self::ROOT;
        let named = |names: &str| {
            format!(
                "select 'xf-b 0 '||substr(key,14)||' - '||hex(substr(value,1,{})) from cursorDiskKV where key in ({names})",
                Self::BLOB_BYTES * 4
            )
        };
        let newest_root = format!("select 'xf-root '||{root}");
        let query = match ask {
            GrokStoreAsk::Newest => [
                newest_root,
                named(&format!("'agentKv:blob:'||{root}")),
                format!("select * from ({})", Self::blobs("1")),
            ]
            .join(" union all "),
            GrokStoreAsk::Since { root: known, row } => [
                newest_root,
                format!("select 'xf-at '||substr(key,14) from cursorDiskKV where rowid={row}"),
                named(&format!(
                    "select 'agentKv:blob:'||{root} where {root}<>'{}'",
                    Self::name(known)
                )),
                format!("select * from ({})", Self::blobs(&format!("rowid>{row}"))),
            ]
            .join(" union all "),
            GrokStoreAsk::Before { row } => Self::blobs(&format!("rowid<{row}")),
            GrokStoreAsk::Between { from, before } => {
                Self::blobs(&format!("rowid>={from} and rowid<{before}"))
            }
            GrokStoreAsk::Named { names } => {
                let names = names
                    .iter()
                    .map(|name| format!("'agentKv:blob:{}'", Self::name(name)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{} union all select 'xf-all'", named(&names))
            }
            GrokStoreAsk::Mention { text, before } => format!(
                "select 'xf-at '||max(rowid) from cursorDiskKV where rowid<{before} and {}",
                Self::mentions(text)
            ),
        };
        vec![
            AgentShell::PATH_EXPORT.to_string(),
            Self::shell(),
            format!("d={}", AgentShell::quote(&Self::database(path))),
            r#"[ -f "$d" ] || { echo xf-missing; exit 0; }"#.to_string(),
            format!(
                "xf_sql \"$d\" {}{}",
                AgentShell::quote(&query),
                bytes.map_or(String::new(), |bytes| format!(
                    " | head -c {}",
                    bytes.max(1)
                ))
            ),
            "echo; echo xf-end".to_string(),
        ]
    }

    /// A blob's name with nothing in it but hex digits, so it can go into a
    /// query as it is.
    fn name(name: &str) -> String {
        name.chars().filter(char::is_ascii_hexdigit).collect()
    }

    /// Whether a row is a message that holds `text` as the conversation shows
    /// it: the person's, the agent's, a call or a result. Letters' case
    /// counts only where it does in a session search.
    fn mentions(text: &str) -> String {
        let literal = AgentSessionSearch::json_escaped(text.trim()).replace('\'', "''");
        let value = "cast(value as text)";
        let found = if AgentSessionSearch::ignores_case(text.trim()) {
            format!("instr(lower({value}),lower('{literal}'))>0")
        } else {
            format!("instr({value},'{literal}')>0")
        };
        format!(
            "substr(value,1,9)=cast('{{\"role\":\"' as blob) and {found} and (substr(value,10,4)<>cast('user' as blob) or instr(value,cast('<user_query>' as blob))>0) and substr(value,10,6)<>cast('system' as blob)"
        )
    }

    /// The lines of `AgentSessionSearch::script` for sessions kept this way:
    /// for each that holds `query`, `xf-hit <path>` and its newest messages
    /// that do, as Grok keeps them (`xf-line {"role":…}`, see `message_lines`).
    pub fn search_lines(query: &str, paths: &[String]) -> Vec<String> {
        if paths.is_empty() {
            return Vec::new();
        }
        let of = |tool: bool, prefix: &str| {
            format!(
                "select l from (select rowid r, '{prefix} '||cast(value as text) l from cursorDiskKV where {} and {}(substr(value,10,4)=cast('tool' as blob) or instr(value,cast('\"type\":\"tool-call\"' as blob))>0) and length(value)<={} order by r desc limit {}) order by r",
                Self::mentions(query),
                if tool { "" } else { "not " },
                AgentSessionSearch::LINE_LIMIT,
                AgentSessionSearch::LINES_PER_HIT
            )
        };
        let query = format!(
            "select * from ({}) union all select * from ({})",
            of(false, "xf-line"),
            of(true, "xf-tool")
        );
        let files = paths
            .iter()
            .map(|path| AgentShell::quote(path))
            .collect::<Vec<_>>()
            .join(" ");
        vec![
            Self::shell(),
            format!("s={}", AgentShell::quote(&query)),
            format!(
                r#"for f in {files}; do l=$(xf_sql "${{f%/*}}/session.sqlite" "$s"); [ -n "$l" ] && printf 'xf-hit %s\n%s\n' "$f" "$l"; done"#
            ),
        ]
    }

    /// A message as Grok Build 2 keeps it for the model
    /// (`{"role":"assistant","content":[…]}`), as lines of a chat log of Grok
    /// Build 1, which the transcript's scanner reads. Empty for anything else.
    pub fn message_lines(message: &str) -> Vec<Json> {
        let Ok(message) = Json::parse(message) else {
            return Vec::new();
        };
        let words = |kind: &str| {
            Self::parts(&message)
                .iter()
                .filter(|part| part.get("type").and_then(Json::as_str) == Some(kind))
                .filter_map(|part| part.get("text").and_then(Json::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let text = words("text");
        let role = message.get("role").and_then(Json::as_str);
        match role {
            Some("user") => {
                let plain = message.get("content").and_then(Json::as_str);
                vec![object(vec![
                    ("type", "user".into()),
                    ("content", plain.unwrap_or(&text).into()),
                ])]
            }
            Some("assistant") => {
                let mut lines = Vec::new();
                let thought = words("reasoning");
                if !thought.is_empty() {
                    lines.push(Self::thought(thought, None));
                }
                if !text.is_empty() {
                    lines.push(object(vec![
                        ("type", "assistant".into()),
                        ("content", text.into()),
                    ]));
                }
                lines.extend(
                    GrokStoreCall::all(&message)
                        .into_iter()
                        .map(|(_, call)| call.line(None)),
                );
                lines
            }
            Some("tool") => GrokStoreResult::all(&message, false)
                .into_iter()
                .map(|(_, result)| result.line())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn thought(text: String, at: Option<i64>) -> Json {
        let summary = object(vec![("type", "summary_text".into()), ("text", text.into())]);
        timed(
            vec![
                ("type", "reasoning".into()),
                ("summary", Json::Array(vec![summary])),
            ],
            at,
        )
    }

    /// The parts of a message's content.
    fn parts(message: &Json) -> &[Json] {
        message
            .get("content")
            .and_then(Json::as_array)
            .unwrap_or_default()
    }
}

/// What to read of a session's database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrokStoreAsk {
    /// The conversation's end.
    Newest,
    /// What came after `row`, and the root blob when it is another than
    /// `root`.
    Since {
        root: String,
        row: i64,
    },
    /// The blobs before `row`, the newest of them first.
    Before {
        row: i64,
    },
    Between {
        from: i64,
        before: i64,
    },
    Named {
        names: Vec<String>,
    },
    /// The newest message before `row` that holds `text`.
    Mention {
        text: String,
        before: i64,
    },
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// A tool's call, as the model made it.
#[derive(Debug, Clone, PartialEq)]
struct GrokStoreCall {
    name: String,
    arguments: Json,
}

impl GrokStoreCall {
    /// The calls of a message, by id.
    fn all(message: &Json) -> Vec<(String, GrokStoreCall)> {
        GrokStore::parts(message)
            .iter()
            .filter(|part| part.get("type").and_then(Json::as_str) == Some("tool-call"))
            .filter_map(|part| {
                let id = part.get("toolCallId").and_then(Json::as_str)?;
                Some((
                    id.to_string(),
                    GrokStoreCall {
                        name: part.get("toolName").and_then(Json::as_str)?.to_string(),
                        arguments: part.get("args").cloned().unwrap_or(Json::Null),
                    },
                ))
            })
            .collect()
    }

    fn line(self, at: Option<i64>) -> Json {
        let call = object(vec![
            ("name", self.name.into()),
            ("arguments", self.arguments),
        ]);
        timed(
            vec![
                ("type", "assistant".into()),
                ("content", "".into()),
                ("tool_calls", Json::Array(vec![call])),
            ],
            at,
        )
    }
}

/// What a tool's call gave back.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GrokStoreResult {
    text: String,
    failed: bool,
}

impl GrokStoreResult {
    /// The results of a message, by the call's id.
    fn all(message: &Json, failed: bool) -> Vec<(String, GrokStoreResult)> {
        GrokStore::parts(message)
            .iter()
            .filter(|part| part.get("type").and_then(Json::as_str) == Some("tool-result"))
            .filter_map(|part| {
                let id = part.get("toolCallId").and_then(Json::as_str)?;
                let result = part.get("result").unwrap_or(&Json::Null);
                let text = match result {
                    // What a search found, folder by folder.
                    Json::String(text) if text.starts_with("<workspace_result") => {
                        SessionTranscriptScanner::unwrapping("workspace_result", text)
                    }
                    Json::String(text) => text.clone(),
                    Json::Null => String::new(),
                    other => other.to_string(),
                };
                Some((id.to_string(), GrokStoreResult { text, failed }))
            })
            .collect()
    }

    fn line(self) -> Json {
        object(vec![
            ("type", "tool_result".into()),
            ("content", self.text.into()),
            ("is_error", self.failed.into()),
        ])
    }
}

/// A line of the log, with its time.
fn timed(mut fields: Vec<(&str, Json)>, at: Option<i64>) -> Json {
    if let Some(at) = at.and_then(chrono::DateTime::from_timestamp_millis) {
        fields.push(("timestamp", at.to_rfc3339().into()));
    }
    object(fields)
}

/// A session of Grok Build 2 as far as it was read: a stretch of the
/// database's rows up to its newest one, and the blobs found in it.
#[derive(Debug, Clone, Default)]
pub struct GrokStoreLog {
    root: String,
    /// The rows read: from `first` to `last`, whose blob is `last_name`.
    first: i64,
    last: i64,
    last_name: String,
    /// Nothing is before the rows read.
    from_start: bool,
    /// The records, by name.
    records: HashMap<String, Vec<u8>>,
    calls: HashMap<String, GrokStoreCall>,
    results: HashMap<String, GrokStoreResult>,
    /// Names the database does not hold.
    absent: HashSet<String>,
}

impl GrokStoreLog {
    /// How many blobs are asked for by name at once.
    const NAMES: usize = 400;

    /// How much of a long way back is read at once.
    const STRETCH_BYTES: i64 = 16 * 1024 * 1024;

    /// Reads the conversation's end, `bytes` of it, or more when no blob fits
    /// in that. None where there is no database.
    pub fn newest(
        path: &str,
        bytes: i64,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<Option<GrokStoreLog>> {
        let mut bytes = bytes;
        loop {
            let Some(reply) = GrokStoreReply::ask(path, &GrokStoreAsk::Newest, Some(bytes), run)?
            else {
                return Ok(None);
            };
            let mut log = GrokStoreLog {
                root: reply.root.clone().ok_or(AgentError::BadReply)?,
                ..Default::default()
            };
            let rows = reply.rows();
            if rows.is_none() && !reply.all {
                // Not one of them fitted.
                bytes = bytes.saturating_mul(4);
                continue;
            }
            log.from_start = reply.all;
            if let Some((first, last, name)) = rows {
                (log.first, log.last, log.last_name) = (first, last, name);
            }
            log.take(reply);
            log.fill(path, run)?;
            return Ok(Some(log));
        }
    }

    /// Reads what came since the last look.
    pub fn read_since(
        &mut self,
        path: &str,
        bytes: i64,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<GrokStoreSince> {
        let ask = GrokStoreAsk::Since {
            root: self.root.clone(),
            row: self.last,
        };
        let Some(reply) = GrokStoreReply::ask(path, &ask, Some(bytes), run)? else {
            return Ok(GrokStoreSince::Missing);
        };
        // Rows with other blobs than the ones read: written anew. And more
        // than was read at once: a gap would be left.
        if (self.last > 0 && reply.at.as_deref() != Some(self.last_name.as_str())) || !reply.all {
            return Ok(GrokStoreSince::Anew);
        }
        let root = reply.root.clone().ok_or(AgentError::BadReply)?;
        let rows = reply.rows();
        if root == self.root && rows.is_none() {
            return Ok(GrokStoreSince::Unchanged);
        }
        if let Some((first, last, name)) = rows {
            if self.last == 0 {
                self.first = first;
            }
            (self.last, self.last_name) = (last, name);
        }
        self.root = root;
        self.take(reply);
        self.fill(path, run)?;
        Ok(GrokStoreSince::Read)
    }

    /// Reads back until more of the conversation shows, `bytes` at a time.
    pub fn read_before(
        &mut self,
        path: &str,
        bytes: i64,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<()> {
        let shown = self.reach();
        let mut bytes = bytes;
        while !self.from_start && self.reach() == shown {
            let ask = GrokStoreAsk::Before { row: self.first };
            let reply =
                GrokStoreReply::ask(path, &ask, Some(bytes), run)?.ok_or(AgentError::BadReply)?;
            match reply.rows() {
                Some((first, _, _)) => self.first = first,
                None if !reply.all => bytes = bytes.saturating_mul(4),
                None => {}
            }
            self.from_start = reply.all;
            self.take(reply);
            self.fill(path, run)?;
        }
        Ok(())
    }

    /// Reads back to the newest message before what was read that holds
    /// `text`, with what came before it for `context` rows. False when none
    /// does; nothing is read then.
    pub fn read_back_to(
        &mut self,
        path: &str,
        text: &str,
        context: i64,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<bool> {
        let ask = GrokStoreAsk::Mention {
            text: text.to_string(),
            before: self.first,
        };
        let reply = GrokStoreReply::ask(path, &ask, None, run)?.ok_or(AgentError::BadReply)?;
        let Some(at) = reply.at.and_then(|at| at.parse::<i64>().ok()) else {
            return Ok(false);
        };
        let from = at.saturating_sub(context).max(0);
        let mut bytes = Self::STRETCH_BYTES;
        while self.first > from {
            let ask = GrokStoreAsk::Between {
                from,
                before: self.first,
            };
            let reply =
                GrokStoreReply::ask(path, &ask, Some(bytes), run)?.ok_or(AgentError::BadReply)?;
            match reply.rows() {
                _ if reply.all => self.first = from,
                Some((first, _, _)) => self.first = first,
                None => bytes = bytes.saturating_mul(4),
            }
            self.take(reply);
        }
        self.from_start = from <= 1;
        self.fill(path, run)?;
        Ok(true)
    }

    /// Whether the conversation goes back further than what was read.
    pub fn has_earlier(&self) -> bool {
        !self.from_start && self.reach() != (0, 0)
    }

    fn take(&mut self, reply: GrokStoreReply) {
        for blob in reply.blobs {
            if blob.bytes.starts_with(b"{\"role\":") {
                let Some(message) = Self::message(&blob.bytes) else {
                    continue;
                };
                self.calls.extend(GrokStoreCall::all(&message));
                self.results
                    .extend(GrokStoreResult::all(&message, blob.error));
            } else {
                self.records.insert(blob.name, blob.bytes);
            }
        }
    }

    /// A message the server may have cut: before the second copy of a
    /// result, or inside a long one's text.
    fn message(bytes: &[u8]) -> Option<Json> {
        let text = String::from_utf8_lossy(bytes);
        let text = text.trim_end_matches('\u{FFFD}');
        ["", "}]}"]
            .iter()
            .find_map(|end| Json::parse_whole(&format!("{text}{end}")).ok())
            .or_else(|| {
                // An escape sequence has six characters at most.
                text.char_indices().rev().take(6).find_map(|(at, _)| {
                    ["\"}]}", "\"}}]}"]
                        .iter()
                        .find_map(|end| Json::parse_whole(&format!("{}{end}", &text[..at])).ok())
                })
            })
    }

    /// Asks by name for what the read part of the conversation lacks: a blob
    /// the script took for one that does not show, or one that is much older
    /// than the turn that names it.
    fn fill(&mut self, path: &str, run: &dyn AgentLogReaderRunner) -> Result<()> {
        // A turn's record names more.
        for _ in 0..4 {
            let names = self.lacking();
            if names.is_empty() {
                return Ok(());
            }
            for names in names.chunks(Self::NAMES) {
                let ask = GrokStoreAsk::Named {
                    names: names.to_vec(),
                };
                let reply =
                    GrokStoreReply::ask(path, &ask, None, run)?.ok_or(AgentError::BadReply)?;
                if !reply.all {
                    return Err(AgentError::BadReply);
                }
                self.take(reply);
            }
            for name in names {
                if !self.records.contains_key(&name) {
                    self.absent.insert(name);
                }
            }
        }
        Ok(())
    }

    fn lacking(&self) -> Vec<String> {
        let lacks = |name: &String| !self.records.contains_key(name) && !self.absent.contains(name);
        if lacks(&self.root) {
            return Vec::from_iter((!self.root.is_empty()).then(|| self.root.clone()));
        }
        let root = GrokStoreRoot::read(self.records.get(&self.root));
        let mut out: IndexSet<String> = IndexSet::new();
        let from = if self.from_start { 0 } else { self.reach().0 };
        let mut compactions = 0;
        for (at, name) in root.turns.iter().enumerate().skip(from) {
            let Some(record) = self.records.get(name) else {
                if lacks(name) {
                    out.insert(name.clone());
                }
                continue;
            };
            let turn = GrokStoreTurn::read(record);
            compactions += turn.compactions.len();
            let mut parts = Vec::from_iter(turn.message.clone());
            parts.extend(turn.steps.iter().cloned());
            if at == from && !self.from_start {
                // The read part begins inside this turn.
                let have = parts.iter().position(|name| !lacks(name));
                parts.drain(..have.unwrap_or(parts.len()));
            }
            out.extend(parts.into_iter().filter(|name| lacks(name)));
        }
        out.extend(
            root.summaries
                .iter()
                .rev()
                .take(compactions)
                .filter(|name| lacks(name))
                .cloned(),
        );
        out.into_iter().collect()
    }

    /// Where the read part of the conversation begins: a turn, counted from
    /// the first, and how many of its parts (its message, then its steps) are
    /// before it.
    fn reach(&self) -> (usize, usize) {
        let has = |name: &String| self.records.contains_key(name) || self.absent.contains(name);
        let root = GrokStoreRoot::read(self.records.get(&self.root));
        let read = root.turns.iter().rev().take_while(|name| has(name)).count();
        let mut from = root.turns.len() - read;
        // The newest turn is asked for by name when it is not among the rows.
        if read == 0 {
            return (from.saturating_sub(1), 0);
        }
        let parts_before = |at: usize| {
            let Some(record) = self.records.get(&root.turns[at]) else {
                return (0, 0);
            };
            let turn = GrokStoreTurn::read(record);
            let parts: Vec<&String> = turn.message.iter().chain(&turn.steps).collect();
            let mut before = parts
                .iter()
                .rposition(|name| !has(name))
                .map_or(0, |at| at + 1);
            // Grok writes a tool's call and result ahead of its step, so the
            // first one read may be without them.
            while !self.from_start
                && parts
                    .get(before)
                    .and_then(|name| self.records.get(*name))
                    .is_some_and(|step| self.is_without_result(step))
            {
                before += 1;
            }
            (before, parts.len())
        };
        // A turn whose record was read and none of its parts shows nothing.
        let (mut before, mut all) = parts_before(from);
        while before == all && all > 0 && from + 1 < root.turns.len() {
            from += 1;
            (before, all) = parts_before(from);
        }
        (from, before)
    }

    /// Whether `step` is a tool's whose call or result was not read.
    fn is_without_result(&self, step: &[u8]) -> bool {
        step.first() == Some(&0x12)
            && GrokRecord(step).bytes(2).is_some()
            && self
                .call(step)
                .is_none_or(|(id, _)| !self.results.contains_key(id))
    }

    // ---- The transcript ----

    /// What was read, as the transcript's scanner makes it of a chat log of
    /// Grok Build 1. None while it holds no conversation.
    pub fn transcript(&self) -> Option<SessionTranscript> {
        let (lines, ends) = self.lines();
        let mut bytes = Vec::new();
        for line in lines {
            bytes.extend_from_slice(line.to_string().as_bytes());
            bytes.push(b'\n');
        }
        let mut scanner = SessionTranscriptScanner::new();
        scanner.feed(&bytes);
        scanner.finish(Some(&ends), true)
    }

    fn lines(&self) -> (Vec<Json>, GrokTurnEnds) {
        let root = GrokStoreRoot::read(self.records.get(&self.root));
        let (from, before) = self.reach();
        let turns: Vec<(usize, GrokStoreTurn)> = root
            .turns
            .iter()
            .enumerate()
            .skip(from)
            .filter_map(|(at, name)| Some((at, GrokStoreTurn::read(self.records.get(name)?))))
            .collect();
        let compactions: usize = turns.iter().map(|(_, turn)| turn.compactions.len()).sum();
        let mut summaries = root
            .summaries
            .iter()
            .skip(root.summaries.len().saturating_sub(compactions));
        let mut out = Vec::new();
        let mut ends = GrokTurnEnds::default();
        let mut shown_calls: HashSet<&str> = HashSet::new();
        for (at, turn) in &turns {
            // How many of its parts are before the ones to show.
            let before = if *at == from { before } else { 0 };
            let message = turn
                .message
                .as_ref()
                .filter(|_| before == 0)
                .and_then(|name| self.records.get(name));
            let hidden = before.saturating_sub(usize::from(turn.message.is_some()));
            out.push(GrokStoreMessage::line(message, *at));
            if let Some((command, output)) = &turn.shell {
                out.extend(self.shell_lines(command, output));
            }
            for (number, name) in turn.steps.iter().enumerate() {
                if turn.compactions.contains(&(number as u64)) {
                    let compaction = self.compaction(summaries.next());
                    out.extend(compaction.filter(|_| number >= hidden));
                }
                if let Some(step) = self.records.get(name).filter(|_| number >= hidden) {
                    self.step_lines(step, turn, &mut shown_calls, &mut out);
                }
            }
            let last = turn.steps.len() as u64;
            for _ in turn.compactions.iter().filter(|&&count| count >= last) {
                out.extend(self.compaction(summaries.next()));
            }
            if let Some(end) = turn.end() {
                ends.by_prompt.entry(*at as i32).or_default().push(end);
            }
        }
        // The calls that run now: a step joins its turn when it is done.
        for pending in &root.pending {
            let Ok(message) = Json::parse(pending) else {
                continue;
            };
            for (id, call) in GrokStoreCall::all(&message) {
                if !shown_calls.contains(id.as_str()) {
                    out.push(call.line(None));
                }
            }
        }
        (out, ends)
    }

    fn step_lines<'a>(
        &'a self,
        step: &[u8],
        turn: &GrokStoreTurn,
        shown_calls: &mut HashSet<&'a str>,
        out: &mut Vec<Json>,
    ) {
        let fields = GrokRecord(step);
        if let Some(said) = fields.record(1) {
            let mut line = vec![
                ("type", Json::from("assistant")),
                ("content", said.text(1).into()),
            ];
            if let Some(model) = &turn.model {
                line.push(("model_id", model.into()));
            }
            if let Some(effort) = &turn.effort {
                line.push(("reasoning_effort", effort.into()));
            }
            out.push(timed(line, said.time(3).or(said.time(2))));
        } else if let Some(thought) = fields.record(3) {
            out.push(GrokStore::thought(thought.text(1), thought.time(3)));
        } else if step.first() == Some(&0x12) {
            // A tool's step, maybe cut in the middle: the call is found by
            // its id.
            let tool = fields.record(2);
            let at = tool.as_ref().and_then(|tool| tool.time(59));
            let Some((id, call)) = self.call(step) else {
                if let Some(call) = tool.and_then(|tool| tool.unknown_call()) {
                    out.push(call.line(at));
                }
                return;
            };
            shown_calls.insert(id);
            out.push(call.clone().line(at));
            if let Some(result) = self.results.get(id) {
                out.push(result.clone().line());
            }
        }
    }

    /// The call a tool's step is of. Its id is the step's field 57; in a
    /// session of Grok Build 1 that was moved over it is only among the
    /// call's own.
    fn call(&self, step: &[u8]) -> Option<(&str, &GrokStoreCall)> {
        const FIELD: &[u8] = &[0xCA, 0x03];
        let known = |id: &[u8]| {
            let (id, call) = self.calls.get_key_value(std::str::from_utf8(id).ok()?)?;
            Some((id.as_str(), call))
        };
        let mut rest = step;
        while let Some(at) = memchr::memmem::rfind(rest, FIELD) {
            let id = &step[at + FIELD.len()..];
            if let Some(found) = id
                .split_first()
                .and_then(|(&length, id)| known(id.get(..usize::from(length))?))
            {
                return Some(found);
            }
            rest = &rest[..at];
        }
        self.calls
            .iter()
            .find(|(id, _)| memchr::memmem::find(step, id.as_bytes()).is_some())
            .map(|(id, call)| (id.as_str(), call))
    }

    /// A command the person ran with `!`, as Grok's screen shows it.
    fn shell_lines(&self, command: &str, output: &str) -> Vec<Json> {
        let Some(command) = self.records.get(command) else {
            return Vec::new();
        };
        let call = GrokStoreCall {
            name: "Ran (user)".to_string(),
            arguments: object(vec![("command", GrokRecord(command).text(1).into())]),
        };
        let mut lines = vec![call.line(None)];
        if let Some(output) = self.records.get(output) {
            let output = GrokRecord(output);
            let text = [output.text(1), output.text(2)]
                .into_iter()
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            lines.push(
                GrokStoreResult {
                    text,
                    failed: output.number(3).is_some_and(|code| code != 0),
                }
                .line(),
            );
        }
        lines
    }

    /// What took the place of the conversation above it.
    fn compaction(&self, summary: Option<&String>) -> Option<Json> {
        let summary = GrokRecord(self.records.get(summary?)?).text(2);
        let summary = summary
            .trim_start()
            .trim_start_matches("[Previous conversation summary]:");
        // Where the whole conversation is, for the model.
        let summary = summary
            .split("\n### Transcript location:")
            .next()
            .unwrap_or_default();
        Some(object(vec![
            ("type", "user".into()),
            ("synthetic_reason", "compaction_meta".into()),
            ("content", summary.trim().into()),
        ]))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrokStoreSince {
    Missing,
    Unchanged,
    /// The database is not the one that was read, or too much came at once:
    /// it is to be read from its end again.
    Anew,
    Read,
}

/// What a script printed.
#[derive(Debug, Default)]
struct GrokStoreReply {
    root: Option<String>,
    at: Option<String>,
    blobs: Vec<GrokStoreBlob>,
    /// Everything asked for is there.
    all: bool,
}

#[derive(Debug)]
struct GrokStoreBlob {
    /// 0 for a blob asked for by name.
    row: i64,
    name: String,
    error: bool,
    bytes: Vec<u8>,
}

impl GrokStoreReply {
    /// None where there is no database. A look that falls together with Grok
    /// opening or closing it fails; the next one does not.
    fn ask(
        path: &str,
        ask: &GrokStoreAsk,
        bytes: Option<i64>,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<Option<GrokStoreReply>> {
        let script = GrokStore::script(path, ask, bytes);
        let first = Self::read(&run.run(&script)?, ask);
        if matches!(first, Err(AgentError::BadReply)) {
            return Self::read(&run.run(&script)?, ask);
        }
        first
    }

    fn read(output: &[u8], ask: &GrokStoreAsk) -> Result<Option<GrokStoreReply>> {
        let mut reply = GrokStoreReply::default();
        let mut ended = false;
        for line in output.split(|&byte| byte == b'\n') {
            let line = String::from_utf8_lossy(line);
            let mut words = line.split(' ');
            match words.next() {
                Some("xf-missing") => return Ok(None),
                Some("xf-no-sqlite") => {
                    return Err(AgentError::io(
                        "Reading this Grok session needs sqlite3 or python3 on the server",
                    ));
                }
                Some("xf-root") => {
                    reply.root = Some(words.next().unwrap_or_default().to_lowercase());
                }
                Some("xf-at") => reply.at = words.next().map(str::to_string),
                Some("xf-all") => reply.all = true,
                Some("xf-end") => ended = true,
                Some("xf-b") => {
                    // The last one may have been cut short: it is one with
                    // nothing after it, so it does not count.
                    let (Some(row), Some(name), Some(flags), Some(hex)) =
                        (words.next(), words.next(), words.next(), words.next())
                    else {
                        continue;
                    };
                    let Ok(row) = row.parse::<i64>() else {
                        continue;
                    };
                    reply.blobs.push(GrokStoreBlob {
                        row,
                        name: name.to_lowercase(),
                        error: flags == "e",
                        bytes: bytes_of(hex),
                    });
                }
                _ => {}
            }
        }
        let mention = matches!(ask, GrokStoreAsk::Mention { .. });
        if !ended || (reply.root.is_none() && reply.blobs.is_empty() && !reply.all && !mention) {
            return Err(AgentError::BadReply);
        }
        if !reply.all && reply.blobs.last().is_some_and(|blob| blob.row > 0) {
            reply.blobs.pop();
        }
        Ok(Some(reply))
    }

    /// The rows read: the first, the last and the last one's name. They come
    /// newest first.
    fn rows(&self) -> Option<(i64, i64, String)> {
        let mut rows = self.blobs.iter().filter(|blob| blob.row > 0);
        let last = rows.next()?;
        let first = rows.next_back().unwrap_or(last);
        Some((first.row, last.row, last.name.clone()))
    }
}

/// Two hex digits a byte; an odd last digit is left out.
fn bytes_of(hex: &str) -> Vec<u8> {
    let digit = |byte: u8| char::from(byte).to_digit(16).unwrap_or(0) as u8;
    hex.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[high, low]| digit(*high) << 4 | digit(*low))
        .collect()
}

/// The root blob: what the conversation is made of.
#[derive(Debug, Default)]
struct GrokStoreRoot {
    turns: Vec<String>,
    /// Messages with the calls that run now.
    pending: Vec<String>,
    /// The summaries that took the place of what was compacted.
    summaries: Vec<String>,
}

impl GrokStoreRoot {
    fn read(record: Option<&Vec<u8>>) -> GrokStoreRoot {
        let mut root = GrokStoreRoot::default();
        for (number, value) in record
            .map(|record| GrokRecord(record).fields())
            .unwrap_or_default()
        {
            match (number, value) {
                (4, GrokField::Bytes(message)) => {
                    root.pending
                        .push(String::from_utf8_lossy(message).into_owned());
                }
                (8, GrokField::Bytes(name)) => root.turns.push(hex_of(name)),
                (13, GrokField::Bytes(name)) => root.summaries.push(hex_of(name)),
                _ => {}
            }
        }
        root
    }
}

/// A turn: the person's message, or a report Grok wrote in their place, and
/// what the agent did about it. Or a command the person ran with `!`.
#[derive(Debug, Default)]
struct GrokStoreTurn {
    message: Option<String>,
    steps: Vec<String>,
    /// How many steps there were each time the conversation was compacted.
    compactions: Vec<u64>,
    /// The names of the command and of what it printed.
    shell: Option<(String, String)>,
    model: Option<String>,
    effort: Option<String>,
    started: Option<i64>,
    finished: Option<i64>,
    /// The state of the turn's run: 1 for one under way, 2 for one that came
    /// to its end, 4 for one that was stopped.
    state: Option<u64>,
    elapsed: Option<u64>,
    settled: Option<GrokStoreSettled>,
}

#[derive(Debug)]
struct GrokStoreSettled {
    /// 1 for a turn that came to its end, 2 for a stopped one, 3 for one that
    /// failed.
    outcome: u64,
    words: String,
    at: Option<i64>,
}

impl GrokStoreTurn {
    fn read(record: &[u8]) -> GrokStoreTurn {
        let mut turn = GrokStoreTurn::default();
        let record = GrokRecord(record);
        if let Some(shell) = record.record(2) {
            turn.shell = shell.bytes(1).map(hex_of).zip(shell.bytes(2).map(hex_of));
            return turn;
        }
        let Some(agent) = record.record(1) else {
            return turn;
        };
        for (number, value) in agent.fields() {
            match (number, value) {
                (1, GrokField::Bytes(name)) => turn.message = Some(hex_of(name)),
                (2, GrokField::Bytes(name)) => turn.steps.push(hex_of(name)),
                (17, GrokField::Bytes(run)) => {
                    let run = GrokRecord(run);
                    turn.state = run.number(2);
                    turn.started = run.time(3);
                    turn.finished = run.time(4);
                }
                (1000, GrokField::Bytes(kept)) => {
                    let kept = GrokRecord(kept);
                    turn.model = Some(kept.text(2)).filter(|model| !model.is_empty());
                    turn.elapsed = kept.number(4);
                    turn.settled = kept.record(5).map(|settled| GrokStoreSettled {
                        outcome: settled.number(2).unwrap_or(0),
                        words: settled.text(3),
                        at: settled.time(9),
                    });
                    turn.effort = kept
                        .fields()
                        .into_iter()
                        .filter(|(number, _)| *number == 6)
                        .filter_map(|(_, value)| match value {
                            GrokField::Bytes(setting) => Some(GrokRecord(setting)),
                            GrokField::Number(_) => None,
                        })
                        .find(|setting| setting.text(1) == "reasoning")
                        .map(|setting| setting.text(2))
                        .filter(|effort| !effort.is_empty() && effort != "default");
                }
                (1001, GrokField::Number(count)) => turn.compactions.push(count),
                (1001, GrokField::Bytes(counts)) => {
                    let mut rest = counts;
                    while let Some((count, after)) = varint(rest) {
                        turn.compactions.push(count);
                        rest = after;
                    }
                }
                _ => {}
            }
        }
        turn
    }

    /// How the turn ended, in the words of Grok's screen; None for one under
    /// way, and for one of Grok Build 1 that was moved over, which came
    /// without it.
    fn end(&self) -> Option<GrokTurnEndsEnd> {
        let took = self
            .elapsed
            .map(|ms| ms as f64)
            .or_else(|| Some((self.finished? - self.started?) as f64));
        let (reason, trigger) = match &self.settled {
            Some(settled) if settled.outcome == 3 => {
                return Some(GrokTurnEndsEnd {
                    text: Self::failure(&settled.words),
                    at_millis: settled.at,
                    failed: true,
                });
            }
            // "cancelled from grok TUI": a key at the desk, the apps' too.
            Some(settled) if settled.outcome == 2 => (
                "cancelled",
                settled.words.contains("grok TUI").then_some("ctrl_c"),
            ),
            Some(_) => ("end_turn", None),
            None if self.state == Some(2) => ("end_turn", None),
            None if self.state == Some(4) => ("cancelled", None),
            None => return None,
        };
        let (text, failed) = GrokTurnEnds::words(Some(reason), took, None, trigger, None);
        Some(GrokTurnEndsEnd {
            text,
            at_millis: self
                .settled
                .as_ref()
                .and_then(|settled| settled.at)
                .or(self.finished),
            failed,
        })
    }

    /// `API error (status 400 Bad Request): …` as the screen has it,
    /// `Bad request (400): …`.
    fn failure(words: &str) -> String {
        let named = || {
            let rest = words.strip_prefix("API error (status ")?;
            let (status, message) = rest.split_once("): ")?;
            let (code, name) = status.split_once(' ')?;
            let mut letters = name.chars();
            let first = letters.next()?;
            Some(format!(
                "{first}{} ({code}): {message}",
                letters.as_str().to_lowercase()
            ))
        };
        match words.trim() {
            "" => "Something went wrong".to_string(),
            words => named().unwrap_or_else(|| words.to_string()),
        }
    }
}

/// What a turn answers.
struct GrokStoreMessage;

impl GrokStoreMessage {
    /// The line of turn `at`. It is there for a message that was not read
    /// too, as it says where the turn begins.
    fn line(message: Option<&Vec<u8>>, at: usize) -> Json {
        let mut line = vec![("type", Json::from("user")), ("prompt_index", at.into())];
        let mut when = None;
        if let Some(message) = message.map(|message| GrokRecord(message)) {
            when = message.time(25);
            let text = message.text(1);
            if message.number(5) == Some(1) {
                line.push(("synthetic_reason", "task_completed".into()));
                line.push(("content", Self::report(&text).into()));
            } else {
                // The pictures that came along without a word in their place.
                let pictures = message.record(3).map_or(0, |context| {
                    context
                        .fields()
                        .iter()
                        .filter(|(number, _)| *number == 1)
                        .count()
                });
                let text = if text.trim().is_empty() {
                    vec!["[Image]"; pictures].join("\n")
                } else {
                    text
                };
                line.push((
                    "content",
                    format!("<user_query>\n{text}\n</user_query>").into(),
                ));
            }
        } else {
            line.push(("content", "".into()));
        }
        timed(line, when)
    }

    /// A report of work that finished: `Subagent completed: “Walk the beds”`
    /// and what it found. Grok writes it for the model as a list of fields.
    fn report(text: &str) -> String {
        let Some(task) = SessionTranscriptScanner::element("task", text) else {
            let plain = SessionTranscriptScanner::element("system_notification", text);
            return plain.unwrap_or_else(|| text.to_string()).trim().to_string();
        };
        let field = |name: &str| {
            task.split('\n')
                .find_map(|line| line.strip_prefix(name)?.strip_prefix(": "))
                .unwrap_or_default()
        };
        let mut kind = field("kind").to_string();
        if let Some(first) = kind.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        let status = match field("status") {
            "success" => "completed",
            "error" => "failed",
            other => other,
        };
        let head = format!("{kind} {status}: “{}”", field("title"));
        match task.split_once("\ndetail: ") {
            Some((_, detail)) if !detail.trim().is_empty() => {
                format!("{}\n{}", head.trim(), detail.trim())
            }
            _ => head.trim().to_string(),
        }
    }
}

/// A protobuf record, read field by field: the ones the transcript needs are
/// known by their numbers.
#[derive(Clone, Copy)]
struct GrokRecord<'a>(&'a [u8]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GrokField<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

impl<'a> GrokRecord<'a> {
    /// The fields up to the first that does not read as one.
    fn fields(self) -> Vec<(u64, GrokField<'a>)> {
        let mut out = Vec::new();
        let mut rest = self.0;
        while let Some((tag, after)) = varint(rest) {
            let (value, after) = match tag & 7 {
                0 => match varint(after) {
                    Some((number, after)) => (GrokField::Number(number), after),
                    None => break,
                },
                2 => {
                    let Some((length, after)) = varint(after) else {
                        break;
                    };
                    let Some((bytes, after)) = usize::try_from(length)
                        .ok()
                        .and_then(|length| after.split_at_checked(length))
                    else {
                        break;
                    };
                    (GrokField::Bytes(bytes), after)
                }
                wire @ (1 | 5) => {
                    let Some((bytes, after)) =
                        after.split_at_checked(if wire == 1 { 8 } else { 4 })
                    else {
                        break;
                    };
                    (GrokField::Bytes(bytes), after)
                }
                _ => break,
            };
            out.push((tag >> 3, value));
            rest = after;
        }
        out
    }

    fn bytes(self, number: u64) -> Option<&'a [u8]> {
        self.fields()
            .into_iter()
            .find_map(|(at, value)| match value {
                GrokField::Bytes(bytes) if at == number => Some(bytes),
                _ => None,
            })
    }

    fn record(self, number: u64) -> Option<GrokRecord<'a>> {
        self.bytes(number).map(GrokRecord)
    }

    fn text(self, number: u64) -> String {
        String::from_utf8_lossy(self.bytes(number).unwrap_or_default()).into_owned()
    }

    fn number(self, number: u64) -> Option<u64> {
        self.fields()
            .into_iter()
            .find_map(|(at, value)| match value {
                GrokField::Number(value) if at == number => Some(value),
                _ => None,
            })
    }

    /// Milliseconds since 1970.
    fn time(self, number: u64) -> Option<i64> {
        self.number(number)
            .and_then(|ms| i64::try_from(ms).ok())
            .filter(|&ms| ms > 0)
    }

    /// A tool's step whose call is not among the messages: the tool by its
    /// place in the record, with the first words of what it was given.
    fn unknown_call(self) -> Option<GrokStoreCall> {
        let (number, value) = self.fields().into_iter().next()?;
        let name = match number {
            1 => "Shell",
            3 => "Delete",
            4 => "Glob",
            5 => "Grep",
            8 => "Read",
            9 => "TodoWrite",
            12 => "Edit",
            18 => "WebSearch",
            19 => "Task",
            37 => "WebFetch",
            _ => "Tool",
        };
        let GrokField::Bytes(call) = value else {
            return None;
        };
        let given = GrokRecord(call).record(1).map(|given| given.text(1));
        Some(GrokStoreCall {
            name: name.to_string(),
            arguments: given.unwrap_or_default().into(),
        })
    }
}

/// A number as protobuf writes it, and what follows it.
fn varint(bytes: &[u8]) -> Option<(u64, &[u8])> {
    let mut value = 0u64;
    for (at, &byte) in bytes.iter().enumerate().take(10) {
        value |= u64::from(byte & 0x7F) << (7 * at);
        if byte < 0x80 {
            return Some((value, &bytes[at + 1..]));
        }
    }
    None
}

fn hex_of(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}
