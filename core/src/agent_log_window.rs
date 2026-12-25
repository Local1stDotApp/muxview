use crate::prelude::*;
use std::collections::VecDeque;
use std::io::Read;
use std::sync::{MutexGuard, PoisonError};

/// Reads a stretch of a session log on the server and sends back only whole
/// lines, without what the transcript never shows.
///
/// A Claude Code log runs to hundreds of megabytes: pasted screenshots and
/// files Claude read sit in it as base64, and every request is logged in
/// full. Here the server cuts the stretch at line breaks, drops the request
/// dumps, empties the base64 strings and (through `AgentRemote::run_packed`)
/// packs the rest with gzip.
///
/// Offsets are the log's own bytes, so a stretch read later joins the ones
/// before it exactly. The script is fixed text, byte for byte.
pub struct AgentLogRange;

impl AgentLogRange {
    /// Lines Claude Code writes for itself that the transcript skips (the
    /// scanner reads none of these types): the request dumps are a quarter of
    /// a long log. They begin with their type.
    pub const DROPPED_LINE_TYPES: &[&str] = &[
        "api-request",
        "file-history-",
        "last-prompt",
        "session-owner",
        "frame-link",
        "atis-latch",
        "cost-state",
        "mode\"",
    ];

    /// Keys whose long base64 values are emptied: pasted and read images, the
    /// signatures of thinking blocks and Codex's encrypted reasoning. The
    /// transcript names images and never shows the rest.
    pub const BASE64_KEYS: &[&str] = &["data", "signature", "base64", "encrypted_content"];

    /// The script for `AgentRemote::run_packed`: a header line
    /// `xf-range <start> <end> <size>`, then the filtered lines between those
    /// offsets. `end` None reads to the end of the file. A start inside a
    /// line moves to the next line; an end inside a line (the agent is
    /// writing it) moves back to the line's start. `xf-missing` when the file
    /// is not there.
    pub fn script(path: &str, start: AgentLogRangeStart, end: Option<i64>) -> Vec<String> {
        let start_value = match start {
            AgentLogRangeStart::Offset { offset } => offset.max(0).to_string(),
            AgentLogRangeStart::Tail { bytes } => format!("-{}", bytes.max(0)),
        };
        let end_value = end.map_or_else(|| "end".to_string(), |end| end.max(0).to_string());
        let dropped = Self::DROPPED_LINE_TYPES.join("|");
        let keys = Self::BASE64_KEYS.join("|");
        let filter = format!(
            r#"LC_ALL=C grep -v -E '^\{{"type":"({dropped})' | LC_ALL=C sed -E -e 's/"({keys})":"[A-Za-z0-9+\/=_-]{{64,}}"/"\1":""/g' -e 's/"image_url":"data:[^"]*"/"image_url":""/g'"#
        );
        vec![
            format!(
                "f={}; s={start_value}; e={end_value}",
                AgentShell::quote(path)
            ),
            r#"size=$(wc -c < "$f" 2>/dev/null | tr -d ' ')"#.to_string(),
            r#"if [ -z "$size" ]; then echo xf-missing; else"#.to_string()
                + r#" { [ "$e" = end ] || [ "$e" -gt "$size" ]; } && e=$size;"#
                + r#" case $s in -*) s=$((e + s)); [ "$s" -lt 0 ] && s=0;; esac;"#
                + r#" [ "$s" -gt "$e" ] && s=$e;"#
                + r#" s0=$s; [ "$s" -gt 0 ] && s0=$((s - 1)); n=$((e - s0));"#
                // `part <offset> <count>` prints those bytes of the log: dd
                // seeks to the first and reads it, head reads the rest.
                // macOS's `tail -c +N` copies a byte at a time, a second
                // for every 4 MB stretch read through it.
                + r#" part() { { dd bs=1 skip=$1 count=1 2>/dev/null; [ "$2" -gt 1 ] && head -c $(($2 - 1)); } < "$f"; };"#
                // The byte before the start is read too: a line break there
                // means the start is a line's start, and only that byte is
                // skipped.
                + r#" skip=0; [ "$s" -gt 0 ] && [ "$n" -gt 0 ] && skip=$(part $s0 $n | head -n 1 | wc -c | tr -d ' ');"#
                + r#" drop=0; [ "$n" -gt 0 ] && [ "$(part $((e - 1)) 1 | od -An -tx1 | tr -d ' \n')" != 0a ] && drop=$(part $s0 $n | tail -n 1 | wc -c | tr -d ' ');"#
                + r#" keep=$((n - skip - drop)); [ "$keep" -lt 0 ] && keep=0;"#
                + r#" echo "xf-range $((s0 + skip)) $((s0 + skip + keep)) $size";"#
                + &format!(r#" [ "$keep" -gt 0 ] && part $((s0 + skip)) $keep | {filter};"#)
                + " fi",
        ]
    }

    /// Where the newest line before `before` that holds `query` begins, for
    /// Find: `xf-at <offset>`, or `xf-none`. Request dumps do not count; they
    /// repeat the whole conversation. The text is looked for as the log
    /// spells it, without regard to the case of ASCII letters when it has
    /// some (`AgentSessionSearch`). awk counts the bytes: BusyBox grep has no
    /// `-b`.
    pub fn find_script(path: &str, before: i64, query: &str) -> Vec<String> {
        let trimmed = query.trim();
        let literal = AgentSessionSearch::json_escaped(trimmed);
        let fold = if AgentSessionSearch::ignores_case(trimmed) {
            "1"
        } else {
            "0"
        };
        // A thought's signature and Codex's encrypted reasoning are base64,
        // which holds short words by chance; the match must be in the words.
        let program = r#"BEGIN { pos = 0; q = ENVIRON["XFQ"]; if (fold) q = tolower(q) } { line = fold ? tolower($0) : $0 } "#
            .to_string()
            + r#"index(line, "\"signature\":\"") || index(line, "\"encrypted_content\":\"") { gsub(/"(signature|encrypted_content)":"[^"]*"/, "", line) } "#
            + &format!(
                r#"index(line, q) && {} {{ at = pos }} {{ pos += length($0) + 1 }} "#,
                AgentSessionSearch::shown_lines()
            )
            + r#"END { if (at != "") print "xf-at " at; else print "xf-none" }"#;
        vec![
            format!(
                "f={}; XFQ={}; export XFQ",
                AgentShell::quote(path),
                AgentShell::quote(&literal)
            ),
            format!(
                r#"LC_ALL=C head -c {} "$f" 2>/dev/null | LC_ALL=C awk -v fold={fold} {}"#,
                before.max(0),
                AgentShell::quote(&program)
            ),
        ]
    }

    /// The newest word before `before` on whether Claude Code runs with
    /// Ultracode: it writes one as Ultracode comes on or goes, at the next
    /// message, which can be many megabytes back.
    pub fn ultracode_script(path: &str, before: i64) -> Vec<String> {
        vec![format!(
            r#"LC_ALL=C head -c {} {} 2>/dev/null | LC_ALL=C grep -a -o '"attachment":{{"type":"ultra_effort_e[nx][a-z]*"' | tail -n 1"#,
            before.max(0),
            AgentShell::quote(path)
        )]
    }

    /// What `ultracode_script` found; None for no word.
    pub fn parse_ultracode(output: &[u8]) -> Option<bool> {
        let said = String::from_utf8_lossy(output);
        (!said.trim().is_empty()).then(|| said.contains("ultra_effort_enter"))
    }

    /// The offset `find_script` printed; None for none. Fails on another
    /// reply.
    pub fn parse_find(output: &[u8]) -> Result<Option<i64>> {
        let decoded = String::from_utf8_lossy(output);
        let text = decoded.trim();
        if text == "xf-none" {
            return Ok(None);
        }
        let Some(at) = text.strip_prefix("xf-at ") else {
            return Err(AgentError::BadReply);
        };
        at.parse::<i64>().ok().map(Some).ok_or(AgentError::BadReply)
    }

    pub fn parse(output: &[u8]) -> Option<AgentLogRangeReply> {
        let Some(newline) = output.iter().position(|&byte| byte == b'\n') else {
            let text = String::from_utf8_lossy(output);
            return (text.trim() == "xf-missing").then_some(AgentLogRangeReply::Missing);
        };
        let header = String::from_utf8_lossy(&output[..newline]);
        if header == "xf-missing" {
            return Some(AgentLogRangeReply::Missing);
        }
        let fields: Vec<&str> = header.split(' ').collect();
        if fields.len() != 4 || fields[0] != "xf-range" {
            return None;
        }
        let start = fields[1].parse::<i64>().ok()?;
        let end = fields[2].parse::<i64>().ok()?;
        let size = fields[3].parse::<i64>().ok()?;
        if start > end {
            return None;
        }
        // Every line the server kept ended in a break; one cut short in
        // transit is not kept.
        let body = &output[newline + 1..];
        let lines = match body.iter().rposition(|&byte| byte == b'\n') {
            Some(last) => body[..=last].to_vec(),
            None => Vec::new(),
        };
        Some(AgentLogRangeReply::Read {
            stretch: AgentLogRangeStretch {
                start,
                end,
                size,
                lines,
            },
        })
    }
}

/// Where a stretch starts: an offset, or this many bytes before its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentLogRangeStart {
    Offset { offset: i64 },
    Tail { bytes: i64 },
}

/// A stretch of the log as the server sent it. Equal when the offsets, the
/// size and the bytes are.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct AgentLogRangeStretch {
    pub start: i64,
    pub end: i64,
    /// The file's size when it was read.
    pub size: i64,
    /// Whole lines, each ending in a line break.
    pub lines: Vec<u8>,
}

impl std::fmt::Debug for AgentLogRangeStretch {
    // The byte count, not the bytes.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Stretch({}, {}, {}, {} bytes)",
            self.start,
            self.end,
            self.size,
            self.lines.len()
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AgentLogRangeReply {
    Missing,
    Read { stretch: AgentLogRangeStretch },
}

/// Output packed for the trip: a weak network carries a session log's text
/// four to six times faster gzipped. A server without `gzip` sends it as is.
pub struct AgentPacked;

impl AgentPacked {
    pub fn command(lines: &[String]) -> String {
        let script = lines.join("; ");
        AgentShell::posix(&[format!(
            "if command -v gzip >/dev/null 2>&1; then echo xf-gz; {{ {script}; }} | gzip -1; else echo xf-plain; {{ {script}; }}; fi"
        )])
    }

    pub fn unpack(output: &[u8]) -> Result<Vec<u8>> {
        const NO_HEADER: &str = "The server's reply had no header";
        let Some(newline) = output.iter().position(|&byte| byte == b'\n') else {
            return Err(AgentError::io(NO_HEADER));
        };
        let header = String::from_utf8_lossy(&output[..newline]);
        let rest = &output[newline + 1..];
        match header.trim_matches(['\r', ' ']) {
            "xf-gz" if rest.is_empty() => Ok(Vec::new()),
            "xf-gz" => gunzip(rest),
            "xf-plain" => Ok(rest.to_vec()),
            _ => Err(AgentError::io(NO_HEADER)),
        }
    }
}

/// What a gzip reader reads: one gzip member after another, until
/// what follows is not the start of one.
fn gunzip(packed: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(packed.len().saturating_mul(4));
    let mut rest = packed;
    loop {
        let mut decoder = flate2::bufread::GzDecoder::new(rest);
        decoder
            .read_to_end(&mut out)
            .map_err(|error| AgentError::io(error.to_string()))?;
        let after = decoder.into_inner();
        if after.len() >= rest.len() || !after.starts_with(&[0x1f, 0x8b]) {
            return Ok(out);
        }
        rest = after;
    }
}

/// A session's conversation, read from its end: the newest stretch first,
/// what the agent appends as it comes, and earlier stretches when the person
/// scrolls up. Calls block; they take turns. `Default` reads with the usual
/// sizes, `new` with others.
pub struct AgentLogReader {
    /// One lock guards the reader's state.
    state: Mutex<AgentLogReaderState>,
}

// The server shares a session's reader between its threads.
const _: fn() = || {
    fn shared<T: Send + Sync>() {}
    shared::<AgentLogReader>();
};

struct AgentLogReaderState {
    first_bytes: i64,
    page_bytes: i64,
    parts: Vec<String>,
    /// Where the read part of the log begins: a file of `parts` and an offset
    /// in it.
    start_part: i32,
    start_offset: i64,
    /// How far the newest file has been read; None before the first read.
    end: Option<i64>,
    /// The read lines, oldest first.
    chunks: VecDeque<Vec<u8>>,
    scanner: SessionTranscriptScanner,
    version: i64,
    /// How far Grok Build's updates file has been read, for the ends of its
    /// turns (`GrokTurnEnds`): its chat log keeps none.
    grok_reading: Option<GrokTurnEndsReading>,
    /// What was read of a session of Grok Build 2, which keeps a database
    /// (`GrokStore`): parts, offsets, chunks and scanner are a log's.
    store: Option<GrokStoreLog>,
}

impl Default for AgentLogReader {
    fn default() -> Self {
        Self::new(Self::FIRST_BYTES, Self::PAGE_BYTES)
    }
}

impl AgentLogReader {
    /// The first look: enough for the last few turns of a busy session.
    pub const FIRST_BYTES: i64 = 1 << 20;

    /// Each earlier stretch; one that holds no line break (an image pasted as
    /// one long line) is asked for again, twice as long.
    pub const PAGE_BYTES: i64 = 4 << 20;

    /// How many earlier stretches the first look reads at most while what it
    /// read shows nothing: a log's end can be all bookkeeping, and "nothing
    /// recorded yet" is wrong for a session that has a conversation.
    pub const LOOK_BACK_PAGES: i32 = 8;

    /// Bytes read before a line Find reads back to: a few lines of what led
    /// to it.
    pub const FIND_CONTEXT: i64 = 32 * 1024;

    /// The same in the rows of a Grok Build 2 session's database, a dozen of
    /// which hold a short turn.
    pub const FIND_CONTEXT_ROWS: i64 = 40;

    pub fn new(first_bytes: i64, page_bytes: i64) -> Self {
        AgentLogReader {
            state: Mutex::new(AgentLogReaderState {
                first_bytes: first_bytes.max(1),
                page_bytes: page_bytes.max(1),
                parts: Vec::new(),
                start_part: 0,
                start_offset: 0,
                end: None,
                chunks: VecDeque::new(),
                scanner: SessionTranscriptScanner::new(),
                version: 0,
                grok_reading: None,
                store: None,
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, AgentLogReaderState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the log goes back further than what was read.
    pub fn has_earlier(&self) -> bool {
        let state = self.state();
        if let Some(store) = &state.store {
            return store.has_earlier();
        }
        state.end.is_some() && (state.start_part > 0 || state.start_offset > 0)
    }

    /// Reads what the agent appended since the last call, through the
    /// session's files (oldest first, see `AgentSession::parts`). The first
    /// call reads the newest file's end.
    pub fn read_more(
        &self,
        new_parts: &[String],
        run: &dyn AgentLogReaderRunner,
    ) -> Result<AgentLogReaderOutcome> {
        self.state().read_more(new_parts, run)
    }

    /// Whether Ultracode was on by the log's last word before what was read;
    /// None for no word.
    pub fn ultracode_before(&self, run: &dyn AgentLogReaderRunner) -> Result<Option<bool>> {
        let (path, before) = {
            let state = self.state();
            (state.part(state.start_part)?, state.start_offset)
        };
        let said = run.run(&AgentLogRange::ultracode_script(&path, before))?;
        Ok(AgentLogRange::parse_ultracode(&said))
    }

    /// Reads the stretch before what was read. None when the log begins
    /// there.
    pub fn read_earlier(
        &self,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<Option<AgentLogReaderEarlier>> {
        self.state().read_earlier(run)
    }

    /// For Find: reads back to the
    /// newest line before what was read that holds `matching`, in one
    /// stretch, with a few lines before it. None when no earlier line holds
    /// it; nothing is read then. In a session kept in several files, the file
    /// before is read a stretch at a time until the search reaches it.
    pub fn read_earlier_matching(
        &self,
        run: &dyn AgentLogReaderRunner,
        matching: &str,
    ) -> Result<Option<AgentLogReaderEarlier>> {
        self.state().read_earlier_matching(run, matching)
    }
}

impl AgentLogReaderState {
    fn read_more(
        &mut self,
        new_parts: &[String],
        run: &dyn AgentLogReaderRunner,
    ) -> Result<AgentLogReaderOutcome> {
        let Some(newest) = new_parts.last() else {
            return Ok(AgentLogReaderOutcome::Missing);
        };
        if new_parts != self.parts.as_slice() {
            match self.end {
                Some(end)
                    if !self.parts.is_empty()
                        && new_parts.len() > self.parts.len()
                        && new_parts[..self.parts.len()] == self.parts[..] =>
                {
                    // Codex began a new file for the thread: the old one is
                    // finished.
                    let last = self.parts[self.parts.len() - 1].clone();
                    let finished =
                        read(&last, AgentLogRangeStart::Offset { offset: end }, None, run)?;
                    if let AgentLogRangeReply::Read { stretch } = finished
                        && stretch.start == end
                    {
                        self.append(stretch.lines);
                    }
                    self.parts = new_parts.to_vec();
                    self.end = Some(0);
                }
                _ => self.reset(new_parts.to_vec()),
            }
        }
        if GrokStore::holds(newest) {
            return self.read_store(newest, run);
        }
        let Some(end) = self.end else {
            return self.read_first(newest, run);
        };
        let AgentLogRangeReply::Read { stretch } = read(
            newest,
            AgentLogRangeStart::Offset { offset: end },
            None,
            run,
        )?
        else {
            self.reset(new_parts.to_vec());
            return Ok(AgentLogReaderOutcome::Missing);
        };
        if stretch.size < end || stretch.start != end {
            // Rewritten or cut short: read again from its end.
            self.reset(new_parts.to_vec());
            return self.read_first(newest, run);
        }
        // Grok writes a turn's end to its updates file after the turn's last
        // line.
        let ended = self.read_grok_ends(newest, run);
        if stretch.end <= end && !ended {
            return Ok(AgentLogReaderOutcome::Unchanged);
        }
        if stretch.end > end {
            self.end = Some(stretch.end);
            self.append(stretch.lines);
        }
        self.version += 1;
        Ok(AgentLogReaderOutcome::Read {
            transcript: self.transcript(),
            version: self.version,
        })
    }

    fn read_earlier(
        &mut self,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<Option<AgentLogReaderEarlier>> {
        if self.store.is_some() {
            return self.store_earlier(run, None);
        }
        if self.end.is_none() || (self.start_part == 0 && self.start_offset == 0) {
            return Ok(None);
        }
        self.read_page(run)?;
        Ok(Some(self.rescanned()))
    }

    fn read_earlier_matching(
        &mut self,
        run: &dyn AgentLogReaderRunner,
        matching: &str,
    ) -> Result<Option<AgentLogReaderEarlier>> {
        if self.store.is_some() {
            return self.store_earlier(run, Some(matching));
        }
        if self.end.is_none() || (self.start_part == 0 && self.start_offset == 0) {
            return Ok(None);
        }
        if self.start_offset > 0 {
            let path = self.part(self.start_part)?;
            let script = AgentLogRange::find_script(&path, self.start_offset, matching);
            if let Some(at) = AgentLogRange::parse_find(&run.run(&script)?)? {
                let from = at.saturating_sub(AgentLogReader::FIND_CONTEXT).max(0);
                self.prepend_stretch(from, run)?;
                return Ok(Some(self.rescanned()));
            }
            if self.start_part == 0 {
                return Ok(None);
            }
            // Not in this file: the rest of it, then on into the one before.
            self.prepend_stretch(0, run)?;
            return Ok(Some(self.rescanned()));
        }
        self.read_page(run)?;
        Ok(Some(self.rescanned()))
    }

    /// One stretch before what was read: `page_bytes`, or longer when no line
    /// begins in it.
    fn read_page(&mut self, run: &dyn AgentLogReaderRunner) -> Result<()> {
        let mut page = self.page_bytes;
        loop {
            if self.start_offset > 0 {
                // The read part starts a line, so the stretch before it ends
                // in a break.
                let from = self.start_offset.saturating_sub(page).max(0);
                let path = self.part(self.start_part)?;
                let reply = read(
                    &path,
                    AgentLogRangeStart::Offset { offset: from },
                    Some(self.start_offset),
                    run,
                )?;
                let AgentLogRangeReply::Read { stretch } = reply else {
                    return Err(AgentError::BadReply);
                };
                if stretch.start == stretch.end && from > 0 {
                    // No line began in it.
                    page = page.saturating_mul(2);
                    continue;
                }
                if stretch.end != self.start_offset {
                    return Err(AgentError::BadReply);
                }
                self.start_offset = stretch.start;
                self.prepend(stretch.lines);
            } else {
                // The file before, read from its end.
                let part = self.start_part - 1;
                let path = self.part(part)?;
                let reply = read(&path, AgentLogRangeStart::Tail { bytes: page }, None, run)?;
                let AgentLogRangeReply::Read { stretch } = reply else {
                    return Err(AgentError::BadReply);
                };
                if stretch.start == stretch.end && stretch.start > 0 && page < stretch.size {
                    page = page.saturating_mul(2);
                    continue;
                }
                self.start_part = part;
                self.start_offset = stretch.start;
                self.prepend(stretch.lines);
            }
            return Ok(());
        }
    }

    /// The part of the log before `start_offset` in the same file, from
    /// `offset`.
    fn prepend_stretch(&mut self, offset: i64, run: &dyn AgentLogReaderRunner) -> Result<()> {
        let path = self.part(self.start_part)?;
        let reply = read(
            &path,
            AgentLogRangeStart::Offset { offset },
            Some(self.start_offset),
            run,
        )?;
        let AgentLogRangeReply::Read { stretch } = reply else {
            return Err(AgentError::BadReply);
        };
        if stretch.end != self.start_offset {
            return Err(AgentError::BadReply);
        }
        self.start_offset = stretch.start;
        self.prepend(stretch.lines);
        Ok(())
    }

    /// A session of Grok Build 2: its end the first time, then what came
    /// since.
    fn read_store(
        &mut self,
        path: &str,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<AgentLogReaderOutcome> {
        if let Some(store) = &mut self.store {
            match store.read_since(path, self.page_bytes, run)? {
                GrokStoreSince::Missing => {
                    self.store = None;
                    return Ok(AgentLogReaderOutcome::Missing);
                }
                GrokStoreSince::Unchanged => return Ok(AgentLogReaderOutcome::Unchanged),
                GrokStoreSince::Anew => self.store = None,
                GrokStoreSince::Read => {}
            }
        }
        if self.store.is_none() {
            let Some(mut store) = GrokStoreLog::newest(path, self.first_bytes, run)? else {
                return Ok(AgentLogReaderOutcome::Missing);
            };
            let mut pages = 0;
            while store.transcript().is_none()
                && store.has_earlier()
                && pages < AgentLogReader::LOOK_BACK_PAGES
            {
                store.read_before(path, self.page_bytes, run)?;
                pages += 1;
            }
            self.store = Some(store);
        }
        self.version += 1;
        Ok(AgentLogReaderOutcome::Read {
            transcript: self.transcript(),
            version: self.version,
        })
    }

    /// A stretch of such a session before what was read, or back to the
    /// newest message that holds `matching`.
    fn store_earlier(
        &mut self,
        run: &dyn AgentLogReaderRunner,
        matching: Option<&str>,
    ) -> Result<Option<AgentLogReaderEarlier>> {
        let page = self.page_bytes;
        let before = self.transcript();
        let (Some(path), Some(store)) = (self.parts.last(), &mut self.store) else {
            return Ok(None);
        };
        if !store.has_earlier() {
            return Ok(None);
        }
        match matching {
            None => store.read_before(path, page, run)?,
            Some(text) => {
                if !store.read_back_to(path, text, AgentLogReader::FIND_CONTEXT_ROWS, run)? {
                    return Ok(None);
                }
            }
        }
        Ok(Some(self.earlier_than(before)))
    }

    /// Reads the kept lines again from the start, with what came before.
    fn rescanned(&mut self) -> AgentLogReaderEarlier {
        let before = self.transcript();
        self.rescan();
        self.earlier_than(before)
    }

    /// The reading that goes further back than `before`.
    fn earlier_than(&mut self, before: Option<SessionTranscript>) -> AgentLogReaderEarlier {
        fn entries(transcript: Option<&SessionTranscript>) -> i32 {
            transcript.map_or(0, |transcript| transcript.entries.len() as i32)
        }
        fn users(transcript: Option<&SessionTranscript>) -> i32 {
            transcript.map_or(0, |transcript| {
                transcript
                    .entries
                    .iter()
                    .filter(|entry| entry.kind == SessionTranscriptEntryKind::User)
                    .count() as i32
            })
        }
        let after = self.transcript();
        self.version += 1;
        AgentLogReaderEarlier {
            entries: (entries(after.as_ref()) - entries(before.as_ref())).max(0),
            user_messages: (users(after.as_ref()) - users(before.as_ref())).max(0),
            transcript: after,
            version: self.version,
        }
    }

    fn rescan(&mut self) {
        self.scanner = SessionTranscriptScanner::new();
        for chunk in &self.chunks {
            self.scanner.feed(chunk);
        }
    }

    fn reset(&mut self, new_parts: Vec<String>) {
        self.start_part = (new_parts.len() as i32 - 1).max(0);
        self.parts = new_parts;
        self.start_offset = 0;
        self.end = None;
        self.chunks.clear();
        self.scanner = SessionTranscriptScanner::new();
        self.grok_reading = None;
        self.store = None;
    }

    /// Reads what Grok Build added to the session's updates file since the
    /// last time; true when another turn's end came. Only for Grok's chat
    /// log; a failed reading is tried again next time and keeps the log's.
    fn read_grok_ends(&mut self, log_path: &str, run: &dyn AgentLogReaderRunner) -> bool {
        if !log_path.ends_with(&format!("/{}", AgentKind::Grok.session_file_glob())) {
            return false;
        }
        let before = self.grok_reading.clone().unwrap_or_default();
        let Ok(output) = run.run(&GrokTurnEnds::command(log_path, before.offset)) else {
            return false;
        };
        let Some(after) = GrokTurnEnds::read(&output, &before) else {
            return false;
        };
        let ended = after.ends != before.ends;
        self.grok_reading = Some(after);
        ended
    }

    fn read_first(
        &mut self,
        newest: &str,
        run: &dyn AgentLogReaderRunner,
    ) -> Result<AgentLogReaderOutcome> {
        let mut bytes = self.first_bytes;
        loop {
            let AgentLogRangeReply::Read { stretch } =
                read(newest, AgentLogRangeStart::Tail { bytes }, None, run)?
            else {
                return Ok(AgentLogReaderOutcome::Missing);
            };
            // A last line longer than the stretch: look further back.
            if stretch.start == stretch.end && stretch.start > 0 && bytes < stretch.size {
                bytes = bytes.saturating_mul(4);
                continue;
            }
            self.start_part = self.parts.len() as i32 - 1;
            self.start_offset = stretch.start;
            self.end = Some(stretch.end);
            self.append(stretch.lines);
            self.read_grok_ends(newest, run);
            // An end that shows nothing (bookkeeping, a command's output
            // still being written): the stretches before it, until something
            // shows or the log begins. A failed look is tried again whole.
            if let Err(error) = self.look_back(run) {
                let parts = std::mem::take(&mut self.parts);
                self.reset(parts);
                return Err(error);
            }
            self.version += 1;
            return Ok(AgentLogReaderOutcome::Read {
                transcript: self.transcript(),
                version: self.version,
            });
        }
    }

    fn look_back(&mut self, run: &dyn AgentLogReaderRunner) -> Result<()> {
        let mut pages = 0;
        while self.transcript().is_none()
            && (self.start_part > 0 || self.start_offset > 0)
            && pages < AgentLogReader::LOOK_BACK_PAGES
        {
            self.read_page(run)?;
            self.rescan();
            pages += 1;
        }
        Ok(())
    }

    /// The session's file at `index`; an index past its ends is an error.
    fn part(&self, index: i32) -> Result<String> {
        usize::try_from(index)
            .ok()
            .and_then(|at| self.parts.get(at))
            .cloned()
            .ok_or_else(|| {
                AgentError::other(format!(
                    "Index {index} out of bounds for length {}",
                    self.parts.len()
                ))
            })
    }

    fn prepend(&mut self, lines: Vec<u8>) {
        if !lines.is_empty() {
            self.chunks.push_front(lines);
        }
    }

    fn append(&mut self, lines: Vec<u8>) {
        if lines.is_empty() {
            return;
        }
        self.scanner.feed(&lines);
        self.chunks.push_back(lines);
    }

    /// The read part, from inside the log: what shows of it, a run of tool
    /// calls with nothing said too.
    fn transcript(&self) -> Option<SessionTranscript> {
        if let Some(store) = &self.store {
            return store.transcript();
        }
        self.scanner.snapshot(
            self.grok_reading.as_ref().map(|reading| &reading.ends),
            true,
        )
    }
}

fn read(
    path: &str,
    start: AgentLogRangeStart,
    end: Option<i64>,
    run: &dyn AgentLogReaderRunner,
) -> Result<AgentLogRangeReply> {
    AgentLogRange::parse(&run.run(&AgentLogRange::script(path, start, end))?)
        .ok_or(AgentError::BadReply)
}

/// Runs a script on the server and returns what it printed, unpacked.
/// Any closure of that shape is one.
pub trait AgentLogReaderRunner {
    fn run(&self, lines: &[String]) -> Result<Vec<u8>>;
}

impl<F: Fn(&[String]) -> Result<Vec<u8>>> AgentLogReaderRunner for F {
    fn run(&self, lines: &[String]) -> Result<Vec<u8>> {
        self(lines)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "one a read, moved straight out; a box would only add an allocation"
)]
pub enum AgentLogReaderOutcome {
    /// The log is not there (yet).
    Missing,
    Unchanged,
    /// Something new was read; `transcript` is None while the log holds no
    /// conversation. `version` counts the reader's readings, so an older one
    /// that arrives late does not replace a newer one (0 unless set).
    Read {
        transcript: Option<SessionTranscript>,
        version: i64,
    },
}

/// A reading that reaches further back than the one before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentLogReaderEarlier {
    pub transcript: Option<SessionTranscript>,
    /// Entries, and messages of the person's, in front of the ones read
    /// before.
    pub entries: i32,
    pub user_messages: i32,
    /// See `AgentLogReaderOutcome::Read`'s `version`.
    pub version: i64,
}

impl AgentLogReaderEarlier {
    /// An earlier reading with version 0.
    pub fn new(transcript: Option<SessionTranscript>, entries: i32, user_messages: i32) -> Self {
        AgentLogReaderEarlier {
            transcript,
            entries,
            user_messages,
            version: 0,
        }
    }
}
