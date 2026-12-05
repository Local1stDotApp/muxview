package app.local1st.muxview.agent

import java.io.IOException

/**
 * The permission part of Claude Code's `settings.json`, edited as a form:
 * the default mode and the allow / deny rules. Everything else in the file
 * is carried through untouched.
 */
data class AgentPermissions(
    /**
     * `permissions.defaultMode` as written; null when the file does not set it.
     * A value the form does not know (a newer mode) is kept, not replaced.
     */
    val mode: String? = null,
    val allow: List<String> = emptyList(),
    val deny: List<String> = emptyList(),
) {
    /** Reads the form's fields. An empty file is an empty settings object. */
    @Throws(IOException::class)
    constructor(settings: ByteArray) : this(block = AgentSettingsJson.read(settings)["permissions"] as? Map<*, *>)

    private constructor(block: Map<*, *>?) : this(
        mode = block?.get("defaultMode") as? String,
        allow = (block?.get("allow") as? List<*>)?.filterIsInstance<String>() ?: emptyList(),
        deny = (block?.get("deny") as? List<*>)?.filterIsInstance<String>() ?: emptyList(),
    )

    /**
     * The rows to offer. Null is "not set": the key is left out and Claude
     * Code starts in its own default, which depends on its version (Auto in
     * a terminal since 2.1.283), so the form does not name one for it. The
     * file's own mode is added when it is one the form does not know.
     */
    val offeredModes: List<String?>
        get() {
            val known = listOf<String?>(null) + KNOWN_MODES
            val selected = selectedMode
            return if (selected == null || selected in KNOWN_MODES) known else known + selected
        }

    /** The row that stands for the file's mode. */
    val selectedMode: String? get() = if (mode == "manual") "default" else mode

    /**
     * Writes the fields back into `settings`, which is read again at save
     * time so a change made on the server in between is not lost. Keys are
     * sorted, so saving twice gives the same file.
     */
    @Throws(IOException::class)
    fun applying(to: ByteArray): ByteArray {
        val root = AgentSettingsJson.read(to)
        val permissions = LinkedHashMap<String, Any?>()
        (root["permissions"] as? Map<*, *>)?.forEach { (key, value) -> permissions[key as String] = value }
        if (mode != null) {
            permissions["defaultMode"] = mode
        } else {
            permissions.remove("defaultMode")
        }
        set(allow, "allow", permissions)
        set(deny, "deny", permissions)
        if (permissions.isEmpty()) {
            root.remove("permissions")
        } else {
            root["permissions"] = permissions
        }
        return AgentSettingsJson.data(root)
    }

    private fun set(rules: List<String>, key: String, permissions: MutableMap<String, Any?>) {
        if (rules.isEmpty()) {
            permissions.remove(key)
        } else {
            permissions[key] = rules
        }
    }

    companion object {
        /**
         * Modes the form offers. The raw values are Claude Code's own; it calls
         * "default" Manual and also accepts "manual" for it.
         */
        val KNOWN_MODES: List<String> = listOf("default", "acceptEdits", "plan", "auto")

        /** A rule as typed: trimmed, and null when empty or already listed. */
        fun cleaned(rule: String, existing: List<String>): String? {
            val trimmed = rule.trim(AgentText::isSpaceOrNewline)
            return if (trimmed.isEmpty() || trimmed in existing) null else trimmed
        }
    }
}
