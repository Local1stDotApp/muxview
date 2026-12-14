import Foundation
import MuxviewFFI

/// The permission part of Claude Code's `settings.json`, edited as a form:
/// the default mode and the allow / deny rules. Everything else in the file
/// is carried through untouched. The reading and the edits are Muxview's
/// Rust core (`AgentPermissions`).
public struct AgentPermissions: Equatable, Sendable {
    /// Modes the form offers. The raw values are Claude Code's own; it calls
    /// "default" Manual and also accepts "manual" for it.
    public static let knownModes = permissionsKnownModes()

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
        self.init(try settingsCall { try permissionsRead(settings: settings) })
    }

    /// The rows to offer. nil is "not set": the key is left out and Claude
    /// Code starts in its own default, which depends on its version, so the
    /// form does not name one for it. The file's own mode is added when it
    /// is one the form does not know.
    public var offeredModes: [String?] { permissionsOfferedModes(permissions: ffi) }

    /// The row that stands for the file's mode.
    public var selectedMode: String? { permissionsSelectedMode(permissions: ffi) }

    /// Writes the fields back into `settings`, which is read again at save
    /// time so a change made on the server in between is not lost. Keys are
    /// sorted, so saving twice gives the same file.
    public func applying(to settings: Data) throws -> Data {
        try settingsCall { try permissionsApplying(permissions: ffi, to: settings) }
    }

    /// A rule as typed: trimmed, and nil when empty or already listed.
    public static func cleaned(_ rule: String, existing: [String]) -> String? {
        permissionsCleaned(rule: rule, existing: existing)
    }
}
