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

}

public struct AgentCompletionEdit: Equatable, Sendable {
    public let text: String
    public let cursor: Int

    public init(text: String, cursor: Int) {
        self.text = text
        self.cursor = cursor
    }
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
