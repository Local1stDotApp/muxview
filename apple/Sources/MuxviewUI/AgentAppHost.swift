#if canImport(UIKit)
import Foundation
import MuxviewCore
import UIKit

/// The app around one agent's screens on one host: what it keeps for them,
/// how they reach the agent's files, and what it adds beside them (a file
/// browser, a viewer, a terminal, a guide to keeping sessions running). Each
/// extra is optional; a screen offers only what the app has. Mirrors
/// `AgentAppHost` in Muxview's agent-ui on Android.
@MainActor
public protocol AgentAppHost: AnyObject {
    /// The app's name, as the screens' copy names it ("… when you come back to XFiles").
    var appName: String { get }

    /// The agent's server. Asked for each time it is needed, since the app's
    /// settings for it may change while the screens are open (Herdr turned
    /// on, say); nil once the app no longer has it.
    var remote: AgentRemote? { get }

    /// What is kept for this agent on this host between visits.
    var memory: any AgentMemory { get }

    /// The agent's files, for Setup's forms.
    var files: any AgentFiles { get }

    /// Leaves the agent's screens: Close on the first one.
    func close()

    /// Leaves the agent's screens and shows `path` on this host in the app's
    /// own file browser. Nil when the app has none; the screens then offer no
    /// Show Files, Show the Folder or log file entries.
    var showFiles: ((_ path: String) -> Void)? { get }

    /// Opens one of the agent's files (CLAUDE.md, settings.json) in the app's
    /// own viewer, over `presenter`, and returns once it is up. Nil: Muxview's
    /// own text page opens it.
    var openFile: ((_ path: String, _ presenter: UIViewController) async -> Void)? { get }

    /// Opens the app's terminal on this host, attached to Herdr's `session`
    /// when one is given; `presenter` is the screen that asked. Nil: no terminal.
    var openTerminal: ((_ session: String?, _ presenter: UIViewController) -> Void)? { get }

    /// Where conversations open while the app shows its open pages itself, as
    /// tabs; asked for each time. Nil: in the row of the agent screens' own
    /// navigation controller.
    var openPages: (any OpenPages)? { get }

    /// How the app keeps sessions running on this host, for Setup's "Keep
    /// sessions running" row and the card that says Herdr is missing. Nil
    /// hides the row, and the card has no button.
    var keepSessions: AgentHostSetting? { get }

    /// A turn sent from these screens finished with an answer.
    func turnFinished()

    /// The person went back from a session after a turn finished there, with
    /// no question waiting: a calm moment, as for a store's rating card.
    /// `screens` is the agent screens' navigation controller, or nil where
    /// the session shows in the app's own tabs; `stillCalm` turns false once
    /// a session shows in it again.
    func sessionLeft(from screens: UIViewController?, stillCalm: @escaping @MainActor () -> Bool)
}

public extension AgentAppHost {
    var showFiles: ((_ path: String) -> Void)? { nil }
    var openFile: ((_ path: String, _ presenter: UIViewController) async -> Void)? { nil }
    var openTerminal: ((_ session: String?, _ presenter: UIViewController) -> Void)? { nil }
    var openPages: (any OpenPages)? { nil }
    var keepSessions: AgentHostSetting? { nil }
    func turnFinished() {}
    func sessionLeft(from screens: UIViewController?, stillCalm: @escaping @MainActor () -> Bool) {}
}

/// One of the app's own settings for the host, shown as a row: its current
/// `value`, and what a tap opens over `presenter`. The app calls `changed`
/// once the person picked something else and the screens should look again;
/// a choice that ends the screens (no Herdr any more) closes them instead.
@MainActor
public struct AgentHostSetting {
    public let value: String
    public let open: (_ presenter: UIViewController, _ changed: @escaping @MainActor () -> Void) -> Void

    public init(
        value: String,
        open: @escaping (_ presenter: UIViewController, _ changed: @escaping @MainActor () -> Void) -> Void
    ) {
        self.value = value
        self.open = open
    }
}

/// What the screens keep for one agent on one host between visits. The app
/// decides where it lives; `InMemoryAgentMemory` keeps it for the run.
@MainActor
public protocol AgentMemory: AnyObject {
    /// How New Session and Continue start the agent, until the person picks again.
    var startOptions: AgentStartOptions { get set }

    /// The models Codex or Grok Build listed when last asked; nil before that.
    var models: CodexModelCatalog? { get set }

    /// The unsent message of one session.
    func draft(session: String) -> String

    func setDraft(_ text: String, session: String)

    /// The app closed the session's Herdr tab after it sat idle; a message
    /// typed into it resumes it.
    func closedIdle(session: String) -> Bool

    func noteClosedIdle(_ sessions: [String])

    func forgetClosedIdle(session: String)
}

/// Memory kept only while the app runs.
@MainActor
public final class InMemoryAgentMemory: AgentMemory {
    public var startOptions = AgentStartOptions()
    public var models: CodexModelCatalog?
    private var drafts: [String: String] = [:]
    private var idle: Set<String> = []

    public init() {}

    public func draft(session: String) -> String { drafts[session.lowercased()] ?? "" }

    public func setDraft(_ text: String, session: String) {
        drafts[session.lowercased()] = text.isEmpty ? nil : text
    }

    public func closedIdle(session: String) -> Bool { idle.contains(session.lowercased()) }

    public func noteClosedIdle(_ sessions: [String]) { idle.formUnion(sessions.map { $0.lowercased() }) }

    public func forgetClosedIdle(session: String) { idle.remove(session.lowercased()) }
}

/// The agent's files, as Setup's forms read and change them. The app decides
/// how: XFiles goes through the location's own file system, with its Recycle
/// Bin; an app with only SSH can use SFTP. Paths are absolute on the host.
/// Mirrors `AgentFiles` in Muxview's agent-ui on Android.
@MainActor
public protocol AgentFiles: AnyObject {
    /// Whether anything exists at `path`.
    func exists(_ path: String) async throws -> Bool

    /// When the file at `path` last changed; nil when it is not there.
    func modifiedAt(_ path: String) async throws -> Date?

    /// The file's bytes; nil when it does not exist. Fails when it is larger than `limit`.
    func read(_ path: String, limit: Int) async throws -> Data?

    /// Writes `data` to `folder/name`. When `makeFolder`, `folder` is made
    /// first, level by level from the agent's folder down.
    func write(_ data: Data, folder: String, name: String, makeFolder: Bool) async throws

    /// Renames the file or folder at `path`; returns the new path.
    func rename(_ path: String, to name: String) async throws -> String

    /// Whether a delete goes to a Recycle Bin, so it can be undone.
    var deletesToBin: Bool { get }

    /// The Recycle Bin a delete of `path` would make first, which the person
    /// is asked about before anything is made. Nil when nothing new would be made.
    func newBin(for path: String) async throws -> AgentNewBin?

    /// The person said yes to `bin`.
    func agree(to bin: AgentNewBin)

    /// Moves `path` to the Recycle Bin, or deletes it when there is none or `permanently`.
    func trash(_ path: String, permanently: Bool) async throws
}

public extension AgentFiles {
    var deletesToBin: Bool { false }
    func newBin(for path: String) async throws -> AgentNewBin? { nil }
    func agree(to bin: AgentNewBin) {}

    /// The file's bytes, up to the 4 MB a settings or instructions file never reaches.
    func read(_ path: String) async throws -> Data? { try await read(path, limit: 4 * 1024 * 1024) }
}

/// A Recycle Bin a delete would make, worded by the app that keeps it.
public struct AgentNewBin: Sendable {
    public let id: String
    public let title: String
    public let message: String

    public init(id: String, title: String, message: String) {
        self.id = id
        self.title = title
        self.message = message
    }
}

/// A file the screens asked for that is not where they looked.
struct AgentFileMissing: LocalizedError {
    let path: String
    var errorDescription: String? { MuxviewL10n.format("agent_not_found", path) }
}
#endif
