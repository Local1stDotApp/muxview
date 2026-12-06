import Foundation

/// One server the agents run on, as a client reaches it. `AgentRemote` runs
/// every command and writes every file through this; how the client gets
/// there (an SSH session, a shell on the same machine) is the client's own.
/// Every call blocks; call it off the main actor.
public protocol AgentHost: AnyObject, Sendable {
    /// A stable key for what a client keeps about this server between calls.
    var id: String { get }

    /// The server's name as the person knows it, for titles.
    var name: String { get }

    /// Whether Herdr keeps sessions running here; the live side of Herdr's
    /// TUI and herdr-core exists only then.
    var usesHerdr: Bool { get }

    /// Whether the agents in Rex's terminals are reached here, where Rex is
    /// installed. Yes unless a client says otherwise.
    var usesRex: Bool { get }

    /// Runs one POSIX `sh` command and returns what it printed on stdout. A
    /// connection that died while the client was away is replaced once;
    /// cancellation is thrown as it is.
    func exec(_ command: String, timeout: TimeInterval) throws -> Data

    /// Runs `body` with the server's files. A connection that died while the
    /// client was away is replaced once, and `body` runs again on the new
    /// one; cancellation is thrown as it is.
    func withFiles<T>(_ body: (any AgentHostFiles) throws -> T) throws -> T
}

extension AgentHost {
    public var usesRex: Bool { true }
}

/// The few file operations an attachment upload needs.
public protocol AgentHostFiles {
    /// Whether a folder exists at `path`.
    func directoryExists(_ path: String) -> Bool

    /// The login's home folder.
    func homeDirectory() throws -> String

    /// Writes `data` to the file at `path`, made with `mode` permissions.
    func writeFile(path: String, data: Data, mode: Int) throws

    func remove(path: String) throws
}
