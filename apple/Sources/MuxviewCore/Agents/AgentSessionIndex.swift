import Foundation

/// One session log in an agent's home folder.
public struct AgentSession: Identifiable, Equatable, Sendable, Hashable {
    /// The agent's session id: the uuid in the log's file name.
    public let id: String
    public let agent: AgentKind
    /// Absolute path of the log on the server; for a session kept in several
    /// files, the newest one.
    public let path: String
    public let mtime: Date
    public let size: Int64
    /// The session's earlier files, oldest first. Codex's desktop app starts
    /// a new file each time it opens a thread again
    /// (`rollout-<time>-<id>_<file id>.jsonl`), and only the new turns go in it.
    public var earlierParts: [String] = []
    /// The agent's own title for the session: Claude Code writes it into the
    /// log, Codex keeps it in its thread index (`session_index.jsonl`).
    public var title: String?
    /// What the person last asked; stands in for a missing title.
    public var lastPrompt: String?
    /// What the person asked first; stands in for a missing Codex title.
    public var firstPrompt: String?
    /// The folder the session ran in.
    public var cwd: String?
    /// The log itself has been read for the fields above. Until it changes,
    /// a list read again takes them over instead of asking the server.
    public var detailsLoaded: Bool

    public init(
        id: String,
        agent: AgentKind,
        path: String,
        mtime: Date,
        size: Int64,
        title: String? = nil,
        lastPrompt: String? = nil,
        firstPrompt: String? = nil,
        cwd: String? = nil,
        detailsLoaded: Bool = false
    ) {
        self.id = id
        self.agent = agent
        self.path = path
        self.mtime = mtime
        self.size = size
        self.title = title
        self.lastPrompt = lastPrompt
        self.firstPrompt = firstPrompt
        self.cwd = cwd
        self.detailsLoaded = detailsLoaded
    }

    /// Every file of the session, oldest first: read in this order, they are
    /// the whole conversation.
    public var parts: [String] { earlierParts + [path] }

    /// The file a list reads for the session's details. The first prompt is
    /// at the top of the session's first file; Claude Code's title and last
    /// prompt are at the end of its only one.
    public var detailPath: String { earlierParts.first ?? path }

    /// The folder that holds the log. Claude Code keeps one per project.
    public var folder: String { (path as NSString).deletingLastPathComponent }

    /// Groups sessions into projects: the working folder when known, else the
    /// log's own folder (Claude Code names it after the working folder).
    public var projectKey: String {
        switch agent {
        case .claude: return folder
        case .grok: return cwd ?? (folder as NSString).deletingLastPathComponent
        case .codex, .agy: return cwd ?? folder
        }
    }

    /// Whether the session belongs to a project. Codex files its logs by the
    /// day they started and the Antigravity CLI by conversation, so without
    /// the working folder there is no project. Grok names the folder of a
    /// working folder's sessions after it.
    public var hasProject: Bool { agent == .claude || agent == .grok || cwd != nil }

    /// Whether a list still has to read the log: a Codex session that Codex
    /// named, with its folder known, needs nothing more from it. Grok and the
    /// Antigravity CLI keep their titles beside the log.
    public var needsDetails: Bool {
        guard !detailsLoaded else { return false }
        return agent != .codex || title == nil || cwd == nil
    }

    /// The first line of the title or prompt, short enough for a list row.
    public var displayTitle: String? {
        for candidate in [title, lastPrompt, firstPrompt] {
            guard let candidate else { continue }
            // Codex's apps put the files, open tabs or review guidelines that
            // came with a message above what was typed.
            let text = agent == .codex ? CodexUserText.request(in: candidate) : candidate
            let line = text
                .split(whereSeparator: \.isNewline)
                .map { $0.trimmingCharacters(in: .whitespaces) }
                .first { !$0.isEmpty }
            if let line { return String(line.prefix(120)) }
        }
        return nil
    }
}

/// A working folder and the sessions that ran in it.
public struct AgentProject: Identifiable, Equatable, Sendable {
    public var id: String { key }
    public let key: String
    /// The working folder on the server, when a session's log named it.
    public let cwd: String?
    public let name: String
    public let sessions: [AgentSession]

    public init(key: String, cwd: String?, name: String, sessions: [AgentSession]) {
        self.key = key
        self.cwd = cwd
        self.name = name
        self.sessions = sessions
    }

    public var latest: Date { sessions.first?.mtime ?? .distantPast }
}

/// Finds session logs with two `exec` calls instead of reading the logs over
/// SFTP: logs run to tens of megabytes, and a list needs one line from each.
public enum AgentSessionScan {
    public static let doneMarker = "xf-done"

    /// Lists every log with its modification time and size.
    /// `stat` has no portable format flag, so GNU and BSD are both spelled out.
    /// Plain `sh`: a zsh login shell ends the script when a glob matches
    /// nothing, as in a Codex folder that has no sessions yet.
    ///
    /// One `stat` takes all the logs: `xargs` splits a list longer than the
    /// server takes in one command. Grok and the Antigravity CLI keep each
    /// session in a folder of its own, and a `stat` for each folder took
    /// seconds for a thousand sessions on a Mac, against a tenth of a
    /// second for one `stat`.
    public static func listCommand(home: AgentHome) -> String {
        AgentShell.posix(listScript(home: home))
    }

    /// `listCommand`'s lines, for `AgentRemote.runPacked`: a server with
    /// thousands of sessions lists a few hundred kilobytes, a tenth of that packed.
    public static func listScript(home: AgentHome) -> [String] {
        [
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            #"if stat -c %Y . >/dev/null 2>&1; then printf '%s\0' \#(home.kind.sessionDirGlob)\#(home.kind.sessionFileGlob) | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '%s\0' \#(home.kind.sessionDirGlob)\#(home.kind.sessionFileGlob) | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi"#,
            "echo \(doneMarker)",
        ]
    }

    /// Newest first, one entry per session. Nil when the listing did not finish.
    public static func parseList(_ output: String, home: AgentHome) -> [AgentSession]? {
        var sessions: [AgentSession] = []
        var complete = false
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: CharacterSet(charactersIn: "\r "))
            if line == doneMarker {
                complete = true
                continue
            }
            guard line.hasPrefix("xf-s ") else { continue }
            let parts = line.dropFirst("xf-s ".count).split(separator: " ", maxSplits: 2)
            guard parts.count == 3, let seconds = TimeInterval(parts[0]), let size = Int64(parts[1]) else { continue }
            let relative = String(parts[2])
            guard let id = sessionId(relativePath: relative, kind: home.kind) else { continue }
            var session = AgentSession(
                id: id,
                agent: home.kind,
                path: (home.path as NSString).appendingPathComponent(relative),
                mtime: Date(timeIntervalSince1970: seconds),
                size: size
            )
            if home.kind == .grok {
                let folders = relative.split(separator: "/")
                if folders.count >= 3 { session.cwd = grokFolder(encoded: String(folders[folders.count - 3])) }
            }
            sessions.append(session)
        }
        guard complete else { return nil }
        sessions = home.kind == .codex ? joiningParts(sessions) : onePerId(sessions)
        return sessions.sorted { ($0.mtime, $0.id) > ($1.mtime, $1.id) }
    }

    /// One entry per Claude Code session. A session continued from another folder can leave a log
    /// with the same id in a second project folder; the list keeps the newest one that holds
    /// anything (two rows of one session also broke Android's list, whose rows are keyed by session).
    static func onePerId(_ files: [AgentSession]) -> [AgentSession] {
        var kept: [String: AgentSession] = [:]
        for file in files {
            if let other = kept[file.id],
               (other.size > 0 ? 1 : 0, other.mtime, other.path) >= (file.size > 0 ? 1 : 0, file.mtime, file.path) {
                continue
            }
            kept[file.id] = file
        }
        return Array(kept.values)
    }

    /// One session per Codex thread: its files in the order their names give
    /// (the time each began), the newest as the session's own log.
    static func joiningParts(_ files: [AgentSession]) -> [AgentSession] {
        var order: [String] = []
        var byId: [String: [AgentSession]] = [:]
        for file in files {
            if byId[file.id] == nil { order.append(file.id) }
            byId[file.id, default: []].append(file)
        }
        return order.compactMap { id in
            let parts = (byId[id] ?? []).sorted {
                (($0.path as NSString).lastPathComponent, $0.path) < (($1.path as NSString).lastPathComponent, $1.path)
            }
            guard let newest = parts.last else { return nil }
            guard parts.count > 1 else { return newest }
            var joined = AgentSession(
                id: id,
                agent: newest.agent,
                path: newest.path,
                mtime: parts.map(\.mtime).max() ?? newest.mtime,
                size: newest.size
            )
            joined.earlierParts = parts.dropLast().map(\.path)
            return joined
        }
    }

    /// The session a log belongs to, from its path under the agent's folder:
    /// its file name for Claude Code and Codex; for Grok
    /// (`sessions/<folder>/<uuid>/chat_history.jsonl`) and the Antigravity CLI
    /// (`brain/<uuid>/.system_generated/logs/transcript_full.jsonl`), the
    /// session's folder. A Grok subagent's session (it works in a folder Grok
    /// makes for it, `~/.grok/worktrees/…/subagent-…`) is the work of the
    /// session that started it, and Grok lists it under that one.
    static func sessionId(relativePath: String, kind: AgentKind) -> String? {
        let parts = relativePath.split(separator: "/").map(String.init)
        switch kind {
        case .claude, .codex:
            return sessionId(fileName: parts.last ?? relativePath)
        case .grok:
            guard parts.count >= 3, parts[parts.count - 1] == kind.sessionFileGlob else { return nil }
            if let folder = grokFolder(encoded: parts[parts.count - 3]), isGrokSubagentFolder(folder) { return nil }
            return uuid(parts[parts.count - 2])
        case .agy:
            guard let at = parts.firstIndex(of: "brain"), at + 1 < parts.count else { return nil }
            return uuid(parts[at + 1])
        }
    }

    static func uuid(_ text: String) -> String? {
        UUID(uuidString: text) == nil ? nil : text.lowercased()
    }

    /// The working folder Grok names a folder of sessions after: the path,
    /// percent-encoded (`%2FUsers%2Fdev%2Fapp`).
    public static func grokFolder(encoded: String) -> String? {
        guard let path = encoded.removingPercentEncoding, path.hasPrefix("/") else { return nil }
        return path
    }

    static func isGrokSubagentFolder(_ path: String) -> Bool {
        path.contains("/.grok/worktrees/") && (path as NSString).lastPathComponent.hasPrefix("subagent-")
    }

    /// `<uuid>.jsonl` for Claude Code, `rollout-<time>-<uuid>.jsonl` for Codex
    /// (`rollout-<time>-<uuid>_<uuid>.jsonl` for a later file of the same
    /// thread; the first uuid is the thread's). Subagent logs
    /// (`agent-….jsonl`) are not sessions of their own.
    static func sessionId(fileName: String) -> String? {
        var stem = (fileName as NSString).deletingPathExtension
        if stem.hasPrefix("rollout-"), let mark = stem.lastIndex(of: "_") { stem = String(stem[..<mark]) }
        guard stem.count >= 36 else { return nil }
        let tail = String(stem.suffix(36))
        guard UUID(uuidString: tail) != nil else { return nil }
        if stem.count == 36 { return tail.lowercased() }
        return stem.hasPrefix("rollout-") ? tail.lowercased() : nil
    }

    public struct Detail: Equatable, Sendable {
        public var title: String?
        public var lastPrompt: String?
        public var firstPrompt: String?
        public var cwd: String?
    }

    /// Details are keyed by the file they were read from, `detailPath`.
    public static func apply(_ details: [String: Detail], to sessions: [AgentSession]) -> [AgentSession] {
        sessions.map { session in
            guard let detail = details[session.detailPath] else { return session }
            var updated = session
            updated.detailsLoaded = true
            if let title = detail.title, !title.isEmpty { updated.title = title }
            if let prompt = detail.lastPrompt, !prompt.isEmpty { updated.lastPrompt = prompt }
            if let prompt = detail.firstPrompt, !prompt.isEmpty { updated.firstPrompt = prompt }
            if let cwd = detail.cwd, !cwd.isEmpty { updated.cwd = cwd }
            return updated
        }
    }

    // MARK: - Codex's own records

    /// What Codex records about its sessions besides the logs' names. Its
    /// logs sit in a folder per day, so the folder says nothing about the
    /// project: each log's first line, the session's own record, names the
    /// working folder and says whether a subagent wrote the log. The names
    /// Codex shows for its threads are in its thread index.
    public struct CodexIndex: Equatable, Sendable {
        /// Working folder by log path, relative to the home folder.
        public var cwd: [String: String] = [:]
        /// Logs written by subagents, by relative path. They are work done
        /// inside another session, and Codex shows them under that one.
        public var subagents: Set<String> = []
        /// Thread names by session id.
        public var names: [String: String] = [:]

        public init() {}
    }

    static let namesMarker = "xf-names"

    /// The session a Codex started a moment ago in `cwd` writes: the newest
    /// such log (its name starts with its start time) that is not a
    /// subagent's and not one another agent is known to run.
    ///
    /// `bornAfter` (server time): a thread begun earlier is not the one; a
    /// `/new` makes its thread when it is typed, and its log at the first
    /// message. A thread whose id carries no time is not ruled out.
    public static func newCodexSession(
        in index: CodexIndex, cwd: String, excluding: Set<String>, bornAfter: TimeInterval? = nil
    ) -> String? {
        func folder(_ path: String) -> String { path.count > 1 && path.hasSuffix("/") ? String(path.dropLast()) : path }
        let wanted = folder(cwd)
        let candidates = index.cwd.compactMap { path, logCwd -> (name: String, id: String)? in
            guard folder(logCwd) == wanted, !index.subagents.contains(path) else { return nil }
            let name = (path as NSString).lastPathComponent
            guard let id = sessionId(fileName: name), !excluding.contains(id) else { return nil }
            if let bornAfter, let born = CodexNewSession.startTime(ofThread: id), born < bornAfter { return nil }
            return (name, id)
        }
        return candidates.max { $0.name < $1.name }?.id
    }

    /// Working folders and names from Codex's records; subagents' logs leave
    /// the list, as Codex itself lists them under the session they worked for.
    public static func apply(_ index: CodexIndex, to sessions: [AgentSession], home: AgentHome) -> [AgentSession] {
        let prefix = home.path.hasSuffix("/") ? home.path : home.path + "/"
        return sessions.compactMap { session in
            let relative = session.path.hasPrefix(prefix) ? String(session.path.dropFirst(prefix.count)) : session.path
            if index.subagents.contains(relative) { return nil }
            var updated = session
            if let cwd = index.cwd[relative] { updated.cwd = cwd }
            if let name = index.names[session.id] { updated.title = name }
            return updated
        }
    }

    /// Decodes `"key":"value"`. `cut` may have ended the value mid-string, so
    /// a broken tail is dropped until what is left decodes.
    static func jsonValue(_ line: String, key: String) -> String? {
        let prefix = "\"\(key)\":"
        guard line.hasPrefix(prefix) else { return nil }
        // Claude Code writes compact JSON; another writer may put a space after the colon.
        var literal = String(line.dropFirst(prefix.count)).trimmingCharacters(in: .whitespaces)
        guard literal.hasPrefix("\"") else { return nil }
        if let value = decode(literal) { return value }
        // `cut` counts bytes in a C locale and can split a character.
        while literal.hasSuffix("\u{FFFD}") { literal.removeLast() }
        // Cut short: close the string, backing off over a split escape.
        for _ in 0..<8 where literal.count > 1 {
            if let value = decode(literal + "\"") { return value + "…" }
            literal.removeLast()
        }
        return nil
    }

    private static func decode(_ literal: String) -> String? {
        guard let data = "[\(literal)]".data(using: .utf8),
              let array = try? JSONSerialization.jsonObject(with: data) as? [String]
        else { return nil }
        return array.first
    }

    // MARK: - Projects

    /// Sessions by project, newest project first. A Codex session whose
    /// working folder is not known is in none: its log's folder is a day.
    public static func projects(_ sessions: [AgentSession]) -> [AgentProject] {
        var order: [String] = []
        var groups: [String: [AgentSession]] = [:]
        for session in sessions where session.hasProject {
            if groups[session.projectKey] == nil { order.append(session.projectKey) }
            groups[session.projectKey, default: []].append(session)
        }
        return order.map { key in
            let members = groups[key] ?? []
            let cwd = members.lazy.compactMap(\.cwd).first
            return AgentProject(
                key: key,
                cwd: cwd,
                name: projectName(cwd: cwd, key: key),
                sessions: members
            )
        }
    }

    /// The working folder's name. Claude Code's folder name is the path with
    /// every separator turned into a dash, which cannot be turned back, so
    /// without a known path the whole encoded name is shown.
    public static func projectName(cwd: String?, key: String) -> String {
        if let cwd, !cwd.isEmpty {
            let name = (cwd as NSString).lastPathComponent
            return name.isEmpty ? cwd : name
        }
        let folder = (key as NSString).lastPathComponent
        return folder.hasPrefix("-") ? String(folder.dropFirst()) : folder
    }
}

/// Joins the logs with what Herdr says is running right now.
public enum AgentLiveMatch {
    public struct Result: Equatable, Sendable {
        /// Running agents by the id of the session they are in.
        public var bySession: [String: HerdrAgent] = [:]
        /// Running agents whose log could not be told apart.
        public var unmatched: [HerdrAgent] = []
    }

    public static func match(sessions: [AgentSession], agents: [HerdrAgent], kind: AgentKind) -> Result {
        var result = Result()
        let known = Dictionary(sessions.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        for agent in agents where agent.kind == kind {
            if let id = agent.sessionId?.lowercased() {
                // The log may not be listed yet (a session started seconds
                // ago); the id is still the truth.
                result.bySession[id] = agent
                continue
            }
            if let path = agent.sessionPath,
               let id = AgentSessionScan.sessionId(fileName: (path as NSString).lastPathComponent) {
                result.bySession[id] = agent
                continue
            }
            // No integration hook: Herdr knows the folder and the title only.
            // Claude Code shows the session title as its terminal title, so
            // folder plus title picks out one log; anything less is a guess.
            let candidates = known.values.filter { session in
                guard result.bySession[session.id] == nil, let cwd = agent.cwd, session.cwd == cwd else { return false }
                guard let title = agent.title, let own = session.title else { return false }
                return title == own
            }
            if candidates.count == 1, let only = candidates.first {
                result.bySession[only.id] = agent
            } else {
                result.unmatched.append(agent)
            }
        }
        return result
    }
}
