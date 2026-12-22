package app.local1st.muxview.agent

import app.local1st.muxview.ffi.AgentKindInfo
import app.local1st.muxview.ffi.agentKinds

/**
 * A coding agent whose home folder XFiles opens as an app instead of a tree
 * of files. What each one is called and where it keeps its files comes from
 * the Rust core, read once.
 */
enum class AgentKind(val rawValue: String) {
    CLAUDE("claude"),
    CODEX("codex"),

    /** xAI's Grok Build CLI (`grok`). */
    GROK("grok"),

    /** Google's Antigravity CLI (`agy`). */
    AGY("agy"),
    ;

    // The core lists every kind this enum has (AgentKindTest checks it).
    private val info: AgentKindInfo get() = infos.getValue(this)

    /**
     * The agent's own folder, relative to the login's home directory. The
     * Antigravity CLI keeps its own inside `~/.gemini`, which it shares with
     * Google's other tools.
     */
    val folderName: String get() = info.folderName

    /** The folder's own name, the last part of [folderName]. */
    val folderLeafName: String get() = folderName.substringAfterLast('/')

    /** Product name; not translated. */
    val displayName: String get() = info.displayName

    /** Who speaks in a conversation; not translated. */
    val speakerName: String get() = info.speakerName

    /** The command that starts the agent. */
    val binaryName: String get() = info.binaryName

    /** The agent's own instructions file in its home folder. */
    val instructionsFileName: String get() = info.instructionsFileName

    /**
     * Where the instructions file is, for the agent at [home]. The
     * Antigravity CLI reads `~/.gemini/GEMINI.md`, next to its folder, as the
     * Antigravity app does.
     */
    fun instructionsPath(home: String): String {
        val folder = if (this == AGY) home.trimEnd('/').substringBeforeLast('/') else home.trimEnd('/')
        return "$folder/$instructionsFileName"
    }

    val settingsFileName: String get() = info.settingsFileName

    companion object {
        private val infos: Map<AgentKind, AgentKindInfo> by lazy {
            agentKinds().mapNotNull { info -> fromRawValue(info.rawValue)?.let { it to info } }.toMap()
        }

        fun fromRawValue(rawValue: String): AgentKind? = entries.firstOrNull { it.rawValue == rawValue }

        /**
         * The kind whose folder is named [forFolderName], the folder's own
         * name (not a path). A cheap first check; the store says whether the
         * folder at that path is the agent's.
         */
        fun kind(forFolderName: String): AgentKind? = entries.firstOrNull { it.folderLeafName == forFolderName }
    }
}

/** Where an agent lives on one server. */
data class AgentHome(
    val kind: AgentKind,
    /** Absolute path of the folder, e.g. `/home/dev/.claude`. */
    val path: String,
    /** Whether the agent's command is on PATH, so a new session can start. */
    val binaryInstalled: Boolean,
) {
    /**
     * The login's home folder, which holds the agent's. The Antigravity CLI's is
     * two folders down (`~/.gemini/antigravity-cli`), so the folder right above
     * it is not home.
     */
    val loginHome: String
        get() {
            val suffix = "/" + kind.folderName
            return if (path.endsWith(suffix)) path.removeSuffix(suffix).ifEmpty { "/" } else AgentPath.deletingLastComponent(path)
        }
}

/** What the agent check found on a server. */
data class AgentServer(
    /** The agents' folders. */
    val homes: List<AgentHome>,
    /** Rex is installed, so its terminals' agents can be reached without Herdr. */
    val rex: Boolean,
)

/** The login shell agents run in. */
object AgentShell {
    /**
     * The PATH a login shell gets before an agent command runs; a client's
     * terminal uses the same one, so both find the same programs.
     */
    val PATH_EXPORT: String get() = herdrCoreConstants.pathExport
}

/** How the agent screens show a path. */
object AgentDisplay {
    /**
     * The path between Unicode left-to-right isolate marks. A path reads left
     * to right in every language; without them, an Arabic or Hebrew line moves
     * the leading "~/." to its far end ("claude./~").
     */
    fun path(path: String): String = "\u2066" + path + "\u2069"
}
