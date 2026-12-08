// Port of agent/CodexNewSession.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G2

use crate::prelude::*;

/// A running Codex moving on to a new conversation in the same process and
/// the same Herdr tab, as at the desk.
///
/// Codex 0.169 starts one with `/new` ("start a new chat during a
/// conversation"), `/clear` (the same, after clearing the terminal) and
/// `/fork` (a copy of this one), and with "Yes, clear context and implement"
/// ("Start a fresh thread") under a plan. Unlike Claude Code it writes the new
/// log only once the new conversation has its first message, and the log
/// names no conversation before it. Without Herdr's hook, Herdr goes on
/// reporting the old session for the pane.
pub struct CodexNewSession;

impl CodexNewSession {
    pub const COMMANDS: &[&str] = &["/new", "/clear", "/fork"];
}

impl CodexNewSession {
    /// Whether a message is one of the commands: its first word.
    pub fn starts(text: &str) -> bool {
        let first = kt::trim(text)
            .split([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r'])
            .next()
            .unwrap_or("");
        Self::COMMANDS.contains(&first)
    }

    /// Whether answering `dialog` with `key` (a choice's number) starts a new
    /// conversation: "2. Yes, clear context and implement  Start a fresh
    /// thread" under Codex's plan. Codex words its choices in English.
    pub fn starts_fresh(dialog: &str, key: &str) -> bool {
        let Some(number) = kt::to_int_or_null(key) else {
            return false;
        };
        let marker = format!("{number}. ");
        for raw in dialog.split('\n') {
            let mut line = kt::trim(raw);
            if let Some(rest) = line.strip_prefix('›') {
                line = kt::trim(rest);
            }
            if !line.starts_with(&marker) {
                continue;
            }
            let words = line.to_lowercase();
            return words.contains("clear context") || words.contains("fresh thread");
        }
        false
    }

    /// When a Codex thread began (Unix seconds), from its id: Codex 0.16x
    /// names threads with UUIDv7, whose first 48 bits are the Unix time in
    /// milliseconds. None for an id of another kind.
    pub fn start_time(thread_id: &str) -> Option<f64> {
        let hex: String = thread_id
            .to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_digit() || ('a'..='f').contains(c))
            .collect();
        if hex.len() != 32 || hex.as_bytes()[12] != b'7' {
            return None;
        }
        let millis = kt::to_long_radix_or_null(&hex[..12], 16)?;
        Some(millis as f64 / 1000.0)
    }

    // ---- A message that went to another conversation ----

    /// A piece of `text` to look for in a log as Codex writes it (JSON, with
    /// `"` and `\` escaped): its first line up to either of those, at most 80
    /// characters (UTF-16 units, as Kotlin counts; a character is never cut
    /// in half). None when that leaves too little to tell one message from
    /// another.
    pub fn needle(text: &str) -> Option<String> {
        let first_line = kt::lines(text).first().copied().unwrap_or("");
        let before_escape = first_line
            .find(['"', '\\'])
            .map_or(first_line, |at| &first_line[..at]);
        let piece = before_escape
            .get(..kt::utf16_to_byte(before_escape, 80))
            .unwrap_or(before_escape)
            .trim_matches(' ');
        (kt::utf16_len(piece) >= 12).then(|| piece.to_string())
    }

    /// The Codex logs changed in the last `minutes` that hold `needle`: for
    /// each, `==> path <==`, the timestamp of the last line that holds it,
    /// and its working folder, after the server's own time (`xf-now
    /// <seconds>`). A message sent from here goes to whatever conversation
    /// the pane runs; after a `/new` at the desk Herdr still names the one
    /// before, and the message is found here instead.
    pub fn holding_command(home: &AgentHome, needle: &str, minutes: i32) -> String {
        let string = r#""(\\.|[^"\\])*""#;
        AgentShell::posix(&[
            format!(
                "cd {} 2>/dev/null || {{ echo {}; exit 0; }}",
                AgentShell::quote(&home.path),
                AgentSessionScan::DONE_MARKER
            ),
            r#"echo "xf-now $(date +%s)""#.to_string(),
            format!(
                r#"for f in $(find sessions -type f -name 'rollout-*.jsonl' -mmin -{} 2>/dev/null); do "#,
                minutes.max(1)
            ) + &format!(
                r#"t=$(LC_ALL=C grep -F -- {} "$f" | tail -n 1 | LC_ALL=C grep -o '"timestamp":"[^"]*"' | head -n 1); "#,
                AgentShell::quote(needle)
            ) + r#"[ -n "$t" ] || continue; echo "==> $f <=="; echo "$t"; "#
                + &format!(
                    r#"head -n 1 "$f" | LC_ALL=C grep -E -o '"cwd": ?{string}|"source": ?\{{"subagent"' | head -n 2; done"#
                ),
            format!("echo {}", AgentSessionScan::DONE_MARKER),
        ])
    }

    /// The conversation in `cwd` whose log took the message, from what
    /// [`CodexNewSession::holding_command`] printed: written no earlier than
    /// the message was sent (`sent_seconds_ago`, against the server's clock),
    /// not one of `excluding`, not a subagent's. The newest such log.
    pub fn parse_holding(
        output: &str,
        cwd: &str,
        excluding: &IndexSet<String>,
        sent_seconds_ago: f64,
    ) -> Option<String> {
        let index = AgentSessionScan::parse_codex_index(output)?;
        let now = AgentSessionScan::server_now(output)?;
        let mut stamps: HashMap<String, f64> = HashMap::new();
        let mut current: Option<&str> = None;
        for line in AgentText::lines(output, true) {
            if let Some(path) = line
                .strip_prefix("==> ")
                .and_then(|rest| rest.strip_suffix(" <=="))
            {
                current = Some(path);
            } else if let (Some(path), Some(stamp)) =
                (current, line.strip_prefix("\"timestamp\":\""))
            {
                if let Some(time) = Self::time(kt::remove_suffix(stamp, "\"")) {
                    stamps.insert(path.to_string(), time);
                }
            }
        }
        let earliest = now - sent_seconds_ago - 10.0;
        fn folder(path: &str) -> &str {
            if path.len() > 1 {
                path.strip_suffix('/').unwrap_or(path)
            } else {
                path
            }
        }
        let mut newest: Option<(&str, String)> = None;
        for (path, log_cwd) in &index.cwd {
            if folder(log_cwd) != folder(cwd) || index.subagents.contains(path) {
                continue;
            }
            let Some(&stamp) = stamps.get(path) else {
                continue;
            };
            if stamp < earliest {
                continue;
            }
            let name = kt::substring_after_last(path, "/");
            let Some(id) = AgentSessionScan::session_id_of_file(name) else {
                continue;
            };
            if excluding.contains(&id) {
                continue;
            }
            // Kotlin's `maxByOrNull` keeps the first of equals.
            if newest
                .as_ref()
                .is_none_or(|(best, _)| kt::compare_utf16(best, name).is_lt())
            {
                newest = Some((name, id));
            }
        }
        newest.map(|(_, id)| id)
    }

    /// `2026-11-15T04:03:31.123Z` in seconds.
    pub fn time(text: &str) -> Option<f64> {
        kt::instant_parse_millis(text).map(|millis| millis as f64 / 1000.0)
    }
}
