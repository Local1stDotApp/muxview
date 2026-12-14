package app.local1st.muxview.agent

import app.local1st.muxview.ffi.permissionsApplying
import app.local1st.muxview.ffi.permissionsCleaned
import app.local1st.muxview.ffi.permissionsKnownModes
import app.local1st.muxview.ffi.permissionsOfferedModes
import app.local1st.muxview.ffi.permissionsRead
import app.local1st.muxview.ffi.permissionsSelectedMode
import java.io.IOException
import app.local1st.muxview.ffi.AgentPermissions as FfiAgentPermissions

/**
 * The permission part of Claude Code's `settings.json`, edited as a form:
 * the default mode and the allow / deny rules. Everything else in the file
 * is carried through untouched. The reading and the edits are Muxview's
 * Rust core (`AgentPermissions`).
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
    constructor(settings: ByteArray) : this(settingsCall { permissionsRead(settings) })

    private constructor(read: FfiAgentPermissions) : this(read.mode, read.allow, read.deny)

    private val ffi: FfiAgentPermissions get() = FfiAgentPermissions(mode, allow, deny)

    /**
     * The rows to offer. Null is "not set": the key is left out and Claude
     * Code starts in its own default, which depends on its version. The
     * file's own mode is added when it is one the form does not know.
     */
    val offeredModes: List<String?> get() = permissionsOfferedModes(ffi)

    /** The row that stands for the file's mode. */
    val selectedMode: String? get() = permissionsSelectedMode(ffi)

    /**
     * Writes the fields back into `settings`, which is read again at save
     * time so a change made on the server in between is not lost. Keys are
     * sorted, so saving twice gives the same file.
     */
    @Throws(IOException::class)
    fun applying(to: ByteArray): ByteArray = settingsCall { permissionsApplying(ffi, to) }

    companion object {
        /**
         * Modes the form offers. The raw values are Claude Code's own; it calls
         * "default" Manual and also accepts "manual" for it.
         */
        val KNOWN_MODES: List<String> by lazy { permissionsKnownModes() }

        /** A rule as typed: trimmed, and null when empty or already listed. */
        fun cleaned(rule: String, existing: List<String>): String? = permissionsCleaned(rule, existing)
    }
}
