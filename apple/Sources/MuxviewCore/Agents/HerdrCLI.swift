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

    /// Whether its screen is read with its colours, which tell a hint from
    /// what was typed: Herdr's TUI and Rex keep them, herdr-core does not.
    public var screenHasColours: Bool { !isCore }

    /// Whether a terminal can show it: one attaches to its Herdr session or
    /// its core terminal. Rex has no command that does.
    public var canOpenTerminal: Bool { !isRex }

    var runtime: TerminalRuntime? { isCore ? .core : isRex ? .rex : nil }

    /// What the SSH terminal attaches to show this agent: its Herdr
    /// session, or its core terminal (`HerdrCore.attachSession`); nothing
    /// for a Rex terminal.
    public var terminalSession: String? {
        if isCore { return HerdrCore.attachSession(paneId) }
        return isRex ? nil : session
    }

    /// The same agent, as found in `session`.
    public func inSession(_ session: String) -> HerdrAgent {
        HerdrAgent(
            paneId: paneId, name: name, agent: agent, status: status, cwd: cwd, title: title,
            sessionId: sessionId, sessionPath: sessionPath, session: session, tabId: tabId, focused: focused, processId: processId
        )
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
    public static let agentNotReady = "agent_not_ready"
    /// Claude Code's input box kept text XFiles could not clear, so the
    /// message was not typed after it.
    public static let inputNotEmpty = "input_not_empty"
    /// Herdr is missing, or it printed nothing this client understands.
    public static let noReply = "no_reply"
    /// Herdr handed back an agent that runs another session than the one asked for.
    public static let otherSession = "other_session"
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
    /// The dialog a blocked agent is waiting on: what follows the last
    /// full-width rule on its screen, the same region Herdr reads to decide
    /// the agent is blocked. Falls back to the last lines of the screen.
    /// Claude Code's questions draw a rule inside their list of choices
    /// ("6. Chat about this" sits under one), so a list that goes on below a
    /// rule starts at the rule above it.
    public static func dialog(fromScreen text: String, maxLines: Int = 40) -> String {
        // Dashed separators inside the dialog (around a diff, say) wrap into
        // several lines of dots on a phone; the text reads fine without them.
        let lines = dialogLines(fromScreen: text).map { isSeparator($0) ? "" : $0 }
        // Blank runs waste a phone screen; keep one.
        var kept: [String] = []
        for line in lines where !(line.isEmpty && (kept.last?.isEmpty ?? true)) {
            kept.append(line)
        }
        if kept.count > maxLines { kept = Array(kept.suffix(maxLines)) }
        return kept.joined(separator: "\n")
    }

    /// The dialog's lines as the screen has them, separators included, for
    /// `dialog(fromScreen:)` and `AgentDialogLayout`.
    static func dialogLines(fromScreen text: String) -> [String] {
        dialogRegion(fromScreen: text).lines
    }

    /// The dialog's lines, and whether they start under a rule: false when
    /// the dialog's top has scrolled off the screen.
    static func dialogRegion(fromScreen text: String) -> (lines: [String], afterRule: Bool) {
        var lines = text
            .split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
            .map { trimTrailing(String($0)) }
        while let last = lines.last, last.isEmpty { lines.removeLast() }
        var start = lines.lastIndex(where: isRule)
        while let rule = start,
              let next = lines[(rule + 1)...].first(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty }),
              let number = choiceNumber(next), number > 1 {
            // No rule above: the screen's last lines, as with no rule at all.
            start = lines[..<rule].lastIndex(where: isRule)
        }
        if start == nil, let first = lines.firstIndex(where: { choiceNumber($0) == 1 }),
           let said = lines[..<first].lastIndex(where: { $0.trimmingCharacters(in: .whitespaces).hasPrefix("• ") }) {
            // Codex draws no rule above its question; it starts at Codex's own
            // last line ("• Running curl …"), not at the top of the screen.
            start = said - 1
        }
        var afterRule = false
        if let rule = start, rule < lines.count - 1 {
            // -1: Codex's own line is the screen's first, so every line stays.
            afterRule = rule >= 0 && isRule(lines[rule])
            lines = Array(lines[(rule + 1)...])
        }
        return (lines, afterRule)
    }

    /// How wide the screen's rules are: the terminal's width, near enough
    /// to tell a line it wrapped from one that ended. Nil with no rule.
    static func ruleWidth(ofScreen text: String) -> Int? {
        text.split(whereSeparator: \.isNewline)
            .map { trimTrailing(String($0)) }
            .filter(isRule)
            .map(\.count)
            .max()
    }

    /// A full-width rule (`────`), as opposed to a dashed separator.
    static func isRuleLine(_ line: String) -> Bool { isRule(line) }

    /// A separator line of any kind: a rule or dashes.
    static func isSeparatorLine(_ line: String) -> Bool { isSeparator(line) }

    /// The last lines a pane shows after a start that failed, without the
    /// shell prompt it came back to: usually the agent's own error.
    public static func failureLines(_ screen: String, count: Int = 3) -> String {
        var lines = screen.split(whereSeparator: \.isNewline).map { trimTrailing(String($0)) }
            .filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        if let last = lines.last, last.range(of: #"[%$#>] ?$"#, options: .regularExpression) != nil { lines.removeLast() }
        return lines.suffix(count).joined(separator: "\n")
    }

    /// Digits the dialog offers as numbered choices (`❯ 1. Yes`, `2. No`).
    public static func choiceKeys(in dialog: String) -> [String] {
        var keys: [String] = []
        for raw in dialog.split(whereSeparator: \.isNewline) {
            guard let number = choiceNumber(String(raw)), number < 10, !keys.contains(String(number)) else { continue }
            keys.append(String(number))
        }
        return keys
    }

    /// The numbered choice the dialog's marker is on (`› 2. No`); nil when none is marked.
    public static func markedChoice(in dialog: String) -> Int? {
        for raw in dialog.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard line.hasPrefix("❯") || line.hasPrefix("›") || line.hasPrefix(">") else { continue }
            if let number = choiceNumber(String(raw)) { return number }
        }
        return nil
    }

    /// The line a dialog opens on when it is taller than its card: where its
    /// question starts, above the first choice (`❯ 1. Yes`). An edit's
    /// question sits under the whole diff; read from the top, the question
    /// and its choices were out of sight. Up to four lines of the question
    /// show; nil when there is no numbered choice.
    public static func questionLine(in dialog: String) -> Int? {
        let lines = dialog.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).map(String.init)
        guard let first = lines.firstIndex(where: { choiceNumber($0) == 1 }) else { return nil }
        func blank(_ index: Int) -> Bool { lines[index].trimmingCharacters(in: .whitespaces).isEmpty }
        guard let last = lines[..<first].indices.last(where: { !blank($0) }) else { return first }
        var start = last
        while start > 0, !blank(start - 1), last - (start - 1) < 4 { start -= 1 }
        return start
    }

    /// The number of a choice line (`❯ 2. No`, `  6. Chat about this`).
    private static func choiceNumber(_ raw: String) -> Int? {
        var line = raw.trimmingCharacters(in: .whitespaces)
        // Claude Code marks the selected choice with ❯, Codex with ›.
        if line.hasPrefix("❯") || line.hasPrefix("›") || line.hasPrefix(">") {
            line = line.dropFirst().trimmingCharacters(in: .whitespaces)
        }
        let digits = line.prefix { $0.isASCII && $0.isNumber }
        guard !digits.isEmpty, line.dropFirst(digits.count).hasPrefix(".") else { return nil }
        return Int(digits)
    }

    private static func isRule(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        return trimmed.count >= 20 && trimmed.allSatisfy { $0 == "─" }
    }

    private static let separatorMarks: Set<Character> = ["╌", "╍", "┄", "┅", "┈", "┉", "─", "━", "═", "-", "·"]

    private static func isSeparator(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        return trimmed.count >= 20 && trimmed.allSatisfy(separatorMarks.contains)
    }

    private static func trimTrailing(_ line: String) -> String {
        var end = line.endIndex
        while end > line.startIndex {
            let before = line.index(before: end)
            guard line[before].isWhitespace else { break }
            end = before
        }
        return String(line[..<end])
    }
}
