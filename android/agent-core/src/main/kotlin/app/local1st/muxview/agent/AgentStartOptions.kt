package app.local1st.muxview.agent

/**
 * How XFiles starts an agent through Herdr: the permissions and the effort of
 * the new process, put on its command line the way a person types them at the
 * desk (`claude --dangerously-skip-permissions --effort max`,
 * `codex --approve-for-me -c model_reasoning_effort="high"`). Unset adds
 * nothing, and the agent's own settings decide. Mirrors `AgentStartOptions`
 * on iOS, word for word on the command line.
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
    fun known(kind: AgentKind, codex: CodexModelCatalog? = null): AgentStartOptions {
        if (kind == AgentKind.GROK) {
            val model = model?.let { id -> if (codex == null) id.takeIf { it.isNotEmpty() } else codex.model(id)?.slug }
            return AgentStartOptions(
                mode = mode?.takeIf { it in GROK_MODES },
                effort = effort?.takeIf { it in efforts(AgentKind.GROK, model, codex) },
                model = model,
            )
        }
        if (kind != AgentKind.CODEX) {
            return AgentStartOptions(
                mode = mode?.takeIf { it in modes(kind) },
                effort = effort?.takeIf { it in efforts(kind) },
                model = model?.takeIf { it in models(kind) },
            )
        }
        val model = model?.let { slug -> if (codex == null) slug.takeIf { it.isNotEmpty() } else codex.model(slug)?.slug }
        val effort = effort?.takeIf { level -> level in (codex?.efforts(model) ?: CodexModelCatalog.EFFORT_ORDER) }
        return AgentStartOptions(mode = mode?.takeIf { it in CODEX_MODES }, effort = effort, model = model)
    }

    fun isEmpty(kind: AgentKind): Boolean {
        val options = known(kind)
        return options.mode == null && options.effort == null && options.model == null
    }

    /**
     * What goes on the agent's command line ahead of its own arguments.
     * Claude Code takes "default" for Manual, as older versions do.
     */
    fun arguments(kind: AgentKind, codex: CodexModelCatalog? = null): List<String> {
        val options = known(kind, codex)
        val words = mutableListOf<String>()
        when (kind) {
            AgentKind.CLAUDE -> {
                options.mode?.let { words += if (it == BYPASS_MODE) listOf("--dangerously-skip-permissions") else listOf("--permission-mode", it) }
                options.model?.let { words += listOf("--model", it) }
                options.effort?.let { words += listOf("--effort", it) }
            }
            AgentKind.CODEX -> {
                when (options.mode) {
                    CODEX_ASK -> words += listOf("--sandbox", "workspace-write", "--ask-for-approval", "on-request")
                    CODEX_APPROVE_FOR_ME -> words += listOf("--approve-for-me")
                    CODEX_FULL_ACCESS -> words += listOf("--sandbox", "danger-full-access", "--ask-for-approval", "never")
                    CODEX_READ_ONLY -> words += listOf("--sandbox", "read-only", "--ask-for-approval", "on-request")
                }
                options.model?.let { words += listOf("--model", it) }
                options.effort?.let { words += listOf("-c", "model_reasoning_effort=\"$it\"") }
            }
            AgentKind.GROK -> {
                options.mode?.let { words += listOf("--permission-mode", it) }
                options.model?.let { words += listOf("--model", it) }
                options.effort?.let { words += listOf("--reasoning-effort", it) }
            }
            AgentKind.AGY -> {
                when (options.mode) {
                    BYPASS_MODE -> words += listOf("--dangerously-skip-permissions")
                    "acceptEdits" -> words += listOf("--mode", "accept-edits")
                    null -> Unit
                    else -> words += listOf("--mode", options.mode)
                }
                options.model?.let { words += listOf("--model", it) }
                options.effort?.let { words += listOf("--effort", it) }
            }
        }
        return words
    }

    companion object {
        const val BYPASS_MODE = "bypassPermissions"

        /**
         * The Permissions form's modes, plus Bypass permissions. XFiles turns
         * that one on only for a session it starts, never in a settings file.
         */
        val MODES: List<String> = AgentPermissions.KNOWN_MODES + BYPASS_MODE

        /** `claude --effort` levels, lowest first. */
        val EFFORTS = listOf("low", "medium", "high", "xhigh", "max")

        /** `claude --model` aliases, the ones the Model setting offers. */
        val MODELS: List<String> = AgentClaudeSettings.KNOWN_MODELS

        /**
         * Codex's permission presets, as its `/permissions` lists them (Codex
         * CLI 0.169): Ask for approval, Approve for me, Full Access, Read Only.
         */
        const val CODEX_ASK = "on-request"
        const val CODEX_APPROVE_FOR_ME = "approve-for-me"
        const val CODEX_FULL_ACCESS = "full-access"
        const val CODEX_READ_ONLY = "read-only"
        val CODEX_MODES = listOf(CODEX_ASK, CODEX_APPROVE_FOR_ME, CODEX_FULL_ACCESS, CODEX_READ_ONLY)

        /** A preset's row in Codex's `/permissions`, in Codex's English. */
        fun codexPresetLabel(preset: String): String? = when (preset) {
            CODEX_ASK -> "Ask for approval"
            CODEX_APPROVE_FOR_ME -> "Approve for me"
            CODEX_FULL_ACCESS -> "Full Access"
            CODEX_READ_ONLY -> "Read Only"
            else -> null
        }

        /**
         * `model_reasoning_effort` values, lowest first; `/model` names them
         * Low, Medium, High, Extra high and Max.
         */
        val CODEX_EFFORTS = listOf("low", "medium", "high", "xhigh", "max")

        /**
         * Grok Build's `--permission-mode` values, which are Claude Code's
         * names, so they read as Claude Code's do; `bypassPermissions` is its
         * "always-approve".
         */
        val GROK_MODES = listOf("default", "acceptEdits", "auto", "plan", BYPASS_MODE)

        /** `grok --reasoning-effort`: the levels `/effort` offers on its models. */
        val GROK_EFFORTS = listOf("low", "medium", "high", "xhigh")

        /**
         * The Antigravity CLI's `--mode` values, by Claude Code's names
         * (`accept-edits` is Accept edits); Bypass permissions is its
         * `--dangerously-skip-permissions`.
         */
        val AGY_MODES = listOf("acceptEdits", "auto", "plan", BYPASS_MODE)

        /** `agy --effort` levels, lowest first. */
        val AGY_EFFORTS = listOf("low", "medium", "high", "xhigh", "max")

        /** Every agent XFiles starts takes them. */
        @Suppress("UNUSED_PARAMETER")
        fun appliesTo(kind: AgentKind): Boolean = true

        fun modes(kind: AgentKind): List<String> = when (kind) {
            AgentKind.CLAUDE -> MODES
            AgentKind.CODEX -> CODEX_MODES
            AgentKind.GROK -> GROK_MODES
            AgentKind.AGY -> AGY_MODES
        }

        fun efforts(kind: AgentKind): List<String> = when (kind) {
            AgentKind.CLAUDE -> EFFORTS
            AgentKind.CODEX -> CODEX_EFFORTS
            AgentKind.GROK -> GROK_EFFORTS
            AgentKind.AGY -> AGY_EFFORTS
        }

        /**
         * Codex's and Grok Build's models come from the list each keeps
         * ([CodexModelCatalog], passed as [codex] for either); without it, none
         * are offered and a new session starts on the model its settings name.
         * The Antigravity CLI keeps no such list, so it offers none.
         */
        fun models(kind: AgentKind, codex: CodexModelCatalog? = null): List<String> = when (kind) {
            AgentKind.CLAUDE -> MODELS
            AgentKind.CODEX, AgentKind.GROK -> codex?.listed?.map { it.slug }.orEmpty()
            AgentKind.AGY -> emptyList()
        }

        /**
         * The efforts to offer; for Codex and Grok Build, those the model takes
         * (any listed model's for no model), or the usual ones without its list.
         */
        fun efforts(kind: AgentKind, model: String?, codex: CodexModelCatalog?): List<String> = when (kind) {
            AgentKind.CODEX -> codex?.efforts(model) ?: CODEX_EFFORTS
            AgentKind.GROK -> codex?.efforts(model)?.takeIf { it.isNotEmpty() } ?: GROK_EFFORTS
            AgentKind.CLAUDE, AgentKind.AGY -> efforts(kind)
        }

        /**
         * The preset a Codex turn ran under, from its `turn_context`: the
         * sandbox, the approval policy and who reviews approvals. Null when it
         * is none of the four (a custom profile).
         */
        fun codexPreset(approval: String?, reviewer: String?, sandbox: String?): String? = when (sandbox) {
            "read-only" -> CODEX_READ_ONLY
            "danger-full-access" -> if (approval == "never") CODEX_FULL_ACCESS else null
            "workspace-write" -> when {
                reviewer != null && reviewer != "user" -> CODEX_APPROVE_FOR_ME
                approval == "on-request" -> CODEX_ASK
                else -> null
            }
            else -> null
        }
    }
}

/**
 * A model id from a session log, as people say it: `claude-opus-5-5` is
 * "Opus 5.5". Ids of other makers (Codex's `gpt-5-codex`) stay as written.
 * Mirrors `AgentModelName` on iOS.
 */
object AgentModelName {
    fun display(id: String): String {
        var rest = id.trim()
        var suffix = ""
        if (rest.lowercase(java.util.Locale.ROOT).endsWith("[1m]")) {
            rest = rest.dropLast(4)
            suffix = " (1M)"
        }
        if (!rest.lowercase(java.util.Locale.ROOT).startsWith("claude-")) return id
        // Dated snapshots end in -YYYYMMDD.
        val parts = rest.drop("claude-".length).split("-").filter { it.isNotEmpty() }.toMutableList()
        if (parts.lastOrNull()?.let { it.length == 8 && it.all(Char::isDigit) } == true) parts.removeAt(parts.size - 1)
        val numbers = parts.filter { part -> part.all { it in '0'..'9' } }
        val words = parts.filterNot { part -> part.all { it in '0'..'9' } }
        // Older ids put the version first (claude-3-5-sonnet); newer ones the family.
        if (words.size != 1 || numbers.isEmpty()) return id
        val family = words[0]
        return family.take(1).uppercase(java.util.Locale.ROOT) + family.drop(1) + " " + numbers.joinToString(".") + suffix
    }
}
