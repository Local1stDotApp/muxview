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
        public let state: State

        public init(id: Int, text: String, state: State) {
            self.id = id
            self.text = text
            self.state = state
        }
    }

    public let messages: [Message]

    public init(messages: [Message] = []) {
        self.messages = messages
    }

    public var isEmpty: Bool { messages.isEmpty }
}
