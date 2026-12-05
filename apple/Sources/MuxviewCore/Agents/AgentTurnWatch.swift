import Foundation

/// The turns the person starts from the phone on one session screen, and
/// which of them ended the way a turn should: the agent back at its prompt
/// with its answer under the message. A turn stopped from here or at the
/// desk, one that ended in an error, and a message the log never shows do
/// not count. A finished turn counts towards the rating prompt
/// (`ReviewPromptPolicy`) like a finished copy does.
///
/// Android's `AgentTurnWatch` ports this; keep the two in step.
public struct AgentTurnWatch: Equatable, Sendable {
    /// The message sent from here whose turn is under way, as typed.
    public private(set) var awaiting: String?
    /// Its place in the outbox, which says when the log has it.
    private var outboxId: Int?
    /// The turn is known to have begun: the log has the message, or the
    /// agent was seen at work (or at a question) since it went. Until then
    /// the log's last answer may belong to the turn before, which can have
    /// been sent with the same words ("go on").
    private var begun = false
    /// Looks in a row that found the agent resting with no answer to count.
    private var restingLooks = 0
    /// Turns sent from here that ended with the agent's answer.
    public private(set) var finished = 0

    /// A resting agent that shows no answer after this many looks (two
    /// seconds apart on the session screen) ended its turn another way, or
    /// took the message somewhere the log does not show (a command).
    public static let restingLimit = 5

    public init() {}

    /// A message reached the agent from here: typed, or the first message of
    /// a New Session or a Continue. `outboxId` is its place in the outbox;
    /// `inLog` says the log already had it when the send returned.
    public mutating func sent(_ text: String, outboxId: Int?, inLog: Bool = false) {
        awaiting = text
        self.outboxId = outboxId
        begun = inLog
        restingLooks = 0
    }

    /// Stop was tapped: the turn under way does not count.
    public mutating func cancel() {
        awaiting = nil
        outboxId = nil
        begun = false
        restingLooks = 0
    }

    /// One look at the agent and its log, after the outbox was reconciled
    /// with it (`landed`: the outbox messages it found in the log). True when
    /// the turn sent from here has just ended with the agent's answer.
    @discardableResult
    public mutating func look(status: HerdrAgentStatus?, transcript: SessionTranscript?, landed: Set<Int> = []) -> Bool {
        guard let text = awaiting else { return false }
        if let outboxId, landed.contains(outboxId) { begun = true }
        guard let status else {
            // The agent is gone: the session ended or never came up.
            cancel()
            return false
        }
        switch status {
        case .working, .blocked:
            // At work, or at a question: the turn goes on.
            begun = true
            restingLooks = 0
            return false
        case .unknown:
            return false
        case .idle, .done:
            break
        }
        if begun {
            switch Self.ending(of: transcript, sent: text) {
            case .answered:
                cancel()
                finished += 1
                return true
            case .stopped:
                cancel()
                return false
            case .open:
                break
            }
        }
        restingLooks += 1
        if restingLooks >= Self.restingLimit { cancel() }
        return false
    }

    public enum Ending: Equatable, Sendable {
        /// The agent answered the message, and nothing stopped it after.
        case answered
        /// Stopped (Esc at the desk, a refused permission) or ended in an error.
        case stopped
        /// No answer yet, or the message is not the log's latest.
        case open
    }

    /// How the turn of `sent`, the person's latest message in the log, ended.
    public static func ending(of transcript: SessionTranscript?, sent: String) -> Ending {
        guard let entries = transcript?.entries,
              let user = entries.lastIndex(where: { $0.kind == .user }),
              AgentOutbox.matches(logged: AgentOutbox.normalized(entries[user].text), typed: AgentOutbox.normalized(sent))
        else { return .open }
        for entry in entries[(user + 1)...].reversed() {
            switch entry.kind {
            case .assistant:
                return isError(entry) ? .stopped : .answered
            case .note:
                if isStop(entry) { return .stopped }
            case .tool, .toolResult:
                // Ended in a call: still at work, or stopped in the middle of it.
                return .open
            case .user:
                return .open
            case .turn:
                // Grok Build's "Turn cancelled by user in 3.2s.".
                if GrokTurnEnds.isStop(entry.text) { return .stopped }
            case .thinking, .compacted:
                continue
            }
        }
        return .open
    }

    /// Claude Code writes its errors as answers of its own ("API Error: …",
    /// model `<synthetic>`), and its "No response requested." the same way.
    private static func isError(_ entry: SessionTranscript.Entry) -> Bool {
        if let model = entry.reply?.model, model.hasPrefix("<") { return true }
        return entry.text.hasPrefix("API Error")
    }

    /// Claude Code's "Interrupted · What should Claude do instead?",
    /// Codex's red "■" lines (an interrupted turn, an error at its end) and
    /// Grok Build's failed turns, set off with a bar.
    private static func isStop(_ entry: SessionTranscript.Entry) -> Bool {
        entry.mark == "■" || entry.mark == "┃" || entry.text.hasPrefix("Interrupted")
    }
}
