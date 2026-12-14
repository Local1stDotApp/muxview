import Foundation

/// Messages typed in XFiles that the agent's log does not show yet.
///
/// The conversation is read from the agent's log, and the agent writes a
/// message there only once it takes it: at once when it is at its prompt,
/// after its current step when it is busy. A message sent here shows at once
/// instead, marked as on its way, and leaves the outbox when the log has it.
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

    /// A sent message the agent sat idle over this many reads in a row went
    /// somewhere the log does not show (a command such as /clear), and leaves.
    public static let missLimit = 3

    public private(set) var messages: [Message] = []
    private var nextId = 1

    public init() {}

    public var isEmpty: Bool { messages.isEmpty }

    /// Adds a message after everything the log has so far.
    @discardableResult
    public mutating func add(_ text: String, state: State, after transcript: SessionTranscript?) -> Int {
        let id = nextId
        nextId += 1
        let users = transcript?.entries.filter { $0.kind == .user }.count ?? 0
        messages.append(Message(id: id, text: text, state: state, after: users, takenBack: transcript?.takenBackMessages ?? 0))
        return id
    }

    public func state(of id: Int) -> State? {
        messages.first { $0.id == id }?.state
    }

    public mutating func setState(_ state: State, of id: Int) {
        guard let index = messages.firstIndex(where: { $0.id == id }) else { return }
        messages[index].state = state
        messages[index].misses = 0
    }

    @discardableResult
    public mutating func remove(_ id: Int) -> Message? {
        guard let index = messages.firstIndex(where: { $0.id == id }) else { return nil }
        return messages.remove(at: index)
    }

    /// `count` messages of the person's were read in before the ones the log
    /// had: what was sent from here still waits after the same messages.
    public mutating func shift(userMessages count: Int) {
        guard count > 0 else { return }
        for index in messages.indices { messages[index].after += count }
    }

    /// Takes out what the log now shows as the person's own message and
    /// marks what the agent holds in its queue. `agentIdle` says the agent was
    /// at its prompt (or gone) on this read, with the log read to its end.
    /// Gives back the messages found in the log on this read, by id.
    @discardableResult
    public mutating func reconcile(with transcript: SessionTranscript?, agentIdle: Bool) -> Set<Int> {
        guard !messages.isEmpty else { return [] }
        let takenBack = transcript?.takenBackMessages ?? 0
        func earliest(_ message: Message) -> Int {
            max(0, message.after - max(0, takenBack - message.takenBack))
        }
        let first = messages.map(earliest).min() ?? 0
        var users: [(ordinal: Int, text: String)] = []
        var ordinal = 0
        for entry in transcript?.entries ?? [] where entry.kind == .user {
            if ordinal >= first { users.append((ordinal, Self.normalized(entry.text))) }
            ordinal += 1
        }
        var claimed: Set<Int> = []
        var landed: Set<Int> = []
        var queue = (transcript?.queued ?? []).map(Self.normalized)
        var kept: [Message] = []
        for var message in messages {
            guard message.state != .waiting else {
                kept.append(message)
                continue
            }
            let text = Self.normalized(message.text)
            if let found = users.first(where: {
                $0.ordinal >= earliest(message) && !claimed.contains($0.ordinal) && Self.matches(logged: $0.text, typed: text)
            }) {
                // In the conversation now; the log's own line takes its place.
                claimed.insert(found.ordinal)
                landed.insert(message.id)
                continue
            }
            if message.state != .sending, let index = queue.firstIndex(where: { Self.matches(logged: $0, typed: text) }) {
                queue.remove(at: index)
                message.state = .queued
                message.misses = 0
                kept.append(message)
                continue
            }
            if message.state == .queued {
                // Read off the queue; its line in the conversation may be a read away.
                message.state = .sent
            }
            if message.state == .sent {
                message.misses = agentIdle ? message.misses + 1 : 0
                if message.misses >= Self.missLimit { continue }
            }
            kept.append(message)
        }
        messages = kept
        return landed
    }

    /// Runs of spaces and line breaks as one space: the agent may keep what
    /// was typed with different spacing. Claude Code 2.1.3xx also logs a
    /// message Herdr types in, and its queue, inside
    /// `<pasted_content id="…">` tags; they are not part of what was typed.
    static func normalized(_ text: String) -> String {
        var text = text
        if text.contains("pasted_content") {
            text = text.replacingOccurrences(of: #"</?pasted_content(\s[^>]*)?>"#, with: " ", options: .regularExpression)
        }
        return text.split(whereSeparator: { $0.isWhitespace || $0.isNewline }).joined(separator: " ")
    }

    /// The log keeps the start of a long message, cut with an ellipsis.
    static func matches(logged: String, typed: String) -> Bool {
        if logged == typed { return true }
        guard logged.hasSuffix("…") else { return false }
        let start = logged.dropLast().trimmingCharacters(in: .whitespaces)
        return !start.isEmpty && typed.hasPrefix(start)
    }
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
