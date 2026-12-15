import Foundation

/// Messages typed in the app that the agent's log does not show yet, as
/// Muxview's core holds them for a conversation (`AgentConversation`).
///
/// The conversation is read from the agent's log, and the agent writes a
/// message there only once it takes it: at once when it is at its prompt,
/// after its current step when it is busy. A message sent here shows at once
/// instead, marked as on its way, and the core lets it go when the log has it.
public struct AgentOutbox: Equatable, Sendable {
    public enum State: Equatable, Sendable {
        /// Held until the agent is at its prompt (a session just started).
        case waiting
        /// Being handed to the agent.
        case sending
        /// Handed over; the agent has not written it down yet.
        case sent
        /// The agent is busy and holds it for its next step.
        case queued
    }

    public struct Message: Equatable, Sendable, Identifiable {
        public let id: Int
        public let text: String
        public fileprivate(set) var state: State
        /// The person's messages the log had when this one was typed; only a
        /// later one can be this one.
        fileprivate var after: Int
        /// The messages Claude Code had taken back by then. Each one it takes
        /// back later moves this one's place up by one: a message sent after
        /// Stop takes the place of the stopped one.
        fileprivate let takenBack: Int
        /// Reads in a row that found the agent idle and this message nowhere.
        fileprivate var misses = 0
    }

    public private(set) var messages: [Message] = []
    private var nextId = 1

    public init() {}

    public var isEmpty: Bool { messages.isEmpty }
}

extension AgentOutbox {
    /// One message as Muxview's core holds it for a conversation.
    struct CoreMessage {
        let id: Int
        let text: String
        let state: State
        let after: Int
        let takenBack: Int
        let misses: Int
    }

    /// The messages on their way as Muxview's core holds them for a
    /// conversation (`AgentConversation`).
    init(core messages: [CoreMessage]) {
        self.messages = messages.map {
            Message(id: $0.id, text: $0.text, state: $0.state, after: $0.after, takenBack: $0.takenBack, misses: $0.misses)
        }
        nextId = (messages.map(\.id).max() ?? 0) + 1
    }
}
