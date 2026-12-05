import Foundation

/// A running Codex moving on to a new conversation in the same process and
/// the same Herdr tab, as at the desk.
///
/// Codex 0.169 starts one with `/new` ("start a new chat during a
/// conversation"), `/clear` (the same, after clearing the terminal) and
/// `/fork` (a copy of this one), and with "Yes, clear context and implement"
/// ("Start a fresh thread") under a plan. Unlike Claude Code it writes the
/// new log only once the new conversation has its first message, and the
/// log names no conversation before it. Without Herdr's hook, Herdr goes on
/// reporting the old session for the pane.
public enum CodexNewSession {
    public static let commands: Set<String> = ["/new", "/clear", "/fork"]

    /// Whether a message is one of the commands: its first word.
    public static func starts(_ text: String) -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let first = trimmed.split(whereSeparator: \.isWhitespace).first else { return false }
        return commands.contains(String(first))
    }

    /// Whether answering `dialog` with `key` (a choice's number) starts a
    /// new conversation: "2. Yes, clear context and implement  Start a fresh
    /// thread" under Codex's plan. Codex words its choices in English.
    public static func startsFresh(dialog: String, key: String) -> Bool {
        guard let number = Int(key) else { return false }
        for raw in dialog.split(whereSeparator: \.isNewline) {
            var line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("›") { line = line.dropFirst().trimmingCharacters(in: .whitespaces) }
            guard line.hasPrefix("\(number). ") else { continue }
            let words = line.lowercased()
            return words.contains("clear context") || words.contains("fresh thread")
        }
        return false
    }

    /// When a Codex thread began, from its id: Codex 0.16x names threads
    /// with UUIDv7, whose first 48 bits are the Unix time in milliseconds.
    /// Nil for an id of another kind.
    public static func startTime(ofThread id: String) -> TimeInterval? {
        let hex = id.lowercased().filter(\.isHexDigit)
        guard hex.count == 32, hex[hex.index(hex.startIndex, offsetBy: 12)] == "7",
              let millis = UInt64(hex.prefix(12), radix: 16)
        else { return nil }
        return TimeInterval(millis) / 1000
    }

    // MARK: - A message that went to another conversation

    /// A piece of `text` to look for in a log as Codex writes it (JSON, with
    /// `"` and `\` escaped): its first line up to either of those, at most 80
    /// characters. Nil when that leaves too little to tell one message from
    /// another.
    public static func needle(for text: String) -> String? {
        let firstLine = text.split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
        let cut = firstLine.prefix { $0 != "\"" && $0 != "\\" }
        let piece = String(cut.prefix(80)).trimmingCharacters(in: .whitespaces)
        return piece.count >= 12 ? piece : nil
    }

    /// The Codex logs changed in the last `minutes` that hold `needle`: for
    /// each, `==> path <==`, the timestamp of the last line that holds it, and
    /// its working folder, after the server's own time (`xf-now <seconds>`).
    /// A message sent from here goes to whatever conversation the pane runs;
    /// after a `/new` at the desk Herdr still names the one before, and the
    /// message is found here instead.
    public static func holdingCommand(home: AgentHome, needle: String, withinMinutes minutes: Int) -> String {
        let string = #""(\\.|[^"\\])*""#
        return AgentShell.posix([
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(AgentSessionScan.doneMarker); exit 0; }",
            #"echo "xf-now $(date +%s)""#,
            #"for f in $(find sessions -type f -name 'rollout-*.jsonl' -mmin -\#(max(1, minutes)) 2>/dev/null); do "#
                + "t=$(LC_ALL=C grep -F -- \(AgentShell.quote(needle)) \"$f\" | tail -n 1 | LC_ALL=C grep -o '\"timestamp\":\"[^\"]*\"' | head -n 1); "
                + #"[ -n "$t" ] || continue; echo "==> $f <=="; echo "$t"; "#
                + #"head -n 1 "$f" | LC_ALL=C grep -E -o '"cwd": ?\#(string)|"source": ?\{"subagent"' | head -n 2; done"#,
            "echo \(AgentSessionScan.doneMarker)",
        ])
    }

    /// The conversation in `cwd` whose log took the message, from what
    /// `holdingCommand` printed: written no earlier than the message was sent
    /// (`sentSecondsAgo`, against the server's clock), not one of
    /// `excluding`, not a subagent's. The newest such log.
    public static func parseHolding(_ output: String, cwd: String, excluding: Set<String>, sentSecondsAgo: TimeInterval) -> String? {
        guard let index = AgentSessionScan.parseCodexIndex(output), let now = AgentSessionScan.serverNow(in: output) else { return nil }
        var stamps: [String: TimeInterval] = [:]
        var current: String?
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = String(raw)
            if line.hasPrefix("==> "), line.hasSuffix(" <==") {
                current = String(line.dropFirst(4).dropLast(4))
            } else if let path = current, line.hasPrefix("\"timestamp\":\"") {
                let value = line.dropFirst("\"timestamp\":\"".count).dropLast()
                stamps[path] = Self.time(String(value))
            }
        }
        let earliest = now - sentSecondsAgo - 10
        func folder(_ path: String) -> String { path.count > 1 && path.hasSuffix("/") ? String(path.dropLast()) : path }
        let candidates = index.cwd.compactMap { path, logCwd -> (name: String, id: String)? in
            guard folder(logCwd) == folder(cwd), !index.subagents.contains(path),
                  let stamp = stamps[path], stamp >= earliest
            else { return nil }
            let name = (path as NSString).lastPathComponent
            guard let id = AgentSessionScan.sessionId(fileName: name), !excluding.contains(id) else { return nil }
            return (name, id)
        }
        return candidates.max { $0.name < $1.name }?.id
    }

    /// `2026-11-15T04:03:31.123Z` in seconds.
    static func time(_ text: String) -> TimeInterval? {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = formatter.date(from: text) { return date.timeIntervalSince1970 }
        formatter.formatOptions = [.withInternetDateTime]
        return formatter.date(from: text)?.timeIntervalSince1970
    }
}
