package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.toThrowable
import app.local1st.muxview.ffi.FfiClaudeSettings
import app.local1st.muxview.ffi.FfiException
import app.local1st.muxview.ffi.claudeSettingsApplying
import app.local1st.muxview.ffi.claudeSettingsApplyingPlugin
import app.local1st.muxview.ffi.claudeSettingsOfferedModels
import app.local1st.muxview.ffi.claudeSettingsRead
import app.local1st.muxview.ffi.pluginsInstalled
import app.local1st.muxview.ffi.pluginsSplit
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.CodingErrorAction

/**
 * What the Setup tab shows from Claude Code's `settings.json`, and the
 * single-key changes its pickers and switches make. The reading and the
 * edits are Muxview's Rust core (`AgentClaudeSettings`).
 */
data class AgentClaudeSettings(
    /** `model` as written; null when the file leaves it to Claude Code. */
    val model: String? = null,
    /** `permissions.defaultMode` as written. */
    val permissionMode: String? = null,
    /** `enabledPlugins`: `"name@marketplace": true | false`. */
    val enabledPlugins: Map<String, Boolean> = emptyMap(),
) {
    /** Reads the fields. An empty file is an empty settings object. */
    @Throws(IOException::class)
    constructor(settings: ByteArray) : this(read(settings))

    private constructor(read: FfiClaudeSettings) : this(
        model = read.model,
        permissionMode = read.permissionMode,
        enabledPlugins = read.enabledPlugins.associateTo(LinkedHashMap()) { it.key to it.enabled },
    )

    /** The row that stands for the file's model: "default" is the same as none. */
    val selectedModel: String? get() = if (model == "default") null else model

    /** The rows to offer: not set, the known aliases, and the file's own value when it is another. */
    val offeredModels: List<String?> get() = claudeSettingsOfferedModels(model)

    companion object {

        private fun read(settings: ByteArray): FfiClaudeSettings = settingsCall { claudeSettingsRead(settings) }

        /** Sets or clears `model`, keeping the rest of the file. */
        @Throws(IOException::class)
        fun applying(model: String?, settings: ByteArray): ByteArray = settingsCall { claudeSettingsApplying(model, settings) }

        /** Turns one plugin on or off, keeping the rest of the file. */
        @Throws(IOException::class)
        fun applyingPlugin(key: String, enabled: Boolean, settings: ByteArray): ByteArray =
            settingsCall { claudeSettingsApplyingPlugin(key, enabled, settings) }
    }
}

/** Claude Code's plugins, as `installed_plugins.json` and their keys name them. */
object AgentPlugins {
    /** The plugins `installed_plugins.json` lists. */
    fun installed(data: ByteArray): List<String> = pluginsInstalled(data)

    /** A plugin's key as its name and marketplace. */
    fun split(key: String): Pair<String, String?> = pluginsSplit(key).let { it.name to it.marketplace }
}

/** A settings file the core could not read, as the `IOException` Kotlin code catches. */
internal inline fun <T> settingsCall(block: () -> T): T = try {
    block()
} catch (e: FfiException) {
    throw when (e) {
        is FfiException.Io -> IOException(e.reason)
        is FfiException.Other -> IOException(e.reason)
        else -> e.toThrowable()
    }
}

