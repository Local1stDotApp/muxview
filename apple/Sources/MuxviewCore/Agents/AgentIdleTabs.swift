import Foundation

/// Tabs XFiles opened in Herdr, closed once the agent in them has sat idle
/// past its prompt cache.
///
/// Every New Session, and every Continue of a session that is not running,
/// opens a tab; nothing else closes them. Claude Code keeps its prompt cache
/// for an hour on a subscription, and compacts a long conversation shortly
/// before the hour is up (its `idleCompaction`). Once a session has sat for
/// the hour, the process holds nothing its log does not: closing the tab and
/// resuming later re-reads what continuing in the old process would.
///
/// Only an agent XFiles started (its name starts `xf-`) is closed, and only
/// when it waits at its prompt with an empty box, runs nothing in the
/// background, is not the pane in front, and its log has not changed for the
/// hour. A conversation big enough for idle compaction may keep that summary
/// in memory only, and a resume would re-read the whole conversation instead,
/// so it keeps its tab longer.
///
/// Codex asks for a shorter cache (its notes give 30 minutes for current
/// models), holds no summary of its own outside its log, and `codex resume`
/// replays the whole log, so its tabs close after the same hour.
public enum AgentIdleTabs {
    /// Claude Code's prompt cache on a subscription.
    public static let idleAfter: TimeInterval = 60 * 60
    /// For a conversation that may hold an idle-compaction summary.
    public static let bigIdleAfter: TimeInterval = 6 * 60 * 60
    /// The smallest conversation Claude Code compacts while idle
    /// (`CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS` can go no lower; 200k by default).
    public static let compactableTokens = 100_000
    /// How often one server is looked over.
    public static let interval: TimeInterval = 5 * 60
    /// How often a server's Claude Code logs are read for a `/new` typed at
    /// the desk (see `followed`), unless a screen needs it at once.
    public static let followInterval: TimeInterval = 20

    /// An agent XFiles started: Herdr names it after XFiles' own scheme.
    public static func isOwn(_ agent: HerdrAgent) -> Bool {
        agent.name?.hasPrefix("xf-") == true
    }

    /// XFiles' own agents of `kind` with a session: the ones whose logs are read.
    public static func own(_ agents: [HerdrAgent], kind: AgentKind = .claude) -> [HerdrAgent] {
        agents.filter { isOwn($0) && $0.kind == kind && $0.sessionId != nil }
    }

    /// XFiles' own agents of `kind` waiting at their prompt, not in front,
    /// and not in `keep` (agent or session ids): the ones worth a closer look.
    public static func candidates(_ agents: [HerdrAgent], kind: AgentKind = .claude, keep: Set<String> = []) -> [HerdrAgent] {
        own(agents, kind: kind).filter { agent in
            guard agent.status.acceptsPrompt, !agent.focused, let id = agent.sessionId?.lowercased() else { return false }
            return !keep.contains(agent.id) && !keep.contains(id)
        }
    }

    /// Every Claude Code pane with a session, XFiles' own and the desk's:
    /// the ones whose logs are read for a `/new` typed at the desk. Without
    /// Herdr's hook nothing else tells Herdr, and a session it no longer
    /// names would look as if nothing ran it.
    public static func followed(_ agents: [HerdrAgent]) -> [HerdrAgent] {
        agents.filter { $0.kind == .claude && $0.sessionId != nil }
    }

    /// Panes whose conversation moved on with a `/new` Herdr was not told
    /// about, with the session each runs now (see `current`), XFiles' own
    /// and the desk's. Claude Code only: its new log says it began with the
    /// command, and when; Codex's says neither, so a Codex is never reported
    /// as moved on a guess. Nor is a Claude Code: only a step its log or its
    /// birth time ties to the one before counts.
    public static func moved(_ agents: [HerdrAgent], logs: [String: Log], claimed: Set<String>) -> [(agent: HerdrAgent, sessionId: String)] {
        followed(agents).compactMap { agent in
            guard let id = agent.sessionId?.lowercased(), let log = logs[id] else { return nil }
            let now = current(log, claimed: claimed.subtracting([id]), sure: true).id
            return now == id ? nil : (agent, now)
        }
    }

    /// One log file, as `logCommand` read it.
    public struct LogFile: Equatable, Sendable {
        public let id: String
        /// When the file was made; nil where the file system does not keep it.
        public let born: Date?
        public let modified: Date
        /// What the last answer was given, in tokens: what the next turn
        /// sends. Nil before the first answer.
        public let contextTokens: Int?
        /// The session a `/clear` began this one from, where the log says:
        /// Claude Code 2.1.330 and later write a `derived-from` line first.
        public let parent: String?

        public init(id: String, born: Date? = nil, modified: Date, contextTokens: Int?, parent: String? = nil) {
            self.id = id
            self.born = born
            self.modified = modified
            self.contextTokens = contextTokens
            self.parent = parent
        }
    }

    /// A pane's log: the one Herdr names, and the newer logs in its folder
    /// that began with a `/clear` (Claude Code), or the newer logs in its
    /// working folder (Codex, whose new log names no command).
    public struct Log: Equatable, Sendable {
        public let file: LogFile
        public let cleared: [LogFile]
        public let kind: AgentKind

        public init(file: LogFile, cleared: [LogFile] = [], kind: AgentKind = .claude) {
            self.file = file
            self.cleared = cleared
            self.kind = kind
        }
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
    public static func current(_ log: Log, claimed: Set<String>, sure: Bool = false) -> LogFile {
        var current = log.file
        var used: Set<String> = [current.id]
        let codex = log.kind == .codex
        func steps(_ next: LogFile, _ previous: LogFile) -> Bool {
            codex ? begunAfter(next, previous) : follows(next, previous, sure: sure)
        }
        while let next = log.cleared
            .filter({ !used.contains($0.id) && !claimed.contains($0.id) && steps($0, current) })
            .min(by: { ($0.born ?? $0.modified) < ($1.born ?? $1.modified) }) {
            current = next
            used.insert(next.id)
        }
        return current
    }

    private static func follows(_ next: LogFile, _ previous: LogFile, sure: Bool) -> Bool {
        if let parent = next.parent { return parent == previous.id }
        guard let born = next.born else { return !sure && next.modified >= previous.modified }
        return abs(born.timeIntervalSince(previous.modified)) <= 10
    }

    private static func begunAfter(_ next: LogFile, _ previous: LogFile) -> Bool {
        (next.born ?? next.modified).timeIntervalSince(previous.modified) >= -10
    }

    /// Each session's log: `xf-log <id> <birth> <mtime>`, then the newer
    /// logs in its folder a `/clear` began, `xf-sib <id> <birth> <mtime>
    /// [<session it was cleared from>]` each; after every header, unless
    /// `tokens` is off, the token counts of that log's last answer
    /// (`"input_tokens":2` …). Claude Code's logs carry large request lines,
    /// so only the tail is read.
    public static func logCommand(home: AgentHome, sessionIds: [String], tokens: Bool = true) -> String {
        if home.kind == .codex { return codexLogCommand(home: home, sessionIds: sessionIds) }
        if home.kind == .grok || home.kind == .agy { return folderLogCommand(home: home, sessionIds: sessionIds) }
        var lines = [
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            tokens
                ? #"u() { tail -c 1000000 "$1" 2>/dev/null | grep '"type":"assistant"' | grep '"usage"' | tail -n 1 | grep -o '"\(input_tokens\|cache_read_input_tokens\|cache_creation_input_tokens\)":[0-9]*' | head -n 3; }"#
                : "u() { :; }",
            #"t() { if stat -c %Y . >/dev/null 2>&1; then stat -c '%W %Y' "$1"; else stat -f '%B %m' "$1"; fi; }"#,
            // The session a /clear began this log from, where it names one.
            #"p() { head -n 12 "$1" | grep '"type":"derived-from"' | grep -o '"id":"[0-9a-fA-F-]*","via":"clear"' | head -n 1 | cut -d'"' -f4; }"#,
        ]
        for raw in sessionIds {
            let id = raw.lowercased().filter { $0.isASCII && ($0.isHexDigit || $0 == "-") }
            guard !id.isEmpty else { continue }
            lines.append(
                #"for f in \#(home.kind.sessionDirGlob)\#(id).jsonl; do [ -f "$f" ] || continue; echo "xf-log \#(id) $(t "$f")"; u "$f"; "#
                    + #"for g in $(find "${f%/*}" -maxdepth 1 -type f -name '*.jsonl' -newer "$f" 2>/dev/null); do "#
                    + #"head -n 12 "$g" | grep -q '<command-name>/clear</command-name>' || continue; n=${g##*/}; echo "xf-sib ${n%.jsonl} $(t "$g") $(p "$g")"; u "$g"; done; "#
                    + "break; done"
            )
        }
        lines.append("echo \(doneMarker)")
        return AgentShell.posix(lines)
    }

    /// Codex's logs (`sessions/<y>/<m>/<d>/rollout-<time>-<id>.jsonl`):
    /// `xf-log <id> <birth> <mtime>` each, then every newer log whose first
    /// line names the same working folder, `xf-sib <file name> <birth>
    /// <mtime>`. No token counts: Codex's tabs all wait the same hour.
    static func codexLogCommand(home: AgentHome, sessionIds: [String]) -> String {
        var lines = [
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            #"t() { if stat -c %Y . >/dev/null 2>&1; then stat -c '%W %Y' "$1"; else stat -f '%B %m' "$1"; fi; }"#,
        ]
        for raw in sessionIds {
            let id = raw.lowercased().filter { $0.isASCII && ($0.isHexDigit || $0 == "-") }
            guard !id.isEmpty else { continue }
            lines.append(
                #"for f in \#(home.kind.sessionDirGlob)rollout-*-\#(id).jsonl; do [ -f "$f" ] || continue; echo "xf-log \#(id) $(t "$f")"; "#
                    + #"c=$(head -n 1 "$f" | LC_ALL=C grep -o '"cwd": \{0,1\}"[^"]*"' | head -n 1); [ -n "$c" ] || break; "#
                    + #"for g in $(find sessions -type f -name 'rollout-*.jsonl' -newer "$f" 2>/dev/null); do "#
                    + #"head -n 1 "$g" | LC_ALL=C grep -qF "$c" || continue; echo "xf-sib ${g##*/} $(t "$g")"; done; "#
                    + "break; done"
            )
        }
        lines.append("echo \(doneMarker)")
        return AgentShell.posix(lines)
    }

    /// Grok's and the Antigravity CLI's logs, each in the session's own
    /// folder: `xf-log <id> <birth> <mtime>`. No token counts and no logs
    /// a `/new` began: their tabs all wait the same hour.
    static func folderLogCommand(home: AgentHome, sessionIds: [String]) -> String {
        var lines = [
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            #"t() { if stat -c %Y . >/dev/null 2>&1; then stat -c '%W %Y' "$1"; else stat -f '%B %m' "$1"; fi; }"#,
        ]
        for raw in sessionIds {
            let id = raw.lowercased().filter { $0.isASCII && ($0.isHexDigit || $0 == "-") }
            guard !id.isEmpty else { continue }
            let pattern = home.kind == .grok
                ? "sessions/*/\(id)/\(home.kind.sessionFileGlob)"
                : "brain/\(id)/.system_generated/logs/\(home.kind.sessionFileGlob)"
            lines.append(#"for f in \#(pattern); do [ -f "$f" ] || continue; echo "xf-log \#(id) $(t "$f")"; break; done"#)
        }
        lines.append("echo \(doneMarker)")
        return AgentShell.posix(lines)
    }

    public static let doneMarker = "xf-done"

    /// What `logCommand` printed, by session id; nil when it did not finish.
    public static func parseLogs(_ output: String, kind: AgentKind = .claude) -> [String: Log]? {
        var logs: [String: Log] = [:]
        var owner: String?
        var file: (id: String, born: Date?, modified: Date, tokens: [String: Int], parent: String?)?
        var isSibling = false
        var complete = false
        func close() {
            guard let entry = file, let owner else { return }
            let counts = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].compactMap { entry.tokens[$0] }
            let read = LogFile(
                id: entry.id, born: entry.born, modified: entry.modified,
                contextTokens: counts.isEmpty ? nil : counts.reduce(0, +), parent: entry.parent
            )
            if isSibling {
                if let log = logs[owner] { logs[owner] = Log(file: log.file, cleared: log.cleared + [read], kind: kind) }
            } else {
                logs[owner] = Log(file: read, kind: kind)
            }
            file = nil
        }
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: CharacterSet(charactersIn: "\r "))
            if line == doneMarker {
                close()
                complete = true
            } else if line.hasPrefix("xf-log ") || line.hasPrefix("xf-sib ") {
                close()
                let parts = line.split(separator: " ")
                guard parts.count == 4 || parts.count == 5, let modified = TimeInterval(parts[3]) else { continue }
                let born = TimeInterval(parts[2]).flatMap { $0 > 0 ? Date(timeIntervalSince1970: $0) : nil }
                isSibling = line.hasPrefix("xf-sib ")
                if !isSibling { owner = String(parts[1]) }
                // A Codex sibling comes as its file name.
                let id = AgentSessionScan.sessionId(fileName: String(parts[1])) ?? String(parts[1]).lowercased()
                let parent = parts.count == 5 && isSibling ? String(parts[4]).lowercased() : nil
                file = (id, born, Date(timeIntervalSince1970: modified), [:], parent)
            } else if file != nil, line.hasPrefix("\""), let colon = line.lastIndex(of: ":") {
                let key = line[line.index(after: line.startIndex)..<colon].trimmingCharacters(in: CharacterSet(charactersIn: "\""))
                // The first of each: the totals come before the per-call breakdown.
                if file?.tokens[key] == nil, let value = Int(line[line.index(after: colon)...]) {
                    file?.tokens[key] = value
                }
            }
        }
        return complete ? logs : nil
    }

    /// The agent's box is on screen and empty, and nothing runs in the
    /// background; for Codex also no picker is up (Herdr reads one as idle).
    /// `plainRead`: the screen came without colours (herdr-core), so the
    /// agent's box is read by its known hints (`AgentScreens.inputBox`).
    static func restsEmpty(screen: String, kind: AgentKind, plainRead: Bool = false) -> Bool {
        let plain = ClaudeInputBox.plainText(screen: screen)
        guard AgentScreens.inputBox(kind: kind, ansiScreen: screen, plain: plainRead)?.isEmpty == true else { return false }
        switch kind {
        case .claude:
            guard let background = ClaudeScreens.background(screen: plain) else { return false }
            return background.count == 0
        case .codex:
            guard CodexScreens.backgroundTerminals(screen: plain) == 0 else { return false }
            return CodexScreens.dialog(screen: plain) == nil
        case .grok:
            return GrokScreens.dialog(screen: plain) == nil && GrokScreens.activity(screen: plain) == nil
        case .agy:
            return AgyScreens.activity(screen: plain) == nil
        }
    }

    /// How long a session sits before its tab closes.
    public static func idleLimit(_ file: LogFile) -> TimeInterval {
        (file.contextTokens ?? 0) >= compactableTokens ? bigIdleAfter : idleAfter
    }

    /// Whether the pane's conversation has sat past its limit. `claimed`:
    /// the sessions every other agent runs.
    public static func isIdle(_ log: Log, claimed: Set<String>, now: Date) -> Bool {
        let file = current(log, claimed: claimed)
        return now.timeIntervalSince(file.modified) >= idleLimit(file)
    }

    /// The candidates to close now. `screens` are their screens read with
    /// ANSI styling, by agent id: the box must be there and empty (a draft,
    /// a menu or a dialog keeps the tab), with nothing running in the
    /// background. A log that could not be read keeps the tab.
    public static func closable(
        _ candidates: [HerdrAgent],
        logs: [String: Log],
        screens: [String: String],
        claimed: Set<String> = [],
        now: Date = Date()
    ) -> [HerdrAgent] {
        candidates.filter { agent in
            guard let id = agent.sessionId?.lowercased(), let log = logs[id],
                  isIdle(log, claimed: claimed.subtracting([id]), now: now),
                  let screen = screens[agent.id]
            else { return false }
            return restsEmpty(screen: screen, kind: log.kind, plainRead: agent.isCore)
        }
    }
}
