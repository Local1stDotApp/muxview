import Foundation
import MuxviewFFI

/// What the Setup tab shows next to its rows, read with one `exec`: how many
/// skills, subagents, commands, notes and rules there are, the settings file,
/// and the installed plugins. The command and its reading are Muxview's Rust
/// core (`AgentSetupSummary`).
public struct AgentSetupSummary: Equatable, Sendable {
    public var counts: [AgentDocumentKind: Int] = [:]
    /// Skills synced from the account (Claude Code), counted apart: they are read only.
    public var syncedSkills = 0
    /// `settings.json` (Claude Code) or `config.toml` (Codex), as written.
    public var settings: Data?
    /// `plugins/installed_plugins.json` (Claude Code).
    public var installedPlugins: Data?
    /// Codex reads `AGENTS.override.md` instead of `AGENTS.md` when it has text.
    public var codexOverride = false
    /// Codex's plugins, as installed under `plugins/cache`.
    public var codexPlugins: [CodexPlugin] = []

    public init() {}

    public func count(_ kind: AgentDocumentKind) -> Int { counts[kind] ?? 0 }

    public static func command(home: AgentHome) -> String { setupCommand(home: home.ffi) }

    /// Nil when the output never reached the end marker.
    public static func parse(_ output: String) -> AgentSetupSummary? {
        guard let read = setupParse(output: output) else { return nil }
        var summary = AgentSetupSummary()
        for count in read.counts {
            summary.counts[AgentDocumentKind(count.kind)] = Int(count.count)
        }
        summary.syncedSkills = Int(read.syncedSkills)
        summary.settings = read.settings
        summary.installedPlugins = read.installedPlugins
        summary.codexOverride = read.codexOverride
        summary.codexPlugins = read.codexPlugins.map(CodexPlugin.init)
        return summary
    }
}

/// A plugin Codex installed, from its `.codex-plugin/plugin.json` (read by
/// Muxview's Rust core). Codex manages them itself (`/plugins`); the Setup
/// tab lists them.
public struct CodexPlugin: Equatable, Sendable {
    /// `name` in the manifest.
    public let name: String
    /// `interface.displayName`, else the name.
    public let displayName: String
    /// `interface.shortDescription`, else `description`.
    public let summary: String?
    public let version: String?
    /// The marketplace folder it came from (`openai-curated-remote`).
    public let marketplace: String
    /// The plugin's folder, the version's one.
    public let folder: String

    public init(name: String, displayName: String, summary: String?, version: String?, marketplace: String, folder: String) {
        self.name = name
        self.displayName = displayName
        self.summary = summary
        self.version = version
        self.marketplace = marketplace
        self.folder = folder
    }
}

/// The top-level keys of Codex's `config.toml` that the Setup tab edits:
/// `model`, `approval_policy` and `sandbox_mode`. Only the key's own line is
/// touched; tables, comments and every other key stay as written. The edits
/// are Muxview's Rust core (`CodexConfigToml`).
public enum CodexConfigToml {
    private static let keys = codexConfigKeys()

    public static let model = keys.model
    public static let approvalPolicy = keys.approvalPolicy
    public static let sandboxMode = keys.sandboxMode

    /// `approval_policy` values Codex loads. `untrusted` stops Codex from
    /// loading its config, and `on-failure` is read as `on-request`.
    public static let approvalPolicies = keys.approvalPolicies
    /// `sandbox_mode` values, as Codex writes them.
    public static let sandboxModes = keys.sandboxModes

    /// The form may set this key: it is missing or a plain string, no
    /// `[key]` table spells it out, and (for the sandbox) no
    /// `default_permissions` overrides it.
    public static func editable(_ key: String, in text: String) -> Bool {
        codexConfigEditable(key: key, text: text)
    }

    /// A top-level string value; nil when the key is missing or not a plain string.
    public static func value(_ key: String, in text: String) -> String? {
        codexConfigValue(key: key, text: text)
    }

    /// Sets a top-level key to a string, or removes it when `value` is nil.
    /// A new key goes after the last top-level line, before the first table.
    public static func setting(_ key: String, to value: String?, in text: String) -> String {
        codexConfigSetting(key: key, value: value, text: text)
    }
}
