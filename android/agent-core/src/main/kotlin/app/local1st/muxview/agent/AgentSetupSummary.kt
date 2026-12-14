package app.local1st.muxview.agent

import app.local1st.muxview.ffi.codexConfigEditable
import app.local1st.muxview.ffi.codexConfigKeys
import app.local1st.muxview.ffi.codexConfigSetting
import app.local1st.muxview.ffi.codexConfigValue
import app.local1st.muxview.ffi.setupCommand
import app.local1st.muxview.ffi.setupParse


/**
 * What the Setup tab shows next to its rows, read with one `exec`: how many
 * skills, subagents, commands, notes and rules there are, the settings file,
 * and the installed plugins.
 */
data class AgentSetupSummary(
    val counts: Map<AgentDocumentKind, Int> = emptyMap(),
    /** Skills synced from the account (Claude Code), counted apart: they are read only. */
    val syncedSkills: Int = 0,
    /** `settings.json` (Claude Code) or `config.toml` (Codex), as written. */
    val settings: ByteArray? = null,
    /** `plugins/installed_plugins.json` (Claude Code). */
    val installedPlugins: ByteArray? = null,
    /** Codex reads `AGENTS.override.md` instead of `AGENTS.md` when it has text. */
    val codexOverride: Boolean = false,
    /** Codex's plugins, as installed under `plugins/cache`. */
    val codexPlugins: List<CodexPlugin> = emptyList(),
) {
    fun count(kind: AgentDocumentKind): Int = counts[kind] ?: 0

    override fun equals(other: Any?): Boolean =
        other is AgentSetupSummary &&
            other.counts == counts &&
            other.syncedSkills == syncedSkills &&
            other.settings contentEquals settings &&
            other.installedPlugins contentEquals installedPlugins &&
            other.codexOverride == codexOverride &&
            other.codexPlugins == codexPlugins

    override fun hashCode(): Int {
        var result = counts.hashCode()
        result = 31 * result + syncedSkills
        result = 31 * result + settings.contentHashCode()
        result = 31 * result + installedPlugins.contentHashCode()
        result = 31 * result + codexOverride.hashCode()
        return 31 * result + codexPlugins.hashCode()
    }

    override fun toString(): String =
        "AgentSetupSummary(counts=$counts, syncedSkills=$syncedSkills, " +
            "settings=${settings?.toString(Charsets.UTF_8)}, installedPlugins=${installedPlugins?.toString(Charsets.UTF_8)}, " +
            "codexOverride=$codexOverride, codexPlugins=$codexPlugins)"

    companion object {
        /** The one command that reads a home's summary. */
        fun command(home: AgentHome): String = setupCommand(home.toFfi())

        /** The summary in what that command printed; null when it was cut short. */
        fun parse(output: String): AgentSetupSummary? = setupParse(output)?.let { read ->
            AgentSetupSummary(
                counts = read.counts.associateTo(LinkedHashMap()) { it.kind.toKind() to it.count },
                syncedSkills = read.syncedSkills,
                settings = read.settings,
                installedPlugins = read.installedPlugins,
                codexOverride = read.codexOverride,
                codexPlugins = read.codexPlugins.map {
                    CodexPlugin(it.name, it.displayName, it.summary, it.version, it.marketplace, it.folder)
                },
            )
        }
    }
}

/**
 * A plugin Codex installed, from its `.codex-plugin/plugin.json` (read by
 * Muxview's Rust core). Codex manages them itself (`/plugins`); the Setup tab
 * lists them.
 */
data class CodexPlugin(
    /** `name` in the manifest. */
    val name: String,
    /** `interface.displayName`, else the name. */
    val displayName: String,
    /** `interface.shortDescription`, else `description`. */
    val summary: String?,
    val version: String?,
    /** The marketplace folder it came from (`openai-curated-remote`). */
    val marketplace: String,
    /** The plugin's folder, the version's one. */
    val folder: String,
)

/**
 * The top-level keys of Codex's `config.toml` that the Setup tab edits:
 * `model`, `approval_policy` and `sandbox_mode`. Only the key's own line is
 * touched; tables, comments and every other key stay as written.
 */
object CodexConfigToml {
    private val keys by lazy { codexConfigKeys() }

    val MODEL: String get() = keys.model
    val APPROVAL_POLICY: String get() = keys.approvalPolicy
    val SANDBOX_MODE: String get() = keys.sandboxMode

    /** `approval_policy` values, as Codex writes them. */
    val APPROVAL_POLICIES: List<String> get() = keys.approvalPolicies

    /** `sandbox_mode` values, as Codex writes them. */
    val SANDBOX_MODES: List<String> get() = keys.sandboxModes

    /** Whether [key] can be set in [text] without losing anything. */
    fun editable(key: String, text: String): Boolean = codexConfigEditable(key, text)

    /** A top-level string value; null when the key is missing or not a plain string. */
    fun value(key: String, text: String): String? = codexConfigValue(key, text)

    /** [text] with [key] set to [value], or taken out when null. */
    fun setting(key: String, value: String?, text: String): String = codexConfigSetting(key, value, text)
}
