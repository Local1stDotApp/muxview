import Foundation

/// The permission part of Claude Code's `settings.json`, edited as a form:
/// the default mode and the allow / deny rules. Everything else in the file
/// is carried through untouched.
public struct AgentPermissions: Equatable, Sendable {
    /// Modes the form offers. The raw values are Claude Code's own; it calls
    /// "default" Manual and also accepts "manual" for it.
    public static let knownModes = ["default", "acceptEdits", "plan", "auto"]

    /// `permissions.defaultMode` as written; nil when the file does not set it.
    /// A value the form does not know (a newer mode) is kept, not replaced.
    public var mode: String?
    public var allow: [String]
    public var deny: [String]

    public init(mode: String? = nil, allow: [String] = [], deny: [String] = []) {
        self.mode = mode
        self.allow = allow
        self.deny = deny
    }

    /// Reads the form's fields. An empty file is an empty settings object.
    public init(settings: Data) throws {
        let root = try Self.object(settings)
        let permissions = root["permissions"] as? [String: Any] ?? [:]
        mode = permissions["defaultMode"] as? String
        allow = (permissions["allow"] as? [Any])?.compactMap { $0 as? String } ?? []
        deny = (permissions["deny"] as? [Any])?.compactMap { $0 as? String } ?? []
    }

    /// The rows to offer. nil is "not set": the key is left out and Claude
    /// Code starts in its own default, which depends on its version (Auto in
    /// a terminal since 2.1.283), so the form does not name one for it. The
    /// file's own mode is added when it is one the form does not know.
    public var offeredModes: [String?] {
        let known: [String?] = [nil] + Self.knownModes
        guard let selected = selectedMode, !Self.knownModes.contains(selected) else { return known }
        return known + [selected]
    }

    /// The row that stands for the file's mode.
    public var selectedMode: String? { mode == "manual" ? "default" : mode }

    /// Writes the fields back into `settings`, which is read again at save
    /// time so a change made on the server in between is not lost. Keys are
    /// sorted, so saving twice gives the same file.
    public func applying(to settings: Data) throws -> Data {
        var root = try Self.object(settings)
        var permissions = root["permissions"] as? [String: Any] ?? [:]
        if let mode {
            permissions["defaultMode"] = mode
        } else {
            permissions.removeValue(forKey: "defaultMode")
        }
        set(allow, for: "allow", in: &permissions)
        set(deny, for: "deny", in: &permissions)
        if permissions.isEmpty {
            root.removeValue(forKey: "permissions")
        } else {
            root["permissions"] = permissions
        }
        return try AgentSettingsJSON.data(root)
    }

    /// `"key" : value` to `"key": value`; see `AgentSettingsJSON.conventional`.
    static func conventional(_ json: String) -> String { AgentSettingsJSON.conventional(json) }

    /// A rule as typed: trimmed, and nil when empty or already listed.
    public static func cleaned(_ rule: String, existing: [String]) -> String? {
        let trimmed = rule.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !existing.contains(trimmed) else { return nil }
        return trimmed
    }

    private func set(_ rules: [String], for key: String, in permissions: inout [String: Any]) {
        if rules.isEmpty {
            permissions.removeValue(forKey: key)
        } else {
            permissions[key] = rules
        }
    }

    private static func object(_ data: Data) throws -> [String: Any] {
        try AgentSettingsJSON.object(data)
    }
}
