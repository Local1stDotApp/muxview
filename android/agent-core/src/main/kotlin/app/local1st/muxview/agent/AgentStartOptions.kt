package app.local1st.muxview.agent

import app.local1st.muxview.ffi.agentModelDisplay
import app.local1st.muxview.ffi.startConstants
import app.local1st.muxview.ffi.startOptionsArguments
import app.local1st.muxview.ffi.startOptionsCodexPreset
import app.local1st.muxview.ffi.startOptionsCodexPresetLabel
import app.local1st.muxview.ffi.startOptionsEfforts
import app.local1st.muxview.ffi.startOptionsEffortsFor
import app.local1st.muxview.ffi.startOptionsIsEmpty
import app.local1st.muxview.ffi.startOptionsKnown
import app.local1st.muxview.ffi.startOptionsModels
import app.local1st.muxview.ffi.startOptionsModes

/**
 * How XFiles starts an agent through Herdr: the permissions and the effort of
 * the new process, put on its command line the way a person types them at the
 * desk (`claude --dangerously-skip-permissions --effort max`,
 * `codex --approve-for-me -c model_reasoning_effort="high"`). Unset adds
 * nothing, and the agent's own settings decide. The words are Muxview's Rust
 * core's (`AgentStartOptions`).
 */
data class AgentStartOptions(
    /** One of [modes]; null leaves it to the agent's settings. */
    val mode: String? = null,
    /** One of [efforts]; null leaves it to the agent. */
    val effort: String? = null,
    /**
     * One of [models]; null leaves it to the agent's settings. Given on the
     * command line it holds for that session only, unlike `/model`, which
     * Claude Code also saves as the default for new sessions.
     */
    val model: String? = null,
) {
    /**
     * The values this version knows for [kind]; one stored by a newer version is
     * dropped. A Codex or Grok Build model or effort is checked against the
     * agent's list when it is at hand ([codex]); without it, any model the agent
     * may take stays.
     */
    fun known(kind: AgentKind, codex: CodexModelCatalog? = null): AgentStartOptions =
        startOptionsKnown(toFfi(), kind.toFfi(), codex?.toFfi()).toOptions()

    fun isEmpty(kind: AgentKind): Boolean = startOptionsIsEmpty(toFfi(), kind.toFfi())

    /**
     * What goes on the agent's command line ahead of its own arguments.
     * Claude Code takes "default" for Manual, as older versions do.
     */
    fun arguments(kind: AgentKind, codex: CodexModelCatalog? = null): List<String> =
        startOptionsArguments(toFfi(), kind.toFfi(), codex?.toFfi())

    companion object {
        private val constants by lazy { startConstants() }

        val BYPASS_MODE: String get() = constants.bypassMode

        /** Claude Code's permission modes, the form's and Bypass. */
        val MODES: List<String> get() = constants.modes

        /** `claude --effort` levels, lowest first. */
        val EFFORTS: List<String> get() = constants.efforts

        /** `claude --model` aliases, the ones the Model setting offers. */
        val MODELS: List<String> get() = constants.models

        /** Codex's presets, as its `/permissions` names them. */
        val CODEX_ASK: String get() = constants.codexAsk
        val CODEX_APPROVE_FOR_ME: String get() = constants.codexApproveForMe
        val CODEX_FULL_ACCESS: String get() = constants.codexFullAccess
        val CODEX_READ_ONLY: String get() = constants.codexReadOnly
        val CODEX_MODES: List<String> get() = constants.codexModes

        /** A preset's row in Codex's `/permissions`, in Codex's English. */
        fun codexPresetLabel(preset: String): String? = startOptionsCodexPresetLabel(preset)

        /** `-c model_reasoning_effort` levels, lowest first. */
        val CODEX_EFFORTS: List<String> get() = constants.codexEfforts

        /** `grok --permission-mode` values. */
        val GROK_MODES: List<String> get() = constants.grokModes

        /** `grok --reasoning-effort`: the levels `/effort` offers on its models. */
        val GROK_EFFORTS: List<String> get() = constants.grokEfforts

        /** `agy --mode` values. */
        val AGY_MODES: List<String> get() = constants.agyModes

        /** `agy --effort` levels, lowest first. */
        val AGY_EFFORTS: List<String> get() = constants.agyEfforts

        /** Every agent XFiles starts takes them. */
        fun appliesTo(kind: AgentKind): Boolean = true

        fun modes(kind: AgentKind): List<String> = startOptionsModes(kind.toFfi())

        fun efforts(kind: AgentKind): List<String> = startOptionsEfforts(kind.toFfi())

        /** The models to offer for [kind]; Codex's and Grok's from their list when at hand. */
        fun models(kind: AgentKind, codex: CodexModelCatalog? = null): List<String> =
            startOptionsModels(kind.toFfi(), codex?.toFfi())

        /** The efforts [model] takes, for [kind]. */
        fun efforts(kind: AgentKind, model: String?, codex: CodexModelCatalog?): List<String> =
            startOptionsEffortsFor(kind.toFfi(), model, codex?.toFfi())

        /**
         * The preset a Codex config makes of its sandbox, the approval policy
         * and who reviews approvals. Null when it is none of them.
         */
        fun codexPreset(approval: String?, reviewer: String?, sandbox: String?): String? =
            startOptionsCodexPreset(approval, reviewer, sandbox)
    }
}

/** A model id as people read it (`claude-opus-5-5` as "Opus 5.5"). */
object AgentModelName {
    fun display(id: String): String = agentModelDisplay(id)
}
