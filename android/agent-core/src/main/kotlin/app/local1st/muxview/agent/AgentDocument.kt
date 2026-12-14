package app.local1st.muxview.agent

import app.local1st.muxview.ffi.FfiFrontmatterDocument
import app.local1st.muxview.ffi.documentItemPath
import app.local1st.muxview.ffi.documentKindClaudeFolder
import app.local1st.muxview.ffi.documentKindInfo
import app.local1st.muxview.ffi.documentsConstants
import app.local1st.muxview.ffi.documentsListCommand
import app.local1st.muxview.ffi.documentsNameProblem
import app.local1st.muxview.ffi.documentsNewLocation
import app.local1st.muxview.ffi.documentsNewText
import app.local1st.muxview.ffi.documentsParseList
import app.local1st.muxview.ffi.documentsSummarize
import app.local1st.muxview.ffi.frontmatterEncode

/**
 * A Markdown file with YAML front matter: how skills, subagents, commands
 * and memory notes are written. Only single-value keys are read and written;
 * everything else in the front matter stays exactly as written. The reading
 * and writing are Muxview's Rust core (`AgentFrontmatterDocument`); [copy]
 * gives an independent document.
 */
class AgentFrontmatterDocument private constructor(internal val native: FfiFrontmatterDocument) {
    constructor(header: List<String>? = null, gap: String = "", body: String = "") :
        this(FfiFrontmatterDocument(header, gap, body))

    /** Reads a file's text. */
    constructor(text: String) : this(FfiFrontmatterDocument.fromText(text))

    /** The front matter's lines without the fences; null when the file has none. */
    var header: List<String>?
        get() = native.header()
        set(value) = native.setHeader(value)

    /** The blank lines between the front matter and the body. */
    var gap: String
        get() = native.gap()
        set(value) = native.setGap(value)

    var body: String
        get() = native.body()
        set(value) = native.setBody(value)

    /** The file's text, with the line breaks it was read with. */
    val text: String get() = native.text()

    fun copy(): AgentFrontmatterDocument = AgentFrontmatterDocument(native.copy())

    /** A single-value key's value, unquoted; null when it is missing or not a single value. */
    fun value(key: String): String? = native.value(key)

    /** Sets [key] to [value], or takes it out when null, leaving every other line as it was. */
    fun set(key: String, value: String?) = native.set(key, value)

    override fun equals(other: Any?): Boolean = other is AgentFrontmatterDocument && other.native == native

    override fun hashCode(): Int = native.hashCode()

    override fun toString(): String = native.toString()

    companion object {
        /** [value] as a header line writes it: quoted when YAML would read it as something else. */
        fun encode(value: String): String = frontmatterEncode(value)
    }
}

// The kinds of documents

/** Front-matter files under an agent's folder that the Setup tab edits as forms. */
enum class AgentDocumentKind(val rawValue: String) {
    /** `skills/<name>/SKILL.md` */
    SKILL("skill"),

    /** `agents/<name>.md` (Claude Code) */
    SUBAGENT("subagent"),

    /** `commands/**/<name>.md` (Claude Code, the older form of a skill) */
    COMMAND("command"),

    /**
     * `projects/<project>/memory/<note>.md` (Claude Code's auto memory);
     * `memories/**/*.md` (the memories Codex writes from past threads)
     */
    MEMORY("memory"),

    /** `rules/**/<name>.md` (Claude Code) */
    RULE("rule"),
    ;

    /** Folder under the agent's home. */
    fun folder(agent: AgentKind): String = documentKindInfo(toFfi(), agent.toFfi()).folder

    /** Folder under Claude Code's home. */
    val folder: String get() = documentKindClaudeFolder(toFfi())

    /**
     * New ones can be made from the app. Commands became skills, and
     * memory notes and rules are Claude Code's to write.
     */
    val canCreate: Boolean get() = documentKindInfo(toFfi(), AgentKind.CLAUDE.toFfi()).canCreate

    /** The front matter carries the name and the file is named after it. */
    val namesFile: Boolean get() = documentKindInfo(toFfi(), AgentKind.CLAUDE.toFfi()).namesFile

    fun available(agent: AgentKind): Boolean = documentKindInfo(toFfi(), agent.toFfi()).available

    companion object {
        fun fromRawValue(raw: String): AgentDocumentKind? = entries.firstOrNull { it.rawValue == raw }
    }
}

/** One document as the lists show it. */
data class AgentDocumentSummary(
    val kind: AgentDocumentKind,
    /** The Markdown file. */
    val path: String,
    val name: String,
    val description: String?,
    /** The first lines of the text, for files without a description. */
    val excerpt: String?,
    /** Kept in step from elsewhere (a skill synced from the account); shown, not edited. */
    val readOnly: Boolean,
    /** Memory: the project folder the note belongs to. Commands: the namespace. */
    val group: String?,
) {
    val id: String get() = path

    /** What the item is on disk: a skill is its folder, the rest their file. */
    val itemPath: String get() = documentItemPath(toFfi())
}

/** The documents of one kind under a home: listed with one `exec`, made new from a name. */
object AgentDocuments {
    private val constants by lazy { documentsConstants() }

    val DONE_MARKER: String get() = constants.doneMarker

    /** Front matter and a few lines of text per file are enough for a list. */
    internal val HEAD_BYTES: Int get() = constants.headBytes

    /** Prints, per file, its path, its front matter and its first three non-blank lines. */
    fun listCommand(kind: AgentDocumentKind, home: AgentHome): String = documentsListCommand(kind.toFfi(), home.toFfi())

    /** Null when the output never reached the end marker. */
    fun parseList(output: String, kind: AgentDocumentKind, home: AgentHome): List<AgentDocumentSummary>? =
        documentsParseList(output, kind.toFfi(), home.toFfi())?.map { it.toSummary() }

    /** A document's summary from its front matter and first lines; [root] is the folder of its kind. */
    internal fun summarize(
        kind: AgentDocumentKind,
        agent: AgentKind = AgentKind.CLAUDE,
        root: String,
        path: String,
        document: AgentFrontmatterDocument,
        excerpt: List<String>,
    ): AgentDocumentSummary =
        documentsSummarize(kind.toFfi(), agent.toFfi(), root, path, document.native, excerpt).toSummary()

    /** What is wrong with [name] for a new document; null when nothing is. */
    fun nameProblem(name: String, kind: AgentDocumentKind): String? = documentsNameProblem(name, kind.toFfi())

    /** Where a new document goes: the folder to create and the file in it. */
    data class Location(val folder: String, val file: String)

    fun newLocation(kind: AgentDocumentKind, home: AgentHome, name: String): Location =
        documentsNewLocation(kind.toFfi(), home.toFfi(), name).let { Location(it.folder, it.file) }

    /** The text of a new skill or subagent. */
    fun newText(kind: AgentDocumentKind, name: String, description: String, body: String): String =
        documentsNewText(kind.toFfi(), name, description, body)
}
