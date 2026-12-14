import Foundation
import MuxviewFFI

/// What the Setup tab shows from Claude Code's `settings.json`, and the
/// single-key changes its pickers and switches make. The reading and the
/// edits are Muxview's Rust core (`AgentClaudeSettings`), which writes the
/// file the way a person would: keys sorted, two-space indent,
/// `"key": value`, numbers as written, everything else unchanged.
public struct AgentClaudeSettings: Equatable, Sendable {
    /// `model` as written; nil when the file leaves it to Claude Code.
    public var model: String?
    /// `permissions.defaultMode` as written.
    public var permissionMode: String?
    /// `enabledPlugins`: `"name@marketplace": true | false`.
    public var enabledPlugins: [String: Bool]

    public init(model: String? = nil, permissionMode: String? = nil, enabledPlugins: [String: Bool] = [:]) {
        self.model = model
        self.permissionMode = permissionMode
        self.enabledPlugins = enabledPlugins
    }

    public init(settings: Data) throws {
        let read = try settingsCall { try claudeSettingsRead(settings: settings) }
        model = read.model
        permissionMode = read.permissionMode
        enabledPlugins = Dictionary(read.enabledPlugins.map { ($0.key, $0.enabled) }) { _, last in last }
    }

    /// The row that stands for the file's model: "default" is the same as none.
    public var selectedModel: String? { model == "default" ? nil : model }

    /// Models the picker offers. The raw values are Claude Code's aliases.
    public static let knownModels = claudeSettingsKnownModels()

    /// The rows to offer: not set, the known aliases, and the file's own value when it is another.
    public var offeredModels: [String?] { claudeSettingsOfferedModels(model: model) }

    /// Sets or clears `model`, keeping the rest of the file.
    public static func applying(model: String?, to settings: Data) throws -> Data {
        try settingsCall { try claudeSettingsApplying(model: model, settings: settings) }
    }

    /// Turns one plugin on or off, keeping the rest of the file.
    public static func applying(plugin key: String, enabled: Bool, to settings: Data) throws -> Data {
        try settingsCall { try claudeSettingsApplyingPlugin(key: key, enabled: enabled, settings: settings) }
    }
}

/// Plugins Claude Code installed, from `plugins/installed_plugins.json`
/// (`{"version": 2, "plugins": {"name@marketplace": [...]}}`).
public enum AgentPlugins {
    public static func installed(_ data: Data) -> [String] { pluginsInstalled(data: data) }

    /// `name@marketplace` split for display; a key without `@` is all name.
    public static func split(_ key: String) -> (name: String, marketplace: String?) {
        let split = pluginsSplit(key: key)
        return (split.name, split.marketplace)
    }
}
