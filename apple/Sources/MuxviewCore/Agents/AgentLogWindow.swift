import Foundation

/// What can go wrong reading a session's log. The reading itself is
/// Muxview's Rust core's (`AgentLogReader`), and a session screen follows
/// its log through the core's `AgentConversation`.
public enum AgentLogReader {
    public enum ReadError: Error, Equatable {
        case badReply
    }
}
