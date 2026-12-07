import Foundation

/// Completion in the message box, as the CLIs complete what is typed into
/// their own: `/` at the start of a message offers the agent's commands, and
/// `@` before a word offers files and folders in the session's folder.
/// Mirrors `AgentCompletion` on Android; spec/completion/cases.json holds the
/// samples both run.
///
/// The CLI's own box is never typed into to ask it: the person's half-typed
/// words would show at the desk, and every key would cost a round trip. The
/// candidates come from where the CLI takes them: its built-in list
/// (spec/completion/commands.json) and the files on the server.
///
/// Positions are UTF-16 offsets, as `NSRange`, Android's text fields and the
/// web page count them.
public enum AgentCompletion {
    /// The most rows a list shows; a longer word narrows it.
    public static let limit = 50

    /// The word at `cursor` that would complete, or nil. A command is the
    /// first word of a message that starts with `/`, while the cursor is in
    /// it; a file is a word that starts with `@`, from just after the `@`.
    public static func token(text: String, cursor: Int) -> AgentCompletionToken? {
        let units = Array(text.utf16)
        guard cursor >= 0, cursor <= units.count else { return nil }
        if units.first == slash {
            let firstEnd = units.firstIndex(where: isSpace) ?? units.count
            if cursor >= 1, cursor <= firstEnd {
                let query = string(units[1..<cursor])
                // `/usr/lib` is a path, not a command.
                if !query.contains("/") { return AgentCompletionToken(kind: .command, start: 0, end: firstEnd, query: query) }
            }
        }
        var start = cursor
        while start > 0, !isSpace(units[start - 1]) { start -= 1 }
        if start < cursor, units[start] == at {
            var end = cursor
            while end < units.count, !isSpace(units[end]) { end += 1 }
            return AgentCompletionToken(kind: .file, start: start, end: end, query: string(units[(start + 1)..<cursor]))
        }
        return nil
    }

    /// The commands `kind`'s CLI offers by itself, in its menu's order.
    public static func builtIn(_ kind: AgentKind) -> [AgentCommand] {
        switch kind {
        case .claude: AgentCommandList.claude
        case .codex: AgentCommandList.codex
        case .grok: AgentCommandList.grok
        case .agy: AgentCommandList.agy
        }
    }

    /// The CLI's own commands, then those from files: the project's, the
    /// person's, the plugins'. A name comes once, the first one found, as the
    /// CLI runs one command per name.
    public static func merged(_ kind: AgentKind, custom: [AgentCommand]) -> [AgentCommand] {
        let order: [AgentCommandSource] = [.project, .user, .plugin]
        let files = custom.enumerated().sorted { a, b in
            let left = order.firstIndex(of: a.element.source) ?? -1
            let right = order.firstIndex(of: b.element.source) ?? -1
            return left != right ? left < right : a.offset < b.offset
        }.map(\.element)
        var seen = Set<String>()
        return (builtIn(kind) + files).filter { seen.insert($0.name.lowercased()).inserted }
    }

    /// The commands that match `query` (the word after the `/`), best first,
    /// ranked the way Claude Code 2.1.337 ranks its menu: the name itself, an
    /// alias itself, then names that start with it (shorter first, so `mo`
    /// puts `/model` before `/mobile`), aliases that do, near matches in a
    /// name, its parts or its aliases (`stats` also finds `/status`), and last
    /// the commands with a word in their description that starts with it.
    /// Codex 0.172 keeps its menu's order and only takes names that start with
    /// what is typed. Grok Build and the Antigravity CLI are ranked like
    /// Claude Code, without the descriptions.
    public static func commandItems(
        _ commands: [AgentCommand], query: String, kind: AgentKind, limit: Int = limit
    ) -> [AgentCompletionItem] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if q.isEmpty { return commands.prefix(limit).map { item($0, alias: nil) } }
        if kind == .codex {
            return commands.filter { $0.name.lowercased().hasPrefix(q) }.prefix(limit).map { item($0, alias: nil) }
        }
        let word = String(String.UnicodeScalarView(q.unicodeScalars.filter(isWordScalar)))
        var ranked: [(key: [Double], item: AgentCompletionItem)] = []
        for (index, command) in commands.enumerated() {
            let name = command.name.lowercased()
            let aliases = command.aliases.map { $0.lowercased() }
            let parts = name.split(whereSeparator: { $0 == ":" || $0 == "_" || $0 == "-" }).map(String.init)
            let keys = [name] + (parts.count > 1 ? parts : []) + aliases
            let near = keys.compactMap { nearScore(query: q, text: $0) }.min()
            var hits = 0
            if near == nil {
                guard kind == .claude, !word.isEmpty else { continue }
                hits = descriptionHits(description: command.description, word: word)
                guard hits > 0 else { continue }
            }
            let prefixAlias = aliases.first { $0.hasPrefix(q) }
            let key: [Double] = [
                name == q ? 0 : 1,
                aliases.contains(q) ? 0 : 1,
                name.hasPrefix(q) ? Double(name.utf16.count) : .greatestFiniteMagnitude,
                prefixAlias.map { Double($0.utf16.count) } ?? .greatestFiniteMagnitude,
                near ?? 10,
                -Double(hits),
                Double(index),
            ]
            let shown = name.hasPrefix(q) ? nil : prefixAlias.flatMap { alias in aliases.firstIndex(of: alias).map { command.aliases[$0] } }
            ranked.append((key, item(command, alias: shown)))
        }
        ranked.sort { a, b in
            for (left, right) in zip(a.key, b.key) where left != right { return left < right }
            return false
        }
        return ranked.prefix(limit).map(\.item)
    }

    /// How well `query` appears in `text`, as the fuzzy search Claude Code
    /// uses scores it: the typos per letter plus a hundredth for each
    /// character before the match; nil past 0.3. Up to three letters must
    /// appear as typed.
    static func nearScore(query: String, text: String) -> Double? {
        let p = Array(query.utf16)
        let t = Array(text.utf16)
        let m = p.count
        let n = t.count
        if m == 0 { return 0 }
        let most = Int(0.3 * Double(m))
        // Edit distance from the query to a part of the text that may start
        // anywhere, keeping where the best match starts.
        var cost = [Int](repeating: 0, count: n + 1)
        var from = Array(0...n)
        for i in 1...m {
            var next = [Int](repeating: 0, count: n + 1)
            var nextFrom = [Int](repeating: 0, count: n + 1)
            next[0] = i
            nextFrom[0] = 0
            if n > 0 {
                for j in 1...n {
                    var best = cost[j - 1] + (p[i - 1] == t[j - 1] ? 0 : 1)
                    var start = from[j - 1]
                    if cost[j] + 1 < best || (cost[j] + 1 == best && from[j] < start) {
                        best = cost[j] + 1
                        start = from[j]
                    }
                    if next[j - 1] + 1 < best || (next[j - 1] + 1 == best && nextFrom[j - 1] < start) {
                        best = next[j - 1] + 1
                        start = nextFrom[j - 1]
                    }
                    next[j] = best
                    nextFrom[j] = start
                }
            }
            cost = next
            from = nextFrom
        }
        var score: Double?
        for j in 0...n where cost[j] <= most {
            let value = Double(cost[j]) / Double(m) + Double(from[j]) / 100
            if value <= 0.3, score == nil || value < score! { score = value }
        }
        return score
    }

    /// The words of `description` that start with `word`, counted once each,
    /// with words such as `claude.md` also read without their dots.
    static func descriptionHits(description: String, word: String) -> Int {
        let lower = description.lowercased()
        var text = lower
        let range = NSRange(location: 0, length: (lower as NSString).length)
        for match in compound.matches(in: lower, range: range) {
            let found = (lower as NSString).substring(with: match.range)
            text += " " + String(String.UnicodeScalarView(found.unicodeScalars.filter(isWordScalar)))
        }
        let units = Array(text.utf16)
        let needle = Array(word.utf16)
        var found = Set<[UInt16]>()
        var at = 0
        while at + needle.count <= units.count {
            guard units[at..<(at + needle.count)].elementsEqual(needle) else {
                at += 1
                continue
            }
            var end = at + needle.count
            while end < units.count, isWordUnit(units[end]) { end += 1 }
            if at == 0 || !isWordUnit(units[at - 1]) { found.insert(Array(units[at..<end])) }
            at = end
        }
        return found.count
    }

    /// Files and folders under the session's folder that match `query` (the
    /// word after the `@`), best first: a name that starts with it, a path that
    /// starts with it, a name or path that holds it, then the letters in order
    /// (`btn` finds `Button.tsx`), as the CLIs search. Shallower paths
    /// first, folders before files, then shorter ones. `paths` are relative, a
    /// folder with a `/` after it; the folders around each file are offered
    /// too. An empty query lists the top of the folder, folders first.
    public static func fileItems(
        _ paths: [String], query: String, kind: AgentKind, limit: Int = limit
    ) -> [AgentCompletionItem] {
        var candidates: [String] = []
        var seen = Set<String>()
        func add(_ path: String) { if seen.insert(path).inserted { candidates.append(path) } }
        for raw in paths {
            let path = raw.hasPrefix("./") ? String(raw.dropFirst(2)) : raw
            if path.isEmpty || path == "/" { continue }
            add(path)
            // Every folder above a file: `src/`, `src/components/`.
            let units = Array(path.utf16)
            for (index, unit) in units.enumerated() where unit == slash && index < units.count - 1 {
                add(string(units[0...index]))
            }
        }
        let q = query.lowercased()
        if q.isEmpty {
            let top = candidates.filter { !trimmedSlashes($0).contains("/") }
            let sorted = top.sorted { a, b in
                let left = (a.hasPrefix(".") ? 1 : 0, a.hasSuffix("/") ? 0 : 1)
                let right = (b.hasPrefix(".") ? 1 : 0, b.hasSuffix("/") ? 0 : 1)
                if left != right { return left < right }
                return utf16Less(a.lowercased(), b.lowercased())
            }
            return sorted.prefix(limit).map { fileItem($0, kind: kind) }
        }
        var scored: [(tier: Int, path: String)] = []
        for path in candidates {
            let lower = path.lowercased()
            // `@src/` lists what is in the folder, not the folder again.
            if q.hasSuffix("/"), lower == q { continue }
            let bare = trimmedSlashes(lower)
            let base = bare.components(separatedBy: "/").last ?? bare
            let tier: Int
            if bare == trimmedSlashes(q) {
                tier = 0
            } else if !q.contains("/"), base.hasPrefix(q) {
                tier = 1
            } else if lower.hasPrefix(q) {
                tier = 1
            } else if base.contains(q) {
                tier = 2
            } else if lower.contains(q) {
                tier = 3
            } else if inOrder(q, lower) {
                tier = 4
            } else {
                continue
            }
            scored.append((tier, path))
        }
        scored.sort { a, b in
            if a.tier != b.tier { return a.tier < b.tier }
            let depthA = trimmedSlashes(a.path).utf16.filter { $0 == slash }.count
            let depthB = trimmedSlashes(b.path).utf16.filter { $0 == slash }.count
            if depthA != depthB { return depthA < depthB }
            let folderA = a.path.hasSuffix("/")
            let folderB = b.path.hasSuffix("/")
            if folderA != folderB { return folderA }
            if a.path.utf16.count != b.path.utf16.count { return a.path.utf16.count < b.path.utf16.count }
            return utf16Less(a.path.lowercased(), b.path.lowercased())
        }
        return scored.prefix(limit).map { fileItem($0.path, kind: kind) }
    }

    /// The text with `item` in place of `token`, and where the cursor goes:
    /// after the item and the space that ends it. A space already after the
    /// word is not doubled.
    public static func apply(text: String, token: AgentCompletionToken, item: AgentCompletionItem) -> AgentCompletionEdit {
        let units = Array(text.utf16)
        let end = min(max(token.end, 0), units.count)
        let start = min(max(token.start, 0), end)
        let head = string(units[0..<start])
        let tail = Array(units[end...])
        var insert = item.insert
        var step = 0
        if insert.hasSuffix(" "), let next = tail.first, isSpace(next) {
            insert.removeLast()
            step = 1
        }
        let headCount = head.utf16.count
        return AgentCompletionEdit(text: head + insert + string(tail[...]), cursor: headCount + insert.utf16.count + step)
    }

    // MARK: - Rows

    private static func item(_ command: AgentCommand, alias: String?) -> AgentCompletionItem {
        let tag: String?
        switch command.source {
        case .builtIn: tag = nil
        case .project: tag = "project"
        case .user: tag = "user"
        case .plugin: tag = command.plugin
        }
        return AgentCompletionItem(
            label: "/" + command.name + (alias.map { " (\($0))" } ?? ""),
            detail: command.description,
            insert: "/" + command.name + " ",
            kind: .command,
            tag: tag,
            hint: command.hint
        )
    }

    /// What a pick inserts. Claude Code, Grok and the Antigravity CLI keep the
    /// `@`; Codex puts the bare path in its place. A Claude Code folder keeps
    /// its `/` and the list goes on inside it; Codex ends the word there.
    private static func fileItem(_ path: String, kind: AgentKind) -> AgentCompletionItem {
        let folder = path.hasSuffix("/")
        let insert: String
        if kind == .codex {
            insert = trimmedSlashes(path) + " "
        } else if folder {
            insert = "@" + path
        } else {
            insert = "@" + path + " "
        }
        return AgentCompletionItem(label: path, detail: "", insert: insert, kind: folder ? .folder : .file)
    }

    // MARK: - Text

    private static let slash = UInt16(UInt8(ascii: "/"))
    private static let at = UInt16(UInt8(ascii: "@"))

    // Kotlin's `Regex("(?:^|[^a-z0-9])[a-z0-9]+(?:[^a-z0-9\\s]+[a-z0-9]+)+")`.
    // swiftlint:disable:next force_try
    private static let compound = try! NSRegularExpression(pattern: #"(?:^|[^a-z0-9])[a-z0-9]+(?:[^a-z0-9\s]+[a-z0-9]+)+"#)

    private static func isSpace(_ unit: UInt16) -> Bool {
        guard let scalar = Unicode.Scalar(unit) else { return false }
        return scalar.properties.isWhitespace
    }

    private static func isWordUnit(_ unit: UInt16) -> Bool {
        (0x61...0x7A).contains(unit) || (0x30...0x39).contains(unit)
    }

    private static func isWordScalar(_ scalar: Unicode.Scalar) -> Bool {
        ("a"..."z").contains(scalar) || ("0"..."9").contains(scalar)
    }

    private static func string<C: Collection>(_ units: C) -> String where C.Element == UInt16 {
        String(decoding: Array(units), as: UTF16.self)
    }

    /// The path without the slashes at its end, as Kotlin's `trimEnd('/')`.
    private static func trimmedSlashes(_ path: String) -> String {
        var text = path
        while text.hasSuffix("/") { text.removeLast() }
        return text
    }

    /// Kotlin compares strings by UTF-16 code unit.
    private static func utf16Less(_ a: String, _ b: String) -> Bool {
        a.utf16.lexicographicallyPrecedes(b.utf16)
    }

    /// The characters of `query` appear in `text` in order.
    private static func inOrder(_ query: String, _ text: String) -> Bool {
        let t = Array(text.utf16)
        var index = 0
        for unit in query.utf16 {
            while index < t.count, t[index] != unit { index += 1 }
            if index == t.count { return false }
            index += 1
        }
        return true
    }
}

/// Where a slash command comes from.
public enum AgentCommandSource: String, Sendable {
    case builtIn
    case project
    case user
    case plugin
}

/// One slash command an agent's CLI offers.
public struct AgentCommand: Equatable, Sendable {
    /// Without the `/`; a plugin's carries its name (`cloudflare:cf-cli`).
    public let name: String
    public let description: String
    /// What follows the command, as the CLI shows it (`<question>`); nil when nothing does.
    public let hint: String?
    /// Other names the CLI also takes (Claude Code's `/review` for `/code-review`).
    public let aliases: [String]
    public let source: AgentCommandSource
    /// The plugin that adds it.
    public let plugin: String?

    public init(
        _ name: String, _ description: String, hint: String? = nil, aliases: [String] = [],
        source: AgentCommandSource = .builtIn, plugin: String? = nil
    ) {
        self.name = name
        self.description = description
        self.hint = hint
        self.aliases = aliases
        self.source = source
        self.plugin = plugin
    }
}

public enum AgentCompletionKind: Sendable {
    case command
    case file
}

/// The word that would complete: `start..<end` in the text, and what is typed of it before the cursor.
public struct AgentCompletionToken: Equatable, Sendable {
    public let kind: AgentCompletionKind
    public let start: Int
    public let end: Int
    public let query: String

    public init(kind: AgentCompletionKind, start: Int, end: Int, query: String) {
        self.kind = kind
        self.start = start
        self.end = end
        self.query = query
    }
}

/// One row of the list.
public struct AgentCompletionItem: Equatable, Sendable {
    public enum Kind: Sendable {
        case command
        case file
        case folder
    }

    /// `/model`, `src/app.ts`, `src/`
    public let label: String
    /// A command's description; empty for a file.
    public let detail: String
    /// What replaces the word.
    public let insert: String
    public let kind: Kind
    /// Who added a command: `user`, `project` or a plugin's name; nil for the CLI's own.
    public let tag: String?
    /// What follows a command, as the CLI shows it (`[name]`, `<path>`).
    public let hint: String?

    public init(label: String, detail: String, insert: String, kind: Kind, tag: String? = nil, hint: String? = nil) {
        self.label = label
        self.detail = detail
        self.insert = insert
        self.kind = kind
        self.tag = tag
        self.hint = hint
    }

    /// Enter on this row sends the message as well, as Claude Code and Codex
    /// run a command picked from their menus with Enter; on a file Enter only
    /// completes.
    public var enterSends: Bool { kind == .command }

    /// A folder that keeps the list open inside it.
    public var opensFolder: Bool { kind == .folder && !insert.hasSuffix(" ") }
}

public struct AgentCompletionEdit: Equatable, Sendable {
    public let text: String
    public let cursor: Int

    public init(text: String, cursor: Int) {
        self.text = text
        self.cursor = cursor
    }
}

/// Commands that come from files on the server: the person's and the
/// project's commands and skills, and Claude Code's enabled plugins. One
/// `exec` lists them all; nothing is written.
public enum AgentCommandFiles {
    public static let doneMarker = "xf-done"

    /// A folder the CLI reads commands from.
    public struct Root: Equatable, Sendable {
        public let path: String
        public let documents: AgentDocumentKind
        public let source: AgentCommandSource
    }

    /// Where `home`'s CLI looks. Claude Code: its folder's `commands/` and
    /// `skills/`, and the project's `.claude/`. Grok Build also reads the
    /// person's `~/.claude` and `~/.agents/skills` (checked with Grok Build
    /// 1.0.92). Codex 0.172 and the Antigravity CLI 1.5 offer none.
    public static func roots(home: AgentHome, cwd: String?) -> [Root] {
        var folder = home.path
        while folder.hasSuffix("/") { folder.removeLast() }
        let login = (folder as NSString).deletingLastPathComponent
        var project = cwd
        while project?.hasSuffix("/") == true { project?.removeLast() }
        // A session started in the home folder has no project folder of its own.
        if let p = project, p.isEmpty || p + "/.claude" == folder || p + "/.grok" == folder { project = nil }
        var roots: [Root] = []
        func add(_ path: String, _ documents: AgentDocumentKind, _ source: AgentCommandSource) {
            if !roots.contains(where: { $0.path == path && $0.documents == documents }) {
                roots.append(Root(path: path, documents: documents, source: source))
            }
        }
        switch home.kind {
        case .claude:
            if let project {
                add(project + "/.claude/commands", .command, .project)
                add(project + "/.claude/skills", .skill, .project)
            }
            add(folder + "/commands", .command, .user)
            add(folder + "/skills", .skill, .user)
        case .grok:
            if let project {
                add(project + "/.claude/commands", .command, .project)
                add(project + "/.claude/skills", .skill, .project)
            }
            add(folder + "/commands", .command, .user)
            add(folder + "/skills", .skill, .user)
            add(login + "/.claude/commands", .command, .user)
            add(login + "/.claude/skills", .skill, .user)
            add(login + "/.agents/skills", .skill, .user)
        case .codex, .agy:
            break
        }
        return roots
    }

    /// Prints each file's front matter and first lines, and Claude Code's plugin records. Nil when there is nothing to list.
    public static func listCommand(home: AgentHome, cwd: String?) -> String? {
        let roots = roots(home: home, cwd: cwd)
        if roots.isEmpty { return nil }
        var lines: [String] = []
        for (index, root) in roots.enumerated() {
            lines.append("r=" + AgentShell.quote(root.path))
            lines.append(loop(root.documents) + #" [ -f "$f" ] || continue; echo "xf-doc \#(index) $f"; "# + head + "; echo; echo xf-end; done")
        }
        if home.kind == .claude {
            var folder = home.path
            while folder.hasSuffix("/") { folder.removeLast() }
            lines.append("h=" + AgentShell.quote(folder))
            lines.append(#"if [ -f "$h/settings.json" ]; then echo xf-settings; head -c 65536 "$h/settings.json"; echo; echo xf-settings-end; fi"#)
            // Each plugin's folder, from Claude Code's record of what is installed.
            lines.append(
                #"if [ -f "$h/plugins/installed_plugins.json" ]; then sed -n 's/.*"installPath"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$h/plugins/installed_plugins.json" | while IFS= read -r p; do echo "xf-plugin $p"; for f in "$p"/commands/*.md "$p"/skills/*/SKILL.md; do [ -f "$f" ] || continue; echo "xf-doc p $f"; "#
                    + head + "; echo; echo xf-end; done; done; fi"
            )
        }
        lines.append("echo \(doneMarker)")
        return AgentShell.posix(lines)
    }

    /// Nil when the output never reached the end marker.
    public static func parse(_ output: String, home: AgentHome, cwd: String?) -> [AgentCommand]? {
        let roots = roots(home: home, cwd: cwd)
        var out: [AgentCommand] = []
        var settingsLines: [String] = []
        var settings: String?
        var inSettings = false
        var plugin: String?
        var doc: (root: String, path: String)?
        var header: [String] = []
        var body: [String] = []
        var inBody = false
        var complete = false
        var pending: [(key: String, command: AgentCommand)] = []

        func finish() {
            guard let current = doc else { return }
            doc = nil
            let rootKey = current.root
            let path = current.path
            let document = AgentFrontmatterDocument(header: header, body: "")
            let excerpt = body.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            let hint = document.value("argument-hint").flatMap { $0.isEmpty ? nil : $0 }
            if rootKey == "p" {
                guard let folder = plugin else { return }
                let skill = (path as NSString).lastPathComponent == "SKILL.md"
                if skill, document.value("user-invocable")?.lowercased() == "false" { return }
                let summary = AgentDocuments.summarize(
                    kind: skill ? .skill : .command, agent: home.kind,
                    root: folder + (skill ? "/skills" : "/commands"), path: path, document: document, excerpt: excerpt
                )
                let (name, key) = pluginName(folder)
                pending.append((key, AgentCommand(
                    name + ":" + summary.name, summary.description ?? summary.excerpt ?? "",
                    hint: hint, source: .plugin, plugin: name
                )))
                return
            }
            guard let index = Int(rootKey), roots.indices.contains(index) else { return }
            let root = roots[index]
            if root.documents == .skill, document.value("user-invocable")?.lowercased() == "false" { return }
            let summary = AgentDocuments.summarize(
                kind: root.documents, agent: home.kind, root: root.path, path: path, document: document, excerpt: excerpt
            )
            out.append(AgentCommand(summary.name, summary.description ?? summary.excerpt ?? "", hint: hint, source: root.source))
        }

        // By scalar: Swift's split keeps "\r\n", one Character, in one piece.
        for raw in output.components(separatedBy: "\n") {
            let line = raw.hasSuffix("\r") ? String(raw.dropLast()) : raw
            if inSettings {
                if line == "xf-settings-end" {
                    inSettings = false
                    settings = settingsLines.joined(separator: "\n")
                } else {
                    settingsLines.append(line)
                }
                continue
            }
            if line == doneMarker, doc == nil {
                complete = true
            } else if line == "xf-settings", doc == nil {
                inSettings = true
            } else if line.hasPrefix("xf-plugin "), doc == nil {
                plugin = String(line.dropFirst("xf-plugin ".count))
            } else if line.hasPrefix("xf-doc ") {
                finish()
                let rest = String(line.dropFirst("xf-doc ".count))
                if let space = rest.firstIndex(of: " "), space != rest.startIndex {
                    doc = (String(rest[..<space]), String(rest[rest.index(after: space)...]))
                }
                header = []
                body = []
                inBody = false
            } else if line == "xf-end", doc != nil {
                finish()
            } else if doc != nil {
                if line == "xf-body", !inBody {
                    inBody = true
                } else if inBody {
                    body.append(line)
                } else {
                    header.append(line)
                }
            }
        }
        guard complete else { return nil }
        let enabled = enabledPlugins(settings)
        for (key, command) in pending where enabled.contains(key) { out.append(command) }
        return out
    }

    /// A plugin's name and its key in `enabledPlugins` (`name@marketplace`),
    /// from where Claude Code put it: `plugins/cache/<marketplace>/<name>/<version>`.
    static func pluginName(_ folder: String) -> (name: String, key: String) {
        let parts = folder.split(separator: "/").map(String.init)
        let name = parts.count >= 2 ? parts[parts.count - 2] : (parts.last ?? "")
        let marketplace = parts.count >= 3 ? parts[parts.count - 3] : ""
        return (name, name + "@" + marketplace)
    }

    /// The plugins `settings.json` turns on.
    static func enabledPlugins(_ settings: String?) -> Set<String> {
        guard let data = settings?.data(using: .utf8),
              let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let map = root["enabledPlugins"] as? [String: Any]
        else { return [] }
        return Set(map.compactMap { key, value in (value as? Bool) == true ? key : nil })
    }

    private static func loop(_ documents: AgentDocumentKind) -> String {
        switch documents {
        // Skills synced from the account sit one level deeper, under `synced/<account>/`.
        case .skill: #"for f in "$r"/*/SKILL.md "$r"/synced/*/*/SKILL.md; do"#
        default: #"find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"#
        }
    }

    /// The front matter and the first lines of `$f`, as the Setup lists read them.
    private static let head =
        #"awk 'NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=1) exit }' "$f" 2>/dev/null | head -c 8192"#
}

/// The files `@` offers, from the session's folder on the server: Git's list
/// where the folder is in a repository (tracked files and new ones it doesn't
/// ignore), else ripgrep's, else `find`, filtered there by the letters typed
/// so only a short list comes back. An empty word lists the folder itself.
public enum AgentFileSearch {
    public static let doneMarker = "xf-done"

    /// The most lines the server sends back for one word.
    public static let most = 3000

    public static func command(cwd: String, query: String) -> String {
        var lines: [String] = [AgentShell.pathExport]
        lines.append("cd " + AgentShell.quote(cwd) + " 2>/dev/null || { echo \(doneMarker); exit 0; }")
        if query.isEmpty {
            lines.append("ls -1Ap 2>/dev/null | head -n \(most)")
        } else {
            lines.append(
                "{ if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then git ls-files -co --exclude-standard 2>/dev/null; "
                    + "elif command -v rg >/dev/null 2>&1; then rg --files --hidden --max-depth 8 -g '!.git' 2>/dev/null; "
                    + #"else find . -maxdepth 8 -type f ! -path '*/.git/*' 2>/dev/null | sed 's|^\./||'; fi; } | "#
                    + "grep -i -e " + AgentShell.quote(pattern(query)) + " | head -n \(most)"
            )
        }
        lines.append("echo \(doneMarker)")
        return AgentShell.posix(lines)
    }

    /// The paths, relative to the folder; nil when the output never reached the end marker.
    public static func parse(_ output: String) -> [String]? {
        let lines = output.components(separatedBy: "\n").map { $0.hasSuffix("\r") ? String($0.dropLast()) : $0 }
        guard let end = lines.lastIndex(of: doneMarker) else { return nil }
        return lines[..<end].filter { !$0.isEmpty }
    }

    /// The paths for `query` out of what the server listed for `listedFor`, or
    /// nil when that listing can't tell and the server is asked again. A word
    /// typed on from one listed whole holds its letters in order in what the
    /// shorter word's held, as `grep -i` takes them. The empty word lists only
    /// the folder's top level, and a listing cut at `most` lines may lack some.
    public static func narrowed(listedFor: String, paths: [String], query: String) -> [String]? {
        if listedFor == query { return paths }
        guard !listedFor.isEmpty, query.hasPrefix(listedFor), paths.count < most else { return nil }
        let letters = Array(query.lowercased().unicodeScalars)
        return paths.filter { path in
            var rest = Substring(path.lowercased()).unicodeScalars[...]
            for letter in letters {
                guard let at = rest.firstIndex(of: letter) else { return false }
                rest = rest[rest.index(after: at)...]
            }
            return true
        }
    }

    /// A basic regular expression for the letters of `query` in order, with
    /// anything between them (`a.b` becomes `a.*\..*b`).
    static func pattern(_ query: String) -> String {
        query.unicodeScalars.map { scalar -> String in
            let char = String(scalar)
            return ".[]*^$\\".unicodeScalars.contains(scalar) ? "\\" + char : char
        }.joined(separator: ".*")
    }
}
