import Foundation

/// Whether Herdr (or herdr-core, or Rex) can say what the agents on a
/// server are doing.
public enum AgentLiveState: Equatable, Sendable {
    /// At least one Herdr session, core or Rex on the server answered; its
    /// agents, and those of the others.
    case running([HerdrAgent])
    /// Herdr, core or Rex is installed; none of them has a server running.
    case notRunning
    case notInstalled
}

/// The agents on one server: their logs through `exec`, their live side
/// through Herdr, herdr-core or Rex. Every call blocks; run it off the main
/// actor.
public final class AgentRemote: @unchecked Sendable {
    public let host: any AgentHost

    public init(host: any AgentHost) {
        self.host = host
    }

    /// Herdr's default session, the one a plain `herdr` at the desk uses;
    /// nil when Herdr doesn't keep sessions running on this server.
    public var herdr: HerdrCLI? {
        guard host.usesHerdr else { return nil }
        return HerdrCLI()
    }

    /// Whether the agents in Rex's terminals are reached here, where Rex is
    /// installed.
    public var rexAllowed: Bool { host.usesRex }

    /// The live features can work here: Herdr keeps sessions running, or
    /// Rex's terminals are looked at. Whether either is installed, the live
    /// state says.
    public var liveAllowed: Bool { herdr != nil || rexAllowed }

    // MARK: - Transport

    /// Runs one command and returns what it printed. A transport that died
    /// while the app was away is replaced once.
    public func run(_ command: String, timeout: TimeInterval = 25) throws -> String {
        String(decoding: try runData(command, timeout: timeout), as: UTF8.self)
    }

    /// `run`, with the bytes as printed.
    public func runData(_ command: String, timeout: TimeInterval = 25) throws -> Data {
        try host.exec(command, timeout: timeout)
    }

    /// Runs a POSIX `sh` script and returns what it printed, packed with
    /// gzip on the way where the server has it (see `AgentPacked`).
    public func runPacked(_ lines: [String], timeout: TimeInterval = 60) throws -> Data {
        try AgentPacked.unpack(try runData(AgentPacked.command(lines), timeout: timeout))
    }

    // MARK: - Files

    public func probe() throws -> [AgentHome] {
        try probeServer().homes
    }

    /// The agents' folders, and whether Rex is installed.
    public func probeServer() throws -> AgentServer {
        guard let server = AgentProbe.parseServer(try run(AgentProbe.command())) else {
            throw AgentError("The server did not answer the agent check")
        }
        return server
    }

    /// Every session log, newest first, with titles for the first `firstPage`
    /// a list shows; the rest are read a page at a time as they scroll into
    /// view (`AgentSessionDetailLoader`). Logs that have not changed since
    /// `known` was read keep what was found in them then.
    public func sessions(home: AgentHome, known: [String: AgentSession] = [:], firstPage: Int = 20) throws -> [AgentSession] {
        let listing = String(decoding: try runPacked(AgentSessionScan.listScript(home: home), timeout: 40), as: UTF8.self)
        guard var listed = AgentSessionScan.parseList(listing, home: home) else {
            throw AgentError("The server did not finish listing sessions")
        }
        listed = AgentSessionScan.carry(known, into: listed)
        // Codex's records give every session its folder and name in one go.
        // Without them the list still stands, titled by first prompts.
        if home.kind == .codex,
           let output = try? run(AgentSessionScan.codexIndexCommand(home: home), timeout: 40),
           let index = AgentSessionScan.parseCodexIndex(output) {
            listed = AgentSessionScan.apply(index, to: listed, home: home)
        }
        return try withDetails(listed, for: Array(listed.prefix(firstPage)))
    }

    /// One session's log, or nil while the agent has not written it yet.
    public func session(home: AgentHome, id: String) throws -> AgentSession? {
        let output = try run(AgentSessionScan.findCommand(home: home, sessionId: id), timeout: 12)
        guard var found = AgentSessionScan.parseList(output, home: home)?.first else { return nil }
        if home.kind == .codex,
           let names = try? run(AgentSessionScan.codexNameCommand(home: home, sessionId: found.id), timeout: 12),
           let name = AgentSessionScan.parseCodexIndex(names)?.names[found.id] {
            found.title = name
        }
        return try withDetails([found], for: [found]).first
    }

    /// Fills in titles for `wanted`, e.g. the rows that scrolled into view.
    public func withDetails(_ sessions: [AgentSession], for wanted: [AgentSession]) throws -> [AgentSession] {
        let missing = wanted.filter(\.needsDetails)
        let paths = missing.map(\.detailPath)
        guard let kind = missing.first?.agent else { return sessions }
        let details = AgentSessionScan.parseDetails(
            try run(AgentSessionScan.detailCommand(paths: paths, kind: kind), timeout: 40)
        )
        return AgentSessionScan.apply(details, to: sessions)
    }

    /// Uploads files for a message and returns their paths, in order: to
    /// `/tmp`, or the home folder when the server has no `/tmp`. See
    /// `AgentAttachments`. A file that fails takes the ones before it along.
    public func upload(_ files: [(name: String, data: Data)]) throws -> [String] {
        try host.withFiles { remote in
            let tmpAvailable = remote.directoryExists(AgentAttachments.directory)
            let directory = try AgentAttachments.folder(
                tmpAvailable: tmpAvailable,
                home: tmpAvailable ? "" : remote.homeDirectory()
            )
            let plan = try AgentAttachments.plan(
                directory: directory,
                files: files.map { (name: $0.name, byteCount: $0.data.count) }
            )
            var written: [String] = []
            do {
                for (file, path) in zip(files, plan) {
                    try Task.checkCancellation()
                    try remote.writeFile(path: path, data: file.data, mode: AgentAttachments.fileMode)
                    written.append(path)
                }
            } catch {
                for path in written.reversed() { try? remote.remove(path: path) }
                throw error
            }
            return written
        }
    }

    // MARK: - Live

    /// The agents of every Herdr session running on the server, not only the
    /// location's own: one started at the desk with a plain `herdr` lives in
    /// the default session.
    /// The models Codex or Grok Build lists in `/model`, from the list it
    /// keeps in its folder; nil where it has not fetched one.
    public func codexModels(home: AgentHome) throws -> CodexModelCatalog? {
        CodexModelCatalog.parse(try runPacked(CodexModelCatalog.commandLines(home: home), timeout: 30))
    }

    public func liveState() throws -> AgentLiveState {
        let herdr = self.herdr != nil
        guard herdr || rexAllowed else { return .notInstalled }
        let state = try HerdrReply.liveAcrossSessions(
            try run(HerdrCLI.liveAcrossSessions(herdr: herdr, rex: rexAllowed), timeout: 15)
        )
        guard case .running(let agents) = state else { return state }
        return .running(withProcessSessions(agents))
    }

    /// Agents Herdr names no session for (their hook is missing), with the
    /// one their process runs, read off the server's files
    /// (`AgentProcessSession`). Herdr is told, as the hook would tell it; it
    /// keeps that in memory, no file is written. herdr-core and Rex keep none
    /// and name each terminal's process, so their agents are looked up by
    /// process and remembered here. Each one is looked up now and then, not on every
    /// poll; a Claude Code's also while Herdr names a session, as without
    /// the hook its `/clear` and `/resume` reach Herdr no other way.
    private func withProcessSessions(_ listed: [HerdrAgent]) -> [HerdrAgent] {
        let memory = CoreSessionMemory.shared
        let moved = PaneSessionMemory.shared
        memory.forget(host.id, except: listed.filter(\.knownByProcess))
        moved.forget(host.id, except: listed.filter { !$0.knownByProcess })
        // What Herdr names for each pane, before a move found here replaces it.
        let named = Dictionary(listed.map { ($0.id, $0.sessionId?.lowercased()) }, uniquingKeysWith: { first, _ in first })
        let agents = listed.map { agent -> HerdrAgent in
            if agent.knownByProcess {
                guard agent.sessionId == nil, let known = memory.session(host.id, agent: agent) else { return agent }
                return agent.running(sessionId: known)
            }
            switch moved.look(host.id, agent: agent) {
            case .herdr: return agent
            case .session(let now): return agent.running(sessionId: now)
            case .unknown: return agent.withoutSession()
            }
        }
        let now = Date()
        // As with Herdr, a session once known stays until the process
        // changes; a `/new` is followed as it is without the hook. A Claude
        // Code, a Grok Build or an Antigravity CLI is asked again now and
        // then: Herdr does not follow their own `/new` without the hook.
        let due = agents.filter { agent in
            guard let kind = agent.kind, AgentProcessSession.reads(kind),
                  agent.sessionId == nil || AgentProcessSession.asksAgain(kind),
                  !agent.knownByProcess || agent.processId != nil
            else { return false }
            return ProcessSessionClock.shared.claim(host.id, agent: agent.id, now: now)
        }
        guard !due.isEmpty else { return agents }
        let panes = due.filter { !$0.knownByProcess }
        let processes = due.compactMap { agent -> (id: String, kind: AgentKind, pid: Int)? in
            guard agent.knownByProcess, let kind = agent.kind, let pid = agent.processId else { return nil }
            return (agent.id, kind, pid)
        }
        var found: [String: String] = [:]
        if !panes.isEmpty, let output = try? run(AgentProcessSession.herdrCommand(panes), timeout: 15) {
            found.merge(AgentProcessSession.parse(output)) { first, _ in first }
        }
        if !processes.isEmpty, let output = try? run(AgentProcessSession.pidCommand(processes), timeout: 15) {
            found.merge(AgentProcessSession.parse(output)) { first, _ in first }
        }
        guard !found.isEmpty else { return agents }
        // Another pane already running that session keeps it: a second
        // process on one log is not something to follow.
        let claimed = Set(agents.compactMap { agent in
            found[agent.id] == nil ? agent.sessionId?.lowercased() : nil
        })
        return agents.map { agent in
            guard let id = found[agent.id], !claimed.contains(id), let kind = agent.kind else { return agent }
            if agent.knownByProcess {
                memory.remember(host.id, agent: agent, session: id)
            } else if let herdrNames = named[agent.id] ?? nil {
                guard herdrNames != id else {
                    moved.drop(host.id, agent: agent)
                    return agent.running(sessionId: id)
                }
                // Moved on with its own /new (or a Claude Code's /resume).
                // Herdr moves a pane only for a report that says so; Grok
                // Build's it does not take at all.
                moved.remember(host.id, agent: agent, named: herdrNames, session: id)
                if agent.sessionId?.lowercased() != id {
                    _ = try? report(agent, kind: kind, sessionId: id, startSource: "clear")
                }
            } else {
                _ = try? report(agent, kind: kind, sessionId: id)
            }
            return agent.running(sessionId: id)
        }
    }

    /// The commands for the session the agent runs in.
    func cli(for agent: HerdrAgent) throws -> HerdrCLI {
        guard let herdr, !agent.knownByProcess else { throw HerdrError(code: HerdrError.noReply, message: "Herdr is not set up") }
        return agent.session.map(HerdrCLI.init(session:)) ?? herdr
    }

    // MARK: - One agent, in Herdr's TUI, herdr-core or Rex

    /// The agent as it is now. A core or Rex agent keeps the session it was
    /// known to run.
    func current(_ agent: HerdrAgent) throws -> HerdrAgent {
        guard let runtime = agent.runtime else {
            return try HerdrReply.agent(try run(try cli(for: agent).agentGet(target: agent.target), timeout: 12))
        }
        guard let now = try runtime.agent(try run(runtime.get(agent.paneId), timeout: 12)) else {
            throw HerdrError(code: HerdrError.agentGone, message: "The agent is no longer running in that terminal")
        }
        let known = agent.sessionId ?? CoreSessionMemory.shared.session(host.id, agent: now)
        return known.map { now.running(sessionId: $0) } ?? now
    }

    /// Types `text` into the agent and presses Return.
    func type(_ agent: HerdrAgent, _ text: String) throws {
        if let runtime = agent.runtime {
            try runtime.check(try run(runtime.send(agent.paneId, text: text), timeout: 30))
        } else {
            try HerdrReply.check(try run(try cli(for: agent).prompt(target: agent.target, text: text), timeout: 20))
        }
    }

    /// The agent's screen; with `ansi`, with its colours where they are kept
    /// (Herdr's TUI and Rex keep them; core does not, see `AgentScreens.inputBox`).
    func readScreen(_ agent: HerdrAgent, ansi: Bool) throws -> String {
        if let runtime = agent.runtime {
            return try runtime.screen(try run(runtime.read(agent.paneId), timeout: 12), ansi: ansi)
        }
        let output = try run(try cli(for: agent).read(target: agent.target, source: .visible, ansi: ansi), timeout: 12)
        if output.hasPrefix("{"), output.contains("\"error\"") { try HerdrReply.check(output) }
        return output
    }

    /// `lines` of the agent's history and its screen; Herdr's TUI and Rex
    /// join the lines they wrapped.
    func readRecent(_ agent: HerdrAgent, lines: Int) throws -> String {
        if let runtime = agent.runtime {
            return try runtime.screen(try run(runtime.read(agent.paneId, lines: lines), timeout: 12), ansi: false)
        }
        let output = try run(try cli(for: agent).read(target: agent.target, source: .recentUnwrapped, lines: lines), timeout: 12)
        if output.hasPrefix("{"), output.contains("\"error\"") { try HerdrReply.check(output) }
        return output
    }

    public func integrationState(_ kind: AgentKind) throws -> HerdrIntegrationState? {
        HerdrReply.integrationState(try run(HerdrCLI.integrationStatus(), timeout: 12), kind: kind)
    }

    public func installIntegration(_ kind: AgentKind) throws {
        let output = try run(HerdrCLI.integrationInstall(kind), timeout: 30)
        guard output.contains("xf-ok") else {
            let line = output.split(whereSeparator: \.isNewline).last.map(String.init) ?? ""
            throw AgentError(line.isEmpty ? "Herdr could not install the integration" : line)
        }
    }

    /// Types a message into a running agent. Throws `agent_blocked` when the
    /// agent is waiting at a dialog; nothing is typed then.
    ///
    /// Herdr types after whatever the agent's input box holds: text typed at
    /// the desk, or the message Claude Code puts back when it is stopped
    /// before it answers. The box is emptied first, so only `text` goes. A
    /// box that will not empty stops the message (`input_not_empty`). A
    /// message that ends on an `@` mention gets a space after it, or the
    /// agent's file completion (Claude Code's and Codex's) takes the Enter.
    /// Claude Code's side-question panel (`/btw`) is closed first: it would
    /// take the message's keys.
    public func prompt(_ agent: HerdrAgent, text: String) throws {
        try emptyInputBox(agent)
        try type(agent, ClaudeInputBox.submittable(text))
    }

    /// What the agent's own input box holds; nil for an agent whose box
    /// XFiles cannot read, or a screen without the box (a dialog, a menu
    /// over it).
    public func inputBox(_ agent: HerdrAgent) throws -> ClaudeInputBox? {
        guard let kind = agent.kind else { return nil }
        return AgentScreens.inputBox(kind: kind, ansiScreen: try ansiScreen(agent), plain: !agent.screenHasColours)
    }

    /// The next message Claude Code suggests in its empty box, or nil. Only a
    /// screen read with its colours tells the dim suggestion from typed text
    /// (herdr-core keeps none).
    public func promptSuggestion(_ agent: HerdrAgent) throws -> String? {
        guard agent.kind == .claude, agent.screenHasColours else { return nil }
        return ClaudeInputBox.parse(screen: try ansiScreen(agent))?.suggestion
    }

    // MARK: - Completion

    /// The commands `/` offers for `home`'s agent working in `cwd`: the CLI's
    /// own, then those its files add (see `AgentCommandFiles`).
    public func commands(home: AgentHome, cwd: String?) throws -> [AgentCommand] {
        guard let command = AgentCommandFiles.listCommand(home: home, cwd: cwd) else { return AgentCompletion.builtIn(home.kind) }
        guard let custom = AgentCommandFiles.parse(try run(command, timeout: 20), home: home, cwd: cwd) else {
            throw AgentError("The server did not finish listing the commands")
        }
        return AgentCompletion.merged(home.kind, custom: custom)
    }

    /// The paths `@` offers in `cwd` for `query`, the word typed after it (see `AgentFileSearch`).
    public func completionFiles(cwd: String, query: String) throws -> [String] {
        guard let paths = AgentFileSearch.parse(try run(AgentFileSearch.command(cwd: cwd, query: query), timeout: 15)) else {
            throw AgentError("The server did not finish listing the files")
        }
        return paths
    }

    /// The agent's screen with its colours where they are kept (Herdr's TUI
    /// and Rex keep them, core does not): they tell a step Claude Code draws as
    /// under way from a call that has ended (`ClaudeScreens.activity(ansiScreen:)`).
    public func ansiScreen(_ agent: HerdrAgent) throws -> String {
        try readScreen(agent, ansi: true)
    }

    private func emptyInputBox(_ agent: HerdrAgent) throws {
        guard agent.status != .blocked, let kind = agent.kind, var shown = try? ansiScreen(agent) else { return }
        if kind == .claude, ClaudeScreens.sideQuestion(screen: ClaudeInputBox.plainText(screen: shown)) != nil {
            // Claude Code's `/btw` panel takes every key while it is up, and a
            // message typed then is lost. Esc closes it, as at the desk.
            try sendKeys(agent, keys: ["esc"])
            for _ in 0..<8 {
                Thread.sleep(forTimeInterval: 0.12)
                guard let after = try? ansiScreen(agent) else { continue }
                shown = after
                if ClaudeScreens.sideQuestion(screen: ClaudeInputBox.plainText(screen: after)) == nil { break }
            }
        }
        // A box that cannot be read is left as it is, as before.
        guard var box = AgentScreens.inputBox(kind: kind, ansiScreen: shown, plain: !agent.screenHasColours), !box.isEmpty else { return }
        // Keys must never land on a dialog that came up since the last look;
        // Herdr's prompt turns a blocked agent away on its own.
        let now = try? current(agent)
        guard now?.status != .blocked else { return }
        for _ in 0..<3 {
            try sendKeys(agent, keys: box.clearingKeys)
            // The agent redraws a moment after the keys land.
            var after: ClaudeInputBox?
            for _ in 0..<5 {
                Thread.sleep(forTimeInterval: 0.12)
                after = try? inputBox(agent)
                if after != box { break }
            }
            guard let next = after, !next.isEmpty else { return }
            // Read without colours, a hint XFiles does not know looks typed;
            // keys that change nothing found no text to clear. Rex's colours
            // are newer to XFiles than Herdr's: the same holds there.
            if agent.knownByProcess, next == box { return }
            box = next
        }
        throw HerdrError(code: HerdrError.inputNotEmpty, message: "Claude Code’s own input box still holds text, so the message wasn’t sent. Clear it in the terminal and send again.")
    }

    /// Brings the agent's pane to the front before the terminal attaches.
    public func focus(_ agent: HerdrAgent) throws {
        // `herdr-core attach` takes the terminal itself; Rex has no terminal to attach.
        guard herdr != nil, !agent.knownByProcess else { return }
        try HerdrReply.check(try run(try cli(for: agent).focus(target: agent.target), timeout: 12))
    }

    public func sendKeys(_ agent: HerdrAgent, keys: [String]) throws {
        if let runtime = agent.runtime {
            try runtime.check(try run(runtime.keys(agent.paneId, keys: keys), timeout: 12))
        } else {
            try HerdrReply.check(try run(try cli(for: agent).sendKeys(target: agent.target, keys: keys), timeout: 12))
        }
    }

    /// The dialog a blocked agent shows, as its terminal draws it. Codex's
    /// question tool ("Question 1/1") opens at its question, without the
    /// message it answers.
    public func dialog(_ agent: HerdrAgent) throws -> String {
        let shown = try screen(agent)
        guard let kind = agent.kind else { return AgentScreenText.dialog(fromScreen: shown) }
        return AgentScreens.dialog(kind: kind, screen: shown)
    }

    /// The dialog a blocked agent shows, as its terminal draws it, and for
    /// Claude Code also sorted for a native card when it sorts cleanly: one
    /// read of the screen for both.
    public func dialogRead(_ agent: HerdrAgent) throws -> AgentDialogRead {
        let shown = try screen(agent)
        guard let kind = agent.kind else {
            return AgentDialogRead(text: AgentScreenText.dialog(fromScreen: shown), layout: nil)
        }
        return AgentDialogRead(
            text: AgentScreens.dialog(kind: kind, screen: shown),
            layout: kind == .claude ? AgentDialogLayout.claude(screen: shown) : nil
        )
    }

    public func screen(_ agent: HerdrAgent) throws -> String {
        if agent.knownByProcess { return try readScreen(agent, ansi: false) }
        let output = try run(try cli(for: agent).read(target: agent.target, source: .visible), timeout: 12)
        // A read prints text; only an error is JSON.
        if output.contains("\"error\"") { try HerdrReply.check(output) }
        return output
    }

    // MARK: - What a Codex command printed

    /// The lines read back to find a command's output: enough for `/status`
    /// or `/mcp verbose` on a phone-sized terminal.
    static let commandReadLines = 400

    /// Codex's conversation as its screen shows it, read before a slash
    /// command goes, so its output can be told from what was there.
    public func codexConversation(_ agent: HerdrAgent) throws -> [String]? {
        CodexScreens.conversation(screen: try readRecent(agent, lines: Self.commandReadLines))
    }

    /// What a slash command sent from here printed (see
    /// `CodexCommandOutput`), once the screen settles. A full-screen view
    /// it opened (`/diff`) is read page by page and closed with `q`, as at
    /// the desk, so the next message reaches Codex's box. Nil when the
    /// command printed nothing, opened a picker, started a turn, or
    /// `cancelled` says something else was sent since.
    public func codexCommandOutput(
        _ agent: HerdrAgent,
        command: String,
        before: [String]?,
        timeout: TimeInterval = 20,
        cancelled: () -> Bool = { false }
    ) throws -> String? {
        let end = Date().addingTimeInterval(timeout)
        var last: String?
        while Date() < end {
            Thread.sleep(forTimeInterval: 0.7)
            if cancelled() { return nil }
            let screen = try readRecent(agent, lines: Self.commandReadLines)
            if CodexCommandOutput.page(screen: screen) != nil { return try readCodexView(agent) }
            if CodexScreens.dialog(screen: screen) != nil || CodexScreens.isWorking(screen: screen) { return nil }
            guard let before, let now = CodexScreens.conversation(screen: screen),
                  let printed = CodexCommandOutput.printed(before: before, after: now, command: command)
            else { continue }
            // Codex prints the block at once; one more read the same says it is all there.
            if printed == last { return printed }
            last = printed
        }
        return last
    }

    /// Reads Codex's full-screen view to its end, then closes it.
    private func readCodexView(_ agent: HerdrAgent) throws -> String? {
        var lines: [String] = []
        for _ in 0..<40 {
            let screen = try readScreen(agent, ansi: false)
            guard let page = CodexCommandOutput.page(screen: screen) else { break }
            lines = CodexCommandOutput.appending(page.lines, to: lines)
            if page.percent >= 100 || lines.count > CodexCommandOutput.lineLimit { break }
            // Herdr has no Page Down key: a page of ↓, keeping one line to line them up.
            try sendKeys(agent, keys: Array(repeating: "down", count: max(1, page.lines.count - 1)))
            Thread.sleep(forTimeInterval: 0.25)
        }
        // Only onto the view: a `q` in the box would go out with the next message.
        let screen = try readScreen(agent, ansi: false)
        if CodexCommandOutput.page(screen: screen) != nil {
            try sendKeys(agent, keys: ["q"])
        }
        return CodexCommandOutput.viewText(lines)
    }

    /// The log a Codex started a moment ago in `cwd` writes, if it is there yet.
    /// `bornWithin`: the conversation began no more than that many seconds
    /// ago (a `/new` sent from here), on the server's clock.
    public func newCodexSession(
        home: AgentHome, cwd: String, withinMinutes: Int, excluding: Set<String>, bornWithin: TimeInterval? = nil
    ) throws -> String? {
        let output = try run(AgentSessionScan.codexRecentCommand(home: home, withinMinutes: withinMinutes))
        guard let index = AgentSessionScan.parseCodexIndex(output) else { return nil }
        var bornAfter: TimeInterval?
        if let bornWithin {
            // Without the server's time a thread cannot be told apart from an older one.
            guard let now = AgentSessionScan.serverNow(in: output) else { return nil }
            // A little slack for the time the command took to arrive.
            bornAfter = now - bornWithin - 5
        }
        return AgentSessionScan.newCodexSession(in: index, cwd: cwd, excluding: excluding, bornAfter: bornAfter)
    }

    /// The conversation in `cwd` that holds `text`, sent from here a moment
    /// ago, when it is not one of `excluding`: after a `/new` typed at the desk
    /// Herdr goes on naming the conversation before it, and the message went
    /// to the new one.
    /// `sentAt`: when it was sent, on this device's clock; only a log line
    /// written since counts.
    public func codexSessionHolding(
        home: AgentHome, text: String, cwd: String, excluding: Set<String>, sentAt: Date, withinMinutes: Int
    ) throws -> String? {
        guard let needle = CodexNewSession.needle(for: text) else { return nil }
        let output = try run(CodexNewSession.holdingCommand(home: home, needle: needle, withinMinutes: withinMinutes), timeout: 20)
        return CodexNewSession.parseHolding(output, cwd: cwd, excluding: excluding, sentSecondsAgo: Date().timeIntervalSince(sentAt))
    }

    /// Tells Herdr which session an agent runs, as its hook would; the app
    /// knows it once it found the log. Herdr's own state, no file changes.
    /// `startSource` "clear": the pane moved on to this session with a `/new`.
    public func report(_ agent: HerdrAgent, kind: AgentKind, sessionId: String, startSource: String? = nil) throws {
        // Core and Rex keep no sessions; XFiles remembers it.
        if agent.knownByProcess {
            CoreSessionMemory.shared.remember(host.id, agent: agent, session: sessionId.lowercased())
            return
        }
        try HerdrReply.check(try run(
            try cli(for: agent).reportSession(paneId: agent.paneId, kind: kind, sessionId: sessionId, startSource: startSource),
            timeout: 12
        ))
    }

    // MARK: - Idle tabs

    /// Closes the tabs XFiles opened whose agents have sat idle past their
    /// prompt cache (see `AgentIdleTabs`), at most every few minutes for a
    /// server unless `force`d. Returns the session ids whose tabs closed.
    /// `keep` holds agent or session ids to leave alone, e.g. the one on screen.
    ///
    /// The same look tells Herdr about a `/new` typed at the desk without its
    /// hook, which left it naming the old session for one of XFiles' own
    /// panes (`followClears` does it for every pane).
    @discardableResult
    public func closeIdleTabs(home: AgentHome, keep: Set<String> = [], force: Bool = false, now: Date = Date()) throws -> [String] {
        guard herdr != nil || rexAllowed,
              IdleTabClock.shared.claim(host.id + "/" + home.kind.rawValue, now: now, force: force)
        else { return [] }
        guard case .running(let agents) = try liveState() else { return [] }
        let own = AgentIdleTabs.own(agents, kind: home.kind)
        guard !own.isEmpty,
              let logs = AgentIdleTabs.parseLogs(
                try run(AgentIdleTabs.logCommand(home: home, sessionIds: own.compactMap(\.sessionId)), timeout: 20),
                kind: home.kind
              )
        else { return [] }
        let claimed = Set(agents.compactMap { $0.sessionId?.lowercased() })
        reportMoves(agents, logs: logs)
        let idle = AgentIdleTabs.candidates(agents, kind: home.kind, keep: keep).filter { agent in
            guard let id = agent.sessionId?.lowercased(), let log = logs[id] else { return false }
            let current = AgentIdleTabs.current(log, claimed: claimed.subtracting([id]))
            return !keep.contains(current.id) && AgentIdleTabs.isIdle(log, claimed: claimed.subtracting([id]), now: now)
        }
        guard !idle.isEmpty else { return [] }
        let screens = HerdrReply.screenBottoms(try run(HerdrCLI.screenBottoms(of: idle, ansi: true), timeout: 20))
        let closing = AgentIdleTabs.closable(idle, logs: logs, screens: screens, claimed: claimed, now: now)
        guard !closing.isEmpty else { return [] }
        let output = try run(HerdrCLI.closePanes(of: closing), timeout: 20)
        let closed = Set(output.split(whereSeparator: \.isNewline).compactMap { line -> String? in
            line.hasPrefix("xf-closed ") ? String(line.dropFirst("xf-closed ".count)) : nil
        })
        // The conversation each pane ran, which after a /new is not the one Herdr named.
        // A Codex's next log is a guess (see `AgentIdleTabs.current`): the one Herdr named.
        return closing.filter { closed.contains($0.id) }.compactMap { agent in
            guard let id = agent.sessionId?.lowercased() else { return nil }
            guard home.kind == .claude else { return id }
            return logs[id].map { AgentIdleTabs.current($0, claimed: claimed.subtracting([id])).id } ?? id
        }
    }

    // MARK: - A /new typed at the desk

    /// `agents`, as `liveState` listed them, with the session each Claude
    /// Code pane runs now where a `/new` (or `/clear`) typed at the desk
    /// moved it on: without its hook Herdr goes on naming the session before,
    /// and the one the pane runs would look as if nothing ran it, so
    /// Continue would start a second Claude Code on it. XFiles' own panes
    /// and the desk's alike. Each move is followed through the logs (see
    /// `AgentIdleTabs.current`); Claude Code's record of its process says it
    /// sooner, but a record that is not whole JSON says nothing
    /// (`AgentProcessSession.recordSession`). Herdr is told, as the hook
    /// would tell it, and the move is remembered until Herdr names it.
    ///
    /// Where the logs end in one Claude Code has left, the pane went on
    /// elsewhere, with a `/resume` say: the session it took up is the one
    /// log since then whose title is the pane's title (see
    /// `AgentIdleTabs.resumed`), and Herdr is told so. Without one, the pane
    /// comes back with no session rather than one it no longer runs, until
    /// Herdr names another.
    ///
    /// The logs are read at most every few seconds for a server unless
    /// `force`d; in between, `agents` come back as they are.
    public func followClears(home: AgentHome, in agents: [HerdrAgent], force: Bool = false, now: Date = Date()) -> [HerdrAgent] {
        guard home.kind == .claude else { return agents }
        // A pane found running a session nothing names comes without one:
        // its logs are read from the session Herdr names for it.
        let bases = Dictionary(agents.compactMap { agent -> (String, String)? in
            guard !agent.knownByProcess, agent.kind == .claude, agent.sessionId == nil,
                  let basis = PaneSessionMemory.shared.unknownBasis(host.id, agentId: agent.id)
            else { return nil }
            return (agent.id, basis)
        }, uniquingKeysWith: { first, _ in first })
        let looked = agents.map { agent in bases[agent.id].map { agent.running(sessionId: $0) } ?? agent }
        let panes = AgentIdleTabs.followed(looked)
        guard !panes.isEmpty,
              IdleTabClock.shared.claim(
                "follow/" + host.id + "/" + home.path, now: now, force: force, interval: AgentIdleTabs.followInterval
              ),
              let output = try? run(
                AgentIdleTabs.logCommand(home: home, sessionIds: panes.compactMap(\.sessionId), tokens: false), timeout: 20
              ),
              let logs = AgentIdleTabs.parseLogs(output, kind: .claude)
        else { return agents }
        var found = reportMoves(looked, logs: logs)
        found.merge(resolveStranded(looked, logs: logs, home: home)) { _, resolved in resolved }
        // Back on the session Herdr names (taken up again in the same pane).
        for agent in looked where bases[agent.id] != nil && found[agent.id] == nil {
            PaneSessionMemory.shared.drop(host.id, agent: agent)
            found[agent.id] = agent.sessionId
        }
        guard !found.isEmpty else { return agents }
        return agents.map { agent in
            guard let now = found[agent.id] else { return agent }
            return now.map { agent.running(sessionId: $0) } ?? agent.withoutSession()
        }
    }

    /// Tells Herdr about each pane `logs` show moved on with a `/new` it was
    /// not told of, and remembers the move until Herdr names it. By agent
    /// id, the session each runs now.
    @discardableResult
    private func reportMoves(_ agents: [HerdrAgent], logs: [String: AgentIdleTabs.Log]) -> [String: String?] {
        let claimed = Set(agents.compactMap { $0.sessionId?.lowercased() })
        var moves: [String: String?] = [:]
        for (agent, sessionId) in AgentIdleTabs.moved(agents, logs: logs, claimed: claimed) {
            if !agent.knownByProcess {
                PaneSessionMemory.shared.remember(host.id, agent: agent, named: nil, session: sessionId)
            }
            // Core and Rex keep no sessions: XFiles remembers this one.
            _ = try? report(agent, kind: .claude, sessionId: sessionId, startSource: "clear")
            moves[agent.id] = sessionId
        }
        return moves
    }

    /// The panes whose logs end in one Claude Code has left
    /// (`AgentIdleTabs.stranded`), by agent id: the session each took up,
    /// where its title tells (Herdr is told, and the move remembered), else
    /// nil, remembered until Herdr names another session.
    private func resolveStranded(_ agents: [HerdrAgent], logs: [String: AgentIdleTabs.Log], home: AgentHome) -> [String: String?] {
        let claimed = Set(agents.compactMap { $0.sessionId?.lowercased() })
        let stranded = AgentIdleTabs.stranded(agents, logs: logs, claimed: claimed)
        guard !stranded.isEmpty else { return [:] }
        // Only a pane whose title says something can be matched.
        let ends = stranded.filter { $0.agent.sessionTitle != nil }.map(\.end.id)
        var candidates: [String: [AgentIdleTabs.Resumable]] = [:]
        if !ends.isEmpty,
           let output = try? run(AgentIdleTabs.resumeCommand(home: home, ends: ends), timeout: 20),
           let read = AgentIdleTabs.parseResumable(output) {
            candidates = read
        }
        let picks = AgentIdleTabs.resumed(stranded, candidates: candidates, claimed: claimed)
        var found: [String: String?] = [:]
        for (agent, _) in stranded {
            if let id = picks[agent.id] {
                if !agent.knownByProcess {
                    PaneSessionMemory.shared.remember(host.id, agent: agent, named: nil, session: id)
                }
                _ = try? report(agent, kind: .claude, sessionId: id, startSource: "resume")
                found[agent.id] = id
            } else if agent.knownByProcess {
                CoreSessionMemory.shared.drop(host.id, agent: agent)
                found[agent.id] = .some(nil)
            } else if let named = agent.sessionId {
                PaneSessionMemory.shared.rememberUnknown(host.id, agent: agent, named: named)
                found[agent.id] = .some(nil)
            }
        }
        return found
    }

    // MARK: - New conversation in the same process

    /// The session a `/new` (or `/clear`, `/reset`) sent to `agent` a moment
    /// ago started, once there is one: what Herdr reports for the pane when
    /// its hook told it, or else the log Claude Code began next to the old
    /// one. Herdr is told about a log found that way, as the hook would.
    public func sessionAfterClear(_ agent: HerdrAgent, oldSessionId: String, oldLogPath: String, sentAt: Date) throws -> String? {
        let old = oldSessionId.lowercased()
        let now = agent.knownByProcess ? nil : try? current(agent)
        if let id = now?.sessionId?.lowercased(), id != old { return id }
        let minutes = Int(Date().timeIntervalSince(sentAt) / 60) + 2
        var claimed: Set<String> = [old]
        if case .running(let agents)? = try? liveState() {
            claimed.formUnion(agents.filter { $0.id != agent.id }.compactMap { $0.sessionId?.lowercased() })
        }
        guard let found = ClaudeNewSession.parse(
            try run(ClaudeNewSession.findCommand(nextTo: oldLogPath, withinMinutes: minutes), timeout: 12),
            excluding: claimed, sentSecondsAgo: Date().timeIntervalSince(sentAt)
        ) else { return nil }
        _ = try? report(agent, kind: .claude, sessionId: found, startSource: "clear")
        return found
    }

    /// The session a `/new` sent to a Grok Build or an Antigravity CLI a
    /// moment ago began, once its process runs it (see
    /// `AgentProcessSession`); nil while it still runs `oldSessionId`.
    /// Herdr goes on naming the old one, so the move is remembered here, and
    /// Herdr is told as it would be by a hook.
    public func sessionAfterNew(_ agent: HerdrAgent, oldSessionId: String) throws -> String? {
        guard let kind = agent.kind, AgentProcessSession.movesOn(kind) else { return nil }
        let output: String
        if agent.knownByProcess {
            guard let pid = agent.processId else { return nil }
            output = try run(AgentProcessSession.pidCommand([(agent.id, kind, pid)]), timeout: 12)
        } else {
            output = try run(AgentProcessSession.herdrCommand([agent]), timeout: 12)
        }
        guard let id = AgentProcessSession.parse(output)[agent.id], id != oldSessionId.lowercased() else { return nil }
        if agent.knownByProcess {
            CoreSessionMemory.shared.remember(host.id, agent: agent, session: id)
        } else {
            PaneSessionMemory.shared.remember(host.id, agent: agent, named: nil, session: id)
            _ = try? report(agent, kind: kind, sessionId: id, startSource: "clear")
        }
        return id
    }

    /// Starts the agent in a new Herdr pane, or returns the pane that already
    /// runs `resume`. The agent may come back blocked: a first run in a
    /// folder asks whether to trust it. `options` go on the new process's
    /// command line; an agent already running keeps the ones it has.
    /// Where Herdr's TUI is not installed, herdr-core's terminal (the Herdr
    /// app's) takes it, and where core is not either, Rex's; where the host
    /// keeps no Herdr, Rex's.
    public func start(
        kind: AgentKind,
        cwd: String,
        label: String,
        resume sessionId: String? = nil,
        prompt: String? = nil,
        options: AgentStartOptions = AgentStartOptions()
    ) throws -> HerdrAgent {
        guard herdr != nil || rexAllowed else { throw HerdrError(code: HerdrError.noReply, message: "Herdr is not set up") }
        // Already running, in this session or another (the desk's): that one, not a second copy.
        var everywhere: [HerdrAgent] = []
        if sessionId != nil, case .running(let agents)? = try? liveState() {
            everywhere = agents
        }
        if let sessionId, let live = everywhere.first(where: { $0.sessionId?.lowercased() == sessionId.lowercased() }) {
            return live
        }
        let newId = sessionId == nil && kind.takesSessionId ? UUID().uuidString.lowercased() : nil
        var arguments = HerdrCLI.agentArguments(kind: kind, resume: sessionId, newSessionId: newId, options: options)
        if let prompt, !prompt.isEmpty {
            // The agent reads a leading dash as an option.
            arguments.append(prompt.hasPrefix("-") ? " " + prompt : prompt)
        }
        var name = HerdrCLI.agentName(sessionId: sessionId ?? newId ?? UUID().uuidString)
        // The tab the session ran in keeps its name after a /clear typed
        // there and runs the new session now; Herdr would refuse the name.
        if everywhere.contains(where: { $0.name == name && $0.sessionId != nil }) {
            name = HerdrCLI.agentName(sessionId: UUID().uuidString)
        }

        guard let herdr else {
            return try startInRex(kind: kind, cwd: cwd, label: label, name: name, arguments: arguments, sessionId: sessionId ?? newId)
        }
        let server = try run(herdr.startServer(), timeout: 30)
        if Self.said(server, HerdrCLI.notInstalledMarker) {
            if let agent = try startInCore(kind: kind, cwd: cwd, name: name, arguments: arguments, sessionId: sessionId ?? newId) {
                return agent
            }
            guard rexAllowed else { throw HerdrError(code: HerdrError.noReply, message: "Herdr is not installed") }
            return try startInRex(kind: kind, cwd: cwd, label: label, name: name, arguments: arguments, sessionId: sessionId ?? newId)
        }
        let running = try HerdrReply.agents(server).map { $0.inSession(herdr.session) }
        if let sessionId, let live = running.first(where: { $0.sessionId?.lowercased() == sessionId.lowercased() }) {
            return live
        }
        let workspaces = try HerdrReply.workspaceIds(try run(herdr.workspaceList(), timeout: 12))
        let paneId = try HerdrReply.rootPaneId(
            try run(herdr.createPane(workspaceId: workspaces.first, cwd: cwd, label: label), timeout: 15)
        )
        return try startAgent(
            herdr, name: name, kind: kind, paneId: paneId, arguments: arguments, sessionId: sessionId ?? newId
        )
    }

    /// Starts the agent in an idle shell pane and returns it. Without the
    /// integration hook Herdr cannot tell which log the pane writes; when
    /// XFiles chose or knows the id, it says so itself.
    func startAgent(
        _ herdr: HerdrCLI, name: String, kind: AgentKind, paneId: String, arguments: [String], sessionId known: String?
    ) throws -> HerdrAgent {
        let command = herdr.startAgent(name: name, kind: kind, paneId: paneId, arguments: arguments)
        func started(_ agent: HerdrAgent) throws -> HerdrAgent {
            if let known, let id = agent.sessionId, id.lowercased() != known.lowercased() {
                // Following it would show another conversation, or none.
                closeIdlePane(herdr, paneId: paneId)
                throw HerdrError(
                    code: HerdrError.otherSession,
                    message: "Herdr returned the agent of session \(id), not \(known)."
                )
            }
            guard let known, kind.takesSessionId, agent.sessionId == nil else { return agent.inSession(herdr.session) }
            _ = try? run(herdr.reportSession(paneId: agent.paneId, kind: kind, sessionId: known), timeout: 12)
            return agent.inSession(herdr.session).running(sessionId: known)
        }
        var lastError: Error?
        // A new pane's shell needs a moment to reach its prompt.
        for attempt in 0..<4 {
            if attempt > 0 { Thread.sleep(forTimeInterval: 1) }
            do {
                return try started(try HerdrReply.agent(try run(command, timeout: 60)))
            } catch let error as HerdrError where error.code == HerdrError.agentNotReady {
                // Stopped at a dialog; the name is kept so it can be answered.
                return try started(try HerdrReply.agent(try run(herdr.agentGet(target: name), timeout: 12)))
            } catch let error as HerdrError where error.code == HerdrError.otherSession {
                throw error
            } catch let error as HerdrError where error.code == "timeout" {
                throw failedStart(herdr, paneId: paneId, error: error)
            } catch {
                lastError = error
            }
        }
        // A start that was reported as failed may still have gone through,
        // in this pane; an agent elsewhere holding the name is not this one.
        if let agent = try? HerdrReply.agent(try run(herdr.agentGet(target: name), timeout: 12)), agent.paneId == paneId {
            return try started(agent)
        }
        throw failedStart(herdr, paneId: paneId, error: lastError ?? HerdrError(code: HerdrError.noReply, message: "Herdr did not start the agent"))
    }

    /// A start that failed. The pane's last lines say why (a config error, a
    /// missing login) and go with the error. A pane left at its shell prompt
    /// is closed so a failed start leaves nothing behind; one still running
    /// something is the person's to keep.
    func failedStart(_ herdr: HerdrCLI, paneId: String, error: Error) -> Error {
        let screen = (try? run(herdr.paneRead(paneId: paneId), timeout: 12)) ?? ""
        closeIdlePane(herdr, paneId: paneId)
        let said = AgentScreenText.failureLines(screen)
        guard !said.isEmpty, let herdrError = error as? HerdrError else { return error }
        return HerdrError(code: herdrError.code, message: herdrError.message + "\n\n" + said)
    }

    /// Closes the pane if it sits at its shell prompt; one running something
    /// is the person's to keep.
    func closeIdlePane(_ herdr: HerdrCLI, paneId: String) {
        if let info = try? run(herdr.paneProcessInfo(paneId: paneId), timeout: 12), HerdrReply.shellIdle(info) == true {
            _ = try? run(herdr.paneClose(paneId: paneId), timeout: 12)
        }
    }

    // MARK: - herdr-core and Rex

    static func said(_ output: String, _ marker: String) -> Bool {
        output.split(whereSeparator: \.isNewline).contains { $0.trimmingCharacters(in: .whitespaces) == marker }
    }

    /// Starts the agent in a new herdr-core terminal: a login shell, as the
    /// Herdr app opens one, with the agent's command typed into it, as Herdr
    /// types it into a pane. Returns once the agent is up, which may be at a
    /// dialog (the folder trust question); nil where core is not installed.
    func startInCore(kind: AgentKind, cwd: String, name: String, arguments: [String], sessionId known: String?) throws -> HerdrAgent? {
        let opened: [String: Any]
        do {
            let output = try run(HerdrCore.openShell(name: name, cwd: cwd), timeout: 30)
            if Self.said(output, HerdrCore.missing) { return nil }
            opened = try HerdrCore.object(output)
        } catch let error as HerdrError where error.code == "name_taken" {
            // XFiles' terminal for this session is still there; its agent
            // quit to the shell, or it would have been found running.
            guard let state = HerdrCore.terminalState(try run(HerdrCore.get(name), timeout: 12)), state.shellOnly,
                  let address = (try? HerdrCore.object(try run(HerdrCore.get(name), timeout: 12)))?["address"] as? String
            else { throw error }
            return try typeAgent(.core, kind: kind, into: address, arguments: arguments, sessionId: known, closeOnFailure: false)
        }
        guard let address = opened["address"] as? String, !address.isEmpty else {
            throw HerdrError(code: HerdrError.noReply, message: "herdr-core opened no terminal")
        }
        return try typeAgent(.core, kind: kind, into: address, arguments: arguments, sessionId: known, closeOnFailure: true)
    }

    /// Starts the agent in a new Rex terminal, in a window of its own
    /// labelled `label` in the first Rex session (`Rex.open`): a login shell,
    /// as Rex opens one, with the agent's command typed into it once it starts.
    /// Returns once the agent is up, which may be at a dialog.
    func startInRex(kind: AgentKind, cwd: String, label: String, name: String, arguments: [String], sessionId known: String?) throws -> HerdrAgent {
        let line = HerdrCore.commandLine(kind: kind, arguments: arguments)
        let opened = try Rex.object(try run(Rex.open(name: name, label: label, cwd: cwd, input: line + "\r"), timeout: 30))
        guard let block = opened["block"] as? String, !block.isEmpty else {
            throw HerdrError(code: HerdrError.noReply, message: "Rex opened no terminal")
        }
        guard opened["existing"] as? Bool == true else {
            return try awaitAgent(.rex, kind: kind, in: block, sessionId: known, closeOnFailure: true)
        }
        // XFiles' terminal for this session is still there; its agent quit
        // to the shell, or it would have been found running.
        guard let state = Rex.terminalState(try run(Rex.get(block), timeout: 12)), state.shellOnly else {
            throw HerdrError(code: "name_taken", message: "Rex’s terminal \(name) is running something else.")
        }
        return try typeAgent(.rex, kind: kind, into: block, arguments: arguments, sessionId: known, closeOnFailure: false)
    }

    /// Types the agent's command into the shell of terminal `address` and
    /// waits for it to come up (`awaitAgent`).
    func typeAgent(
        _ runtime: TerminalRuntime, kind: AgentKind, into address: String, arguments: [String],
        sessionId known: String?, closeOnFailure: Bool
    ) throws -> HerdrAgent {
        let line = HerdrCore.commandLine(kind: kind, arguments: arguments)
        return try awaitAgent(runtime, kind: kind, in: address, sessionId: known, closeOnFailure: closeOnFailure) {
            try runtime.check(try self.run(runtime.send(address, text: line), timeout: 40))
        }
    }

    /// Waits for the agent typed into terminal `address` to come up, after
    /// `typing` it. A terminal XFiles just opened is closed again when the
    /// agent does not start; its last lines say why.
    func awaitAgent(
        _ runtime: TerminalRuntime, kind: AgentKind, in address: String, sessionId known: String?,
        closeOnFailure: Bool, typing: () throws -> Void = {}
    ) throws -> HerdrAgent {
        do {
            try typing()
            let end = Date().addingTimeInterval(45)
            var seen: HerdrAgent?
            while Date() < end {
                Thread.sleep(forTimeInterval: 0.5)
                let output = try run(runtime.get(address), timeout: 12)
                if let state = runtime.terminalState(output), state.finished { break }
                if let agent = try runtime.agent(output) {
                    seen = agent
                    // Up once it says what it does, or shows its box or a dialog.
                    if agent.status != .unknown || terminalAgentShows(agent) {
                        return started(agent, kind: kind, sessionId: known)
                    }
                } else if let state = runtime.terminalState(output), state.shellOnly && seen != nil {
                    break
                }
            }
            if let seen { return started(seen, kind: kind, sessionId: known) }
            throw HerdrError(code: "timeout", message: "The agent did not start")
        } catch {
            let screen = (try? runtime.screen(try run(runtime.read(address), timeout: 12), ansi: false)) ?? ""
            if closeOnFailure { _ = try? run(runtime.close(address), timeout: 20) }
            let said = AgentScreenText.failureLines(screen)
            guard !said.isEmpty, let herdrError = error as? HerdrError else { throw error }
            throw HerdrError(code: herdrError.code, message: herdrError.message + "\n\n" + said)
        }
    }

    private func started(_ agent: HerdrAgent, kind: AgentKind, sessionId known: String?) -> HerdrAgent {
        guard let known, kind.takesSessionId else { return agent }
        CoreSessionMemory.shared.remember(host.id, agent: agent, session: known.lowercased())
        return agent.running(sessionId: known.lowercased())
    }

    /// An agent that reports nothing (one too old for OSC 7501) is up once
    /// its screen shows its box or a dialog.
    private func terminalAgentShows(_ agent: HerdrAgent) -> Bool {
        guard let kind = agent.kind, let screen = try? screen(agent) else { return false }
        return AgentScreens.inputBox(kind: kind, ansiScreen: screen, plain: true) != nil
            || AgentScreens.idleDialog(kind: kind, screen: screen) != nil
    }

    /// Ends the agent in its core or Rex terminal with `/exit`, as at the
    /// desk, and starts it again with `arguments`: in the terminal's shell,
    /// or in a new terminal (a new window labelled `label` in Rex) when the
    /// agent was the terminal's own program.
    func restartInTerminal(
        _ agent: HerdrAgent, kind: AgentKind, sessionId: String, arguments: [String], cwd: String?, label: String
    ) throws -> HerdrAgent {
        guard let runtime = agent.runtime else { throw HerdrError(code: HerdrError.noReply, message: "Not a terminal agent") }
        try type(agent, "/exit")
        var shell = false
        var finished = false
        for _ in 0..<40 {
            Thread.sleep(forTimeInterval: 0.25)
            guard let output = try? run(runtime.get(agent.paneId), timeout: 12),
                  let state = runtime.terminalState(output)
            else { continue }
            if state.finished { finished = true; break }
            if state.shellOnly { shell = true; break }
        }
        if shell {
            return try typeAgent(runtime, kind: kind, into: agent.paneId, arguments: arguments, sessionId: sessionId, closeOnFailure: false)
        }
        guard finished, let cwd = agent.cwd ?? cwd else {
            throw HerdrError(code: Self.restartFailed, message: "Claude Code didn’t exit, so it wasn’t restarted.")
        }
        let name = HerdrCLI.agentName(sessionId: sessionId)
        switch runtime {
        case .core:
            guard let started = try startInCore(kind: kind, cwd: cwd, name: name, arguments: arguments, sessionId: sessionId) else {
                throw HerdrError(code: HerdrError.noReply, message: "herdr-core is not installed")
            }
            return started
        case .rex:
            return try startInRex(kind: kind, cwd: cwd, label: label, name: name, arguments: arguments, sessionId: sessionId)
        }
    }
}

/// When each server was last looked over: for idle tabs, or for a `/new`
/// typed at the desk (keyed apart).
final class IdleTabClock: @unchecked Sendable {
    static let shared = IdleTabClock()
    private let lock = NSLock()
    private var last: [String: Date] = [:]

    func claim(_ connectionId: String, now: Date, force: Bool, interval: TimeInterval = AgentIdleTabs.interval) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if !force, let previous = last[connectionId], now.timeIntervalSince(previous) < interval { return false }
        last[connectionId] = now
        return true
    }
}
