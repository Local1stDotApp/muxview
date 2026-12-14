import Foundation
import MuxviewFFI

/// A Markdown file with YAML front matter: how skills, subagents, commands
/// and memory notes are written. Only single-value keys are read and written;
/// everything else in the front matter stays exactly as written. The reading
/// and writing are Muxview's Rust core (`AgentFrontmatterDocument`); a copy
/// is made on the first change, as Swift's own values do.
public struct AgentFrontmatterDocument: Equatable, Sendable {
    private(set) var native: FfiFrontmatterDocument

    public init(header: [String]? = nil, gap: String = "", body: String = "") {
        native = FfiFrontmatterDocument(header: header, gap: gap, body: body)
    }

    public init(text: String) {
        native = FfiFrontmatterDocument.fromText(text: text)
    }

    /// The lines between the two `---` fences, as written; nil when the file has none.
    public var header: [String]? {
        get { native.header() }
        set { owned().setHeader(header: newValue) }
    }

    /// The blank lines between the front matter and the text, as written. A
    /// form shows `body` without them, and they are written back unchanged.
    public var gap: String {
        get { native.gap() }
        set { owned().setGap(gap: newValue) }
    }

    public var body: String {
        get { native.body() }
        set { owned().setBody(body: newValue) }
    }

    /// The file as it is written back.
    public var text: String { native.text() }

    /// A key's value when it is a single string: plain, quoted, folded or
    /// literal. Nil when the key is missing or holds a list or a map.
    public func value(_ key: String) -> String? { native.value(key: key) }

    /// Sets a single-line value, or removes the key when `value` is nil.
    /// `name` leads the front matter and `description` follows it.
    public mutating func set(_ key: String, to value: String?) {
        owned().set(key: key, value: value)
    }

    /// Plain when YAML reads it back unchanged, double-quoted otherwise.
    static func encode(_ value: String) -> String { frontmatterEncode(value: value) }

    public static func == (lhs: Self, rhs: Self) -> Bool { lhs.native == rhs.native }

    /// The core's document, copied first when another value shares it.
    private mutating func owned() -> FfiFrontmatterDocument {
        if !isKnownUniquelyReferenced(&native) { native = native.copy() }
        return native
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
    public func folder(for agent: AgentKind) -> String { documentKindInfo(kind: ffi, agent: agent.ffi).folder }

    /// Folder under Claude Code's home.
    public var folder: String { documentKindClaudeFolder(kind: ffi) }

    /// New ones can be made from the app. Commands became skills, and
    /// memory notes and rules are Claude Code's to write.
    public var canCreate: Bool { documentKindInfo(kind: ffi, agent: .claude).canCreate }

    /// The front matter carries the name and the file is named after it.
    public var namesFile: Bool { documentKindInfo(kind: ffi, agent: .claude).namesFile }

    public func available(for agent: AgentKind) -> Bool { documentKindInfo(kind: ffi, agent: agent.ffi).available }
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
    public var itemPath: String { documentItemPath(summary: ffi) }
}

/// The documents of one kind under a home: listed with one `exec`, made new
/// from a name. The commands and their reading are Muxview's Rust core
/// (`AgentDocuments`).
public enum AgentDocuments {
    private static let constants = documentsConstants()

    public static let doneMarker = constants.doneMarker
    /// Front matter and a few lines of text per file are enough for a list.
    static let headBytes = Int(constants.headBytes)

    /// Prints, per file, its path, its front matter and its first three non-blank lines.
    public static func listCommand(kind: AgentDocumentKind, home: AgentHome) -> String {
        documentsListCommand(kind: kind.ffi, home: home.ffi)
    }

    /// Nil when the output never reached the end marker.
    public static func parseList(_ output: String, kind: AgentDocumentKind, home: AgentHome) -> [AgentDocumentSummary]? {
        documentsParseList(output: output, kind: kind.ffi, home: home.ffi)?.map(AgentDocumentSummary.init)
    }

    /// A document's summary from its front matter and first lines; `root`
    /// is the folder of its kind.
    static func summarize(
        kind: AgentDocumentKind,
        agent: AgentKind = .claude,
        root: String,
        path: String,
        document: AgentFrontmatterDocument,
        excerpt: [String]
    ) -> AgentDocumentSummary {
        AgentDocumentSummary(documentsSummarize(
            kind: kind.ffi, agent: agent.ffi, root: root, path: path, document: document.native, excerpt: excerpt
        ))
    }

    /// Why `name` cannot be a new skill's or subagent's name, as a string key; nil when it can.
    /// Lowercase letters, digits and hyphens: what both Claude Code and Codex accept,
    /// and what makes a safe folder or file name on any server.
    public static func nameProblem(_ name: String, kind: AgentDocumentKind) -> String? {
        documentsNameProblem(name: name, kind: kind.ffi)
    }

    /// Where a new document goes: the folder to create and the file in it.
    public static func newLocation(kind: AgentDocumentKind, home: AgentHome, name: String) -> (folder: String, file: String) {
        let location = documentsNewLocation(kind: kind.ffi, home: home.ffi, name: name)
        return (location.folder, location.file)
    }

    /// The text of a new skill or subagent.
    public static func newText(kind: AgentDocumentKind, name: String, description: String, body: String) -> String {
        documentsNewText(kind: kind.ffi, name: name, description: description, body: body)
    }
}
