package app.local1st.muxview.agent

/** What a step of an agent's own picker lets the person choose. */
enum class AgentLiveChoice { MODEL, WINDOW, EFFORT }

/**
 * One step of a Grok Build or Antigravity CLI picker as the app shows it: what
 * its rows are, and the rows in the agent's words. [current] is the row the
 * agent marks as what the session runs now, [mark] its word for it
 * ("(current)", Grok Build's `/effort` "(active)").
 */
data class AgentLiveStep(
    val choice: AgentLiveChoice,
    val rows: List<String>,
    val current: Int?,
    val mark: String = "(current)",
) {
    companion object {
        internal fun of(choice: AgentLiveChoice, rows: List<GrokScreens.Picker.Row>): AgentLiveStep {
            val current = rows.indexOfFirst { it.isCurrent }.takeIf { it >= 0 }
            return AgentLiveStep(choice, rows.map { it.label }, current, current?.let { rows[it].mark } ?: "(current)")
        }
    }
}

/**
 * What a Grok Build's or an Antigravity CLI's screen says the session runs:
 * its mode (by `--permission-mode`'s names), model and effort.
 */
data class AgentLiveLook(val mode: String, val model: String, val effort: String?)

/** How a pick in such a step ended: another step, or the agent back at its box. */
sealed interface AgentLiveOutcome {
    data class Step(val step: AgentLiveStep) : AgentLiveOutcome
    data class Done(val look: AgentLiveLook?) : AgentLiveOutcome
}

/** What can be switched in a running session. */
enum class AgentLiveSwitch { MODE, MODEL }

/**
 * Whether a running session's mode, model and effort are switched through the
 * agent's own keys and pickers here (Claude Code and Codex have theirs, see
 * [ClaudeLiveSwitch] and [CodexLiveSwitch]).
 */
val AgentKind.switchesLive: Boolean get() = this == AgentKind.GROK || this == AgentKind.AGY

/**
 * The modes Shift+Tab goes through in a running session, in its order. Grok
 * Build: Always-Approve, Normal, Plan, Auto-review. The Antigravity CLI: Auto,
 * Plan, its default, Accept edits.
 */
val AgentKind.liveModes: List<String>
    get() = when (this) {
        AgentKind.GROK -> listOf(AgentStartOptions.BYPASS_MODE, "default", "plan", "auto")
        AgentKind.AGY -> listOf("auto", "plan", "default", "acceptEdits")
        AgentKind.CLAUDE, AgentKind.CODEX -> emptyList()
    }

/**
 * The file the agent itself writes when a running session's mode or model is
 * switched, as it does at the desk; null when the switch stays with the
 * session. Grok Build 1.0.92 saves its mode (all but Plan), model and effort in
 * `config.toml`; the Antigravity CLI 1.5.22 its model and effort in
 * `settings.json`, never its mode.
 */
fun AgentKind.liveSwitchSaves(what: AgentLiveSwitch): String? = when {
    this == AgentKind.GROK -> "~/.grok/config.toml"
    this == AgentKind.AGY && what == AgentLiveSwitch.MODEL -> "~/.gemini/antigravity-cli/settings.json"
    else -> null
}

/**
 * The file Shift+Tab from [current] to [target] makes the agent save in: every
 * mode it stops at on the way is saved, but Grok Build's Plan. Null when none
 * is; the file when [current] is not known to be one of them, to be safe.
 */
fun AgentKind.liveModeSaves(current: String?, target: String): String? {
    val file = liveSwitchSaves(AgentLiveSwitch.MODE) ?: return null
    if (current == target) return null
    val modes = liveModes
    val start = current?.let { modes.indexOf(it) } ?: -1
    if (start < 0 || target !in modes) return file
    var index = start
    do {
        index = (index + 1) % modes.size
        if (modes[index] != "plan") return file
    } while (modes[index] != target)
    return null
}

/**
 * Changing a running Grok Build or Antigravity CLI from the phone with the keys
 * a person uses at the desk: Shift+Tab for the mode, the agent's own `/model`
 * and `/effort` pickers for the model and effort, each step shown in the
 * agent's words. Both save some of these as their defaults, as at the desk
 * ([liveSwitchSaves]); the app asks before. Every call blocks; run it on
 * `Dispatchers.IO`. Mirrors `AgentLiveSwitch.swift` on iOS.
 *
 * Errors are [HerdrError]s with [ClaudeLiveSwitch]'s codes (the menu did not
 * show, or has no such mode), [HerdrError.AGENT_BLOCKED],
 * [HerdrError.INPUT_NOT_EMPTY], or Herdr's own; the screen words them.
 */
object AgentLive {
    /** What the screen says the agent runs; null when its box is not on screen. */
    fun look(kind: AgentKind, screen: String): AgentLiveLook? = when (kind) {
        AgentKind.GROK -> GrokScreens.look(screen)?.let { AgentLiveLook(it.mode, it.model, it.effort) }
        AgentKind.AGY -> AgyScreens.footer(screen)?.let { AgentLiveLook(it.mode, it.model, it.effort) }
        AgentKind.CLAUDE, AgentKind.CODEX -> null
    }

    /** The picker step on the screen, if one of `/model` or `/effort` is up. */
    fun step(kind: AgentKind, screen: String): AgentLiveStep? = when (kind) {
        AgentKind.GROK -> GrokScreens.picker(screen)
            // Not the list of commands that shows while one is typed.
            ?.takeIf { picker ->
                (picker.command.startsWith("/model") || picker.command.startsWith("/effort")) &&
                    picker.rows.none { it.label.startsWith("/") }
            }
            ?.let { AgentLiveStep.of(it.choice, it.rows) }
        AgentKind.AGY -> AgyScreens.modelPicker(screen)?.let { AgentLiveStep.of(AgentLiveChoice.MODEL, it.rows) }
            ?: AgyScreens.effortSlider(screen)?.let { AgentLiveStep(AgentLiveChoice.EFFORT, it.levels, it.selected) }
        AgentKind.CLAUDE, AgentKind.CODEX -> null
    }
}

/** The mode, model and effort the screen shows; null while a picker or a dialog is up. */
fun AgentRemote.liveLook(agent: HerdrAgent, tries: Int = 1): AgentLiveLook? {
    val kind = agent.kind ?: return null
    return liveWait(agent, tries) { AgentLive.look(kind, it) }
}

/** Presses Shift+Tab until the screen shows [mode]; throws when a whole round passes without it. */
fun AgentRemote.setLiveMode(agent: HerdrAgent, mode: String): AgentLiveLook {
    val kind = agent.kind ?: throw liveMenuUp(agent)
    if (current(agent).status == HerdrAgentStatus.BLOCKED) throw liveBusy(agent)
    var look = liveLook(agent) ?: throw liveMenuUp(agent)
    val seen = ArrayList<String>()
    repeat(maxOf(kind.liveModes.size, 4) + 1) {
        if (look.mode == mode) return look
        if (look.mode in seen) throw HerdrError(ClaudeLiveSwitch.CHOICE_MISSING, "${kind.displayName} has no \"$mode\" mode")
        seen += look.mode
        sendKeys(agent, listOf("shift+tab"))
        val before = look.mode
        look = liveWait(agent) { screen -> AgentLive.look(kind, screen)?.takeIf { it.mode != before } } ?: throw liveMenuUp(agent)
    }
    if (look.mode != mode) throw HerdrError(ClaudeLiveSwitch.CHOICE_MISSING, "${kind.displayName} has no \"$mode\" mode")
    return look
}

/**
 * Types `/model` (or `/effort`, for [AgentLiveChoice.EFFORT]) into an idle agent
 * whose box is empty and returns the first step of the picker it opens.
 */
fun AgentRemote.openLivePicker(agent: HerdrAgent, choice: AgentLiveChoice): AgentLiveStep {
    val kind = agent.kind?.takeIf { it.switchesLive } ?: throw liveMenuUp(agent)
    if (!current(agent).status.acceptsPrompt) throw liveBusy(agent)
    val box = inputBox(agent) ?: throw liveMenuUp(agent)
    // The command would join what is typed there.
    if (!box.isEmpty) throw HerdrError(HerdrError.INPUT_NOT_EMPTY, "${kind.displayName}'s input box holds text")
    type(agent, if (choice == AgentLiveChoice.EFFORT) "/effort" else "/model")
    return liveWait(agent, tries = 15) { AgentLive.step(kind, it) } ?: run {
        runCatching { closeLivePicker(agent) }
        throw liveMenuUp(agent)
    }
}

/**
 * Picks [row] of [shown], the step the app showed. Grok Build goes on to its
 * next step or switches; in the Antigravity CLI's `/model` a model only moves
 * the cursor, and its effort slider is the next step.
 */
fun AgentRemote.pickLiveRow(agent: HerdrAgent, shown: AgentLiveStep, row: Int): AgentLiveOutcome {
    if (row !in shown.rows.indices) throw liveMenuUp(agent)
    return when (agent.kind) {
        AgentKind.GROK -> pickGrok(agent, shown, row)
        AgentKind.AGY -> pickAgy(agent, shown, row)
        else -> throw liveMenuUp(agent)
    }
}

/**
 * Closes the picker without a pick, as at the desk: Esc, and for Grok Build the command it
 * leaves in its box taken out. Only the app's own `/model` or `/effort` is, with what Grok
 * wrote after it as its steps went on (`/model Grok 4.7`): anything else there was typed by
 * the person.
 */
fun AgentRemote.closeLivePicker(agent: HerdrAgent) {
    val kind = agent.kind ?: return
    for (attempt in 0 until 4) {
        if (AgentLive.step(kind, screen(agent)) == null) break
        sendKeys(agent, listOf("esc"))
        Thread.sleep(300)
    }
    if (kind != AgentKind.GROK) return
    val box = liveWait(agent) { runCatching { inputBox(agent) }.getOrNull() } ?: return
    val left = box.text.trim()
    if (listOf("/model", "/effort").any { left == it || left.startsWith("$it ") }) sendKeys(agent, box.clearingKeys)
}

// ---- Steps ----

private fun AgentRemote.pickGrok(agent: HerdrAgent, shown: AgentLiveStep, row: Int): AgentLiveOutcome {
    // A step that changed since it was shown (or is gone) is not picked from; the picker
    // is closed as Cancel would.
    var picker = liveWait(agent) { GrokScreens.picker(it) }?.takeIf { it.rows.map { r -> r.label } == shown.rows }
        ?: run {
            runCatching { closeLivePicker(agent) }
            throw liveMenuUp(agent)
        }
    for (attempt in 0 until 3) {
        val at = picker.cursor ?: break
        if (at == row) break
        sendKeys(agent, ClaudeScreens.moves(at, row, back = "up", forward = "down"))
        picker = liveWait(agent) { screen -> GrokScreens.picker(screen)?.takeIf { it.cursor != at } } ?: picker
    }
    if (picker.cursor != row) {
        runCatching { closeLivePicker(agent) }
        throw liveMenuUp(agent)
    }
    sendKeys(agent, listOf("enter"))
    val before = picker
    val next = liveWait<AgentLiveOutcome>(agent, tries = 20) { screen ->
        val step = GrokScreens.picker(screen)
        if (step != null) return@liveWait if (step == before) null else AgentLiveOutcome.Step(AgentLiveStep.of(step.choice, step.rows))
        // Back at an empty box: the command ran.
        if (GrokScreens.inputBox(screen)?.isEmpty != true) return@liveWait null
        GrokScreens.look(screen)?.let { AgentLiveOutcome.Done(AgentLiveLook(it.mode, it.model, it.effort)) }
    }
    if (next != null) return next
    runCatching { closeLivePicker(agent) }
    throw liveMenuUp(agent)
}

private fun AgentRemote.pickAgy(agent: HerdrAgent, shown: AgentLiveStep, row: Int): AgentLiveOutcome {
    val screen = screen(agent)
    val models = if (shown.choice == AgentLiveChoice.MODEL) AgyScreens.modelPicker(screen) else null
    if (models != null && models.rows.map { it.label } == shown.rows) {
        // A model moves the cursor; the slider under the list is then that model's.
        var picker: AgyScreens.ModelPicker = models
        for (attempt in 0 until 3) {
            val at = picker.cursor ?: break
            if (at == row) break
            sendKeys(agent, ClaudeScreens.moves(at, row, back = "up", forward = "down"))
            picker = liveWait(agent) { s -> AgyScreens.modelPicker(s)?.takeIf { it.cursor != at } } ?: picker
        }
        val slider = picker.slider
        if (picker.cursor != row || slider == null) {
            runCatching { closeLivePicker(agent) }
            throw liveMenuUp(agent)
        }
        return AgentLiveOutcome.Step(AgentLiveStep(AgentLiveChoice.EFFORT, slider.levels, slider.selected))
    }
    // The effort: in `/model` under the model picked, or `/effort`'s own slider.
    fun slider(s: String): AgyScreens.EffortSlider? = AgyScreens.modelPicker(s)?.slider ?: AgyScreens.effortSlider(s)
    var now = slider(screen)?.takeIf { shown.choice == AgentLiveChoice.EFFORT && it.levels == shown.rows } ?: run {
        runCatching { closeLivePicker(agent) }
        throw liveMenuUp(agent)
    }
    for (attempt in 0 until 3) {
        val at = now.selected ?: break
        if (at == row) break
        sendKeys(agent, ClaudeScreens.moves(at, row, back = "left", forward = "right"))
        now = liveWait(agent) { s -> slider(s)?.takeIf { it.selected != at } } ?: now
    }
    if (now.selected != row) {
        runCatching { closeLivePicker(agent) }
        throw liveMenuUp(agent)
    }
    sendKeys(agent, listOf("enter"))
    val look = liveWait(agent, tries = 20) { AgyScreens.footer(it) }
    return AgentLiveOutcome.Done(look?.let { AgentLiveLook(it.mode, it.model, it.effort) })
}

private fun liveMenuUp(agent: HerdrAgent) =
    HerdrError(ClaudeLiveSwitch.MENU_MISSING, "${agent.kind?.displayName ?: "The agent"} did not show its menu")

private fun liveBusy(agent: HerdrAgent) =
    HerdrError(HerdrError.AGENT_BLOCKED, "${agent.kind?.displayName ?: "The agent"} is busy")

/** Reads the screen until [parse] finds what it looks for; null when it never does. The agent redraws a moment after a key lands. */
private fun <T> AgentRemote.liveWait(agent: HerdrAgent, tries: Int = 10, parse: (String) -> T?): T? {
    for (attempt in 0 until tries) {
        if (attempt > 0) Thread.sleep(200)
        parse(screen(agent))?.let { return it }
    }
    return null
}
