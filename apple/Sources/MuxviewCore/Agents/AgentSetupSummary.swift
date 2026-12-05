import Foundation

/// What the Setup tab shows next to its rows, read with one `exec`: how many
/// skills, subagents, commands, notes and rules there are, the settings file,
/// and the installed plugins.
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

    static let doneMarker = "xf-done"
    /// Settings files are small; this only bounds a broken one.
    static let fileBytes = 256 * 1024
    static let pluginBytes = 32 * 1024

    public static func command(home: AgentHome) -> String {
        let root = AgentShell.quote(home.path)
        var lines = [
            "r=\(root)",
            // Globs that match nothing stay literal; `[ -f ]` drops them.
            #"c() { n=0; for f in "$@"; do [ -f "$f" ] && n=$((n+1)); done; echo $n; }"#,
            #"echo "xf-count skill $(c "$r"/skills/*/SKILL.md)""#,
        ]
        switch home.kind {
        case .claude:
            lines += [
                #"echo "xf-count synced $(c "$r"/skills/synced/*/*/SKILL.md)""#,
                #"echo "xf-count subagent $(find "$r"/agents -type f -name '*.md' 2>/dev/null | wc -l)""#,
                #"echo "xf-count command $(find "$r"/commands -type f -name '*.md' 2>/dev/null | wc -l)""#,
                #"echo "xf-count rule $(find "$r"/rules -type f -name '*.md' 2>/dev/null | wc -l)""#,
                // MEMORY.md is the index of the notes beside it, not a note.
                #"m=0; for f in "$r"/projects/*/memory/*.md; do [ -f "$f" ] || continue; case "$f" in */MEMORY.md) ;; *) m=$((m+1)) ;; esac; done; echo "xf-count memory $m""#,
                file("settings", #""$r"/settings.json"#),
                file("plugins", #""$r"/plugins/installed_plugins.json"#),
            ]
        case .grok:
            lines += [
                #"echo "xf-count subagent $(c "$r"/agents/*.md)""#,
                #"echo "xf-count rule $(find "$r"/rules -type f -name '*.md' 2>/dev/null | wc -l)""#,
                file("settings", #""$r"/config.toml"#),
            ]
        case .agy:
            lines.append(file("settings", #""$r"/settings.json"#))
        case .codex:
            // A non-empty AGENTS.override.md is read instead of AGENTS.md.
            lines.append(#"[ -s "$r"/AGENTS.override.md ] && echo xf-override"#)
            // Codex's memories: Markdown it writes from past threads.
            lines.append(#"echo "xf-count memory $(find "$r"/memories -type f -name '*.md' 2>/dev/null | wc -l)""#)
            lines.append(file("settings", #""$r"/config.toml"#))
            // plugins/cache/<marketplace>/<plugin>/<version>/.codex-plugin/plugin.json
            lines.append(#"for f in "$r"/plugins/cache/*/*/*/.codex-plugin/plugin.json; do [ -f "$f" ] || continue; echo "xf-plugin $f"; head -c \#(pluginBytes) "$f"; echo; echo xf-plugin-end; done"#)
        }
        lines.append("echo \(doneMarker)")
        return AgentShell.posix(lines)
    }

    /// The file between markers; `xf-none` when it does not exist.
    private static func file(_ name: String, _ path: String) -> String {
        #"if [ -f \#(path) ]; then echo "xf-file \#(name)"; head -c \#(fileBytes) \#(path); echo; echo xf-file-end; else echo "xf-none \#(name)"; fi"#
    }

    /// Nil when the output never reached the end marker.
    public static func parse(_ output: String) -> AgentSetupSummary? {
        var summary = AgentSetupSummary()
        var complete = false
        var file: String?
        var collected: [String] = []
        // By scalar: Swift's split keeps "\r\n", one Character, in one piece.
        var plugin: String?
        for raw in output.components(separatedBy: "\n") {
            if let path = plugin {
                if raw == "xf-plugin-end" || raw == "xf-plugin-end\r" {
                    if let found = CodexPlugin(manifest: Data(collected.joined(separator: "\n").utf8), path: path) {
                        summary.codexPlugins.append(found)
                    }
                    plugin = nil
                    collected = []
                } else {
                    collected.append(raw)
                }
                continue
            }
            if let name = file {
                if raw == "xf-file-end" || raw == "xf-file-end\r" {
                    // The newline `echo` adds after the file is the one this split
                    // consumed; what was collected is the file as written.
                    let data = Data(collected.joined(separator: "\n").utf8)
                    if name == "settings" { summary.settings = data }
                    if name == "plugins" { summary.installedPlugins = data }
                    file = nil
                    collected = []
                } else {
                    collected.append(raw)
                }
                continue
            }
            let line = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if line == doneMarker {
                complete = true
            } else if line == "xf-override" {
                summary.codexOverride = true
            } else if line.hasPrefix("xf-plugin ") {
                plugin = String(line.dropFirst("xf-plugin ".count))
            } else if line.hasPrefix("xf-file ") {
                file = String(line.dropFirst("xf-file ".count))
            } else if line.hasPrefix("xf-count ") {
                let parts = line.split(separator: " ", omittingEmptySubsequences: true)
                guard parts.count == 3, let count = Int(parts[2]) else { continue }
                if parts[1] == "synced" {
                    summary.syncedSkills = count
                } else if let kind = AgentDocumentKind(rawValue: String(parts[1])) {
                    summary.counts[kind] = count
                }
            }
        }
        summary.codexPlugins = CodexPlugin.newest(summary.codexPlugins)
        return complete ? summary : nil
    }
}

/// A plugin Codex installed, from its `.codex-plugin/plugin.json`. Codex
/// manages them itself (`/plugins`); the Setup tab lists them.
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

    /// `path` is `…/plugins/cache/<marketplace>/<plugin>/<version>/.codex-plugin/plugin.json`.
    init?(manifest: Data, path: String) {
        guard let root = try? JSONSerialization.jsonObject(with: manifest) as? [String: Any] else { return nil }
        let parts = path.split(separator: "/").map(String.init)
        guard parts.count >= 5 else { return nil }
        let folder = ((path as NSString).deletingLastPathComponent as NSString).deletingLastPathComponent
        let interface = root["interface"] as? [String: Any]
        func text(_ value: Any?) -> String? {
            (value as? String).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.flatMap { $0.isEmpty ? nil : $0 }
        }
        let name = text(root["name"]) ?? parts[parts.count - 4]
        self.init(
            name: name,
            displayName: text(interface?["displayName"]) ?? name,
            summary: text(interface?["shortDescription"]) ?? text(root["description"]),
            version: text(root["version"]) ?? parts[parts.count - 3],
            marketplace: parts[parts.count - 5],
            folder: folder
        )
    }

    /// One per plugin: the cache may keep an older version beside the new one.
    static func newest(_ plugins: [CodexPlugin]) -> [CodexPlugin] {
        var best: [String: CodexPlugin] = [:]
        for plugin in plugins {
            let key = plugin.marketplace + "/" + plugin.name
            if let kept = best[key], (kept.version ?? "").compare(plugin.version ?? "", options: .numeric) != .orderedAscending { continue }
            best[key] = plugin
        }
        return best.values.sorted { $0.displayName.localizedStandardCompare($1.displayName) == .orderedAscending }
    }
}

/// The top-level keys of Codex's `config.toml` that the Setup tab edits:
/// `model`, `approval_policy` and `sandbox_mode`. Only the key's own line is
/// touched; tables, comments and every other key stay as written.
public enum CodexConfigToml {
    public static let model = "model"
    public static let approvalPolicy = "approval_policy"
    public static let sandboxMode = "sandbox_mode"

    /// `approval_policy` values Codex loads. `untrusted` stops Codex from
    /// loading its config, and `on-failure` is read as `on-request`.
    public static let approvalPolicies = ["on-request", "never"]
    /// `sandbox_mode` values, as Codex writes them.
    public static let sandboxModes = ["read-only", "workspace-write", "danger-full-access"]

    /// The form may set this key: it is missing or a plain string, no
    /// `[key]` table spells it out, and (for the sandbox) no
    /// `default_permissions` overrides it.
    public static func editable(_ key: String, in text: String) -> Bool {
        let lines = text.components(separatedBy: "\n")
        let tables = lines.map { $0.trimmingCharacters(in: .whitespaces) }.filter { $0.hasPrefix("[") }
        if tables.contains(where: { $0.hasPrefix("[\(key)]") || $0.hasPrefix("[\(key).") }) { return false }
        if key == sandboxMode, keyLine("default_permissions", in: lines) != nil { return false }
        guard keyLine(key, in: lines) != nil else { return true }
        return value(key, in: text) != nil
    }

    /// A top-level string value; nil when the key is missing or not a plain string.
    public static func value(_ key: String, in text: String) -> String? {
        let lines = text.components(separatedBy: "\n")
        guard let index = keyLine(key, in: lines) else { return nil }
        let line = lines[index]
        guard let equals = line.firstIndex(of: "=") else { return nil }
        return parseString(String(line[line.index(after: equals)...]))
    }

    /// Sets a top-level key to a string, or removes it when `value` is nil.
    /// A new key goes after the last top-level line, before the first table.
    public static func setting(_ key: String, to value: String?, in text: String) -> String {
        var lines = text.components(separatedBy: "\n")
        let crlf = lines.first?.hasSuffix("\r") ?? false
        let line = value.map { "\(key) = \(encode($0))" + (crlf ? "\r" : "") }
        if let index = keyLine(key, in: lines) {
            if let line {
                lines[index] = line
            } else {
                lines.remove(at: index)
            }
            return lines.joined(separator: "\n")
        }
        guard let line else { return text }
        if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return line + "\n" }
        // After the last top-level key, before the first table; a comment that
        // introduces the first table stays with it.
        let tableStart = lines.firstIndex(where: isTableHeader) ?? lines.count
        var insertAt = 0
        for index in 0..<tableStart {
            // With newlines: a CRLF file's blank lines are a lone "\r".
            let trimmed = lines[index].trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty, !trimmed.hasPrefix("#") { insertAt = index + 1 }
        }
        lines.insert(line, at: insertAt)
        return lines.joined(separator: "\n")
    }

    /// The line of a top-level `key = …`, before any `[table]`.
    static func keyLine(_ key: String, in lines: [String]) -> Int? {
        for (index, raw) in lines.enumerated() {
            if isTableHeader(raw) { return nil }
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard line.hasPrefix(key) else { continue }
            let after = line.dropFirst(key.count).drop { $0 == " " || $0 == "\t" }
            if after.first == "=" { return index }
            // A quoted key, `"model" = …`, is rare; leave it to the file.
        }
        return nil
    }

    private static func isTableHeader(_ line: String) -> Bool {
        line.trimmingCharacters(in: .whitespaces).hasPrefix("[")
    }

    /// `"basic"` or `'literal'`, with a trailing `# comment` allowed.
    static func parseString(_ raw: String) -> String? {
        let text = raw.trimmingCharacters(in: .whitespaces)
        if text.hasPrefix("'''") || text.hasPrefix("\"\"\"") { return nil }
        if text.hasPrefix("'") {
            let rest = text.dropFirst()
            guard let end = rest.firstIndex(of: "'") else { return nil }
            return String(rest[..<end])
        }
        guard text.hasPrefix("\"") else { return nil }
        var out = ""
        var iterator = text.unicodeScalars.dropFirst().makeIterator()
        while let scalar = iterator.next() {
            switch scalar {
            case "\"":
                return out
            case "\\":
                guard let escaped = iterator.next() else { return nil }
                switch escaped {
                case "n": out += "\n"
                case "t": out += "\t"
                case "r": out += "\r"
                case "\"": out += "\""
                case "\\": out += "\\"
                case "b": out += "\u{8}"
                case "f": out += "\u{C}"
                case "u", "U":
                    var hex = ""
                    for _ in 0..<(escaped == "u" ? 4 : 8) { if let digit = iterator.next() { hex.unicodeScalars.append(digit) } }
                    guard let value = UInt32(hex, radix: 16), let decoded = Unicode.Scalar(value) else { return nil }
                    out.unicodeScalars.append(decoded)
                default:
                    return nil
                }
            default:
                out.unicodeScalars.append(scalar)
            }
        }
        return nil
    }

    static func encode(_ value: String) -> String {
        var out = "\""
        for scalar in value.unicodeScalars {
            switch scalar {
            case "\"": out += "\\\""
            case "\\": out += "\\\\"
            case "\n": out += "\\n"
            case "\t": out += "\\t"
            case "\r": out += "\\r"
            default:
                if scalar.value < 0x20 || scalar.value == 0x7F {
                    out += String(format: "\\u%04X", scalar.value)
                } else {
                    out.unicodeScalars.append(scalar)
                }
            }
        }
        return out + "\""
    }
}
