import Foundation
import MuxviewFFI

/// A message that goes back to an earlier session: every CLI's `/resume`, and
/// Claude Code's `/continue`. The CLI would open a list of its own in its
/// terminal, so the app shows the folder's sessions itself
/// (`AgentConversation.resumable`).
public struct AgentResume: Equatable, Sendable {
    /// The session it names by its whole id, in lowercase.
    public let session: String?
    /// Else the words after the command, to look for among the sessions.
    public let words: String

    /// What `text` asks for; nil for any other message.
    public static func asked(_ text: String, kind: AgentKind) -> AgentResume? {
        agentResumeAsked(text: text, kind: kind.ffi).map { AgentResume(session: $0.session, words: $0.words) }
    }
}
