import Foundation

/// Reads and writes Claude Code's `settings.json` the way a person would:
/// keys sorted, two-space indent, `"key": value`, and numbers as written.
/// Everything a form does not touch goes through unchanged.
enum AgentSettingsJSON {
    /// An empty or blank file is an empty settings object.
    static func object(_ data: Data) throws -> [String: Any] {
        if data.allSatisfy({ $0 == 0x20 || $0 == 0x0A || $0 == 0x0D || $0 == 0x09 }) { return [:] }
        guard let root = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw AgentError("settings.json is not a JSON object")
        }
        return root
    }

    static func data(_ root: [String: Any]) throws -> Data {
        // Foundation writes 0.1 back as 0.10000000000000001. Fractions go
        // through as placeholders and are put back in their shortest form.
        var fractions: [String] = []
        let data = try JSONSerialization.data(
            withJSONObject: holdingFractions(root, &fractions),
            options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        )
        var text = conventional(String(decoding: data, as: UTF8.self))
        for (index, number) in fractions.enumerated() {
            text = text.replacingOccurrences(of: "\"\(fractionMark)\(index)\(fractionMark)\"", with: number)
        }
        return Data((text + "\n").utf8)
    }

    /// A private-use character no settings file contains.
    private static let fractionMark = "\u{F8FF}"

    private static func holdingFractions(_ value: Any, _ fractions: inout [String]) -> Any {
        if let object = value as? [String: Any] {
            return object.mapValues { holdingFractions($0, &fractions) }
        }
        if let array = value as? [Any] {
            return array.map { holdingFractions($0, &fractions) }
        }
        guard let number = value as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID(),
              CFNumberIsFloatType(number)
        else { return value }
        let double = number.doubleValue
        // Whole values and what JSON cannot spell stay with Foundation.
        guard double.isFinite, double != double.rounded() else { return value }
        fractions.append("\(double)")
        return "\(fractionMark)\(fractions.count - 1)\(fractionMark)"
    }

    /// Foundation prints `"key" : value`; settings files are written `"key": value`.
    /// Pretty-printed output has one key per line, so only the separator after
    /// a line's leading key is touched, never text inside a value.
    static func conventional(_ json: String) -> String {
        json.split(separator: "\n", omittingEmptySubsequences: false).map { line -> String in
            guard let range = line.range(of: #"^\s*"(?:[^"\\]|\\.)*" : "#, options: .regularExpression) else {
                return String(line)
            }
            let key = line[range].dropLast(3)
            return key + ": " + line[range.upperBound...]
        }.joined(separator: "\n")
    }
}

/// What the Setup tab shows from Claude Code's `settings.json`, and the
/// single-key changes its pickers and switches make.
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
        let root = try AgentSettingsJSON.object(settings)
        model = (root["model"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        permissionMode = (root["permissions"] as? [String: Any])?["defaultMode"] as? String
        var plugins: [String: Bool] = [:]
        for (key, value) in root["enabledPlugins"] as? [String: Any] ?? [:] {
            if let on = value as? Bool { plugins[key] = on }
        }
        enabledPlugins = plugins
    }

    /// The row that stands for the file's model: "default" is the same as none.
    public var selectedModel: String? { model == "default" ? nil : model }

    /// Models the picker offers. The raw values are Claude Code's aliases.
    public static let knownModels = ["opus", "sonnet", "haiku", "fable", "opusplan"]

    /// The rows to offer: not set, the known aliases, and the file's own value when it is another.
    public var offeredModels: [String?] {
        let known: [String?] = [nil] + Self.knownModels
        guard let selected = selectedModel, !Self.knownModels.contains(selected) else { return known }
        return known + [selected]
    }

    /// Sets or clears `model`, keeping the rest of the file.
    public static func applying(model: String?, to settings: Data) throws -> Data {
        var root = try AgentSettingsJSON.object(settings)
        if let model, !model.isEmpty {
            root["model"] = model
        } else {
            root.removeValue(forKey: "model")
        }
        return try AgentSettingsJSON.data(root)
    }

    /// Turns one plugin on or off, keeping the rest of the file.
    public static func applying(plugin key: String, enabled: Bool, to settings: Data) throws -> Data {
        var root = try AgentSettingsJSON.object(settings)
        var plugins = root["enabledPlugins"] as? [String: Any] ?? [:]
        plugins[key] = enabled
        root["enabledPlugins"] = plugins
        return try AgentSettingsJSON.data(root)
    }
}

/// Plugins Claude Code installed, from `plugins/installed_plugins.json`
/// (`{"version": 2, "plugins": {"name@marketplace": [...]}}`).
public enum AgentPlugins {
    public static func installed(_ data: Data) -> [String] {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let plugins = root["plugins"] as? [String: Any]
        else { return [] }
        return plugins.keys.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    /// `name@marketplace` split for display; a key without `@` is all name.
    public static func split(_ key: String) -> (name: String, marketplace: String?) {
        guard let at = key.lastIndex(of: "@"), at != key.startIndex else { return (key, nil) }
        return (String(key[..<at]), String(key[key.index(after: at)...]))
    }
}
