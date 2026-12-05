import Foundation

/// Which session a running agent writes, read off its process: the record
/// Claude Code keeps of its running processes (`~/.claude/sessions/<pid>.json`),
/// Grok Build's (`~/.grok/active_sessions.json`), or the conversation the
/// Antigravity CLI holds open (`presence/<id>.lock`).
///
/// It only reads. It stands in for the agent's Herdr integration hook, which
/// a pane started without it lacks, and serves herdr-core, which has no hooks
/// at all. Codex keeps no such record; its log is found by its folder and
/// time (see `AgentSessionScan`).
public enum AgentProcessSession {
    /// The agents whose process says which session it runs.
    public static func reads(_ kind: AgentKind) -> Bool { kind != .codex }

    /// The agents whose own `/new` Herdr does not follow: Herdr goes on
    /// naming the session it first saw for the process, so the process is
    /// asked again now and then. Grok Build keeps the old session open beside
    /// the new one; the Antigravity CLI's `/new` (its `/clear`) holds a new
    /// conversation open in place of the old.
    public static func movesOn(_ kind: AgentKind) -> Bool { kind == .grok || kind == .agy }

    /// The agents whose process is asked again now and then while Herdr
    /// names a session: the ones that `movesOn`, and Claude Code, whose
    /// record names the session it runs at once, through `/clear` and
    /// `/resume` alike (2.1.337). Without Herdr's hook nothing else tells
    /// of a `/resume` typed at the desk. A record that is not whole JSON is
    /// never read (see `recordSession`); the logs stand in for it
    /// (`AgentRemote.followClears`).
    public static func asksAgain(_ kind: AgentKind) -> Bool { kind == .claude || movesOn(kind) }

    /// Whether a message starts a new session in the same process, as the
    /// agent reads it: the first word is its `/new` (Grok Build 1.0.92), or
    /// `/new` or `/clear` (the Antigravity CLI 1.5.22, one an alias of the
    /// other).
    public static func startsNew(_ text: String, kind: AgentKind) -> Bool {
        let commands: Set<String>
        switch kind {
        case .grok: commands = ["/new"]
        case .agy: commands = ["/new", "/clear"]
        case .claude, .codex: return false
        }
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let first = trimmed.split(whereSeparator: \.isWhitespace).first else { return false }
        return commands.contains(String(first))
    }

    /// `xf_sid <kind> <pid>`: the session id the process runs, or nothing.
    /// Grok Build lists every session a process has open, the one its `/new`
    /// began last: the latest `opened_at` is the one it runs. For the
    /// Antigravity CLI the open files are read: `/proc` on Linux, `lsof` on a
    /// Mac. No globs: zsh, a common login shell, stops at one that matches
    /// nothing; and `${p}`, as zsh reads `$p[…]` as a subscript.
    ///
    /// `xf_rec <pid>`: Claude Code's record of the process, whole, on one
    /// line. It is read here rather than searched, so that a record that is
    /// not whole JSON can be told (see `recordSession`).
    static let lookup = [
        "xf_sid() { k=$1; p=$2; i=; case $k in",
        #"grok) f="$HOME/.grok/active_sessions.json"; [ -f "$f" ] && i=$(tr -d '\n\r' < "$f" | tr '}' '\n' | grep "\"pid\": *${p}[^0-9]" | while IFS= read -r l; do s=$(printf '%s\n' "$l" | grep -o '"session_id": *"[0-9a-fA-F-]*"' | grep -o '[0-9a-fA-F-]\{36\}'); t=$(printf '%s\n' "$l" | grep -o '"opened_at": *"[^"]*"' | cut -d'"' -f4); [ -n "$s" ] && printf '%s %s\n' "$t" "$s"; done | sort | tail -n 1 | grep -o '[0-9a-fA-F-]\{36\}$') ;;"#,
        #"agy) if [ -d "/proc/$p/fd" ]; then o=$(ls -l "/proc/$p/fd" 2>/dev/null); else o=$(lsof -p "$p" -Fn 2>/dev/null); fi; i=$(printf '%s\n' "$o" | grep -o 'antigravity-cli/presence/[0-9a-fA-F-]*\.lock' | head -n 1 | grep -o '[0-9a-fA-F-]\{36\}') ;;"#,
        #"esac; [ -n "$i" ] && printf '%s\n' "$i"; };"#,
        #"xf_rec() { f="$HOME/.claude/sessions/$1.json"; [ -f "$f" ] && tr -d '\n\r' < "$f" | head -c 65536; }"#,
    ].joined(separator: " ")

    /// For Herdr's panes, in one round trip: each pane's foreground
    /// processes (`herdr pane process-info`), and the session the first of
    /// them that has one runs. Prints `xf-ps <agent id> <session id>`, and
    /// for a Claude Code each record its processes have, `xf-rec <agent id>
    /// <record>`.
    public static func herdrCommand(_ agents: [HerdrAgent]) -> String {
        var lines = ["command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }", lookup]
        for agent in agents {
            guard let kind = agent.kind, reads(kind) else { continue }
            let cli = HerdrCLI(session: agent.session ?? HerdrCLI.defaultSession)
            let info = (cli.program + ["pane", "process-info", "--pane", agent.paneId])
                .map(AgentShell.quote).joined(separator: " ")
            let pids = info + #" </dev/null 2>/dev/null | grep -o '"pid": *[0-9]*' | grep -o '[0-9]*$' | "#
            if kind == .claude {
                lines.append(
                    pids + #"while IFS= read -r p; do r=$(xf_rec "$p"); "#
                        + #"[ -n "$r" ] && printf '%s %s\n' \#(AgentShell.quote(recordMarker + agent.id)) "$r"; done"#
                )
            } else {
                lines.append(
                    pids + #"while IFS= read -r p; do i=$(xf_sid \#(kind.rawValue) "$p"); "#
                        + #"[ -n "$i" ] && { echo \#(AgentShell.quote(marker + agent.id)) "$i"; break; }; done"#
                )
            }
        }
        lines.append("echo \(doneMarker)")
        return AgentShell.login(lines)
    }

    /// For processes whose ids are known (herdr-core reports each
    /// terminal's foreground process): `xf-ps <id> <session id>` each, or
    /// for a Claude Code `xf-rec <id> <record>`.
    public static func pidCommand(_ processes: [(id: String, kind: AgentKind, pid: Int)]) -> String {
        var lines = [lookup]
        for process in processes where reads(process.kind) && process.pid > 0 {
            if process.kind == .claude {
                lines.append(
                    #"r=$(xf_rec \#(process.pid)); [ -n "$r" ] && printf '%s %s\n' \#(AgentShell.quote(recordMarker + process.id)) "$r""#
                )
            } else {
                lines.append(
                    #"i=$(xf_sid \#(process.kind.rawValue) \#(process.pid)); [ -n "$i" ] && echo \#(AgentShell.quote(marker + process.id)) "$i""#
                )
            }
        }
        lines.append("echo \(doneMarker)")
        return AgentShell.posix(lines)
    }

    static let marker = "xf-ps "
    static let recordMarker = "xf-rec "
    public static let doneMarker = "xf-done"

    /// The session a Claude Code record names, when the record is whole
    /// JSON from an interactive Claude Code; nil for anything else. Claude
    /// Code merges each change into the record it reads back, so one short
    /// write over a longer record leaves bytes after the JSON, and from then
    /// on the record keeps naming the session it named then (2.1.337).
    static func recordSession(_ record: String) -> String? {
        guard let object = try? JSONSerialization.jsonObject(with: Data(record.utf8)) as? [String: Any],
              let session = (object["sessionId"] as? String)?.lowercased(),
              session.count == 36, session.allSatisfy({ $0.isHexDigit || $0 == "-" })
        else { return nil }
        // A Claude Code another one runs for a task keeps a record too.
        if let kind = object["kind"] as? String, kind != "interactive" { return nil }
        return session
    }

    /// Session ids by agent (or terminal) id, lower-cased. Of a pane's
    /// records, the first one `recordSession` reads.
    public static func parse(_ output: String) -> [String: String] {
        var found: [String: String] = [:]
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix(recordMarker) {
                let rest = line.dropFirst(recordMarker.count)
                guard let brace = rest.range(of: " {") else { continue }
                let id = rest[..<brace.lowerBound].trimmingCharacters(in: .whitespaces)
                guard !id.isEmpty, found[id] == nil,
                      let session = recordSession(String(rest[rest.index(after: brace.lowerBound)...]))
                else { continue }
                found[id] = session
                continue
            }
            guard line.hasPrefix(marker), let space = line.lastIndex(of: " ") else { continue }
            let id = line[line.index(line.startIndex, offsetBy: marker.count)..<space].trimmingCharacters(in: .whitespaces)
            let session = line[line.index(after: space)...].lowercased()
            guard !id.isEmpty, session.count == 36,
                  session.allSatisfy({ $0.isHexDigit || $0 == "-" })
            else { continue }
            found[id] = session
        }
        return found
    }
}

/// When each agent without a session was last looked up, so a list that
/// polls Herdr reads the processes now and then, not on every poll.
final class ProcessSessionClock: @unchecked Sendable {
    static let shared = ProcessSessionClock()
    /// A process that named no session yet (an Antigravity CLI before its
    /// first message) is asked again after this long.
    static let retryAfter: TimeInterval = 20
    private let lock = NSLock()
    private var asked: [String: Date] = [:]

    /// Whether `agent` on `connection` is due a look now; marks it asked.
    func claim(_ connection: String, agent: String, now: Date) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        let key = connection + "|" + agent
        if let last = asked[key], now.timeIntervalSince(last) < Self.retryAfter { return false }
        asked[key] = now
        return true
    }
}

/// The session each herdr-core terminal's agent runs, once found: core keeps
/// none (Herdr keeps what it is told). By location and terminal, for the
/// process it was found in; a new process in the terminal starts over.
final class CoreSessionMemory: @unchecked Sendable {
    static let shared = CoreSessionMemory()
    private let lock = NSLock()
    private var known: [String: (pid: Int?, session: String)] = [:]

    private func key(_ connection: String, _ agent: HerdrAgent) -> String { connection + "|" + agent.id }

    func session(_ connection: String, agent: HerdrAgent) -> String? {
        lock.lock()
        defer { lock.unlock() }
        let stored = key(connection, agent)
        guard let entry = known[stored] else { return nil }
        // Found before core named the process (a moment after start): this one.
        if entry.pid == nil, let pid = agent.processId { known[stored] = (pid, entry.session) }
        guard entry.pid == nil || agent.processId == nil || entry.pid == agent.processId else { return nil }
        return entry.session
    }

    func remember(_ connection: String, agent: HerdrAgent, session: String) {
        lock.lock()
        defer { lock.unlock() }
        known[key(connection, agent)] = (agent.processId, session)
    }

    /// The terminal's agent left the session it was known to run, for one
    /// nothing names.
    func drop(_ connection: String, agent: HerdrAgent) {
        lock.lock()
        defer { lock.unlock() }
        known[key(connection, agent)] = nil
    }

    /// Drops the terminals of `connection` that are gone.
    func forget(_ connection: String, except live: [HerdrAgent]) {
        lock.lock()
        defer { lock.unlock() }
        let keep = Set(live.map { key(connection, $0) })
        for stored in known.keys where stored.hasPrefix(connection + "|") && !keep.contains(stored) {
            known[stored] = nil
        }
    }
}

/// The session a Herdr pane's agent moved on to with its own `/new` (or a
/// Claude Code's `/resume`) while Herdr goes on naming the one before
/// (Grok Build takes no report of it; a Claude Code's stays here until
/// Herdr takes the report), or that it left the one Herdr names for one
/// nothing names.
/// By location and pane, for as long as Herdr names the same session as
/// when the move was found; once Herdr names another (it took the report,
/// or the pane runs a new process), Herdr is right again.
final class PaneSessionMemory: @unchecked Sendable {
    static let shared = PaneSessionMemory()
    private let lock = NSLock()
    /// `named`: what Herdr named when the move was found; nil until the
    /// next list says (a move found from the session screen). `session`
    /// nil: the pane left the session Herdr names, and nothing says which
    /// one it runs now.
    private var known: [String: (named: String?, session: String?)] = [:]

    /// What a pane runs, as far as found here.
    enum Look: Equatable {
        /// What Herdr names.
        case herdr
        case session(String)
        /// Not what Herdr names, and nothing says what.
        case unknown
    }

    private func key(_ connection: String, _ agent: HerdrAgent) -> String { connection + "|" + agent.id }

    /// What `agent` runs now, Herdr's list as it came (`named` its session).
    func look(_ connection: String, agent: HerdrAgent) -> Look {
        lock.lock()
        defer { lock.unlock() }
        let stored = key(connection, agent)
        guard let entry = known[stored] else { return .herdr }
        let named = agent.sessionId?.lowercased()
        guard let basis = entry.named else {
            known[stored] = (named, entry.session)
            guard let session = entry.session, session != named else { return .herdr }
            return .session(session)
        }
        guard basis == named, entry.session != named else {
            known[stored] = nil
            return .herdr
        }
        return entry.session.map(Look.session) ?? .unknown
    }

    /// The session `agent` runs now, Herdr's list as it came; nil when
    /// Herdr is right, or when nothing says.
    func session(_ connection: String, agent: HerdrAgent) -> String? {
        guard case .session(let id) = look(connection, agent: agent) else { return nil }
        return id
    }

    func remember(_ connection: String, agent: HerdrAgent, named: String?, session: String) {
        lock.lock()
        defer { lock.unlock() }
        known[key(connection, agent)] = (named?.lowercased(), session.lowercased())
    }

    /// The pane left `named`, the session Herdr names for it, for one
    /// nothing names: until Herdr names another, it runs no known session.
    func rememberUnknown(_ connection: String, agent: HerdrAgent, named: String) {
        lock.lock()
        defer { lock.unlock() }
        known[key(connection, agent)] = (named.lowercased(), nil)
    }

    /// For a pane that runs no known session (`Look.unknown`), the session
    /// Herdr names for it: its logs are read from there.
    func unknownBasis(_ connection: String, agentId: String) -> String? {
        lock.lock()
        defer { lock.unlock() }
        guard let entry = known[connection + "|" + agentId], entry.session == nil else { return nil }
        return entry.named
    }

    func drop(_ connection: String, agent: HerdrAgent) {
        lock.lock()
        defer { lock.unlock() }
        known[key(connection, agent)] = nil
    }

    /// Drops the panes of `connection` that are gone.
    func forget(_ connection: String, except live: [HerdrAgent]) {
        lock.lock()
        defer { lock.unlock() }
        let keep = Set(live.map { key(connection, $0) })
        for stored in known.keys where stored.hasPrefix(connection + "|") && !keep.contains(stored) {
            known[stored] = nil
        }
    }
}
