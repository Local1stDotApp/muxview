import Foundation
import MuxviewFFI

/// What the core remembers about one server between screens: the sessions
/// opened from the app, the agents it started, the tabs it closed for sitting
/// idle. One per server (`of(_:)`), shared by every conversation on it.
public final class AgentHostMemory: @unchecked Sendable {
    let native: FfiAgentHostMemory

    private init(_ native: FfiAgentHostMemory) {
        self.native = native
    }

    private static let lock = NSLock()
    nonisolated(unsafe) private static var servers: [String: AgentHostMemory] = [:]

    /// The memory of `host`'s server, the same for every screen on it.
    public static func of(_ host: any AgentHost) -> AgentHostMemory {
        lock.lock()
        defer { lock.unlock() }
        if let known = servers[host.id] { return known }
        let made = AgentHostMemory(FfiAgentHostMemory(host: HostBridge(host)))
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

    public func forgetOpened(_ kind: AgentKind, sessionId: String) {
        native.forgetOpened(kind: kind.ffi, sessionId: sessionId)
    }

    /// These sessions' tabs closed after sitting idle: a message resumes each
    /// in a new tab.
    public func noteClosedIdle(_ kind: AgentKind, sessions: [String]) {
        native.noteClosedIdle(kind: kind.ffi, sessions: sessions)
    }

    public func forgetClosedIdle(_ kind: AgentKind, session: String) {
        native.forgetClosedIdle(kind: kind.ffi, session: session)
    }

    public func closedIdle(_ kind: AgentKind, session: String) -> Bool {
        native.closedIdle(kind: kind.ffi, session: session)
    }
}

/// One conversation followed live, as a session screen shows it: its log read
/// from the end as the agent writes it, what Herdr shows of the agent, and the
/// messages typed here that the log does not show yet. The following itself
/// is Muxview's Rust core (`AgentConversation`). The screen holds the loop: it
/// calls `look()` every `Look.pause` while it shows, stops while it does not,
/// and lets the conversation go when it goes. Every call blocks; run it off
/// the main actor.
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
        case unreachable(String)
        case notInstalled
        /// `resumes`: a message resumes the session in a new tab.
        case notRunning(resumes: Bool)
        /// Herdr runs, but no agent there runs this conversation.
        case running(resumes: Bool)
        case agent(Agent)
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
        public let working: Working?
        public let background: Background?
        public let codexFooter: CodexScreens.Footer?
        public let liveLook: AgentLiveLook?
    }

    public enum Dialog: Sendable {
        /// Claude Code's side-question panel, in its box's place.
        case side(ClaudeScreens.SideQuestion)
        /// A dialog, the keys that answer it, and Claude Code's sorted for a
        /// native card.
        case asked(text: String, keys: [(label: String, key: String)], layout: AgentDialogLayout?)
    }

    /// The line over the box while the agent works; `endsInCall`: the log
    /// ends in a call still running.
    public struct Working: Sendable {
        public let activity: ClaudeScreens.Activity
        public let endsInCall: Bool
    }

    public enum Background: Sendable {
        case claude(agents: [ClaudeScreens.Background.Agent], shells: Int, titles: [String])
        case codex(shells: Int, commands: [String]?)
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
        /// Earlier text came in: the rows before the ones shown changed too.
        public let fromStart: Bool
        /// What Herdr shows of the agent; nil while it holds as last given.
        public let live: Live?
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
        /// How long to wait before the next look.
        public let pause: TimeInterval
    }

    /// The messages on their way, the line taken back and what commands
    /// printed: what a send changes, between looks.
    public struct Outgoing: Sendable {
        public let outbox: AgentOutbox
        /// Each message's name here, by outbox id.
        public let tags: [Int: String]
        /// Counts the changes to the messages on their way.
        public let revision: Int
        public let takenBack: TakenBack?
        public let commandOutputs: [CommandOutput]
    }

    public let remote: AgentRemote
    public let home: AgentHome
    private let bridge: HostBridge
    private let native: FfiAgentConversation
    private let lock = NSLock()
    private var held: [SessionTranscript.Entry] = []
    private var heldVersion: Int64?

    public init(remote: AgentRemote, home: AgentHome, target: Target) {
        self.remote = remote
        self.home = home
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
    public private(set) var transcript: SessionTranscript?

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
            fromStart: found.fromStart,
            live: found.live.map(Self.live),
            takeBack: found.takeBack,
            earlier: found.earlier.map { Earlier(found: $0.found, error: $0.error, entries: Int($0.entries)) },
            turnsFinished: Int(found.turnsFinished),
            logChanged: found.logChanged,
            transcript: transcript,
            session: found.session.map(AgentSession.init),
            outgoing: Self.outgoing(
                found.outbox, revision: found.outboxRevision, takenBack: found.takenBack,
                commandOutputs: found.commandOutputs
            ),
            queued: found.queued,
            hasEarlier: found.hasEarlier,
            pause: TimeInterval(found.pauseMs) / 1000
        )
    }

    /// The session shown; nil while a terminal's log is looked for.
    public var sessionId: String? { native.sessionId() }

    /// The conversation's session as the app has it already (from its
    /// list): the first look reads its log at once, without looking it up.
    public func know(_ session: AgentSession) {
        native.know(session: session.ffi)
    }

    /// A message typed here, on its way; `tag` names it here. Its outbox id.
    @discardableResult
    public func add(_ text: String, tag: String? = nil) -> Int {
        Int(native.add(text: text, tag: tag).id)
    }

    /// A message that waits for the agent to reach its prompt: a session's
    /// first message, or one that resumes a session whose tab was closed.
    @discardableResult
    public func addWaiting(_ text: String, tag: String? = nil) -> Int {
        Int(native.addWaiting(text: text, tag: tag).id)
    }

    /// Message `id`, which waited, goes to the agent now.
    public func sending(_ id: Int) { native.sending(id: Int32(clamping: id)) }

    /// Message `id` waits again: the agent asked something first.
    public func hold(_ id: Int) { native.hold(id: Int32(clamping: id)) }

    /// The messages on their way now, the line taken back and what commands
    /// printed.
    public func outgoing() -> Outgoing {
        let now = native.outbox()
        return Self.outgoing(now.messages, revision: now.revision, takenBack: now.takenBack, commandOutputs: now.commandOutputs)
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

    /// The next look reads the stretch before what was read, or (with
    /// `matching`) back to the one that holds those words.
    public func wantEarlier(matching: String? = nil) { native.wantEarlier(matching: matching) }

    /// A message that begins a new conversation in the same process: blocks
    /// while the new one is looked for, and gives it once found (looks show
    /// it then); nil when none was, or none is to be followed.
    public func followIfNew(_ agent: HerdrAgent, text: String, sentAt: Date) -> String? {
        native.followIfNew(agent: agent.ffi, text: text, sentAtMs: Int64((sentAt.timeIntervalSince1970 * 1000).rounded()))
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
        _ messages: [FfiOutboxMessage], revision: Int32, takenBack: FfiTakenBack?, commandOutputs: [MuxviewFFI.AgentCommandOutput]
    ) -> Outgoing {
        Outgoing(
            outbox: AgentOutbox(core: messages.map { message in
                let state: AgentOutbox.State = switch message.message.state {
                case .waiting: .waiting
                case .sending: .sending
                case .sent: .sent
                case .queued: .queued
                }
                return AgentOutbox.CoreMessage(
                    id: Int(message.message.id), text: message.message.text, state: state,
                    after: Int(message.message.after), takenBack: Int(message.message.takenBack),
                    misses: Int(message.message.misses)
                )
            }),
            tags: Dictionary(messages.compactMap { message in message.tag.map { (Int(message.message.id), $0) } }) { _, last in last },
            revision: Int(revision),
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
        case .unreachable(let reason): return .unreachable(reason)
        case .notInstalled: return .notInstalled
        case .notRunning(let resumes): return .notRunning(resumes: resumes)
        case .running(let resumes): return .running(resumes: resumes)
        case .agent(let found):
            let dialog: Dialog? = switch found.dialog {
            case nil: nil
            case .side(let panel): .side(ClaudeScreens.SideQuestion(panel))
            case .asked(let text, let keys, let layout):
                .asked(text: text, keys: keys.map { (label: $0.label, key: $0.key) }, layout: layout.map(AgentDialogLayout.init))
            }
            let background: Background? = switch found.background {
            case nil: nil
            case .claude(let agents, let shells, let titles):
                .claude(
                    agents: agents.map { ClaudeScreens.Background.Agent(name: $0.name, activity: $0.activity, elapsed: $0.elapsed) },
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
                working: found.working.map { Working(activity: ClaudeScreens.Activity($0.activity), endsInCall: $0.endsInCall) },
                background: background,
                codexFooter: found.codexFooter.map(CodexScreens.Footer.init),
                liveLook: found.liveLook.map(AgentLiveLook.init)
            ))
        }
    }
}
