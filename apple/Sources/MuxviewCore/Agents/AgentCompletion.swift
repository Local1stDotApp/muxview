import Foundation
import MuxviewFFI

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
    public static let limit = Int(completionLimit())

    /// The word at `cursor` that would complete, or nil. A command is the
    /// first word of a message that starts with `/`, while the cursor is in
    /// it; a file is a word that starts with `@`, from just after the `@`.
    public static func token(text: String, cursor: Int) -> AgentCompletionToken? {
        completionToken(text: text, cursor: Int32(clamping: cursor)).map(AgentCompletionToken.init)
    }

    /// The commands `kind`'s CLI offers by itself, in its menu's order.
    public static func builtIn(_ kind: AgentKind) -> [AgentCommand] {
        completionBuiltIn(kind: kind.ffi).map(AgentCommand.init)
    }

    /// The CLI's own commands, then those from files: the project's, the
    /// person's, the plugins'. A name comes once, the first one found, as the
    /// CLI runs one command per name.
    public static func merged(_ kind: AgentKind, custom: [AgentCommand]) -> [AgentCommand] {
        completionMerged(kind: kind.ffi, custom: custom.map(\.ffi)).map(AgentCommand.init)
    }

    /// The commands that match `query` (the word after the `/`), best first,
    /// ranked as the agent's own menu ranks them.
    public static func commandItems(
        _ commands: [AgentCommand], query: String, kind: AgentKind, limit: Int = limit
    ) -> [AgentCompletionItem] {
        completionCommandItems(commands: commands.map(\.ffi), query: query, kind: kind.ffi, limit: Int32(clamping: limit))
            .map(AgentCompletionItem.init)
    }

    /// The files and folders that match `query`, best first. `paths` are
    /// relative, a folder with a `/` after it.
    public static func fileItems(
        _ paths: [String], query: String, kind: AgentKind, limit: Int = limit
    ) -> [AgentCompletionItem] {
        completionFileItems(paths: paths, query: query, kind: kind.ffi, limit: Int32(clamping: limit))
            .map(AgentCompletionItem.init)
    }

    /// How near `text` is to `query` when the letters are in order but
    /// apart; nil when they aren't all there.
    static func nearScore(query: String, text: String) -> Double? {
        completionNearScore(query: query, text: text)
    }

    /// The text with `item` in place of `token`, and where the cursor goes:
    /// after the item and the space that ends it. A space already after the
    /// word is not doubled.
    public static func apply(text: String, token: AgentCompletionToken, item: AgentCompletionItem) -> AgentCompletionEdit {
        let edit = completionApply(text: text, token: token.ffi, item: item.ffi)
        return AgentCompletionEdit(text: edit.text, cursor: Int(edit.cursor))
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

// The completion records as they cross to the Rust core and back; the
// core's own types have the same names there, so they go by MuxviewFFI.

extension AgentKind {
    var ffi: FfiAgentKind {
        switch self {
        case .claude: .claude
        case .codex: .codex
        case .grok: .grok
        case .agy: .agy
        }
    }
}

extension AgentCommand {
    init(_ command: MuxviewFFI.AgentCommand) {
        let source: AgentCommandSource = switch command.source {
        case .builtIn: .builtIn
        case .project: .project
        case .user: .user
        case .plugin: .plugin
        }
        self.init(
            command.name, command.description, hint: command.hint,
            aliases: command.aliases, source: source, plugin: command.plugin
        )
    }

    var ffi: MuxviewFFI.AgentCommand {
        let source: MuxviewFFI.AgentCommandSource = switch self.source {
        case .builtIn: .builtIn
        case .project: .project
        case .user: .user
        case .plugin: .plugin
        }
        return MuxviewFFI.AgentCommand(
            name: name, description: description, hint: hint, aliases: aliases, source: source, plugin: plugin
        )
    }
}

extension AgentCompletionToken {
    init(_ token: MuxviewFFI.AgentCompletionToken) {
        self.init(kind: token.kind == .command ? .command : .file, start: Int(token.start), end: Int(token.end), query: token.query)
    }

    var ffi: MuxviewFFI.AgentCompletionToken {
        MuxviewFFI.AgentCompletionToken(
            kind: kind == .command ? .command : .file,
            start: Int32(clamping: start), end: Int32(clamping: end), query: query
        )
    }
}

extension AgentCompletionItem {
    init(_ item: MuxviewFFI.AgentCompletionItem) {
        let kind: Kind = switch item.kind {
        case .command: .command
        case .file: .file
        case .folder: .folder
        }
        self.init(label: item.label, detail: item.detail, insert: item.insert, kind: kind, tag: item.tag, hint: item.hint)
    }

    var ffi: MuxviewFFI.AgentCompletionItem {
        let kind: MuxviewFFI.AgentCompletionItemKind = switch self.kind {
        case .command: .command
        case .file: .file
        case .folder: .folder
        }
        return MuxviewFFI.AgentCompletionItem(label: label, detail: detail, insert: insert, kind: kind, tag: tag, hint: hint)
    }
}
