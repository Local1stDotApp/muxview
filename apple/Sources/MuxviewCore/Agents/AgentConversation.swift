import Foundation
import MuxviewFFI

/// What the core remembers about one server between screens: the sessions
/// opened from the app, the agents it started, and Herdr's word on its hook.
/// One per server (`of(_:)`), shared by every conversation on it.
public final class AgentHostMemory: @unchecked Sendable {
    private let bridge: HostBridge
    let native: FfiAgentHostMemory

    private init(_ host: any AgentHost) {
        bridge = HostBridge(host)
        native = FfiAgentHostMemory(host: bridge)
    }

    private static let lock = NSLock()
    nonisolated(unsafe) private static var servers: [String: AgentHostMemory] = [:]

    /// The memory of `host`'s server, the same for every screen on it.
    public static func of(_ host: any AgentHost) -> AgentHostMemory {
        lock.lock()
        defer { lock.unlock() }
        if let known = servers[host.id] { return known }
        let made = AgentHostMemory(host)
        servers[host.id] = made
        return made
    }

    /// An agent the app started a moment ago.
    public func noteStarted(_ agentId: String) {
        native.noteStarted(agentId: agentId)
    }

    /// The app opened `sessionId` in `agent`'s pane: until Herdr names that
    /// session there, the pane is it.
    public func opened(_ kind: AgentKind, sessionId: String, agent: HerdrAgent) {
        native.opened(kind: kind.ffi, sessionId: sessionId, agent: agent.ffi)
    }

    /// Runs `herdr integration install` for `kind`: only once the person has
    /// read what it changes and said yes. Blocks.
    public func installIntegration(_ kind: AgentKind) throws {
        try bridge.failure.calling { try native.installIntegration(kind: kind.ffi) }
    }
}

/// One conversation followed live, as a session screen shows it: its log read
/// from the end as the agent writes it, what Herdr shows of the agent, and the
/// messages typed here that the log does not show yet. The following itself
/// is Muxview's Rust core (`AgentConversation`). The screen holds the loop: it
/// calls `look()` every couple of seconds while it shows, stops while it does
/// not, and lets the conversation go when it goes. Every call blocks; run it
/// off the main actor.
public final class AgentConversation: @unchecked Sendable {
    /// A session, or a terminal started here whose session is not known yet.
    public enum Target: Equatable, Sendable {
        case session(String)
        case terminal(String)
    }

    /// What Herdr shows of the conversation's agent.
    public enum Live: Sendable {
        /// Herdr keeps no sessions running on this server.
        case off
        /// Herdr couldn't be asked.
        case unreachable
        case notInstalled
        case notRunning
        /// Herdr runs, but no agent there runs this conversation.
        case running
        case agent(Agent)
    }

    /// What `/resume` offers (`resumable`).
    public struct Resumable: Sendable {
        /// Newest first.
        public let sessions: [AgentSession]
        /// The agents that run some of them, by session id in lowercase.
        public let running: [String: HerdrAgent]
        /// The folder holds more that match.
        public let more: Bool
    }

    /// Where a session picked from `/resume` was taken up.
    public enum Resumed: Sendable {
        /// In the conversation's own terminal: the next look moves there.
        case here
        /// Not there: the app opens that session's own page. The agent runs it
        /// in another terminal; nil when none does.
        case apart(HerdrAgent?)
    }

    public struct Agent: Sendable {
        public let agent: HerdrAgent
        /// Herdr's word, or blocked at a question Herdr reads as idle, or idle
        /// where only the side panel is up.
        public let status: HerdrAgentStatus
        /// The screen of a terminal with no log, nor a session to look for.
        public let screen: String?
        /// Whether Herdr's hook would tie this terminal to its log.
        public let offerHook: Bool
        public let dialog: Dialog?
        /// The line over the box while the agent works.
        public let working: ClaudeScreens.Activity?
        public let background: Background?
    }

    /// What the session runs, by its log and its screen, as the screen shows
    /// it.
    public struct Runs: Equatable, Sendable {
        /// Its permission mode by `--permission-mode`'s names, or the preset
        /// of Codex's `/permissions`.
        public let mode: String?
        /// Its model, as the agent names it: "Opus 5.5", "GPT-6-Luna".
        public let model: String?
        /// The model as Claude Code's `/model` lists it (`opus`).
        public let alias: String?
        /// `low` … `max`; nil when it isn't known, or the agent keeps to its
        /// default.
        public let effort: String?
        /// Codex is in Plan mode.
        public let plan: Bool
        /// Claude Code's Ultracode is on: a workflow on every task, whatever
        /// the effort.
        public let ultracode: Bool

        init(_ runs: AgentRuns) {
            mode = runs.mode
            model = runs.model
            alias = runs.alias
            effort = runs.effort
            plan = runs.plan
            ultracode = runs.ultracode
        }
    }

    public enum Dialog: Sendable {
        /// Claude Code's side-question panel, in its box's place.
        case side(ClaudeScreens.SideQuestion)
        /// A dialog, the keys that answer it, and Claude Code's sorted for a
        /// native card.
        case asked(text: String, keys: [(label: String, key: String)], layout: AgentDialogLayout?)
    }

    /// What the agent still runs in the background, as its screen shows it.
    public enum Background: Equatable, Sendable {
        /// Claude Code's agents and workflows, as it lists them under its
        /// footer, those that ended a moment ago with them, and its shell
        /// commands: how many, and the words its log has for them.
        /// `moreAgents` its list keeps out of sight ("↓ 7 more").
        case claude(
            agents: [BackgroundAgent], moreAgents: Int, workflows: [BackgroundWorkflow], shells: Int, titles: [String]
        )
        /// Codex's background terminals: how many, and their commands once a
        /// `/ps` sent from here named them.
        case codex(shells: Int, commands: [String]?)
    }

    public struct BackgroundAgent: Equatable, Sendable {
        /// The agent's type, as Claude Code names it (`general-purpose`).
        public let name: String
        /// What it is doing, in its own words; may be empty.
        public let activity: String
        /// How long it has run and at what cost (`33m 25s · ↓ 31.2k tokens`,
        /// `stopped · 4s`); may be empty.
        public let stats: String
    }

    /// Many agents run by one script, which Claude Code lists as one row with
    /// how far it has got.
    public struct BackgroundWorkflow: Equatable, Sendable {
        public enum State: Sendable {
            case running, completed
            /// It failed or was stopped, or an agent of it failed and it goes
            /// on: Claude Code marks all three alike.
            case failed
        }

        public let name: String
        public let state: State
        /// How far its bar goes, 0 to 100.
        public let percent: Int
        /// What its row says after the bar (`8/9 · 49m06s · ↓ 2.2m tokens`);
        /// may be empty.
        public let stats: String

        init(_ workflow: ClaudeScreensBackgroundWorkflow) {
            name = workflow.name
            state = switch workflow.state {
            case .running: .running
            case .completed: .completed
            case .failed: .failed
            }
            percent = Int(workflow.percent)
            stats = workflow.stats
        }
    }

    /// Earlier text read on a look: whether found, why not, and how many
    /// entries it put in front.
    public struct Earlier: Sendable {
        public let found: Bool
        public let error: String?
        public let entries: Int

        public init(found: Bool, error: String?, entries: Int) {
            self.found = found
            self.error = error
            self.entries = entries
        }
    }

    public struct CommandOutput: Equatable, Sendable {
        public let after: Int
        public let command: String
        public let text: String
    }

    /// The line the agent took back after a Stop, and where it sits in the log.
    public struct TakenBack: Equatable, Sendable {
        public let index: Int
        public let text: String
    }

    /// One look, and the conversation as it stands after it.
    public struct Look: Sendable {
        /// The session of a terminal started here, found on this look.
        public let found: String?
        /// Where the conversation went: the screen moves there.
        public let movedTo: Target?
        /// A `/new` is being followed; nothing else was looked at.
        public let following: Bool
        public let hasSession: Bool
        /// What Herdr shows of the agent; nil while it holds as last given.
        public let live: Live?
        public let runs: Runs
        /// What the agent put back in its own box after a Stop from here.
        public let takeBack: String?
        public let earlier: Earlier?
        /// How many turns sent from here have ended with an answer.
        public let turnsFinished: Int
        /// The log changed on this look (`transcript` is it then).
        public let logChanged: Bool
        public let transcript: SessionTranscript?
        public let session: AgentSession?
        public let outgoing: Outgoing
        /// Messages queued at the desk, without those sent from here.
        public let queued: [String]
        /// The log goes back further than what was read.
        public let hasEarlier: Bool
    }

    /// The messages on their way, the line taken back and what commands
    /// printed: what a send changes, between looks.
    public struct Outgoing: Sendable {
        public let outbox: AgentOutbox
        public let takenBack: TakenBack?
        public let commandOutputs: [CommandOutput]
    }

    private let bridge: HostBridge
    private let native: FfiAgentConversation
    private let lock = NSLock()
    private var held: [SessionTranscript.Entry] = []
    private var heldVersion: Int64?

    public init(remote: AgentRemote, home: AgentHome, target: Target) {
        bridge = HostBridge(remote.host)
        let ffiTarget: FfiConversationTarget = switch target {
        case .session(let id): .session(id: id)
        case .terminal(let agentId): .terminal(agentId: agentId)
        }
        native = FfiAgentConversation(
            memory: AgentHostMemory.of(remote.host).native, host: bridge, home: home.ffi, target: ffiTarget
        )
    }

    /// The log as last read; nil until one was.
    private var transcript: SessionTranscript?

    /// One look; one at a time.
    public func look() throws -> Look {
        lock.lock()
        defer { lock.unlock() }
        let found = try bridge.failure.calling { try native.look(have: heldVersion) }
        if found.logChanged {
            transcript = apply(found.change, version: found.version)
        }
        return Look(
            found: found.found,
            movedTo: found.movedTo.map(Self.target),
            following: found.following,
            hasSession: found.hasSession,
            live: found.live.map(Self.live),
            runs: Runs(found.runs),
            takeBack: found.takeBack,
            earlier: found.earlier.map { Earlier(found: $0.found, error: $0.error, entries: Int($0.entries)) },
            turnsFinished: Int(found.turnsFinished),
            logChanged: found.logChanged,
            transcript: transcript,
            session: found.session.map(AgentSession.init),
            outgoing: Self.outgoing(found.outbox, takenBack: found.takenBack, commandOutputs: found.commandOutputs),
            queued: found.queued,
            hasEarlier: found.hasEarlier
        )
    }

    /// The conversation's session as the app has it already (from its
    /// list): the first look reads its log at once, without looking it up.
    public func know(_ session: AgentSession) {
        native.know(session: session.ffi)
    }

    /// A message typed here, on its way. Its outbox id.
    @discardableResult
    public func add(_ text: String) -> Int {
        Int(native.add(text: text))
    }

    /// A message that waits for the agent to reach its prompt: a session's
    /// first message, or one that resumes a session whose tab was closed.
    @discardableResult
    public func addWaiting(_ text: String) -> Int {
        Int(native.addWaiting(text: text))
    }

    /// Message `id`, which waited, goes to the agent now.
    public func sending(_ id: Int) { native.sending(id: Int32(clamping: id)) }

    /// Message `id` waits again: the agent asked something first.
    public func hold(_ id: Int) { native.hold(id: Int32(clamping: id)) }

    /// The messages on their way now, the line taken back and what commands
    /// printed.
    public func outgoing() -> Outgoing {
        let now = native.outbox()
        return Self.outgoing(now.messages, takenBack: now.takenBack, commandOutputs: now.commandOutputs)
    }

    /// A message from here reached the agent.
    public func noteSent(_ text: String) { native.noteSent(text: text) }

    /// Message `id` reached the agent.
    public func sent(_ id: Int) { native.sent(id: Int32(clamping: id)) }

    /// Message `id` did not reach the agent; it goes back in the box.
    public func unsent(_ id: Int) { native.unsent(id: Int32(clamping: id)) }

    /// Stop went from here, the box empty.
    public func stopped() { native.stopped() }

    /// What the agent took back after a Stop went back in the box.
    public func tookBack(_ text: String) { native.tookBack(text: text) }

    /// A side question (`/btw`) went from here.
    public func sideAsked() { native.sideAsked() }

    /// The screen drives the agent's own pickers, or no longer.
    public func setSwitching(_ on: Bool) { native.setSwitching(on: on) }

    /// A model was picked in Claude Code's `/model` from here: the effort its
    /// picker said the model runs at.
    public func picked(effort: String?) { native.picked(effort: effort) }

    /// Claude Code's Ultracode was turned on or off from here.
    public func picked(ultracode on: Bool) { native.pickedUltracode(on: on) }

    /// What the session runs, read off the agent's screen, where the desk may
    /// have switched it since the last look. Blocks.
    public func readScreen(of agent: HerdrAgent) throws -> Runs {
        Runs(try bridge.failure.calling { try native.readScreen(agent: agent.ffi) })
    }

    /// What a Claude Code that has to start again for Bypass permissions
    /// starts with on this conversation.
    public func bypassOptions() -> AgentStartOptions { AgentStartOptions(native.bypassOptions()) }

    /// The next look reads the stretch before what was read, or (with
    /// `matching`) back to the one that holds those words.
    public func wantEarlier(matching: String? = nil) { native.wantEarlier(matching: matching) }

    /// A message that begins a new conversation in the same process: blocks
    /// while the new one is looked for, and gives it once found (looks show
    /// it then); nil when none was, or none is to be followed.
    public func followIfNew(_ agent: HerdrAgent, text: String, sentAt: Date) -> String? {
        native.followIfNew(agent: agent.ffi, text: text, sentAtMs: Int64((sentAt.timeIntervalSince1970 * 1000).rounded()))
    }

    /// The sessions `/resume` offers here: the folder's others, newest first,
    /// those that hold `words`, at most `limit`.
    public func resumable(_ words: String, limit: Int) throws -> Resumable {
        let found = try bridge.failure.calling { try native.resumable(words: words, limit: Int32(clamping: limit)) }
        return Resumable(
            sessions: found.sessions.map(AgentSession.init), running: found.running.mapValues { HerdrAgent($0) }, more: found.more
        )
    }

    /// Goes back to session `id`: in `agent`'s own terminal where it can
    /// (looks show it then), else the app opens that session by itself.
    public func resume(_ agent: HerdrAgent?, id: String) throws -> Resumed {
        switch try bridge.failure.calling({ try native.resume(agent: agent?.ffi, id: id) }) {
        case .here: .here
        case .apart(let running): .apart(running.map { HerdrAgent($0) })
        }
    }

    /// Codex began a new thread in the same process: looks follow the
    /// terminal until its log is written.
    public func followFreshThread(_ agent: HerdrAgent, sentAt: Date) {
        native.followFreshThread(agent: agent.ffi, sentAtMs: Int64((sentAt.timeIntervalSince1970 * 1000).rounded()))
    }

    /// Reads what one of Codex's own slash commands printed, off its screen,
    /// once it settles. False when nothing came.
    public func readCommandOutput(_ agent: HerdrAgent, command: String, before: [String]?, outboxId: Int?, at: Int) -> Bool {
        native.readCommandOutput(
            agent: agent.ffi, command: command, before: before,
            outboxId: outboxId.map { Int32(clamping: $0) }, at: Int32(clamping: at)
        )
    }

    /// The conversation a change makes of what is held, held from now on.
    private func apply(_ change: FfiTranscriptChange?, version: Int64) -> SessionTranscript? {
        heldVersion = version
        guard let change else {
            held = []
            return nil
        }
        let tail = change.transcript.entries.map(SessionTranscript.Entry.init)
        let entries = change.keep == 0 ? tail : Array(held.prefix(Int(change.keep))) + tail
        held = entries
        return SessionTranscript(change.transcript, entries: entries)
    }

    private static func outgoing(
        _ messages: [FfiOutboxMessage], takenBack: FfiTakenBack?, commandOutputs: [MuxviewFFI.AgentCommandOutput]
    ) -> Outgoing {
        Outgoing(
            outbox: AgentOutbox(messages: messages.map { message in
                let state: AgentOutbox.State = switch message.state {
                case .waiting: .waiting
                case .sending: .sending
                case .sent: .sent
                case .queued: .queued
                }
                return AgentOutbox.Message(id: Int(message.id), text: message.text, state: state)
            }),
            takenBack: takenBack.map { TakenBack(index: Int($0.index), text: $0.text) },
            commandOutputs: commandOutputs.map { CommandOutput(after: Int($0.after), command: $0.command, text: $0.text) }
        )
    }

    private static func target(_ target: FfiConversationTarget) -> Target {
        switch target {
        case .session(let id): .session(id)
        case .terminal(let agentId): .terminal(agentId)
        }
    }

    private static func live(_ live: FfiConversationLive) -> Live {
        switch live {
        case .off: return .off
        case .unreachable: return .unreachable
        case .notInstalled: return .notInstalled
        case .notRunning: return .notRunning
        case .running: return .running
        case .agent(let found):
            let dialog: Dialog? = switch found.dialog {
            case nil: nil
            case .side(let panel): .side(ClaudeScreens.SideQuestion(panel))
            case .asked(let text, let keys, let layout):
                .asked(text: text, keys: keys.map { (label: $0.label, key: $0.key) }, layout: layout.map(AgentDialogLayout.init))
            }
            let background: Background? = switch found.background {
            case nil: nil
            case .claude(let agents, let moreAgents, let workflows, let shells, let titles):
                .claude(
                    agents: agents.map { BackgroundAgent(name: $0.name, activity: $0.activity, stats: $0.stats) },
                    moreAgents: Int(moreAgents), workflows: workflows.map(BackgroundWorkflow.init),
                    shells: Int(shells), titles: titles
                )
            case .codex(let shells, let commands): .codex(shells: Int(shells), commands: commands)
            }
            return .agent(Agent(
                agent: HerdrAgent(found.agent),
                status: HerdrAgentStatus(found.status),
                screen: found.screen,
                offerHook: found.offerHook,
                dialog: dialog,
                working: found.working.map(ClaudeScreens.Activity.init),
                background: background,
            ))
        }
    }
}
