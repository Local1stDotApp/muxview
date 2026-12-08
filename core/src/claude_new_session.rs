// Port of agent/ClaudeNewSession.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G2

use crate::prelude::*;

/// `/new` in a running Claude Code: its own way to start over, in the same
/// process and the same Herdr tab.
///
/// Claude Code 2.1.3xx takes `/new`, `/clear` and `/reset` (one command and
/// its two aliases, with an optional name after it). It ends the
/// conversation, leaves its log on disk, and at once begins a new log in the
/// same project folder, which starts with the command
/// (`<command-name>/clear</command-name>`, whichever alias was typed).
/// Without Herdr's hook, Herdr goes on reporting the old session for the pane.
pub struct ClaudeNewSession;

impl ClaudeNewSession {
    pub const COMMANDS: &[&str] = &["/new", "/clear", "/reset"];

    pub const DONE_MARKER: &str = "xf-done";
}

impl ClaudeNewSession {
    /// Whether a message is one of the commands, as Claude Code reads it: the
    /// first word, anything after it a name.
    pub fn starts(text: &str) -> bool {
        let first = kt::trim(text)
            .split([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r'])
            .next()
            .unwrap_or("");
        Self::COMMANDS.contains(&first)
    }

    /// The logs in `log_path`'s folder changed in the last `minutes` that
    /// begin with the command: `xf-new <birth> <mtime> <file>` each (birth 0
    /// where the file system does not keep it), after the server's own time.
    pub fn find_command(log_path: &str, minutes: i32) -> String {
        let folder = log_path.rfind('/').map_or("", |slash| &log_path[..slash]);
        AgentShell::posix(&[
            format!(
                "cd {} 2>/dev/null || {{ echo {}; exit 0; }}",
                AgentShell::quote(folder),
                Self::DONE_MARKER
            ),
            r#"echo "xf-now $(date +%s)""#.to_string(),
            format!(
                r#"for f in $(find . -maxdepth 1 -type f -name '*.jsonl' -mmin -{} 2>/dev/null); do "#,
                minutes.max(1)
            ) + r#"head -n 12 "$f" | grep -q '<command-name>/clear</command-name>' || continue; "#
                + r#"if stat -c %Y . >/dev/null 2>&1; then t=$(stat -c '%W %Y' "$f"); else t=$(stat -f '%B %m' "$f"); fi; "#
                + r#"echo "xf-new $t ${f#./}"; done"#,
            format!("echo {}", Self::DONE_MARKER),
        ])
    }

    /// The session the command started: the newest such log no other agent
    /// runs, begun no earlier than the command was sent (`sent_seconds_ago`,
    /// timed on this device, against the server's clock so the two clocks
    /// need not agree). A file system that keeps no birth time falls back to
    /// the change time.
    pub fn parse(
        output: &str,
        excluding: &IndexSet<String>,
        sent_seconds_ago: f64,
    ) -> Option<String> {
        let mut server_now: Option<i64> = None;
        let mut complete = false;
        let mut found: Vec<(i64, i64, String)> = Vec::new();
        for raw in AgentText::lines(output, true) {
            let line = raw.trim_matches([' ', '\r']);
            if line == Self::DONE_MARKER {
                complete = true;
            } else if let Some(now) = line.strip_prefix("xf-now ") {
                server_now = kt::to_long_or_null(now);
            } else if let Some(rest) = line.strip_prefix("xf-new ") {
                let parts: Vec<&str> = rest.splitn(3, ' ').collect();
                let changed = parts.get(1).and_then(|part| kt::to_long_or_null(part));
                let (3, Some(changed)) = (parts.len(), changed) else {
                    continue;
                };
                let Some(id) = AgentSessionScan::session_id_of_file(parts[2]) else {
                    continue;
                };
                if excluding.contains(&id) {
                    continue;
                }
                let born = kt::to_long_or_null(parts[0])
                    .filter(|&born| born > 0)
                    .unwrap_or(changed);
                found.push((born, changed, id));
            }
        }
        let now = server_now?;
        if !complete {
            return None;
        }
        // A little slack for the time the command took to arrive.
        let earliest = now as f64 - sent_seconds_ago - 5.0;
        let mut newest: Option<&(i64, i64, String)> = None;
        for candidate in found.iter().filter(|(born, _, _)| *born as f64 >= earliest) {
            // Kotlin's `maxWithOrNull` keeps the first of equals.
            if newest.is_none_or(|best| (best.0, best.1) < (candidate.0, candidate.1)) {
                newest = Some(candidate);
            }
        }
        newest.map(|(_, _, id)| id.clone())
    }
}
