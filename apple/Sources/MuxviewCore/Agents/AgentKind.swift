import Foundation
import MuxviewFFI

/// A coding agent whose home folder XFiles opens as an app instead of a tree
/// of files. What each one is called and where it keeps its files comes from
/// the Rust core, read once.
public enum AgentKind: String, CaseIterable, Sendable, Codable {
    case claude
    case codex
    /// xAI's Grok Build CLI (`grok`).
    case grok
    /// Google's Antigravity CLI (`agy`).
    case agy

    private static let infos: [AgentKind: AgentKindInfo] = {
        var infos: [AgentKind: AgentKindInfo] = [:]
        for info in agentKinds() {
            if let kind = AgentKind(rawValue: info.rawValue) { infos[kind] = info }
        }
        return infos
    }()

    // The core lists every kind this enum has (MuxviewCoreTests checks it).
    private var info: AgentKindInfo { Self.infos[self]! }

    /// The agent's own folder, relative to the login's home directory. The
    /// Antigravity CLI keeps its own inside `~/.gemini`, which it shares
    /// with Google's other tools.
    public var folderName: String { info.folderName }

    /// The folder's own name, the last part of `folderName`.
    public var folderLeafName: String { (folderName as NSString).lastPathComponent }

    /// Product name; not translated.
    public var displayName: String { info.displayName }

    /// Who speaks in a conversation; not translated.
    public var speakerName: String { info.speakerName }

    /// The command that starts the agent.
    public var binaryName: String { info.binaryName }

    /// The agent's own instructions file in its home folder.
    public var instructionsFileName: String { info.instructionsFileName }

    /// Where the instructions file is, for the agent at `home`. The
    /// Antigravity CLI reads `~/.gemini/GEMINI.md`, next to its folder, as
    /// the Antigravity app does.
    public func instructionsPath(home: String) -> String {
        let folder = self == .agy ? (home as NSString).deletingLastPathComponent : home
        return (folder as NSString).appendingPathComponent(instructionsFileName)
    }

    public var settingsFileName: String { info.settingsFileName }

    /// The kind whose folder is named `name`, the folder's own name (not a
    /// path). A cheap first check; `AgentAppStore.kind(ofFolder:conn:)` says
    /// whether the folder at that path is the agent's.
    public static func kind(forFolderName name: String) -> AgentKind? {
        allCases.first { $0.folderLeafName == name }
    }
}

/// Where an agent lives on one server.
public struct AgentHome: Equatable, Sendable, Hashable {
    public let kind: AgentKind
    /// Absolute path of the folder, e.g. `/home/dev/.claude`.
    public let path: String
    /// Whether the agent's command is on PATH, so a new session can start.
    public let binaryInstalled: Bool

    public init(kind: AgentKind, path: String, binaryInstalled: Bool) {
        self.kind = kind
        self.path = path
        self.binaryInstalled = binaryInstalled
    }

    /// The login's home folder, which holds the agent's. The Antigravity
    /// CLI's is two folders down (`~/.gemini/antigravity-cli`), so the
    /// folder right above it is not home.
    public var loginHome: String {
        let suffix = "/" + kind.folderName
        guard path.hasSuffix(suffix) else { return (path as NSString).deletingLastPathComponent }
        return path.count == suffix.count ? "/" : String(path.dropLast(suffix.count))
    }
}

/// What the agent check found on a server.
public struct AgentServer: Equatable, Sendable {
    /// The agents' folders.
    public let homes: [AgentHome]
    /// Rex is installed, so its terminals' agents can be reached without
    /// Herdr.
    public let rex: Bool

    public init(homes: [AgentHome], rex: Bool) {
        self.homes = homes
        self.rex = rex
    }
}

/// How the agent screens show a path.
public enum AgentDisplay {
    /// The path between Unicode left-to-right isolate marks. A path reads left
    /// to right in every language; without them, an Arabic or Hebrew line
    /// moves the leading "~/." to its far end ("claude./~").
    public static func path(_ path: String) -> String {
        "\u{2066}" + path + "\u{2069}"
    }
}

/// Wraps a script for SSH `exec` the way the terminal attach does: the login
/// shell with the same PATH, so "found" here means the terminal finds it too.
public enum AgentShell {
    /// The PATH a login shell gets before an agent command runs; a client's
    /// terminal uses the same one, so both find the same programs. Homebrew
    /// and `~/bin` go first. The per-user install dirs go last: Herdr's
    /// installer and the Zellij release tarball land in `~/.local/bin`,
    /// `cargo install` in `~/.cargo/bin`, and a login shell often adds those
    /// only from `.bashrc`, which `sh -lc` never reads. Appending fills that
    /// gap without shadowing what the profile set up.
    public static let pathExport = herdrConstants().pathExport
}
