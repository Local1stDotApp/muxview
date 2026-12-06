import Foundation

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

/// The screen text `herdr agent read` returns.
public enum HerdrReadSource: String, Sendable {
    case visible
    case recent
    case recentUnwrapped = "recent-unwrapped"
}

/// Commands for one Herdr session, each a complete SSH `exec` payload.
///
/// Herdr 0.9.5 (protocol 22). Every command runs without a TTY and prints one
/// JSON object; errors go to stderr, which is folded into stdout here so one
/// parser reads both.
public struct HerdrCLI: Sendable, Equatable {
    /// The session a plain `herdr` attaches. XFiles uses it too, so the desk,
    /// the phone and the agent apps all see the same workspaces and agents.
    public static let defaultSession = "default"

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
        let kept = raw.lowercased().map { ch -> Character? in
            if ch.isLetter || ch.isNumber || ch == "-" || ch == "_" { return ch }
            return nil
        }
        var collapsed = String(kept.compactMap { $0 })
        while collapsed.contains("--") {
            collapsed = collapsed.replacingOccurrences(of: "--", with: "-")
        }
        collapsed = collapsed.trimmingCharacters(in: CharacterSet(charactersIn: "-_"))
        if collapsed.isEmpty { return fallback }
        return String(collapsed.prefix(max(1, maxLength)))
    }

    /// `herdr` for the default session, as at the desk; `herdr --session <name>`
    /// for another one an agent runs in.
    var program: [String] {
        session == Self.defaultSession ? ["herdr"] : ["herdr", "--session", session]
    }

    private func run(_ arguments: [String]) -> String {
        let words = (program + arguments).map(AgentShell.quote)
        return AgentShell.login([
            "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }",
            words.joined(separator: " ") + " 2>&1",
        ])
    }

    public func agentList() -> String { run(["agent", "list"]) }

    public func agentGet(target: String) -> String { run(["agent", "get", target]) }

    /// Types `text` into the agent and presses Return.
    public func prompt(target: String, text: String) -> String {
        // A leading dash would be read as an option; a space in front is not.
        let safe = text.hasPrefix("-") ? " " + text : text
        return run(["agent", "prompt", target, safe])
    }

    public func sendKeys(target: String, keys: [String]) -> String {
        run(["agent", "send-keys", target] + keys)
    }

    /// Plain text, not JSON; with `ansi`, with the screen's colours and styles.
    public func read(target: String, source: HerdrReadSource = .visible, lines: Int? = nil, ansi: Bool = false) -> String {
        var arguments = ["agent", "read", target, "--source", source.rawValue]
        if let lines { arguments += ["--lines", String(lines)] }
        if ansi { arguments += ["--format", "ansi"] }
        return run(arguments)
    }

    /// What a pane shows, agent or not: a shell where the agent quit at once.
    public func paneRead(paneId: String) -> String { run(["pane", "read", paneId, "--source", "visible"]) }

    /// Which processes hold the pane's terminal; see `HerdrReply.shellIdle`.
    public func paneProcessInfo(paneId: String) -> String { run(["pane", "process-info", "--pane", paneId]) }

    /// Closes a pane XFiles opened for an agent that never came up.
    public func paneClose(paneId: String) -> String { run(["pane", "close", paneId]) }

    /// Closes the panes of agents XFiles started and no longer needs, each
    /// in its own session, one `xf-closed <id>` line for each that went.
    /// A tab with no other pane goes with its pane, a Rex window with its
    /// terminal.
    public static func closePanes(of agents: [HerdrAgent]) -> String {
        var script: [String] = []
        if agents.contains(where: { !$0.knownByProcess }) {
            script.append("command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }")
        }
        if agents.contains(where: \.isCore) { script.append(HerdrCore.resolve) }
        if agents.contains(where: \.isRex) { script += [Rex.resolve, Rex.call] }
        for agent in agents {
            let closed = "echo \(AgentShell.quote("xf-closed " + agent.id))"
            if agent.isCore {
                script.append(HerdrCore.closeLine(agent.paneId) + " && " + closed)
                continue
            }
            if agent.isRex {
                script.append(#"[ -n "$rx" ] && "# + Rex.closeLine(agent.paneId) + " && " + closed)
                continue
            }
            let cli = HerdrCLI(session: agent.session ?? defaultSession)
            let close = (cli.program + ["pane", "close", agent.paneId]).map(AgentShell.quote).joined(separator: " ")
            script.append("\(close) </dev/null >/dev/null 2>&1 && \(closed)")
        }
        script.append("echo \(doneMarker)")
        return AgentShell.login(script)
    }

    /// Brings the agent's pane to the front, so the terminal opens on it.
    public func focus(target: String) -> String { run(["agent", "focus", target]) }

    public func workspaceList() -> String { run(["workspace", "list"]) }

    /// A new shell pane in `cwd`: a tab in `workspaceId`, or a first workspace.
    public func createPane(workspaceId: String?, cwd: String, label: String) -> String {
        if let workspaceId {
            return run(["tab", "create", "--workspace", workspaceId, "--cwd", cwd, "--label", label, "--no-focus"])
        }
        return run(["workspace", "create", "--cwd", cwd, "--label", label, "--no-focus"])
    }

    /// Starts an agent in an idle shell pane. Returns once it is ready, or
    /// with `agent_not_ready` when it stops at a dialog first.
    public func startAgent(
        name: String,
        kind: AgentKind,
        paneId: String,
        arguments: [String] = [],
        timeoutMs: Int = 45_000
    ) -> String {
        var words = ["agent", "start", name, "--kind", kind.herdrKind, "--pane", paneId, "--timeout", String(timeoutMs)]
        if !arguments.isEmpty { words += ["--"] + arguments }
        return run(words)
    }

    /// Tells Herdr which session a pane runs, as Claude Code's integration
    /// hook does at startup. Herdr keeps it in memory; no file is written.
    /// Herdr takes it only from the hook's own source name.
    ///
    /// Herdr 0.9.5 keeps the report with the highest sequence number, as the
    /// hook sends them (its time in nanoseconds), so the server's clock
    /// numbers this one too. Once a pane has a session, Herdr moves it to
    /// another only for a report that says how that one started:
    /// `startSource` "clear" after a `/new`, as the hook says it.
    public func reportSession(paneId: String, kind: AgentKind, sessionId: String, startSource: String? = nil) -> String {
        var words = program + [
            "pane", "report-agent-session", paneId,
            "--source", kind.herdrSource, "--agent", kind.herdrKind,
            "--agent-session-id", sessionId,
        ]
        if let startSource { words += ["--session-start-source", startSource] }
        return AgentShell.login([
            "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }",
            words.map(AgentShell.quote).joined(separator: " ") + #" --seq "$(date +%s)999999999" 2>&1"#,
        ])
    }

    /// Starts the session's server without a terminal attached, and waits
    /// until it answers. A server already running is left alone.
    public func startServer() -> String {
        // The session name is letters, digits, `-` and `_`: safe unquoted.
        let herdr = program.joined(separator: " ")
        return AgentShell.login([
            "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }",
            // Not nohup: on a Mac it refuses to run without a terminal ("can't
            // detach from console"), as over this exec channel. An ignored
            // hangup survives the exec, and the login closing.
            "\(herdr) agent list >/dev/null 2>&1 || { (trap \"\" HUP; exec \(herdr) server </dev/null >/dev/null 2>&1) & }",
            "i=0; while [ $i -lt 20 ]; do \(herdr) agent list >/dev/null 2>&1 && break; i=$((i+1)); sleep 0.25; done",
            "\(herdr) agent list 2>&1",
        ])
    }

    /// `agent list` for every Herdr session running on the server, each after
    /// an `xf-session <name>` line. The default session, the one XFiles and a
    /// plain `herdr` use, is asked first even when it is not running; others
    /// (one an older XFiles started as `xfiles`, say) still have agents to show.
    /// Then herdr-core's terminals and Rex's. Without `herdr`, neither Herdr
    /// nor core is asked; without `rex`, Rex is not.
    public static func liveAcrossSessions(herdr: Bool = true, rex: Bool = true) -> String {
        // Session names are letters, digits, `_` and `-`; the JSON is one line.
        let running = #"herdr session list --json 2>/dev/null | tr '{' '\n' | grep -E '"running": ?true' | sed -n 's/.*"name": \{0,1\}"\([A-Za-z0-9_-]*\)".*/\1/p'"#
        let herdrLines = herdr ? [
            // A `while read` loop: zsh, a common login shell, does not split `$names`.
            "if command -v herdr >/dev/null 2>&1; then { echo \(defaultSession); \(running); } | awk '!seen[$0]++' | while IFS= read -r n; do "
                + #"echo "xf-session $n"; if [ "$n" = default ]; then herdr agent list </dev/null 2>&1; else herdr --session "$n" agent list </dev/null 2>&1; fi; echo; done; else echo xf-no-herdr; fi"#,
        ] + HerdrCore.listLines : ["echo \(notInstalledMarker)", "echo \(HerdrCore.missing)"]
        let rexLines = rex ? Rex.listLines : ["echo \(Rex.missing)"]
        return AgentShell.login(herdrLines + rexLines + ["echo \(doneMarker)"])
    }

    public static let doneMarker = "xf-done"
    /// What the commands print where `herdr` is not installed.
    public static let notInstalledMarker = "xf-no-herdr"

    /// The bottom of each agent's screen, each after an `xf-screen <id>`
    /// line: Claude Code's footer and the background work listed under it.
    /// One command for the lot, so a list of sessions costs one round trip.
    public static func screenBottoms(of agents: [HerdrAgent], lines: Int = 24, ansi: Bool = false) -> String {
        var script: [String] = []
        if agents.contains(where: { !$0.knownByProcess }) {
            script.append("command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }")
        }
        if agents.contains(where: \.isCore) { script.append(HerdrCore.resolve) }
        if agents.contains(where: \.isRex) { script.append(Rex.resolve) }
        for agent in agents {
            let marker = "echo \(AgentShell.quote("xf-screen " + agent.id)); "
            if agent.isCore {
                // Core keeps no colours for a reader, and its screen is tall.
                script.append(marker + #"[ -n "$hc" ] && "$hc" read "# + AgentShell.quote(agent.paneId) + " </dev/null 2>&1 | tail -n \(lines)")
                continue
            }
            if agent.isRex {
                // A capture holds the scrollback too, and ends with a line break.
                let format = ansi ? " --format vt" : ""
                script.append(marker + #"[ -n "$rx" ] && REX_AUTOSTART=0 "$rx" capture -b "# + AgentShell.quote(agent.paneId) + format + " </dev/null 2>/dev/null | tail -n \(lines) | tr -d '\\r'")
                continue
            }
            let cli = HerdrCLI(session: agent.session ?? defaultSession)
            let words = ["agent", "read", agent.target, "--source", "visible", "--lines", String(lines)]
                + (ansi ? ["--format", "ansi"] : [])
            let read = (cli.program + words).map(AgentShell.quote).joined(separator: " ")
            // An ANSI read ends without a line break; the next marker needs its own line.
            script.append(marker + "\(read) </dev/null 2>&1" + (ansi ? "; echo" : ""))
        }
        script.append("echo \(doneMarker)")
        return AgentShell.login(script)
    }

    /// Text, one line per integration: `claude: current (v11) (/path)`.
    public static func integrationStatus() -> String {
        AgentShell.login([
            "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }",
            "herdr integration status 2>&1",
        ])
    }

    /// Installs the hook that tells Herdr which session a pane is running.
    /// It writes into the agent's own folder and does nothing outside Herdr.
    public static func integrationInstall(_ kind: AgentKind) -> String {
        AgentShell.login([
            "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }",
            "herdr integration install \(kind.herdrKind) 2>&1 && echo xf-ok",
        ])
    }

    /// The agent's own arguments, before a first prompt: Codex resumes with a
    /// subcommand (`codex resume <id>`), Claude Code with options in front.
    public static func agentArguments(
        kind: AgentKind,
        resume sessionId: String?,
        newSessionId: String? = nil,
        options: AgentStartOptions
    ) -> [String] {
        guard let sessionId else {
            // Claude Code takes the id of a new session from the caller, so
            // its log is known before the agent writes it.
            if kind.takesSessionId, let newSessionId { return options.arguments(for: kind) + ["--session-id", newSessionId] }
            return options.arguments(for: kind)
        }
        switch kind {
        case .codex: return ["resume", sessionId] + options.arguments(for: kind)
        case .agy: return options.arguments(for: kind) + ["--conversation", sessionId]
        case .claude, .grok: return options.arguments(for: kind) + ["--resume", sessionId]
        }
    }

    /// A name Herdr accepts for an agent: `[a-z][a-z0-9_-]{0,31}`, unique
    /// among live agents. Built from the session id so a resume finds it again.
    public static func agentName(sessionId: String) -> String {
        let clean = sessionId.lowercased().filter { $0.isASCII && ($0.isLetter || $0.isNumber) }
        // Herdr allows 32 characters. The id's start and end both go in, so
        // ids that share a beginning (made by another tool, or by hand) do
        // not name the same agent.
        guard clean.count > 29 else { return "xf-" + clean }
        return "xf-" + String(clean.prefix(12)) + String(clean.suffix(17))
    }
}

/// Reads what the commands in `HerdrCLI` print.
public enum HerdrReply {
    /// The JSON object in the output. A login shell may print a banner first,
    /// so every line is tried. Throws `HerdrError` for an error reply.
    public static func object(_ output: String) throws -> [String: Any] {
        var sawMissing = false
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line == "xf-no-herdr" { sawMissing = true }
            guard line.hasPrefix("{"),
                  let data = line.data(using: .utf8),
                  let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            else { continue }
            if let error = object["error"] as? [String: Any] {
                throw HerdrError(
                    code: error["code"] as? String ?? "error",
                    message: error["message"] as? String ?? ""
                )
            }
            if object["result"] != nil { return object }
        }
        throw HerdrError(
            code: HerdrError.noReply,
            message: sawMissing ? "herdr is not installed" : "no reply from herdr"
        )
    }

    /// What `HerdrCLI.liveAcrossSessions` printed: the agents of every
    /// session that answered, each tagged with its session, and those of
    /// herdr-core and Rex. Not installed only where none of Herdr, core and
    /// Rex is.
    public static func liveAcrossSessions(_ output: String) throws -> AgentLiveState {
        var blocks: [(session: String, text: [Substring])] = []
        var complete = false
        var herdrMissing = false
        var coreMissing = false
        var rexMissing = false
        var rexSaid = false
        for raw in output.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line == "xf-no-herdr" {
                herdrMissing = true
            } else if line == HerdrCore.missing {
                coreMissing = true
            } else if line == HerdrCore.stopped {
                continue
            } else if line == Rex.missing {
                rexMissing = true
            } else if line == Rex.stopped {
                rexSaid = true
            } else if line == HerdrCLI.doneMarker {
                complete = true
            } else if line == HerdrCore.listMarker {
                blocks.append((HerdrCore.session, []))
            } else if line == Rex.listMarker {
                rexSaid = true
                blocks.append((Rex.session, []))
            } else if line.hasPrefix("xf-session ") {
                blocks.append((String(line.dropFirst("xf-session ".count)), []))
            } else if !blocks.isEmpty {
                blocks[blocks.count - 1].text.append(raw)
            }
        }
        // A script that says nothing of Rex asked no Rex.
        if !rexSaid { rexMissing = true }
        // An older script stops at a missing Herdr.
        if herdrMissing && ((coreMissing && rexMissing) || !complete) { return .notInstalled }
        guard complete else { throw HerdrError(code: HerdrError.noReply, message: "no reply from herdr") }
        var agents: [HerdrAgent] = []
        var answered = false
        var failure: HerdrError?
        for block in blocks {
            let text = block.text.joined(separator: "\n")
            if block.session == HerdrCore.session {
                // A reply that is not herdr-core's counts as no core.
                guard let found = try? HerdrCore.agents(text) else {
                    coreMissing = true
                    continue
                }
                agents += found
                answered = true
                continue
            }
            if block.session == Rex.session {
                // Nor does one that is not Rex's count as Rex.
                guard let found = try? Rex.agents(text) else {
                    rexMissing = true
                    continue
                }
                agents += found
                answered = true
                continue
            }
            do {
                agents += try self.agents(text).map { $0.inSession(block.session) }
                answered = true
            } catch let error as HerdrError where error.code == HerdrError.serverNotRunning {
                continue
            } catch let error as HerdrError {
                failure = failure ?? error
            }
        }
        if answered { return .running(agents) }
        if herdrMissing && coreMissing && rexMissing { return .notInstalled }
        if let failure, failure.code != HerdrError.noReply { throw failure }
        return .notRunning
    }

    /// What `HerdrCLI.screenBottoms` printed, by agent id. An agent whose
    /// read failed is left out.
    public static func screenBottoms(_ output: String) -> [String: String] {
        var screens: [String: String] = [:]
        var current: String?
        var text: [Substring] = []
        func close() {
            if let current, !text.contains(where: { $0.hasPrefix("{\"") && $0.contains("\"error\"") }) {
                screens[current] = text.joined(separator: "\n")
            }
            text = []
        }
        for raw in output.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline) {
            if raw.hasPrefix("xf-screen ") {
                close()
                current = String(raw.dropFirst("xf-screen ".count))
            } else if raw == HerdrCLI.doneMarker {
                close()
                current = nil
            } else if current != nil {
                text.append(raw)
            }
        }
        return screens
    }

    public static func agents(_ output: String) throws -> [HerdrAgent] {
        let result = try result(output)
        let list = result["agents"] as? [[String: Any]] ?? []
        return list.compactMap(agent(from:))
    }

    /// The agent in a `get`, `prompt`, `start` or `wait` reply.
    public static func agent(_ output: String) throws -> HerdrAgent {
        let result = try result(output)
        guard let raw = result["agent"] as? [String: Any], let agent = agent(from: raw) else {
            throw HerdrError(code: HerdrError.noReply, message: "no agent in reply")
        }
        return agent
    }

    /// The pane a `workspace create` or `tab create` reply made.
    public static func rootPaneId(_ output: String) throws -> String {
        let result = try result(output)
        guard let pane = result["root_pane"] as? [String: Any], let id = pane["pane_id"] as? String else {
            throw HerdrError(code: HerdrError.noReply, message: "no pane in reply")
        }
        return id
    }

    public static func workspaceIds(_ output: String) throws -> [String] {
        let result = try result(output)
        let list = result["workspaces"] as? [[String: Any]] ?? []
        return list.compactMap { $0["workspace_id"] as? String }
    }

    /// Throws when the reply is an error; otherwise the command went through.
    /// True when only the pane's shell holds its terminal: whatever was
    /// started in it has exited. Nil when the output is not a process report.
    public static func shellIdle(_ output: String) -> Bool? {
        guard let object = try? object(output),
              let result = object["result"] as? [String: Any],
              let info = result["process_info"] as? [String: Any],
              let shell = info["shell_pid"] as? Int,
              let group = info["foreground_process_group_id"] as? Int
        else { return nil }
        return group == shell
    }

    public static func check(_ output: String) throws {
        _ = try object(output)
    }

    public static func integrationState(_ output: String, kind: AgentKind) -> HerdrIntegrationState? {
        let prefix = "\(kind.herdrKind): "
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard line.hasPrefix(prefix) else { continue }
            let rest = line.dropFirst(prefix.count)
            if rest.hasPrefix("not installed") { return .notInstalled }
            if rest.hasPrefix("current") { return .current }
            if rest.hasPrefix("outdated") { return .outdated }
        }
        return nil
    }

    private static func result(_ output: String) throws -> [String: Any] {
        try object(output)["result"] as? [String: Any] ?? [:]
    }

    private static func agent(from raw: [String: Any]) -> HerdrAgent? {
        guard let paneId = raw["pane_id"] as? String else { return nil }
        var sessionId: String?
        var sessionPath: String?
        if let session = raw["agent_session"] as? [String: Any], let value = session["value"] as? String {
            if session["kind"] as? String == "path" {
                sessionPath = value
            } else {
                sessionId = value
            }
        }
        return HerdrAgent(
            paneId: paneId,
            name: raw["name"] as? String,
            agent: raw["agent"] as? String,
            status: HerdrAgentStatus(rawValue: raw["agent_status"] as? String ?? "") ?? .unknown,
            cwd: raw["cwd"] as? String,
            title: (raw["terminal_title_stripped"] as? String) ?? (raw["title"] as? String),
            sessionId: sessionId,
            sessionPath: sessionPath,
            tabId: raw["tab_id"] as? String,
            focused: raw["focused"] as? Bool ?? false
        )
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
