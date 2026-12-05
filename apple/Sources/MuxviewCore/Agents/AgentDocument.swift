import Foundation

/// A Markdown file with YAML front matter: how skills, subagents, commands
/// and memory notes are written. Only single-value keys are read and written;
/// everything else in the front matter stays exactly as written.
public struct AgentFrontmatterDocument: Equatable, Sendable {
    /// The lines between the two `---` fences, as written; nil when the file has none.
    public var header: [String]?
    /// The blank lines between the front matter and the text, as written. A
    /// form shows `body` without them, and they are written back unchanged.
    public var gap: String
    public var body: String
    /// The file's lines end in CRLF; new lines follow suit.
    private var crlf: Bool

    public init(header: [String]? = nil, gap: String = "", body: String = "") {
        self.header = header
        self.gap = gap
        self.body = body
        crlf = false
    }

    public init(text: String) {
        let lines = text.components(separatedBy: "\n")
        crlf = lines.first?.hasSuffix("\r") ?? false
        let rest: String
        if let first = lines.first, Self.isFence(first),
           let close = lines.indices.dropFirst().first(where: { Self.isFence(lines[$0]) }) {
            header = Array(lines[1..<close])
            rest = lines[(close + 1)...].joined(separator: "\n")
        } else {
            header = nil
            rest = text
        }
        (gap, body) = Self.splitGap(rest)
    }

    /// The file as it is written back.
    public var text: String {
        guard let header else { return gap + body }
        let fence = crlf ? "---\r" : "---"
        return ([fence] + header + [fence]).joined(separator: "\n") + "\n" + gap + body
    }

    /// The blank lines the text starts with, each with its newline, and the
    /// rest. By scalar, so the "\n" of a "\r\n" is found.
    static func splitGap(_ text: String) -> (gap: String, body: String) {
        let scalars = text.unicodeScalars
        var cut = scalars.startIndex
        var index = scalars.startIndex
        scan: while index < scalars.endIndex {
            switch scalars[index] {
            case "\n": cut = scalars.index(after: index)
            case " ", "\t", "\r": break
            default: break scan
            }
            index = scalars.index(after: index)
        }
        return (String(scalars[..<cut]), String(scalars[cut...]))
    }

    private static func isFence(_ line: String) -> Bool {
        line.trimmingCharacters(in: CharacterSet(charactersIn: " \t\r")) == "---"
    }

    // MARK: - Keys

    /// A key's value when it is a single string: plain, quoted, folded or
    /// literal. Nil when the key is missing or holds a list or a map.
    public func value(_ key: String) -> String? {
        guard let header, let range = Self.entryRange(key, in: header) else { return nil }
        let first = Self.stripCR(header[range.lowerBound])
        var rest = String(first.dropFirst(key.count + 1)).trimmingCharacters(in: .whitespaces)
        let more = header[(range.lowerBound + 1)..<range.upperBound].map(Self.stripCR)

        if let indicator = rest.first, indicator == "|" || indicator == ">" {
            return Self.block(more, folded: indicator == ">")
        }
        if rest.hasPrefix("\"") || rest.hasPrefix("'") {
            // A quoted scalar may run over several lines; YAML folds them with spaces.
            let joined = ([rest] + more.map { $0.trimmingCharacters(in: .whitespaces) })
                .filter { !$0.isEmpty }
                .joined(separator: " ")
            return rest.hasPrefix("\"") ? Self.doubleQuoted(joined) : Self.singleQuoted(joined)
        }
        let continued = more.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        if rest.isEmpty {
            // `key:` then indented lines: a list or a map, unless it reads as text.
            guard let next = continued.first, !next.hasPrefix("- "), next != "-",
                  next.range(of: #"^[^\s:]+:(\s|$)"#, options: .regularExpression) == nil
            else { return nil }
        }
        rest = Self.withoutComment(rest)
        let words = ([rest] + continued.map(Self.withoutComment)).filter { !$0.isEmpty }
        return words.isEmpty ? (rest.isEmpty ? nil : rest) : words.joined(separator: " ")
    }

    /// Sets a single-line value, or removes the key when `value` is nil.
    /// `name` leads the front matter and `description` follows it.
    public mutating func set(_ key: String, to value: String?) {
        var lines = header ?? []
        let eol = crlf ? "\r" : ""
        let line = value.map { "\(key): \(Self.encode($0))\(eol)" }
        if let range = Self.entryRange(key, in: lines) {
            if let line {
                lines.replaceSubrange(range, with: [line])
            } else {
                lines.removeSubrange(range)
            }
        } else if let line {
            switch key {
            case "name":
                lines.insert(line, at: 0)
            case "description":
                let after = Self.entryRange("name", in: lines)?.upperBound ?? 0
                lines.insert(line, at: after)
            default:
                lines.append(line)
            }
        } else {
            return
        }
        header = lines
    }

    /// The key's line and the indented lines that continue it.
    static func entryRange(_ key: String, in lines: [String]) -> Range<Int>? {
        guard let start = lines.firstIndex(where: { stripCR($0).hasPrefix(key + ":") }) else { return nil }
        var end = start + 1
        var lastContent = start + 1
        while end < lines.count {
            let line = stripCR(lines[end])
            if line.trimmingCharacters(in: .whitespaces).isEmpty {
                end += 1
                continue
            }
            guard line.first == " " || line.first == "\t" else { break }
            end += 1
            lastContent = end
        }
        // Blank lines after the entry belong to the file, not to the key.
        return start..<lastContent
    }

    private static func stripCR(_ line: String) -> String {
        line.hasSuffix("\r") ? String(line.dropLast()) : line
    }

    private static func withoutComment(_ text: String) -> String {
        guard let range = text.range(of: " #") else { return text }
        return String(text[..<range.lowerBound]).trimmingCharacters(in: .whitespaces)
    }

    /// `|` keeps line breaks, `>` folds lines into one paragraph.
    private static func block(_ lines: [String], folded: Bool) -> String {
        let indent = lines.first { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
            .map { $0.prefix { $0 == " " || $0 == "\t" }.count } ?? 0
        let dedented = lines.map { line -> String in
            let cut = min(indent, line.prefix { $0 == " " || $0 == "\t" }.count)
            return String(line.dropFirst(cut))
        }
        var trimmed = dedented
        while let last = trimmed.last, last.trimmingCharacters(in: .whitespaces).isEmpty { trimmed.removeLast() }
        guard folded else { return trimmed.joined(separator: "\n") }
        var out = ""
        var previousBlank = true
        for line in trimmed {
            if line.trimmingCharacters(in: .whitespaces).isEmpty {
                out += "\n"
                previousBlank = true
            } else {
                if !previousBlank { out += " " }
                out += line
                previousBlank = false
            }
        }
        return out
    }

    private static func doubleQuoted(_ text: String) -> String? {
        var out = ""
        var iterator = text.unicodeScalars.dropFirst().makeIterator()
        while let scalar = iterator.next() {
            switch scalar {
            case "\"":
                return out
            case "\\":
                guard let escaped = iterator.next() else { return out }
                switch escaped {
                case "n": out += "\n"
                case "t": out += "\t"
                case "r": out += "\r"
                case "0": out += "\0"
                case "\"": out += "\""
                case "\\": out += "\\"
                case "/": out += "/"
                case " ": out += " "
                case "x", "u", "U":
                    let count = escaped == "x" ? 2 : (escaped == "u" ? 4 : 8)
                    var hex = ""
                    for _ in 0..<count { if let digit = iterator.next() { hex.unicodeScalars.append(digit) } }
                    if let value = UInt32(hex, radix: 16), let decoded = Unicode.Scalar(value) {
                        out.unicodeScalars.append(decoded)
                    }
                default:
                    out.unicodeScalars.append(escaped)
                }
            default:
                out.unicodeScalars.append(scalar)
            }
        }
        // No closing quote: what was written, read as text.
        return out
    }

    private static func singleQuoted(_ text: String) -> String? {
        var out = ""
        var chars = Array(text.dropFirst())
        var index = 0
        while index < chars.count {
            if chars[index] == "'" {
                if index + 1 < chars.count, chars[index + 1] == "'" {
                    out.append("'")
                    index += 2
                    continue
                }
                return out
            }
            out.append(chars[index])
            index += 1
        }
        chars.removeAll()
        return out
    }

    /// Plain when YAML reads it back unchanged, double-quoted otherwise.
    static func encode(_ value: String) -> String {
        if isPlainSafe(value) { return value }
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
                    out += String(format: "\\x%02X", scalar.value)
                } else {
                    out.unicodeScalars.append(scalar)
                }
            }
        }
        return out + "\""
    }

    private static func isPlainSafe(_ value: String) -> Bool {
        guard let first = value.first, let last = value.last,
              !first.isWhitespace, !last.isWhitespace,
              !"-?:,[]{}#&*!|>'\"%@`".contains(first),
              !value.contains(": "), !value.contains(" #"), !value.hasSuffix(":"),
              !value.unicodeScalars.contains(where: { $0.value < 0x20 || $0.value == 0x7F })
        else { return false }
        let word = value.lowercased()
        if ["true", "false", "yes", "no", "on", "off", "null", "~", "y", "n"].contains(word) { return false }
        if Double(value) != nil || Int(value) != nil { return false }
        return true
    }
}

// MARK: - The kinds of documents

/// Front-matter files under an agent's folder that the Setup tab edits as forms.
public enum AgentDocumentKind: String, CaseIterable, Sendable {
    /// `skills/<name>/SKILL.md`
    case skill
    /// `agents/<name>.md` (Claude Code)
    case subagent
    /// `commands/**/<name>.md` (Claude Code, the older form of a skill)
    case command
    /// `projects/<project>/memory/<note>.md` (Claude Code's auto memory);
    /// `memories/**/*.md` (the memories Codex writes from past threads)
    case memory
    /// `rules/**/<name>.md` (Claude Code)
    case rule

    /// Folder under the agent's home.
    public func folder(for agent: AgentKind) -> String {
        self == .memory && agent == .codex ? "memories" : folder
    }

    /// Folder under Claude Code's home.
    public var folder: String {
        switch self {
        case .skill: return "skills"
        case .subagent: return "agents"
        case .command: return "commands"
        case .memory: return "projects"
        case .rule: return "rules"
        }
    }

    /// New ones can be made from the app. Commands became skills, and
    /// memory notes and rules are Claude Code's to write.
    public var canCreate: Bool { self == .skill || self == .subagent }

    /// The front matter carries the name and the file is named after it.
    public var namesFile: Bool { self == .skill || self == .subagent }

    public func available(for agent: AgentKind) -> Bool {
        switch agent {
        case .claude: return true
        case .codex: return self == .skill || self == .memory
        // Grok Build reads `agents/<name>.md` and `rules/*.md` as Claude Code does.
        case .grok: return self == .skill || self == .subagent || self == .rule
        case .agy: return self == .skill
        }
    }
}

/// One document as the lists show it.
public struct AgentDocumentSummary: Equatable, Sendable, Identifiable {
    public var id: String { path }
    public let kind: AgentDocumentKind
    /// The Markdown file.
    public let path: String
    public var name: String
    public var description: String?
    /// The first lines of the text, for files without a description.
    public var excerpt: String?
    /// Kept in step from elsewhere (a skill synced from the account); shown, not edited.
    public var readOnly: Bool
    /// Memory: the project folder the note belongs to. Commands: the namespace.
    public var group: String?

    /// What the item is on disk: a skill is its folder, the rest their file.
    public var itemPath: String {
        kind == .skill ? (path as NSString).deletingLastPathComponent : path
    }
}

public enum AgentDocuments {
    public static let doneMarker = "xf-done"
    /// Front matter and a few lines of text per file are enough for a list.
    static let headBytes = 8 * 1024

    /// Prints, per file, its path, its front matter and its first three non-blank lines.
    public static func listCommand(kind: AgentDocumentKind, home: AgentHome) -> String {
        let root = AgentShell.quote((home.path as NSString).appendingPathComponent(kind.folder(for: home.kind)))
        let files: String
        switch kind {
        case .skill:
            // Skills synced from the account sit one level deeper, under `synced/<account>/`.
            files = #"for f in "$r"/*/SKILL.md "$r"/synced/*/*/SKILL.md; do"#
        case .memory where home.kind == .codex:
            // MEMORY.md, memory_summary.md, raw_memories.md, rollout_summaries/…
            files = #"find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"#
        case .memory:
            files = #"for f in "$r"/*/memory/*.md; do"#
        case .subagent, .command, .rule:
            files = #"find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"#
        }
        let head = #"awk 'NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=3) exit }' "$f" 2>/dev/null | head -c \#(headBytes)"#
        return AgentShell.posix([
            "r=\(root)",
            files + #" [ -f "$f" ] || continue; echo "xf-doc $f"; "# + head + #"; echo; echo xf-end; done"#,
            "echo \(doneMarker)",
        ])
    }

    /// Nil when the output never reached the end marker.
    public static func parseList(_ output: String, kind: AgentDocumentKind, home: AgentHome) -> [AgentDocumentSummary]? {
        var out: [AgentDocumentSummary] = []
        var path: String?
        var header: [String] = []
        var bodyLines: [String] = []
        var inBody = false
        var complete = false
        let root = (home.path as NSString).appendingPathComponent(kind.folder(for: home.kind))

        func finish() {
            guard let file = path else { return }
            defer { path = nil }
            let name = (file as NSString).lastPathComponent
            // Claude Code's MEMORY.md indexes the notes beside it; Codex's is one of its memories.
            if kind == .memory, home.kind == .claude, name == "MEMORY.md" { return }
            let document = AgentFrontmatterDocument(header: header, body: "")
            let summary = summarize(
                kind: kind, agent: home.kind, root: root, path: file, document: document,
                excerpt: bodyLines.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            )
            out.append(summary)
        }

        // By scalar: Swift's split keeps "\r\n", one Character, in one piece.
        for raw in output.components(separatedBy: "\n") {
            let line = raw.hasSuffix("\r") ? String(raw.dropLast()) : raw
            if line == doneMarker, path == nil {
                complete = true
            } else if line.hasPrefix("xf-doc ") {
                finish()
                path = String(line.dropFirst("xf-doc ".count))
                header = []
                bodyLines = []
                inBody = false
            } else if line == "xf-end", path != nil {
                finish()
            } else if path != nil {
                if line == "xf-body", !inBody {
                    inBody = true
                } else if inBody {
                    bodyLines.append(line)
                } else {
                    header.append(line)
                }
            }
        }
        guard complete else { return nil }
        return sorted(out)
    }

    static func summarize(
        kind: AgentDocumentKind,
        agent: AgentKind = .claude,
        root: String,
        path: String,
        document: AgentFrontmatterDocument,
        excerpt: [String]
    ) -> AgentDocumentSummary {
        let file = (path as NSString).lastPathComponent
        let stem = (file as NSString).deletingPathExtension
        let folderName = ((path as NSString).deletingLastPathComponent as NSString).lastPathComponent
        let relative = path.hasPrefix(root + "/") ? String(path.dropFirst(root.count + 1)) : file
        let given = document.value("name").flatMap { $0.isEmpty ? nil : $0 }
        var name: String
        var group: String?
        var readOnly = false
        switch kind {
        case .skill:
            // A skill without a name is called after its folder.
            name = given ?? folderName
            readOnly = relative.hasPrefix("synced/")
        case .subagent:
            name = given ?? stem
        case .command, .rule:
            // A command is invoked by its file name; subfolders are namespaces.
            let parts = (relative as NSString).deletingPathExtension.split(separator: "/")
            name = parts.joined(separator: ":")
            group = parts.count > 1 ? parts.dropLast().joined(separator: ":") : nil
        case .memory where agent == .codex:
            // memories/<file>.md, or a subfolder of them (rollout_summaries/…).
            name = given ?? stem
            let folders = relative.split(separator: "/").dropLast()
            group = folders.isEmpty ? nil : folders.joined(separator: "/")
        case .memory:
            name = given ?? stem
            // projects/<project>/memory/<note>.md
            group = relative.split(separator: "/").first.map(String.init)
        }
        if name.isEmpty { name = stem }
        let description = document.value("description").flatMap { $0.isEmpty ? nil : $0 }
        let firstLines = excerpt
            .map { $0.hasPrefix("#") ? $0.drop(while: { $0 == "#" }).trimmingCharacters(in: .whitespaces) : $0 }
            .filter { !$0.isEmpty }
        return AgentDocumentSummary(
            kind: kind,
            path: path,
            name: name,
            description: description,
            excerpt: firstLines.first,
            readOnly: readOnly,
            group: group
        )
    }

    /// The person's own first, then by group and name.
    static func sorted(_ items: [AgentDocumentSummary]) -> [AgentDocumentSummary] {
        items.sorted { a, b in
            if a.readOnly != b.readOnly { return !a.readOnly }
            if (a.group ?? "") != (b.group ?? "") {
                return (a.group ?? "").localizedStandardCompare(b.group ?? "") == .orderedAscending
            }
            return a.name.localizedStandardCompare(b.name) == .orderedAscending
        }
    }

    // MARK: - Names

    /// Why `name` cannot be a new skill's or subagent's name, as a string key; nil when it can.
    /// Lowercase letters, digits and hyphens: what both Claude Code and Codex accept,
    /// and what makes a safe folder or file name on any server.
    public static func nameProblem(_ name: String, kind: AgentDocumentKind) -> String? {
        guard !name.isEmpty else { return "agent_name_required" }
        guard name.count <= 64,
              name.range(of: #"^[a-z0-9][a-z0-9-]*$"#, options: .regularExpression) != nil
        else { return "agent_name_rule" }
        if kind == .skill, name == "synced" || name.hasPrefix("anthropic-skills") {
            return "agent_name_reserved"
        }
        return nil
    }

    /// Where a new document goes: the folder to create and the file in it.
    public static func newLocation(kind: AgentDocumentKind, home: AgentHome, name: String) -> (folder: String, file: String) {
        let root = (home.path as NSString).appendingPathComponent(kind.folder(for: home.kind))
        switch kind {
        case .skill:
            return ((root as NSString).appendingPathComponent(name), "SKILL.md")
        default:
            return (root, name + ".md")
        }
    }

    /// The text of a new skill or subagent.
    public static func newText(kind: AgentDocumentKind, name: String, description: String, body: String) -> String {
        // By scalar: a body ending in "\r\n" already ends in a newline.
        let ended = body.isEmpty || body.unicodeScalars.last == "\n"
        // A blank line after the front matter, as Claude Code's own examples have it.
        var document = AgentFrontmatterDocument(header: [], gap: body.isEmpty ? "" : "\n", body: ended ? body : body + "\n")
        document.set("name", to: name)
        document.set("description", to: description)
        return document.text
    }
}
