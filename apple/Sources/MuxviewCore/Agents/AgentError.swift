import Foundation

/// A failure the agent code words itself, in plain English: a server that did
/// not answer, a file that is not what it should be.
public struct AgentError: Error, Equatable, Sendable, LocalizedError {
    public let message: String

    public init(_ message: String) {
        self.message = message
    }

    public var errorDescription: String? { message }
}
