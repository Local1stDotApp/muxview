package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentLiveChoice
import app.local1st.muxview.agent.AgentLiveLook
import app.local1st.muxview.agent.AgentLiveOutcome
import app.local1st.muxview.agent.AgentLiveStep
import app.local1st.muxview.agent.AgentLiveSwitch
import app.local1st.muxview.agent.AgentRemote
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.ClaudeLiveSettings
import app.local1st.muxview.agent.ClaudeLiveSwitch
import app.local1st.muxview.agent.ClaudeScreens
import app.local1st.muxview.agent.ClaudeSwitchOutcome
import app.local1st.muxview.agent.CodexPickStep
import app.local1st.muxview.agent.CodexScreens
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrCLI
import app.local1st.muxview.agent.HerdrError
import app.local1st.muxview.agent.answer
import app.local1st.muxview.agent.closeCodexPicker
import app.local1st.muxview.agent.closeLivePicker
import app.local1st.muxview.agent.codexFooter
import app.local1st.muxview.agent.liveLook
import app.local1st.muxview.agent.liveModeSaves
import app.local1st.muxview.agent.liveModes
import app.local1st.muxview.agent.liveSettings
import app.local1st.muxview.agent.liveSwitchSaves
import app.local1st.muxview.agent.openCodexPicker
import app.local1st.muxview.agent.openLivePicker
import app.local1st.muxview.agent.pickCodexRow
import app.local1st.muxview.agent.pickLiveRow
import app.local1st.muxview.agent.restart
import app.local1st.muxview.agent.setCodexPlan
import app.local1st.muxview.agent.setLiveMode
import app.local1st.muxview.agent.switchEffort
import app.local1st.muxview.agent.switchModel
import app.local1st.muxview.agent.switchPermissionMode
import app.local1st.muxview.json.JsonVal
import io.ktor.server.routing.Route
import io.ktor.server.routing.get
import io.ktor.server.routing.post
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger

/**
 * Switching a running session's permissions, model and effort from the
 * page, with the agent's own keys and pickers as the apps do (agent-core's
 * `ClaudeLiveSwitch`, `CodexLiveSwitch` and `AgentLiveSwitch`). These calls
 * write nothing themselves: Claude Code's and Codex's picks hold for the
 * session only, and where Grok Build or the Antigravity CLI saves a switch
 * as its default, the page asks first.
 */
class Switches {
    private val locks = ConcurrentHashMap<String, Mutex>()
    private val steps = ConcurrentHashMap<String, Shown>()
    private val tokens = AtomicInteger()

    /** A picker step shown to the page, and the titles of the steps before it in the same picker. */
    internal class Shown(val token: Int, val step: Any, val titles: List<String>)

    private fun key(host: Host, agent: HerdrAgent) = host.config.id + "|" + agent.id

    /** One switch at a time on an agent: the keys of two must not mix. */
    suspend fun <T> one(host: Host, agent: HerdrAgent, block: suspend () -> T): T =
        locks.getOrPut(key(host, agent)) { Mutex() }.withLock { block() }

    /** Keeps [step] as what the page shows now, and returns it as the page reads it. */
    internal fun show(host: Host, agent: HerdrAgent, step: Any, titles: List<String> = emptyList()): Map<String, Any?> {
        val shown = Shown(tokens.incrementAndGet(), step, titles)
        steps[key(host, agent)] = shown
        return stepJson(shown)
    }

    /** The step the page picks from, while it is the one shown last. */
    internal fun shown(host: Host, agent: HerdrAgent, token: Int?): Shown? =
        steps[key(host, agent)]?.takeIf { it.token == token }

    fun forget(host: Host, agent: HerdrAgent) {
        steps.remove(key(host, agent))
    }

    companion object {
        /** The models Claude Code's `/model` picker lists by name. */
        val CLAUDE_MODELS = listOf("opus", "sonnet", "haiku", "fable")

        /** What can be switched in a running session of [kind], by the names the apps use. */
        fun choices(kind: AgentKind): Map<String, Any?> = when (kind) {
            AgentKind.CLAUDE -> mapOf("modes" to AgentStartOptions.MODES, "models" to CLAUDE_MODELS, "efforts" to AgentStartOptions.EFFORTS)
            AgentKind.CODEX -> mapOf("modes" to AgentStartOptions.CODEX_MODES)
            AgentKind.GROK, AgentKind.AGY -> mapOf("modes" to kind.liveModes)
        }

        fun claude(read: ClaudeLiveSettings): Map<String, Any?> =
            mapOf("mode" to read.mode, "effort" to read.effort, "background" to read.background.count)

        fun codex(read: CodexScreens.Footer): Map<String, Any?> =
            mapOf("model" to read.model, "effort" to read.effort, "plan" to read.plan)

        /**
         * A Grok Build's or an Antigravity CLI's look, with the file each switch
         * makes it save in from here ([AgentKind.liveModeSaves]): the page asks
         * before one does.
         */
        fun look(kind: AgentKind, read: AgentLiveLook?): Map<String, Any?> = mapOf(
            "mode" to read?.mode,
            "model" to read?.model,
            "effort" to read?.effort,
            "saves" to mapOf(
                "modes" to kind.liveModes.associateWith { kind.liveModeSaves(read?.mode, it) },
                "picker" to kind.liveSwitchSaves(AgentLiveSwitch.MODEL),
            ),
        )

        /** What the agent's screen shows the session runs; null while a menu or a question is up. Blocking. */
        fun settings(remote: AgentRemote, agent: HerdrAgent, tries: Int): Map<String, Any?>? = when (val kind = agent.kind) {
            AgentKind.CLAUDE -> remote.liveSettings(agent, tries)?.let(::claude)
            AgentKind.CODEX -> remote.codexFooter(agent, tries)?.let(::codex)
            AgentKind.GROK, AgentKind.AGY -> look(kind, remote.liveLook(agent, tries))
            null -> null
        }

        internal fun stepJson(shown: Shown): Map<String, Any?> = when (val step = shown.step) {
            is CodexScreens.Picker -> mapOf(
                "token" to shown.token,
                "title" to step.title,
                "rows" to step.rows.map { row ->
                    mapOf(
                        "label" to row.label,
                        "detail" to row.detail.ifEmpty { null },
                        "marks" to listOfNotNull("(current)".takeIf { row.isCurrent }, "(default)".takeIf { row.isDefault }),
                    )
                },
            )
            is AgentLiveStep -> mapOf(
                "token" to shown.token,
                "choice" to step.choice.name.lowercase(),
                "rows" to step.rows.mapIndexed { index, label ->
                    mapOf("label" to label, "detail" to null, "marks" to if (index == step.current) listOf(step.mark) else emptyList())
                },
            )
            else -> error("not a picker step")
        }

        fun question(question: ClaudeScreens.Question): Map<String, Any?> = mapOf(
            "title" to question.title,
            "message" to question.message,
            "choices" to question.choices.map { mapOf("key" to it.key, "label" to it.label) },
        )

        /**
         * Claude Code takes Bypass permissions only at start: the options and
         * the command it would be started again with on [sessionId], with the
         * effort and model the page shows as the session's.
         */
        fun bypassRestart(sessionId: String, body: JsonVal?): Map<String, Any?> {
            val options = restartOptions(body)
            val command = (listOf(AgentKind.CLAUDE.binaryName) + HerdrCLI.agentArguments(AgentKind.CLAUDE, sessionId, options)).joinToString(" ")
            return mapOf("command" to command, "options" to mapOf("mode" to options.mode, "effort" to options.effort, "model" to options.model))
        }

        fun restartOptions(body: JsonVal?): AgentStartOptions = AgentStartOptions(
            mode = AgentStartOptions.BYPASS_MODE,
            effort = body?.get("effort")?.str()?.takeIf { it in AgentStartOptions.EFFORTS },
            model = body?.get("model")?.str()?.takeIf { it in CLAUDE_MODELS },
        )

        private fun noChoice(kind: AgentKind, value: String): Nothing =
            throw HerdrError(ClaudeLiveSwitch.CHOICE_MISSING, "${kind.displayName}'s menu has no \"$value\"")

        private fun menuMissing(kind: AgentKind): Nothing =
            throw HerdrError(ClaudeLiveSwitch.MENU_MISSING, "${kind.displayName} did not show its menu")

        /** The session a terminal runs, for a restart on it: the address's id, or the agent's. */
        fun sessionOf(id: String, agent: HerdrAgent): String? =
            if (terminalId(id) == null) id.lowercase() else agent.sessionId?.lowercase()
    }

    /** One switch, by what it changes ([what]) to [value]. Blocking. */
    internal fun switch(host: Host, id: String, agent: HerdrAgent, what: String, value: String, body: JsonVal?): Map<String, Any?> {
        val remote = host.remote
        val kind = agent.kind ?: menuMissing(AgentKind.CLAUDE)
        return when (kind) {
            AgentKind.CLAUDE -> when (what) {
                "mode" -> {
                    if (value !in AgentStartOptions.MODES) noChoice(kind, value)
                    when {
                        remote.switchPermissionMode(agent, value) ->
                            mapOf("done" to true, "settings" to remote.liveSettings(agent, 12)?.let(::claude))
                        value != AgentStartOptions.BYPASS_MODE -> noChoice(kind, value)
                        else -> {
                            // Not offered in a round of Shift+Tab: Claude Code was not started with it allowed.
                            val session = sessionOf(id, agent)
                            mapOf("bypass" to (session?.let { bypassRestart(it, body) } ?: mapOf("needsStart" to true)))
                        }
                    }
                }
                "model" -> claudeOutcome(remote.switchModel(agent, value.takeIf { it in CLAUDE_MODELS } ?: noChoice(kind, value)))
                "effort" -> claudeOutcome(remote.switchEffort(agent, value.takeIf { it in AgentStartOptions.EFFORTS } ?: noChoice(kind, value)))
                else -> noChoice(kind, what)
            }
            AgentKind.CODEX -> when (what) {
                // Codex's `/permissions`, as at the desk. Full Access asks first, in Codex's words.
                "mode" -> {
                    val label = AgentStartOptions.codexPresetLabel(value) ?: noChoice(kind, value)
                    val picker = remote.openCodexPicker(agent, "/permissions")
                    val row = picker.indexOf(label) ?: run {
                        runCatching { remote.closeCodexPicker(agent) }
                        noChoice(kind, label)
                    }
                    if (picker.rows[row].isCurrent) {
                        remote.closeCodexPicker(agent)
                        mapOf("done" to true, "settings" to null)
                    } else {
                        codexNext(host, agent, remote.pickCodexRow(agent, picker, row), listOf(picker.title))
                    }
                }
                // Shift+Tab: Codex cycles Default and Plan.
                "plan" -> mapOf("done" to true, "settings" to codex(remote.setCodexPlan(agent, value == "on")))
                else -> noChoice(kind, what)
            }
            AgentKind.GROK, AgentKind.AGY -> when (what) {
                "mode" -> {
                    if (value !in kind.liveModes) noChoice(kind, value)
                    mapOf("done" to true, "settings" to look(kind, remote.setLiveMode(agent, value)))
                }
                else -> noChoice(kind, what)
            }
        }
    }

    /** Opens the agent's `/model` (or, for Grok Build and the Antigravity CLI, `/effort`). Blocking. */
    internal fun openPicker(host: Host, agent: HerdrAgent, choice: String): Map<String, Any?> {
        val remote = host.remote
        return when (val kind = agent.kind) {
            AgentKind.CODEX -> {
                if (choice != "model") noChoice(kind, choice)
                val picker = remote.openCodexPicker(agent, "/model")
                mapOf("step" to show(host, agent, picker, listOf(picker.title)))
            }
            AgentKind.GROK, AgentKind.AGY -> {
                val step = remote.openLivePicker(agent, if (choice == "effort") AgentLiveChoice.EFFORT else AgentLiveChoice.MODEL)
                mapOf("step" to show(host, agent, step))
            }
            else -> noChoice(kind ?: AgentKind.CLAUDE, choice)
        }
    }

    /** Picks [row] of the step shown with [token]: the agent's next step, or done. Blocking. */
    internal fun pick(host: Host, agent: HerdrAgent, token: Int?, row: Int): Map<String, Any?> {
        val kind = agent.kind ?: menuMissing(AgentKind.CLAUDE)
        // Another step was shown since (another page), or none is: nothing is pressed.
        val shown = shown(host, agent, token) ?: menuMissing(kind)
        val rows = when (val step = shown.step) {
            is CodexScreens.Picker -> step.rows.size
            is AgentLiveStep -> step.rows.size
            else -> 0
        }
        // A row the step doesn't have: nothing is pressed, and the step stays shown.
        if (row !in 0 until rows) noChoice(kind, "row $row")
        forget(host, agent)
        val remote = host.remote
        return when (val step = shown.step) {
            is CodexScreens.Picker -> codexNext(host, agent, remote.pickCodexRow(agent, step, row), shown.titles)
            is AgentLiveStep -> when (val outcome = remote.pickLiveRow(agent, step, row)) {
                is AgentLiveOutcome.Step -> mapOf("step" to show(host, agent, outcome.step))
                is AgentLiveOutcome.Done -> mapOf("done" to true, "settings" to look(kind, outcome.look ?: remote.liveLook(agent, 6)))
            }
            else -> menuMissing(kind)
        }
    }

    /** Closes the picker without a pick, as Esc does at the desk. Blocking. */
    internal fun closePicker(host: Host, agent: HerdrAgent) {
        forget(host, agent)
        when (agent.kind) {
            AgentKind.CODEX -> host.remote.closeCodexPicker(agent)
            AgentKind.GROK, AgentKind.AGY -> host.remote.closeLivePicker(agent)
            else -> Unit
        }
    }

    /**
     * After a pick in a Codex picker: its next step, or done. A step that comes
     * back to one shown before (Cancel in the Full Access question) is closed,
     * and nothing changes, as at the desk.
     */
    private fun codexNext(host: Host, agent: HerdrAgent, step: CodexPickStep, titles: List<String>): Map<String, Any?> = when (step) {
        is CodexPickStep.Done -> mapOf("done" to true, "settings" to step.footer?.let(::codex))
        is CodexPickStep.Picker -> if (step.picker.title in titles) {
            host.remote.closeCodexPicker(agent)
            mapOf("closed" to true)
        } else {
            mapOf("step" to show(host, agent, step.picker, titles + step.picker.title))
        }
    }

    private fun claudeOutcome(outcome: ClaudeSwitchOutcome): Map<String, Any?> = when (outcome) {
        is ClaudeSwitchOutcome.Done -> mapOf("done" to true, "effort" to outcome.effort)
        // Claude Code asks before it switches ("Switch model?"); the page asks in its words.
        is ClaudeSwitchOutcome.Question -> mapOf("question" to question(outcome.question), "effort" to outcome.effort)
    }
}

/** The routes that switch a running session; see [Switches]. */
internal fun Route.switching(state: WebState) {
    val switches = state.switches
    // What Continue can start the agent with, for the menu before Continue.
    get("/api/hosts/{host}/agents/{kind}/choices") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val codex = io {
                if (home.kind == AgentKind.CODEX || home.kind == AgentKind.GROK) runCatching { host.remote.codexModels(home) }.getOrNull() else null
            }
            call.json(mapOf("choices" to Views.startChoices(home.kind, codex)))
        }
    }
    get("$SESSION_PATH/settings") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        val id = call.parameters["id"].orEmpty()
        val tries = call.request.queryParameters["tries"]?.toIntOrNull()?.coerceIn(1, 12) ?: 1
        handled {
            val read = io {
                val agent = host.agent(home.kind, id) ?: throw NotRunning()
                Switches.settings(host.remote, agent, tries)
            }
            call.json(mapOf("settings" to read, "choices" to Switches.choices(home.kind)))
        }
    }
    post("$SESSION_PATH/switch") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val body = call.body()
        val what = body?.get("what")?.str().orEmpty()
        val value = body?.get("value")?.str().orEmpty()
        handled {
            val agent = io { host.agent(home.kind, id) } ?: throw NotRunning()
            val result = switches.one(host, agent) { io { switches.switch(host, id, agent, what, value, body) } }
            state.streams.wake(host.config.id, home.kind, id)
            call.json(result)
        }
    }
    post("$SESSION_PATH/answer") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val key = call.body()?.get("key")?.str().orEmpty()
        handled {
            val agent = io { host.agent(home.kind, id) } ?: throw NotRunning()
            switches.one(host, agent) {
                io {
                    // Only a choice of the question Claude Code shows now.
                    val question = ClaudeScreens.question(host.remote.screen(agent)) ?: throw NoDialog()
                    if (question.choices.none { it.key == key }) throw NoDialog()
                    host.remote.answer(agent, key)
                }
            }
            state.streams.wake(host.config.id, home.kind, id)
            call.json(mapOf("ok" to true))
        }
    }
    post("$SESSION_PATH/restart") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val body = call.body()
        handled {
            if (home.kind != AgentKind.CLAUDE) throw NotRunning()
            val agent = io { host.agent(home.kind, id) } ?: throw NotRunning()
            val session = Switches.sessionOf(id, agent) ?: throw NotRunning()
            val restarted = switches.one(host, agent) {
                io {
                    val label = (host.remote.session(home, session)?.displayTitle ?: home.kind.displayName).take(24)
                    host.remote.restart(agent, session, Switches.restartOptions(body), label)
                }
            }
            host.opened(home.kind, session, restarted)
            state.streams.wake(host.config.id, home.kind, id)
            call.json(mapOf("agent" to Views.agent(restarted)))
        }
    }
    post("$SESSION_PATH/picker") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val choice = call.body()?.get("choice")?.str().orEmpty()
        handled {
            val agent = io { host.agent(home.kind, id) } ?: throw NotRunning()
            call.json(switches.one(host, agent) { io { switches.openPicker(host, agent, choice) } })
        }
    }
    post("$SESSION_PATH/picker/pick") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        val body = call.body()
        val token = body?.get("token")?.long(-1)?.toInt()
        val row = body?.get("row")?.long(-1)?.toInt() ?: -1
        handled {
            val agent = io { host.agent(home.kind, id) } ?: throw NotRunning()
            val result = switches.one(host, agent) { io { switches.pick(host, agent, token, row) } }
            state.streams.wake(host.config.id, home.kind, id)
            call.json(result)
        }
    }
    post("$SESSION_PATH/picker/close") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val id = call.parameters["id"].orEmpty()
        handled {
            val agent = io { host.agent(home.kind, id) } ?: throw NotRunning()
            switches.one(host, agent) { io { switches.closePicker(host, agent) } }
            state.streams.wake(host.config.id, home.kind, id)
            call.json(mapOf("ok" to true))
        }
    }
}
