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

    /// Looks for one session's log, e.g. one that started a moment ago.
    /// Prints the same lines as `listCommand`; for Codex, one per file.
    public static func findCommand(home: AgentHome, sessionId: String) -> String {
        let id = sessionId.filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }
        let glob = home.kind.sessionDirGlob
        let files: String
        switch home.kind {
        case .claude: files = "\(glob)\(id).jsonl"
        case .codex: files = "\(glob)rollout-*-\(id).jsonl \(glob)rollout-*-\(id)_*.jsonl"
        case .grok: files = "sessions/*/\(id)/\(home.kind.sessionFileGlob)"
        case .agy: files = "brain/\(id)/.system_generated/logs/\(home.kind.sessionFileGlob)"
        }
        return AgentShell.posix([
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            #"if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" \#(files) 2>/dev/null; else stat -f "xf-s %m %z %N" \#(files) 2>/dev/null; fi"#,
            "echo \(doneMarker)",
        ])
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

    /// The logs worth a second look: the newest ones, plus the newest of each
    /// project so every project learns its working folder.
    public static func detailCandidates(_ sessions: [AgentSession], newest: Int = 60, limit: Int = 160) -> [AgentSession] {
        var picked = Array(sessions.prefix(newest))
        var seenProjects = Set(picked.map(\.projectKey))
        for session in sessions.dropFirst(newest) where picked.count < limit {
            if seenProjects.insert(session.projectKey).inserted { picked.append(session) }
        }
        return picked
    }

    /// Pulls the title, the last prompt and the working folder out of each
    /// log with `grep`, so the server reads the files and sends back a line.
    ///
    /// The agent writes the title and the last prompt again after every turn,
    /// so they are looked for in the end of the file only: a full pass over
    /// 40 logs (670 MB) took 16 s with BSD grep, the tails about one.
    /// The working folder is in the first lines, and `-m 1` stops there.
    public static func detailCommand(paths: [String], kind: AgentKind = .claude) -> String {
        let files = paths.map(AgentShell.quote).joined(separator: " ")
        let string = #""(\\.|[^"\\])*""#
        let title: String
        switch kind {
        case .grok, .agy:
            return outsideLogDetailCommand(files: files, kind: kind)
        case .claude:
            // Claude Code repeats its title and the last prompt after each turn.
            // One pass per key: after a few short turns the last lines are all
            // prompts, and a shared `tail` would drop the title.
            title = #"; tail -c \#(tailBytes) "$f" 2>/dev/null | LC_ALL=C grep -E -o '"aiTitle": ?\#(string)' | tail -n 1 | cut -c1-600"#
                + #"; tail -c \#(tailBytes) "$f" 2>/dev/null | LC_ALL=C grep -E -o '"lastPrompt": ?\#(string)' | tail -n 1 | cut -c1-600"#
        case .codex:
            // Codex keeps its titles outside the log (see `codexIndexCommand`);
            // this is for a thread it has not named. The first thing typed is
            // near the top, as `user_message` in older logs and as a
            // `UserMessage` item in newer ones; the lines before it hold the
            // model's instructions. Codex's apps put attached files or review
            // guidelines above the request, so that part goes before `cut`.
            let legacy = #"user_message",("client_id":"[^"]*",)?"message""#
            let item = #"UserMessage",("[A-Za-z_]+":"[^"]*",)*"content":\[\{"type":"text","text""#
            title = #"; head -n \#(codexHeadLines) "$f" 2>/dev/null | LC_ALL=C grep -E -o -m 1 '"type":"(\#(legacy)|\#(item)): ?\#(string)'"#
                + #" | sed -E -e 's/^.*"(message|text)": ?"/"firstPrompt":"/' -e 's/^"firstPrompt":".*## My request( for Codex)?:( |\\n)*/"firstPrompt":"/' | cut -c1-600"#
        }
        return AgentShell.login([
            "for f in \(files); do echo \"xf-f $f\""
                + title
                + #"; LC_ALL=C grep -E -o -m 1 '"cwd": ?\#(string)' "$f" 2>/dev/null | cut -c1-1200"#
                + "; done",
            "echo \(doneMarker)",
        ])
    }

    /// Grok keeps a session's title and working folder in `summary.json`
    /// beside its log; the first thing typed is the first `<user_query>` in
    /// the log, after the context Grok sends ahead of it.
    ///
    /// The Antigravity CLI keeps a conversation's title in
    /// `annotations/<id>.pbtxt` (`title:"…"`), and its working folder only in
    /// the conversation's SQLite database, as a protobuf record: the
    /// conversation's id, then the folder's `file://` URI as a string field
    /// (tag `:`, a length, the URI). The record is found with `grep -a` and
    /// sent as hex (`xf-ws`), so no `sqlite3` is needed on the server; before
    /// SQLite folds its journal in, the record is in the `-wal` file.
    ///
    /// Plain `sh`: only `grep`, `sed`, `od` and parameter expansion.
    private static func outsideLogDetailCommand(files: String, kind: AgentKind) -> String {
        let string = #""(\\.|[^"\\])*""#
        let body: String
        switch kind {
        case .grok:
            body = #"d=${f%/*}"#
                + #"; LC_ALL=C grep -E -o -m 1 '"session_summary": ?\#(string)' "$d/summary.json" 2>/dev/null | head -n 1 | sed -E 's/^"session_summary": ?/"aiTitle":/' | cut -c1-600"#
                + #"; LC_ALL=C grep -E -o -m 1 '"cwd": ?\#(string)' "$d/summary.json" 2>/dev/null | head -n 1 | cut -c1-1200"#
                + #"; LC_ALL=C grep -E -o -m 1 '"text": ?"<user_query>(\\.|[^"\\])*"' "$f" 2>/dev/null | head -n 1 | sed -E 's/^"text": ?"<user_query>(\\n)?/"firstPrompt":"/' | cut -c1-600"#
        default:
            body = #"h=${f%/brain/*}; i=${f%/.system_generated/*}; i=${i##*/}"#
                + #"; head -c 2000 "$h/annotations/$i.pbtxt" 2>/dev/null | sed -n 's/^title: *"/xf-title "/p' | head -n 1 | cut -c1-600; echo"#
                + #"; LC_ALL=C grep -E -o -m 1 '"content": ?"<USER_REQUEST>(\\.|[^"\\])*"' "$f" 2>/dev/null | head -n 1 | sed -E 's/^"content": ?"<USER_REQUEST>(\\n)?/"firstPrompt":"/' | cut -c1-600"#
                + #"; for x in "$h/conversations/$i.db" "$h/conversations/$i.db-wal"; do w=$(LC_ALL=C grep -a -o -m 1 "$i:..*" "$x" 2>/dev/null | head -c \#(workspaceBytes) | od -An -tx1 | tr -d ' \n'); [ -n "$w" ] && { echo "xf-ws $w"; break; }; done"#
        }
        return AgentShell.posix([
            "for f in \(files); do echo \"xf-f $f\"; \(body); done",
            "echo \(doneMarker)",
        ])
    }

    /// The id, the tag, two length bytes and a URI up to 1 KB.
    static let workspaceBytes = 36 + 1 + 2 + 1024

    /// Codex's own scanner looks this far for the first prompt.
    static let codexHeadLines = 210

    /// On 60 real logs a 64 KB tail found every title a 2 MB tail found.
    static let tailBytes = 256 * 1024

    public struct Detail: Equatable, Sendable {
        public var title: String?
        public var lastPrompt: String?
        public var firstPrompt: String?
        public var cwd: String?
    }

    /// Details by log path. Without the end marker the last log's lines may
    /// be missing, so that log is left for another read.
    public static func parseDetails(_ output: String) -> [String: Detail] {
        var details: [String: Detail] = [:]
        var current: String?
        var complete = false
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: CharacterSet(charactersIn: "\r"))
            if line == doneMarker {
                complete = true
                continue
            }
            if line.hasPrefix("xf-f ") {
                let path = String(line.dropFirst("xf-f ".count))
                current = path
                details[path] = Detail()
                continue
            }
            guard let current else { continue }
            if line.hasPrefix("xf-title ") {
                // The Antigravity CLI's title, a protobuf text-format string.
                if let value = AgyRecords.textFormatString(String(line.dropFirst("xf-title ".count))) {
                    details[current]?.title = value
                }
            } else if line.hasPrefix("xf-ws ") {
                if details[current]?.cwd == nil,
                   let folder = AgyRecords.workspace(hex: String(line.dropFirst("xf-ws ".count)), path: current) {
                    details[current]?.cwd = folder
                }
            } else if let value = jsonValue(line, key: "aiTitle") {
                details[current]?.title = value
            } else if let value = jsonValue(line, key: "lastPrompt") {
                details[current]?.lastPrompt = value
            } else if let value = jsonValue(line, key: "firstPrompt") {
                details[current]?.firstPrompt = requestOnly(value)
            } else if let value = jsonValue(line, key: "cwd"), details[current]?.cwd == nil {
                // One log line can name the folder more than once; the first is the session's.
                details[current]?.cwd = value
            }
        }
        if !complete, let current { details[current] = nil }
        return details
    }

    /// A first prompt Grok or the Antigravity CLI wrapped in a tag, without
    /// the closing tag and what followed it (the CLI's notes for the model).
    static func requestOnly(_ value: String) -> String {
        var text = value
        for tag in ["</user_query>", "</USER_REQUEST>"] {
            if let end = text.range(of: tag) { text = String(text[..<end.lowerBound]) }
        }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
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

    /// Takes over what an earlier read found in logs that have not changed
    /// since, so reading the list again asks the server only about the rest.
    public static func carry(_ known: [String: AgentSession], into sessions: [AgentSession]) -> [AgentSession] {
        guard !known.isEmpty else { return sessions }
        return sessions.map { session in
            guard let old = known[session.path], old.detailsLoaded,
                  old.mtime == session.mtime, old.size == session.size
            else { return session }
            var updated = session
            // A Codex title is not in the log; Codex's index is read every time.
            if session.agent != .codex { updated.title = old.title }
            updated.lastPrompt = old.lastPrompt
            updated.firstPrompt = old.firstPrompt
            updated.cwd = old.cwd
            updated.detailsLoaded = true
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

    /// The thread index gains a line each time Codex names a thread; its
    /// newest lines are enough for the sessions a list shows.
    static let codexNameLines = 4000
    static let namesMarker = "xf-names"

    /// The whole index in one `exec`. `head` labels each log's line with
    /// `==> path <==`, and the extra `/dev/null` keeps the label when `find`
    /// hands it a single log.
    public static func codexIndexCommand(home: AgentHome) -> String {
        let string = #""(\\.|[^"\\])*""#
        return AgentShell.posix([
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            #"find sessions -type f -name 'rollout-*.jsonl' -exec head -n 1 /dev/null {} + 2>/dev/null | LC_ALL=C grep -E -o '^==> .* <==$|"cwd": ?\#(string)|"source": ?\{"subagent"' | cut -c1-1200"#,
            "echo \(namesMarker)",
            "tail -n \(codexNameLines) session_index.jsonl 2>/dev/null | cut -c1-1000",
            "echo \(doneMarker)",
        ])
    }

    /// First lines of the Codex logs changed in the last `minutes`, in the
    /// format of `codexIndexCommand` without its names. Finds the log of a
    /// Codex started a moment ago: it takes no session id at start, and
    /// without Herdr's hook nothing reports one.
    ///
    /// The server's own time comes first (`xf-now <seconds>`), so a log's
    /// start can be weighed against when something was sent from here
    /// without trusting the two clocks to agree.
    public static func codexRecentCommand(home: AgentHome, withinMinutes minutes: Int) -> String {
        let string = #""(\\.|[^"\\])*""#
        return AgentShell.posix([
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            #"echo "xf-now $(date +%s)""#,
            #"find sessions -type f -name 'rollout-*.jsonl' -mmin -\#(max(1, minutes)) -exec head -n 1 /dev/null {} + 2>/dev/null | LC_ALL=C grep -E -o '^==> .* <==$|"cwd": ?\#(string)|"source": ?\{"subagent"' | cut -c1-1200"#,
            "echo \(doneMarker)",
        ])
    }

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

    /// The server time `codexRecentCommand` printed first.
    public static func serverNow(in output: String) -> TimeInterval? {
        for raw in output.split(whereSeparator: \.isNewline) where raw.hasPrefix("xf-now ") {
            return TimeInterval(raw.dropFirst("xf-now ".count).trimmingCharacters(in: .whitespaces))
        }
        return nil
    }

    /// The name Codex gave one thread, e.g. one that started a moment ago.
    /// Prints the same lines as the names part of `codexIndexCommand`.
    public static func codexNameCommand(home: AgentHome, sessionId: String) -> String {
        let id = sessionId.filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }
        return AgentShell.posix([
            "cd \(AgentShell.quote(home.path)) 2>/dev/null || { echo \(doneMarker); exit 0; }",
            "echo \(namesMarker)",
            "grep -F \(AgentShell.quote("\"\(id)\"")) session_index.jsonl 2>/dev/null | tail -n 1 | cut -c1-1000",
            "echo \(doneMarker)",
        ])
    }

    /// Nil when the output did not reach the end marker.
    public static func parseCodexIndex(_ output: String) -> CodexIndex? {
        var index = CodexIndex()
        var current: String?
        var inNames = false
        var complete = false
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: CharacterSet(charactersIn: "\r"))
            if line == doneMarker {
                complete = true
                continue
            }
            if line == namesMarker {
                inNames = true
                continue
            }
            if inNames {
                // `{"id":…,"thread_name":…,"updated_at":…}`; a later line renames.
                guard let data = line.data(using: .utf8),
                      let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let id = (object["id"] as? String)?.lowercased(), !id.isEmpty
                else { continue }
                let name = (object["thread_name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                index.names[id] = name.isEmpty ? nil : name
                continue
            }
            if line.hasPrefix("==> "), line.hasSuffix(" <=="), line.count > 8 {
                let path = String(line.dropFirst(4).dropLast(4))
                current = path == "/dev/null" ? nil : path
                continue
            }
            guard let current else { continue }
            if line.hasPrefix("\"source\"") {
                index.subagents.insert(current)
            } else if index.cwd[current] == nil, let cwd = jsonValue(line, key: "cwd"), !cwd.isEmpty {
                // The session's own folder comes first in its record.
                index.cwd[current] = cwd
            }
        }
        return complete ? index : nil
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
