use crate::prelude::*;

/// Finds the sessions that mention some text where the conversation shows it.
/// The server reads the logs where they are and sends back, for each log that
/// matches, its newest few matching lines among those the transcript may
/// show; the app reads them as the session screen does (`verify`), so a
/// session is listed only when opening it finds the words. Logs are searched
/// newest first in batches (`batches`). The script is the same on every client,
/// byte for byte.
pub struct AgentSessionSearch;

impl AgentSessionSearch {
    /// An awk condition true for a tool call or a tool's output.
    pub const TOOL_LINE: &str = r#"/"tool_use_id":"|"type":"(tool_use|function_call|function_call_output|custom_tool_call|custom_tool_call_output|local_shell_call)"/"#;

    /// Matching lines sent back per log, of each kind, newest last.
    pub const LINES_PER_HIT: i32 = 3;

    /// A longer line is not sent: a long paste or a report, past what a
    /// message shows anyway.
    pub const LINE_LIMIT: i32 = 256 * 1024;

    /// The bytes of log each batch holds, the first small so the newest
    /// matches come back quickly, the last one repeating: the usual `sizes`
    /// for `batches`.
    pub const BATCH_SIZES: [i64; 3] = [96 << 20, 384 << 20, 1 << 30];

    /// The most logs a batch holds: the usual `max_files` for `batches`.
    pub const MAX_FILES: i32 = 150;

    /// An awk condition true for the log lines the transcript may show: not
    /// the lines `AgentLogRange` drops, nor notes for the model, a subagent's
    /// turns, queue bookkeeping, attachments other than a message sent
    /// mid-turn, or text from an origin that is not the person's
    /// (`ClaudeTranscriptRules`); for Codex, not its session records.
    /// Thinking and Codex's reasoning show, so they count. What is left is
    /// read by the app before it counts (`verify`): a tool's output shows
    /// only its start, for one.
    pub fn shown_lines() -> String {
        let dropped = AgentLogRange::DROPPED_LINE_TYPES.join("|");
        let hidden = ["queue-operation", "session_meta", "turn_context"].join("|");
        let mut origins: Vec<&str> = ClaudeTranscriptRules::NOTE_ORIGINS
            .iter()
            .map(|(origin, _)| *origin)
            .collect();
        origins.sort();
        let shown_origins = std::iter::once("human")
            .chain(origins)
            .collect::<Vec<_>>()
            .join("|");
        // Attachments the screen prints (a file read in, a task checked on),
        // and queued messages.
        let attachments = std::iter::once("queued_command")
            .chain(
                SessionTranscriptScanner::SHOWN_ATTACHMENT_TYPES
                    .iter()
                    .copied(),
            )
            .collect::<Vec<_>>()
            .join("|");
        // A message from another session is a meta line the screen still
        // shows.
        format!(
            r#"!(/^\{{"type":"({dropped})/ || (/"isMeta":true/ && !/"origin":\{{"kind":"peer"/) || /"isSidechain":true|"type":"({hidden})"/"#
        ) + &format!(
            r#" || (/"type":"attachment"/ && !/"type":"({attachments})"/) || (/"origin":\{{"kind":"/ && !/"origin":\{{"kind":"({shown_origins})"/))"#
        )
    }

    /// The awk program that picks the lines sent back: the newest few
    /// messages and, apart from them, the newest few tool lines.
    pub fn selection() -> String {
        let k = Self::LINES_PER_HIT;
        let shown = Self::shown_lines();
        let limit = Self::LINE_LIMIT;
        let tool = Self::TOOL_LINE;
        format!(
            r#"{shown} && length($0) <= {limit} {{ if ({tool}) t[nt++ % {k}] = $0; else m[nm++ % {k}] = $0 }} "#
        ) + &format!(
            r#"END {{ for (i = (nm > {k} ? nm - {k} : 0); i < nm; i++) print "xf-line " m[i % {k}]; "#
        ) + &format!(
            r#"for (i = (nt > {k} ? nt - {k} : 0); i < nt; i++) print "xf-tool " t[i % {k}] }}"#
        )
    }

    /// Long enough to search for: two characters, or one that is not ASCII (a
    /// word in Chinese or Japanese can be one character).
    pub fn is_searchable(query: &str) -> bool {
        let trimmed = query.trim();
        trimmed.chars().count() >= 2 || trimmed.chars().any(|c| c as u32 >= 0x80)
    }

    /// Whether the session's own title, as the list shows it, holds the text.
    pub fn title_matches(session: &AgentSession, query: &str) -> bool {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return false;
        }
        let display_title = session.display_title();
        [
            session.title.as_deref(),
            session.last_prompt.as_deref(),
            session.first_prompt.as_deref(),
            display_title.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|text| !TranscriptSearch::ranges(trimmed, text).is_empty())
    }

    /// The logs to search, newest first, a batch per server call. The first
    /// batch is small so the newest matches come back quickly. The usual
    /// arguments are `BATCH_SIZES` and `MAX_FILES`.
    pub fn batches(sessions: &[AgentSession], sizes: &[i64], max_files: i32) -> Vec<Vec<String>> {
        let mut out: Vec<Vec<String>> = Vec::new();
        let mut current: Vec<String> = Vec::new();
        let mut bytes: i64 = 0;
        for session in sessions {
            // A Codex thread kept in several files is searched in all of them.
            for path in session.parts().into_iter().rev() {
                current.push(path);
                // Earlier files' sizes are not listed; the newest one's
                // stands in.
                bytes = bytes.saturating_add(session.size.max(1));
                // An empty `sizes` is not an error: only the file count splits
                // then.
                let limit = sizes
                    .get(out.len().min(sizes.len().saturating_sub(1)))
                    .copied()
                    .unwrap_or(i64::MAX);
                if bytes >= limit || current.len() as i64 >= max_files as i64 {
                    out.push(std::mem::take(&mut current));
                    bytes = 0;
                }
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
        out
    }

    /// Searches `paths` for `query`. Prints, for each log that matches, in
    /// the order given, `xf-hit <path>` and then its newest matching lines
    /// the transcript may show, as `xf-line <line>` for messages and titles
    /// and `xf-tool <line>` for tool calls and output (base64 emptied, as
    /// `AgentLogRange` does), then `xf-done`. A log whose matches are all in
    /// lines the transcript never shows is left out.
    ///
    /// GNU grep (`ggrep` on a Mac with Homebrew's) reads the logs where the
    /// server has it. BSD grep, the one macOS has, read 1.8 GB of logs in
    /// 45 s without regard to case; Perl took 1.9 s, so it stands in there.
    /// Plain grep is last. A session of Grok Build 2 is a database, which
    /// `GrokStore::search_lines` asks.
    pub fn script(query: &str, paths: &[String]) -> Vec<String> {
        let trimmed = query.trim();
        let literal = Self::json_escaped(trimmed);
        let folds = Self::ignores_case(trimmed);
        let ignore = if folds { " -i" } else { "" };
        let (stores, logs): (Vec<String>, Vec<String>) = paths
            .iter()
            .cloned()
            .partition(|path| GrokStore::holds(path));
        let files = logs
            .iter()
            .map(|path| AgentShell::quote(path))
            .collect::<Vec<_>>()
            .join(" ");
        let regex = r#"my $q = quotemeta $ENV{XFQ}; my $re = $ENV{XFI} ? qr/$q/i : qr/$q/; "#;
        let find = regex.to_string()
            + r#"for my $f (@ARGV) { open(my $h, "<", $f) or next; while (my $l = <$h>) { if ($l =~ $re) { print "$f\n"; last } } close $h }"#;
        let lines = regex.to_string() + r#"while (my $l = <STDIN>) { print $l if $l =~ $re }"#;
        let keys = AgentLogRange::BASE64_KEYS.join("|");
        let perl = format!(r#"XFQ="$q" XFI={} perl -e"#, if folds { "1" } else { "" });
        let quoted_find = AgentShell::quote(&find);
        let quoted_lines = AgentShell::quote(&lines);
        let mut script = vec![
            AgentShell::PATH_EXPORT.to_string(),
            "g=grep; command -v ggrep >/dev/null 2>&1 && g=ggrep".to_string(),
            format!(
                "q={}; v={}",
                AgentShell::quote(&literal),
                AgentShell::quote(&Self::selection())
            ),
            r#"if $g --version 2>/dev/null | head -n 1 | grep -q GNU || ! command -v perl >/dev/null 2>&1;"#
                .to_string()
                + &format!(
                    r#" then xf_find() {{ LC_ALL=C $g -l -F{ignore} -e "$q" -- "$@" 2>/dev/null; }}; xf_lines() {{ LC_ALL=C $g -F{ignore} -e "$q" < "$1" 2>/dev/null; }};"#
                )
                + &format!(
                    r#" else xf_find() {{ {perl} {quoted_find} -- "$@" 2>/dev/null; }}; xf_lines() {{ {perl} {quoted_lines} < "$1" 2>/dev/null; }}; fi"#
                ),
            format!(r#"xf_find {files} | while IFS= read -r f; do"#)
                + &format!(
                    r#" l=$(xf_lines "$f" | LC_ALL=C sed -E -e 's/"({keys})":"[A-Za-z0-9+\/=_-]{{64,}}"/"\1":""/g' -e 's/"image_url":"data:[^"]*"/"image_url":""/g'"#
                )
                // Still a match once the base64 is gone: a thought's
                // signature is not one.
                + &format!(r#" | LC_ALL=C $g -F{ignore} -e "$q" | LC_ALL=C awk "$v");"#)
                + r#" [ -n "$l" ] && printf 'xf-hit %s\n%s\n' "$f" "$l";"#
                + " done",
        ];
        if logs.is_empty() {
            script.truncate(1);
        }
        script.extend(GrokStore::search_lines(query, &stores));
        script.push("echo xf-done".to_string());
        script
    }

    /// The hits, and whether the server finished the batch.
    pub fn parse(output: &str) -> (Vec<AgentSessionSearchHit>, bool) {
        let mut hits: Vec<AgentSessionSearchHit> = Vec::new();
        let mut complete = false;
        for line in output.split('\n') {
            if line == "xf-done" {
                complete = true;
            } else if let Some(path) = line.strip_prefix("xf-hit ") {
                hits.push(AgentSessionSearchHit::new(path));
            } else if let (Some(text), Some(hit)) = (line.strip_prefix("xf-line "), hits.last_mut())
            {
                hit.lines.push(text.to_string());
            } else if let (Some(text), Some(hit)) = (line.strip_prefix("xf-tool "), hits.last_mut())
            {
                hit.tool_lines.push(text.to_string());
            }
        }
        (hits, complete)
    }

    /// The words around the newest mention the conversation shows, read from
    /// the hit's lines as the session screen reads them, with the rules of
    /// Find (`TranscriptSearch`). None when no line shows it: the words were
    /// in a part the screen leaves out (a note the CLI wrote for the model,
    /// the cut end of a tool's output or of a long message).
    pub fn verify(hit: &AgentSessionSearchHit, query: &str) -> Option<String> {
        let needle = query.trim();
        if needle.is_empty() {
            return None;
        }
        // What was said first, newest first; a tool's line when nothing said
        // shows it.
        for line in hit.lines.iter().rev().chain(hit.tool_lines.iter().rev()) {
            let mut scanner = SessionTranscriptScanner::new();
            if line.starts_with(r#"{"role":"#) {
                for line in GrokStore::message_lines(line) {
                    scanner.feed(format!("{line}\n").as_bytes());
                }
            } else {
                scanner.feed(format!("{line}\n").as_bytes());
            }
            let Some(transcript) = scanner
                .finish(None, false)
                .or_else(|| Self::partial(&scanner))
            else {
                continue;
            };
            let Some(found) = TranscriptSearch::matches(needle, &transcript, &[]).pop() else {
                continue;
            };
            let text = match found.place {
                TranscriptSearchPlace::Title => transcript.title.clone().unwrap_or_default(),
                TranscriptSearchPlace::Entry { index } => {
                    match usize::try_from(index)
                        .ok()
                        .and_then(|i| transcript.entries.get(i))
                    {
                        Some(entry) => TranscriptSearch::text(entry),
                        None => continue,
                    }
                }
                TranscriptSearchPlace::Outgoing { .. } => continue,
            };
            if let Some(snippet) = Self::snippet(needle, &text, 40, 90) {
                return Some(snippet);
            }
        }
        None
    }

    /// A line on its own that makes no conversation but shows: the session's
    /// title, or a compaction's summary.
    fn partial(scanner: &SessionTranscriptScanner) -> Option<SessionTranscript> {
        if scanner.title.is_none() && scanner.entries().is_empty() {
            return None;
        }
        Some(SessionTranscript::new(
            scanner.agent.unwrap_or(SessionTranscriptAgent::ClaudeCode),
            scanner.title.clone(),
            scanner.entries().to_vec(),
        ))
    }

    /// The text around the last occurrence of `needle`, white space folded;
    /// `before` and `after` count UTF-16 units, (the usual
    /// values are 40 and 90).
    pub fn snippet(needle: &str, text: &str, before: i32, after: i32) -> Option<String> {
        let range = TranscriptSearch::ranges(needle, text).pop()?;
        let length = i32::try_from(text::utf16_len(text)).unwrap_or(i32::MAX);
        let start = 0.max(range.start.saturating_sub(before));
        let end = length.min(range.end.saturating_add(after));
        // Whole characters only: a surrogate pair is not cut in two, so the
        // start moves back to the character it falls in and the end on past
        // it.
        let mut from = text.len();
        let mut to = text.len();
        let mut at = 0i32;
        for (index, c) in text.char_indices() {
            let units = c.len_utf16() as i32;
            if from == text.len() && at + units > start {
                from = index;
            }
            if at >= end {
                to = index;
                break;
            }
            at += units;
        }
        if from > to {
            return Some(String::new());
        }
        let words = text[from..to]
            // Runs of ASCII white space.
            .split([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r'])
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>();
        Some(words.join(" "))
    }

    /// Matching ignores case only where it can: `LC_ALL=C` folds ASCII
    /// letters.
    pub fn ignores_case(query: &str) -> bool {
        query.chars().any(|c| c.is_ascii_alphabetic())
    }

    /// The text as a log spells it inside a JSON string: agents write other
    /// scripts as they are, and escape quotes, backslashes and control
    /// characters.
    pub fn json_escaped(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentSessionSearchHit {
    /// The log file that matched.
    pub path: String,
    /// Its newest matching lines the transcript may show, oldest first:
    /// messages and titles, and apart from them tool calls and output, so a
    /// run of tools does not crowd out what was said.
    pub lines: Vec<String>,
    pub tool_lines: Vec<String>,
    /// The words around the newest mention, as the person would read them;
    /// set by `verify`.
    pub snippet: Option<String>,
}

impl AgentSessionSearchHit {
    /// A hit with no lines and no snippet yet .
    pub fn new(path: impl Into<String>) -> Self {
        AgentSessionSearchHit {
            path: path.into(),
            lines: Vec::new(),
            tool_lines: Vec::new(),
            snippet: None,
        }
    }
}
