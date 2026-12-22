import Foundation
import MuxviewFFI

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
    /// The first line of the title or prompt, short enough for a list row.
    public var displayTitle: String?
    /// Groups sessions into projects: the working folder when known, else
    /// the folder the agent keeps that folder's logs in.
    public var projectKey = ""
    /// The project's name; nil for a session in none, such as a Codex
    /// session whose working folder is not known (its log's folder is the
    /// day it ran).
    public var projectName: String?
    /// Whether a list still has to read the log.
    public var needsDetails = false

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
}

/// A folder on the server that a new session can start in.
public struct AgentFolder: Equatable, Sendable {
    public let name: String
    public let path: String

    public init(name: String, path: String) {
        self.name = name
        self.path = path
    }
}

/// What a list makes of the sessions the core found.
public enum AgentSessionScan {
    /// Sessions by project, newest project first. A project goes by the
    /// working folder any of its logs names.
    public static func projects(_ sessions: [AgentSession]) -> [AgentProject] {
        var order: [String] = []
        var groups: [String: [AgentSession]] = [:]
        for session in sessions where session.projectName != nil {
            if groups[session.projectKey] == nil { order.append(session.projectKey) }
            groups[session.projectKey, default: []].append(session)
        }
        return order.map { key in
            let members = groups[key] ?? []
            let named = members.first { $0.cwd != nil } ?? members.first
            return AgentProject(key: key, cwd: named?.cwd, name: named?.projectName ?? "", sessions: members)
        }
    }

    /// The name of the project whose logs an agent keeps in the folder
    /// `key`, where no log says which working folder that is.
    public static func projectName(key: String) -> String {
        sessionProjectName(key: key)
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
        guard !agents.isEmpty else { return Result() }
        let found = sessionsLive(
            sessions: sessions.map { FfiLiveMatchRow(id: $0.id, cwd: $0.cwd, title: $0.title) },
            agents: agents.map(\.ffi),
            kind: kind.ffi
        )
        return Result(bySession: found.bySession.mapValues(HerdrAgent.init), unmatched: found.unmatched.map(HerdrAgent.init))
    }
}
