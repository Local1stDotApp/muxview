import Foundation

/// `/new` in a running Claude Code: its own way to start over, in the same
/// process and the same Herdr tab.
///
/// Claude Code 2.1.3xx takes `/new`, `/clear` and `/reset` (one command and
/// its two aliases, with an optional name after it). It ends the
/// conversation, leaves its log on disk, and at once begins a new log in the
/// same project folder, which starts with the command
/// (`<command-name>/clear</command-name>`, whichever alias was typed).
/// Without Herdr's hook, Herdr goes on reporting the old session for the pane.
public enum ClaudeNewSession {
    public static let commands: Set<String> = ["/new", "/clear", "/reset"]

    /// Whether a message is one of the commands, as Claude Code reads it: the
    /// first word, anything after it a name for the new conversation.
    public static func starts(_ text: String) -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let first = trimmed.split(whereSeparator: \.isWhitespace).first else { return false }
        return commands.contains(String(first))
    }

    /// The logs in `logPath`'s folder changed in the last `minutes` that
    /// begin with the command: `xf-new <birth> <mtime> <file>` each (birth 0
    /// where the file system does not keep it), after the server's own time.
    public static func findCommand(nextTo logPath: String, withinMinutes minutes: Int) -> String {
        let folder = (logPath as NSString).deletingLastPathComponent
        return AgentShell.posix([
            "cd \(AgentShell.quote(folder)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            #"echo "xf-now $(date +%s)""#,
            #"for f in $(find . -maxdepth 1 -type f -name '*.jsonl' -mmin -\#(max(1, minutes)) 2>/dev/null); do "#
                + #"head -n 12 "$f" | grep -q '<command-name>/clear</command-name>' || continue; "#
                + #"if stat -c %Y . >/dev/null 2>&1; then t=$(stat -c '%W %Y' "$f"); else t=$(stat -f '%B %m' "$f"); fi; "#
                + #"echo "xf-new $t ${f#./}"; done"#,
            "echo \(doneMarker)",
        ])
    }

    public static let doneMarker = "xf-done"

    /// The session the command started: the newest such log no other agent
    /// runs, begun no earlier than the command was sent (`sentSecondsAgo`,
    /// timed on this device, against the server's clock so the two clocks
    /// need not agree). A file system that keeps no birth time falls back to
    /// the change time.
    public static func parse(_ output: String, excluding: Set<String>, sentSecondsAgo: TimeInterval) -> String? {
        var serverNow: TimeInterval?
        var complete = false
        var found: [(born: TimeInterval, changed: TimeInterval, id: String)] = []
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: CharacterSet(charactersIn: "\r "))
            if line == doneMarker {
                complete = true
            } else if line.hasPrefix("xf-now ") {
                serverNow = TimeInterval(line.dropFirst("xf-now ".count))
            } else if line.hasPrefix("xf-new ") {
                let parts = line.dropFirst("xf-new ".count).split(separator: " ", maxSplits: 2)
                guard parts.count == 3, let changed = TimeInterval(parts[1]),
                      let id = AgentSessionScan.sessionId(fileName: String(parts[2])), !excluding.contains(id)
                else { continue }
                let born = TimeInterval(parts[0]).flatMap { $0 > 0 ? $0 : nil } ?? changed
                found.append((born, changed, id))
            }
        }
        guard complete, let serverNow else { return nil }
        // A little slack for the time the command took to arrive.
        let earliest = serverNow - sentSecondsAgo - 5
        return found.filter { $0.born >= earliest }.max { ($0.born, $0.changed) < ($1.born, $1.changed) }?.id
    }
}
