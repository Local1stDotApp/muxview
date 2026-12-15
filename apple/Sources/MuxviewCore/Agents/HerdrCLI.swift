import Foundation
import MuxviewFFI

/// What Herdr says an agent is doing.
public enum HerdrAgentStatus: String, Sendable, Equatable {
    case idle
    case working
    /// Waiting at an approval or question dialog.
    case blocked
    /// Finished a turn nobody has looked at yet.
    case done
    case unknown

    /// The agent is at its prompt and takes a message.
    public var acceptsPrompt: Bool { self == .idle || self == .done }
}

/// One agent in a Herdr pane, as `herdr agent list` reports it.
public struct HerdrAgent: Equatable, Sendable, Identifiable {
    /// Pane ids repeat from one Herdr session to the next; the session tells them apart.
    public var id: String { session.map { $0 + "/" + paneId } ?? paneId }
    public let paneId: String
    /// The Herdr session the agent runs in: the location's own, the server's
    /// default one (a plain `herdr` at the desk), or another named one.
    public let session: String?
    public let name: String?
    /// Herdr's label for the agent, e.g. `claude`.
    public let agent: String?
    public let status: HerdrAgentStatus
    public let cwd: String?
    /// The agent's own terminal title; Claude Code puts the session title there.
    public let title: String?
    /// The agent's session id. Present only when the agent's Herdr integration
    /// hook is installed; without it Herdr sees the screen but not the session.
    public let sessionId: String?
    public let sessionPath: String?
    /// The tab the pane sits in.
    public let tabId: String?
    /// The pane Herdr has in front: the one an attached terminal shows.
    public let focused: Bool
    /// The agent's process, where the multiplexer says (herdr-core does).
    public let processId: Int?

    public init(
        paneId: String,
        name: String? = nil,
        agent: String? = nil,
        status: HerdrAgentStatus = .unknown,
        cwd: String? = nil,
        title: String? = nil,
        sessionId: String? = nil,
        sessionPath: String? = nil,
        session: String? = nil,
        tabId: String? = nil,
        focused: Bool = false,
        processId: Int? = nil
    ) {
        self.paneId = paneId
        self.session = session
        self.name = name
        self.agent = agent
        self.status = status
        self.cwd = cwd
        self.title = title
        self.sessionId = sessionId
        self.sessionPath = sessionPath
        self.tabId = tabId
        self.focused = focused
        self.processId = processId
    }

    /// What `herdr agent …` commands take: the name when there is one.
    public var target: String { name ?? paneId }

    /// A terminal of herdr-core rather than a pane of Herdr's TUI.
    public var isCore: Bool { session == HerdrCore.session }

    /// A terminal of Rex rather than a pane of Herdr's TUI.
    public var isRex: Bool { session == Rex.session }

    /// A terminal of herdr-core or Rex, which keep no session for it: its
    /// agent is known by what it reports and by its process, and no hook
    /// tells of it.
    public var knownByProcess: Bool { isCore || isRex }

    /// Whether a terminal can show it: one attaches to its Herdr session or
    /// its core terminal. Rex has no command that does.
    public var canOpenTerminal: Bool { !isRex }

    /// What the SSH terminal attaches to show this agent: its Herdr
    /// session, or its core terminal (`HerdrCore.attachSession`); nothing
    /// for a Rex terminal.
    public var terminalSession: String? {
        if isCore { return HerdrCore.attachSession(paneId) }
        return isRex ? nil : session
    }

    /// The same agent, running `sessionId` now: Herdr was told, or its hook said so.
    public func running(sessionId: String) -> HerdrAgent {
        HerdrAgent(
            paneId: paneId, name: name, agent: agent, status: status, cwd: cwd, title: title,
            sessionId: sessionId, sessionPath: nil, session: session, tabId: tabId, focused: focused, processId: processId
        )
    }

    /// The same agent with no session: one whose pane moved on to a
    /// conversation that has no log yet (Codex after `/new`).
    public func withoutSession() -> HerdrAgent {
        HerdrAgent(
            paneId: paneId, name: name, agent: agent, status: status, cwd: cwd, title: title,
            sessionId: nil, sessionPath: nil, session: session, tabId: tabId, focused: focused, processId: processId
        )
    }

    /// The same agent in another state: a Codex waiting at a picker Herdr
    /// reads as idle is shown as waiting.
    public func with(status: HerdrAgentStatus) -> HerdrAgent {
        HerdrAgent(
            paneId: paneId, name: name, agent: agent, status: status, cwd: cwd, title: title,
            sessionId: sessionId, sessionPath: sessionPath, session: session, tabId: tabId, focused: focused, processId: processId
        )
    }

    public var kind: AgentKind? { agent.flatMap(AgentKind.init(rawValue:)) }

    /// The pane's title when it says something about the session. Until the
    /// agent names its session the title is only the command ("claude").
    public var sessionTitle: String? {
        guard let title = title?.trimmingCharacters(in: .whitespaces), !title.isEmpty else { return nil }
        let generic = AgentKind.allCases.flatMap { [$0.displayName, $0.binaryName, $0.speakerName] }
        return generic.contains { $0.caseInsensitiveCompare(title) == .orderedSame } ? nil : title
    }
}

/// An error Herdr answered with, e.g. `server_not_running`, `agent_blocked`.
public struct HerdrError: Error, Equatable, Sendable, LocalizedError {
    public let code: String
    public let message: String

    public init(code: String, message: String) {
        self.code = code
        self.message = message
    }

    public var errorDescription: String? { message }

    public static let serverNotRunning = "server_not_running"
    public static let agentBlocked = "agent_blocked"
    /// Claude Code's input box kept text XFiles could not clear, so the
    /// message was not typed after it.
    public static let inputNotEmpty = "input_not_empty"
    /// Herdr is missing, or it printed nothing this client understands.
    public static let noReply = "no_reply"
    /// The agent's terminal ended, or runs no agent now.
    public static let agentGone = "agent_not_found"
}

public enum HerdrIntegrationState: Equatable, Sendable {
    case notInstalled
    case current
    case outdated
}

/// One Herdr session on a server: the one a plain `herdr` at the desk uses, or
/// another an agent runs in. Muxview's Rust core builds and runs Herdr's
/// commands; this names the session, and the arguments an agent starts with.
public struct HerdrCLI: Sendable, Equatable {
    /// The session a plain `herdr` attaches. XFiles uses it too, so the desk,
    /// the phone and the agent apps all see the same workspaces and agents.
    public static let defaultSession = herdrConstants().herdrDefaultSession

    public let session: String

    public init(session: String = HerdrCLI.defaultSession) {
        self.session = Self.sanitizeSessionName(
            session,
            fallback: HerdrCLI.defaultSession,
            maxLength: 32
        )
    }

    /// A session name safe on a command line: lowercase letters, digits, `-`
    /// and `_`, runs of `-` collapsed, at most `maxLength` long.
    public static func sanitizeSessionName(_ raw: String, fallback: String = "session", maxLength: Int = 32) -> String {
        herdrSanitizeSessionName(raw: raw, fallback: fallback, maxLength: Int32(clamping: maxLength))
    }

    /// The agent's own arguments, before a first prompt: Codex resumes with a
    /// subcommand (`codex resume <id>`), Claude Code with options in front.
    public static func agentArguments(
        kind: AgentKind,
        resume sessionId: String?,
        newSessionId: String? = nil,
        options: AgentStartOptions
    ) -> [String] {
        herdrAgentArguments(kind: kind.ffi, resume: sessionId, options: options.ffi, newSessionId: newSessionId)
    }
}

/// The part of an agent's screen that asks the person something.
public enum AgentScreenText {
    /// The line a dialog opens on when it is taller than its card: where its
    /// question starts, above the first choice (`❯ 1. Yes`). An edit's
    /// question sits under the whole diff; read from the top, the question
    /// and its choices were out of sight. Up to four lines of the question
    /// show; nil when there is no numbered choice.
    public static func questionLine(in dialog: String) -> Int? {
        dialogQuestionLine(dialog: dialog).map(Int.init)
    }
}
