import Foundation
import MuxviewFFI

/// A session's conversation, read from its end: the newest stretch first,
/// what the agent appends as it comes, and earlier stretches when the
/// person scrolls up. Calls block; they take turns. The reading is
/// Muxview's Rust core (`AgentLogReader`); a reading crosses as a change to
/// the entries this already holds, so a long session's text crosses once.
public final class AgentLogReader: @unchecked Sendable {
    /// Runs a script on the server and returns what it printed, unpacked.
    public typealias Runner = ([String]) throws -> Data

    public enum Outcome: Equatable, Sendable {
        /// The log is not there (yet).
        case missing
        case unchanged
        /// Something new was read; nil while the log holds no conversation.
        /// `version` grows with every reading, so one that arrives late can be told apart.
        case read(SessionTranscript?, version: Int)
    }

    public enum ReadError: Error, Equatable {
        case badReply
    }

    /// A reading that reaches further back than the one before it.
    public struct Earlier: Equatable, Sendable {
        public let transcript: SessionTranscript?
        public let version: Int
        /// Entries, and messages of the person's, in front of the ones read before.
        public let entries: Int
        public let userMessages: Int
    }

    private static let constants = logReaderConstants()

    /// The first look: enough for the last few turns of a busy session.
    public static var firstBytes: Int64 { constants.firstBytes }

    /// Each earlier stretch; one that holds no line break (an image pasted
    /// as one long line) is asked for again, twice as long.
    public static var pageBytes: Int64 { constants.pageBytes }

    /// How many earlier stretches the first look reads at most while what it
    /// read shows nothing: a log's end can be all bookkeeping, and "nothing
    /// recorded yet" is wrong for a session that has a conversation.
    static var lookBackPages: Int { Int(constants.lookBackPages) }

    private let lock = NSLock()
    private let native: FfiLogReader

    /// The entries of the last reading, and its version: what the core sends changes to.
    private var held: [SessionTranscript.Entry] = []
    private var heldVersion: Int64?

    public init(firstBytes: Int64 = AgentLogReader.firstBytes, pageBytes: Int64 = AgentLogReader.pageBytes) {
        native = FfiLogReader(firstBytes: max(1, firstBytes), pageBytes: max(1, pageBytes))
    }

    /// Whether the log goes back further than what was read.
    public var hasEarlier: Bool { native.hasEarlier() }

    /// The bytes of the read part, as the server sent them after filtering.
    public var loadedBytes: Int { Int(native.loadedBytes()) }

    /// Reads what the agent appended since the last call, through the
    /// session's files (oldest first, see `AgentSession.parts`). The first
    /// call reads the newest file's end.
    public func readMore(parts newParts: [String], run: @escaping Runner) throws -> Outcome {
        lock.lock()
        defer { lock.unlock() }
        let host = Host(run)
        switch try host.failure.calling({ try native.readMore(parts: newParts, runner: host, have: heldVersion) }) {
        case .missing: return .missing
        case .unchanged: return .unchanged
        case .read(let change, let version): return .read(apply(change, version: version), version: Int(version))
        }
    }

    /// Reads the stretch before what was read. Nil when the log begins there.
    public func readEarlier(run: @escaping Runner) throws -> Earlier? {
        lock.lock()
        defer { lock.unlock() }
        let host = Host(run)
        return try host.failure.calling({ try native.readEarlier(runner: host, have: heldVersion) }).map(earlier)
    }

    /// For Find: reads back to the newest line before what was read that
    /// holds `query`, in one stretch, with a few lines before it. Nil when no
    /// earlier line holds it; nothing is read then. In a session kept in
    /// several files, the file before is read a stretch at a time until the
    /// search reaches it.
    public func readEarlier(run: @escaping Runner, matching query: String) throws -> Earlier? {
        lock.lock()
        defer { lock.unlock() }
        let host = Host(run)
        return try host.failure.calling({ try native.readEarlierMatching(runner: host, matching: query, have: heldVersion) })
            .map(earlier)
    }

    private func earlier(_ earlier: FfiLogEarlier) -> Earlier {
        Earlier(
            transcript: apply(earlier.change, version: earlier.version),
            version: Int(earlier.version),
            entries: Int(earlier.entries),
            userMessages: Int(earlier.userMessages)
        )
    }

    /// The conversation a change makes of what is held, held from now on.
    private func apply(_ change: FfiTranscriptChange?, version: Int64) -> SessionTranscript? {
        guard let change else {
            held = []
            heldVersion = nil
            return nil
        }
        let tail = change.transcript.entries.map(SessionTranscript.Entry.init)
        let entries = change.keep == 0 ? tail : Array(held.prefix(Int(change.keep))) + tail
        held = entries
        heldVersion = version
        return SessionTranscript(change.transcript, entries: entries)
    }

    /// The app's runner as the core calls it.
    private final class Host: FfiLogRunner, @unchecked Sendable {
        let failure = HostFailure()
        private let run: Runner

        init(_ run: @escaping Runner) {
            self.run = run
        }

        func run(lines: [String]) throws -> Data {
            try failure.hosting { try run(lines) }
        }
    }
}

