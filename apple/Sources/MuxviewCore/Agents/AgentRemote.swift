import Foundation
import MuxviewFFI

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
/// through Herdr, herdr-core or Rex. The work is Muxview's Rust core
/// (`AgentRemote`), which reaches the server through `host`. Every call
/// blocks; run it off the main actor.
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

    /// Runs `body` with the core's remote for `host`. A failure the host threw
    /// comes back out as it was thrown; the core's own as `HerdrError` or
    /// `AgentError`. Each call has its own remote: what the core remembers
    /// between calls (a core session's agent, a pane moved on) is the
    /// process's.
    func core<T>(_ body: (FfiAgentRemote) throws -> T) throws -> T {
        let bridge = HostBridge(host)
        let remote = FfiAgentRemote(host: bridge)
        return try bridge.failure.calling { try body(remote) }
    }

    private static func millis(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded())
    }

    // MARK: - Transport

    /// Runs one command and returns what it printed. A transport that died
    /// while the app was away is replaced once.
    public func run(_ command: String, timeout: TimeInterval = 25) throws -> String {
        try core { try $0.run(command: command, timeoutSeconds: coreSeconds(timeout)) }
    }

    /// `run`, with the bytes as printed.
    public func runData(_ command: String, timeout: TimeInterval = 25) throws -> Data {
        try core { try $0.runBytes(command: command, timeoutSeconds: coreSeconds(timeout)) }
    }

    /// Runs a POSIX `sh` script and returns what it printed, packed with
    /// gzip on the way where the server has it (see `AgentPacked`).
    public func runPacked(_ lines: [String], timeout: TimeInterval = 60) throws -> Data {
        try core { try $0.runPacked(lines: lines, timeoutSeconds: coreSeconds(timeout)) }
    }

    // MARK: - The server and its sessions

    public func probe() throws -> [AgentHome] {
        try probeServer().homes
    }

    /// The agents' folders, and whether Rex is installed.
    public func probeServer() throws -> AgentServer {
        AgentServer(try core { try $0.probeServer() })
    }

    /// Every session log, newest first, with titles for the first `firstPage`
    /// a list shows; the rest are read a page at a time as they scroll into
    /// view (`AgentSessionDetailLoader`). Logs that have not changed since
    /// `known` was read keep what was found in them then.
    public func sessions(home: AgentHome, known: [String: AgentSession] = [:], firstPage: Int = 20) throws -> [AgentSession] {
        try core {
            try $0.sessions(home: home.ffi, known: known.mapValues(\.ffi), firstPage: Int32(clamping: firstPage))
        }.map(AgentSession.init)
    }

    /// One session's log, or nil while the agent has not written it yet.
    public func session(home: AgentHome, id: String) throws -> AgentSession? {
        try core { try $0.session(home: home.ffi, id: id) }.map(AgentSession.init)
    }

    /// Fills in titles for `wanted`, e.g. the rows that scrolled into view.
    public func withDetails(_ sessions: [AgentSession], for wanted: [AgentSession]) throws -> [AgentSession] {
        try core { try $0.withDetails(sessionsNow: sessions.map(\.ffi), wanted: wanted.map(\.ffi)) }
            .map(AgentSession.init)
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

    /// The models Codex or Grok Build lists in `/model`, from the list it
    /// keeps in its folder; nil where it has not fetched one.
    public func codexModels(home: AgentHome) throws -> CodexModelCatalog? {
        try core { try $0.codexModels(home: home.ffi) }.map(CodexModelCatalog.init)
    }

    /// The agents of every Herdr session running on the server, not only the
    /// location's own: one started at the desk with a plain `herdr` lives in
    /// the default session.
    public func liveState() throws -> AgentLiveState {
        AgentLiveState(try core { try $0.liveState() })
    }

    public func integrationState(_ kind: AgentKind) throws -> HerdrIntegrationState? {
        try core { try $0.integrationState(kind: kind.ffi) }.map(HerdrIntegrationState.init)
    }

    public func installIntegration(_ kind: AgentKind) throws {
        try core { try $0.installIntegration(kind: kind.ffi) }
    }

    // MARK: - A running agent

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
        try core { try $0.prompt(agent: agent.ffi, text: text) }
    }

    /// What the agent's own input box holds; nil for an agent whose box
    /// XFiles cannot read, or a screen without the box (a dialog, a menu
    /// over it).
    public func inputBox(_ agent: HerdrAgent) throws -> ClaudeInputBox? {
        try core { try $0.inputBox(agent: agent.ffi) }.map(ClaudeInputBox.init)
    }

    /// The next message Claude Code suggests in its empty box, or nil. Only a
    /// screen read with its colours tells the dim suggestion from typed text
    /// (herdr-core keeps none).
    public func promptSuggestion(_ agent: HerdrAgent) throws -> String? {
        try core { try $0.promptSuggestion(agent: agent.ffi) }
    }

    /// The commands `/` offers for `home`'s agent working in `cwd`: the CLI's
    /// own, then those its files add (see `AgentCommandFiles`).
    public func commands(home: AgentHome, cwd: String?) throws -> [AgentCommand] {
        try core { try $0.commands(home: home.ffi, cwd: cwd) }.map(AgentCommand.init)
    }

    /// The paths `@` offers in `cwd` for `query`, the word typed after it (see `AgentFileSearch`).
    public func completionFiles(cwd: String, query: String) throws -> [String] {
        try core { try $0.completionFiles(cwd: cwd, query: query) }
    }

    /// The agent's screen with its colours where they are kept (Herdr's TUI
    /// and Rex keep them, core does not): they tell a step Claude Code draws as
    /// under way from a call that has ended (`ClaudeScreens.activity(ansiScreen:)`).
    public func ansiScreen(_ agent: HerdrAgent) throws -> String {
        try core { try $0.ansiScreen(agent: agent.ffi) }
    }

    /// Brings the agent's pane to the front before the terminal attaches.
    public func focus(_ agent: HerdrAgent) throws {
        try core { try $0.focus(agent: agent.ffi) }
    }

    public func sendKeys(_ agent: HerdrAgent, keys: [String]) throws {
        try core { try $0.sendKeys(agent: agent.ffi, keys: keys) }
    }

    /// The dialog a blocked agent shows, as its terminal draws it. Codex's
    /// question tool ("Question 1/1") opens at its question, without the
    /// message it answers.
    public func dialog(_ agent: HerdrAgent) throws -> String {
        try core { try $0.dialog(agent: agent.ffi) }
    }

    /// The dialog a blocked agent shows, as its terminal draws it, and for
    /// Claude Code also sorted for a native card when it sorts cleanly: one
    /// read of the screen for both.
    public func dialogRead(_ agent: HerdrAgent) throws -> AgentDialogRead {
        AgentDialogRead(try core { try $0.dialogRead(agent: agent.ffi) })
    }

    /// `lines` of the agent's history and its screen; Herdr's TUI and Rex
    /// join the lines they wrapped.
    func readRecent(_ agent: HerdrAgent, lines: Int) throws -> String {
        try core { try $0.readRecent(agent: agent.ffi, lines: Int32(clamping: lines)) }
    }

    public func screen(_ agent: HerdrAgent) throws -> String {
        try core { try $0.screen(agent: agent.ffi) }
    }

    /// Codex's conversation as its screen shows it, read before a slash
    /// command goes, so its output can be told from what was there.
    public func codexConversation(_ agent: HerdrAgent) throws -> [String]? {
        try core { try $0.codexConversation(agent: agent.ffi) }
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
        try withoutActuallyEscaping(cancelled) { cancelled in
            try core {
                try $0.codexCommandOutput(
                    agent: agent.ffi, command: command, before: before,
                    timeoutMs: Int64((timeout * 1000).rounded()), cancelled: Cancelled(cancelled)
                )
            }
        }
    }

    // MARK: - Starting and following sessions

    /// Starts the agent in a herdr-core terminal of its own, as New Session
    /// does where only core runs agents; nil where core is not installed.
    func startInCore(kind: AgentKind, cwd: String, name: String, arguments: [String], sessionId known: String?) throws -> HerdrAgent? {
        try core {
            try $0.startInCore(kind: kind.ffi, cwd: cwd, name: name, arguments: arguments, known: known)
        }.map(HerdrAgent.init)
    }

    /// The log a Codex started a moment ago in `cwd` writes, if it is there yet.
    /// `bornWithin`: the conversation began no more than that many seconds
    /// ago (a `/new` sent from here), on the server's clock.
    public func newCodexSession(
        home: AgentHome, cwd: String, withinMinutes: Int, excluding: Set<String>, bornWithin: TimeInterval? = nil
    ) throws -> String? {
        try core {
            try $0.newCodexSession(
                home: home.ffi, cwd: cwd, minutes: Int32(clamping: withinMinutes),
                excluding: Array(excluding), bornWithinSeconds: bornWithin
            )
        }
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
        try core {
            try $0.codexSessionHolding(
                home: home.ffi, text: text, cwd: cwd, excluding: Array(excluding),
                sentAtMs: Self.millis(sentAt), minutes: Int32(clamping: withinMinutes)
            )
        }
    }

    /// Tells Herdr which session an agent runs, as its hook would; the app
    /// knows it once it found the log. Herdr's own state, no file changes.
    /// `startSource` "clear": the pane moved on to this session with a `/new`.
    public func report(_ agent: HerdrAgent, kind: AgentKind, sessionId: String, startSource: String? = nil) throws {
        try core { try $0.report(agent: agent.ffi, kind: kind.ffi, sessionId: sessionId, startSource: startSource) }
    }

    /// Closes the tabs XFiles opened whose agents have sat idle past their
    /// prompt cache (see `AgentIdleTabs`), at most every few minutes for a
    /// server unless `force`d. Returns the session ids whose tabs closed.
    /// `keep` holds agent or session ids to leave alone, e.g. the one on screen.
    public func closeIdleTabs(home: AgentHome, keep: Set<String> = [], force: Bool = false, now: Date = Date()) throws -> [String] {
        try core {
            try $0.closeIdleTabs(home: home.ffi, keep: Array(keep), force: force, nowMs: Self.millis(now))
        }
    }

    /// `agents`, as `liveState` listed them, with the session each Claude
    /// Code pane runs now where a `/new` (or `/clear`) typed at the desk
    /// moved it on: without its hook Herdr goes on naming the session before,
    /// and the one the pane runs would look as if nothing ran it, so
    /// Continue would start a second Claude Code on it. XFiles' own panes
    /// and the desk's alike. Herdr is told, as the hook would tell it, and
    /// the move is remembered until Herdr names it. Where the logs end in one
    /// Claude Code has left, the pane went on elsewhere, with a `/resume` say:
    /// the session it took up is the one log since then whose title is the
    /// pane's title.
    ///
    /// The logs are read at most every few seconds for a server unless
    /// `force`d; in between, `agents` come back as they are.
    public func followClears(home: AgentHome, in agents: [HerdrAgent], force: Bool = false, now: Date = Date()) -> [HerdrAgent] {
        let bridge = HostBridge(host)
        return FfiAgentRemote(host: bridge)
            .followClears(home: home.ffi, agents: agents.map(\.ffi), force: force, nowMs: Self.millis(now))
            .map(HerdrAgent.init)
    }

    /// The session a `/new` (or `/clear`, `/reset`) sent to `agent` a moment
    /// ago started, once there is one: what Herdr reports for the pane when
    /// its hook told it, or else the log Claude Code began next to the old
    /// one. Herdr is told about a log found that way, as the hook would.
    public func sessionAfterClear(_ agent: HerdrAgent, oldSessionId: String, oldLogPath: String, sentAt: Date) throws -> String? {
        try core {
            try $0.sessionAfterClear(
                agent: agent.ffi, oldSessionId: oldSessionId, oldLogPath: oldLogPath, sentAtMs: Self.millis(sentAt)
            )
        }
    }

    /// The session a `/new` sent to a Grok Build or an Antigravity CLI a
    /// moment ago began, once its process runs it (see
    /// `AgentProcessSession`); nil while it still runs `oldSessionId`.
    /// Herdr goes on naming the old one, so the move is remembered here, and
    /// Herdr is told as it would be by a hook.
    public func sessionAfterNew(_ agent: HerdrAgent, oldSessionId: String) throws -> String? {
        try core { try $0.sessionAfterNew(agent: agent.ffi, oldSessionId: oldSessionId) }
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
        HerdrAgent(try core {
            try $0.start(kind: kind.ffi, cwd: cwd, label: label, resume: sessionId, prompt: prompt, options: options.ffi)
        })
    }
}
