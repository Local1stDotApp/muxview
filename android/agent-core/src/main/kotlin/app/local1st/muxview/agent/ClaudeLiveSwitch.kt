package app.local1st.muxview.agent

/** What Claude Code's screen shows about the running session. */
data class ClaudeLiveSettings(
    val mode: String,
    /** Null when Claude Code shows no effort (automatic). */
    val effort: String?,
    /** What runs in the background. */
    val background: ClaudeScreens.Background = ClaudeScreens.Background.NONE,
)

/**
 * How a switch through one of Claude Code's pickers ended. `effort` is what
 * the session runs at afterwards, as the picker showed it: a new model comes
 * with its own default.
 */
sealed interface ClaudeSwitchOutcome {
    val effort: String?

    data class Done(override val effort: String?) : ClaudeSwitchOutcome

    /**
     * Claude Code asks before it switches ("Switch model? … full history gets
     * re-read"). The question is up; [answer] picks a choice.
     */
    data class Question(val question: ClaudeScreens.Question, override val effort: String?) : ClaudeSwitchOutcome
}

/**
 * Changing a running Claude Code session from the phone, with the keys a
 * person uses at the desk (see [ClaudeScreens]). Nothing is written: the
 * pickers' `s` key applies a pick to this session only, and Shift+Tab never
 * saves. Every call blocks; run it on `Dispatchers.IO`. Mirrors the
 * `AgentRemote` extension in `ClaudeLiveSwitch.swift` on iOS.
 *
 * Errors are [HerdrError]s with these codes, or Herdr's own; the screen puts
 * them in words.
 */
object ClaudeLiveSwitch {
    /** Claude Code's menu, or its input box, did not show when expected; nothing was changed. */
    const val MENU_MISSING = "menu_missing"

    /** The menu has no row for the pick; nothing was changed. */
    const val CHOICE_MISSING = "choice_missing"

    /** Claude Code did not exit for a restart; nothing was started. */
    const val RESTART_FAILED = "restart_failed"
}

/**
 * The mode Claude Code's footer shows now; null when its input box is not on
 * screen (a menu or a dialog is up).
 */
fun AgentRemote.permissionMode(agent: HerdrAgent): String? = liveMode(screen(agent))

/**
 * The mode and effort Claude Code shows now, from one read of its screen;
 * null when its input box is not on screen. [tries] reads again while a menu
 * or a question is still closing.
 */
fun AgentRemote.liveSettings(agent: HerdrAgent, tries: Int = 1): ClaudeLiveSettings? =
    waitFor(agent, tries) { screen ->
        liveMode(screen)?.let {
            ClaudeLiveSettings(
                it, ClaudeScreens.effortIndicator(screen),
                ClaudeScreens.background(screen) ?: ClaudeScreens.Background.NONE,
            )
        }
    }

private fun liveMode(screen: String): String? {
    if (ClaudeInputBox.parse(screen) == null) return null
    // A footer that names no mode is Manual, as versions before 2.1.3xx draw it.
    return ClaudeScreens.permissionMode(screen) ?: "default"
}

/**
 * Presses Shift+Tab until the footer shows [mode]. False when a whole round
 * passes without it: Claude Code offers Bypass only when it was started with
 * it allowed.
 */
fun AgentRemote.switchPermissionMode(agent: HerdrAgent, mode: String): Boolean {
    requireNotBlocked(agent)
    var current = permissionMode(agent) ?: throw menuUp()
    val seen = ArrayList<String>()
    repeat(ClaudeScreens.MODE_CYCLE.size + 1) {
        if (current == mode) return true
        if (current in seen) return false
        seen += current
        sendKeys(agent, listOf("shift+tab"))
        val before = current
        current = waitFor(agent) { screen -> liveMode(screen)?.takeIf { it != before } } ?: throw menuUp()
    }
    return current == mode
}

/**
 * Picks [alias] (`opus`, `sonnet`, `haiku`, `fable`) in Claude Code's
 * `/model` picker for this session only.
 */
fun AgentRemote.switchModel(agent: HerdrAgent, alias: String): ClaudeSwitchOutcome {
    openPicker(agent, "/model")
    var picker = waitFor(agent) { ClaudeScreens.modelPicker(it) } ?: throw menuUp()
    val target = picker.indexOfModel(alias)
    if (!picker.offersSessionOnly || target == null) {
        runCatching { sendKeys(agent, listOf("esc")) }
        throw HerdrError(ClaudeLiveSwitch.CHOICE_MISSING, "Claude Code's menu has no \"$alias\"")
    }
    if (picker.rows[target].isCurrent) {
        // Already the session's model, whatever the log said last.
        sendKeys(agent, listOf("esc"))
        return ClaudeSwitchOutcome.Done(picker.effort)
    }
    for (attempt in 0 until 3) {
        val at = picker.cursor ?: break
        if (at == target) break
        sendKeys(agent, ClaudeScreens.moves(at, target, back = "up", forward = "down"))
        picker = waitFor(agent) { screen -> ClaudeScreens.modelPicker(screen)?.takeIf { it.cursor != at } } ?: picker
    }
    if (picker.cursor != target) giveUp(agent)
    sendKeys(agent, listOf("s"))
    return afterPick(agent, picker.effort)
}

/** Sets [level] (`low` … `max`) in Claude Code's `/effort` slider for this session only. */
fun AgentRemote.switchEffort(agent: HerdrAgent, level: String): ClaudeSwitchOutcome {
    openPicker(agent, "/effort")
    var slider = waitFor(agent) { ClaudeScreens.effortSlider(it) } ?: throw menuUp()
    val target = slider.levels.indexOf(level)
    if (!slider.offersSessionOnly || target < 0) {
        runCatching { sendKeys(agent, listOf("esc")) }
        throw HerdrError(ClaudeLiveSwitch.CHOICE_MISSING, "Claude Code's menu has no \"$level\"")
    }
    if (slider.selected == target) {
        sendKeys(agent, listOf("esc"))
        return ClaudeSwitchOutcome.Done(level)
    }
    for (attempt in 0 until 3) {
        if (slider.selected == target) break
        val before = slider.selected
        // From automatic (no mark) the slider is walked down to its first level.
        val keys = before?.let { ClaudeScreens.moves(it, target, back = "left", forward = "right") }
            ?: List(slider.levels.size) { "left" }
        sendKeys(agent, keys)
        slider = waitFor(agent) { screen -> ClaudeScreens.effortSlider(screen)?.takeIf { it.selected != before } } ?: slider
    }
    if (slider.selected != target) giveUp(agent)
    sendKeys(agent, listOf("s"))
    return afterPick(agent, level)
}

/**
 * Answers the question a switch brought up, by the choice's digit. Claude
 * Code's "No, go back" goes back to the picker it came from; that is closed
 * without a pick, as Esc does at the desk, so Claude Code is at its prompt
 * again either way.
 */
fun AgentRemote.answer(agent: HerdrAgent, key: String) {
    sendKeys(agent, listOf(key))
    val backInPicker = waitFor(agent) { screen ->
        when {
            // Still closing.
            ClaudeScreens.question(screen) != null -> null
            ClaudeInputBox.parse(screen) != null -> false
            ClaudeScreens.modelPicker(screen) != null || ClaudeScreens.effortSlider(screen) != null -> true
            else -> null
        }
    }
    if (backInPicker == true) sendKeys(agent, listOf("esc"))
}

/**
 * Ends Claude Code in its pane with `/exit` and starts it again on the same
 * session with [options] on its command line: what a person does at the desk
 * to turn on something Claude Code takes only at start (Bypass permissions).
 * The conversation carries on.
 */
fun AgentRemote.restart(agent: HerdrAgent, sessionId: String, options: AgentStartOptions, label: String): HerdrAgent {
    requireIdleAndEmpty(agent)
    if (agent.knownByProcess) {
        val arguments = HerdrCLI.agentArguments(AgentKind.CLAUDE, resume = sessionId, options = options)
        return restartInTerminal(agent, AgentKind.CLAUDE, sessionId, arguments, agent.cwd, label)
    }
    val herdr = cli(agent)
    HerdrReply.check(run(herdr.prompt(agent.target, "/exit"), timeoutSeconds = 20))
    var gone = false
    for (attempt in 0 until 40) {
        Thread.sleep(250)
        val agents = runCatching { HerdrReply.agents(run(herdr.agentList(), timeoutSeconds = 12)) }.getOrNull() ?: continue
        if (agents.none { it.paneId == agent.paneId }) {
            gone = true
            break
        }
    }
    if (!gone) throw HerdrError(ClaudeLiveSwitch.RESTART_FAILED, "Claude Code did not exit, so it was not restarted")
    val arguments = HerdrCLI.agentArguments(AgentKind.CLAUDE, resume = sessionId, options = options)
    return try {
        startAgent(herdr, HerdrCLI.agentName(sessionId), AgentKind.CLAUDE, agent.paneId, arguments, known = sessionId)
    } catch (error: Exception) {
        // The pane closed with Claude Code (it was the pane's own command): a new one.
        val cwd = agent.cwd ?: throw error
        start(AgentKind.CLAUDE, cwd, label, resume = sessionId, options = options)
    }
}

/**
 * What each Claude Code runs in the background, by agent id, from one read of
 * the bottom of their screens. An agent whose screen shows no input box (a
 * dialog is up) is left out.
 */
fun AgentRemote.backgrounds(agents: List<HerdrAgent>): Map<String, ClaudeScreens.Background> {
    if (herdr == null || agents.isEmpty()) return emptyMap()
    val screens = HerdrReply.screenBottoms(run(HerdrCLI.screenBottoms(agents), timeoutSeconds = 15))
    return screens.mapNotNull { (id, screen) -> ClaudeScreens.background(screen)?.let { id to it } }.toMap()
}

/** An agent that ended its turn, as its screen shows it. */
data class AgentRestingScreen(
    /** Commands or agents it still runs in the background. */
    val background: Int,
    /** It waits at a question Herdr does not see (Codex's pickers). */
    val asking: Boolean,
)

/**
 * What the screens of agents that ended their turn say, in one `exec`, by agent
 * id: how much each runs in the background, and whether a Codex waits at a
 * picker Herdr reads as idle. A list shows these.
 */
fun AgentRemote.restingScreens(agents: List<HerdrAgent>): Map<String, AgentRestingScreen> {
    if (herdr == null || agents.isEmpty()) return emptyMap()
    val screens = HerdrReply.screenBottoms(run(HerdrCLI.screenBottoms(agents), timeoutSeconds = 15))
    val found = LinkedHashMap<String, AgentRestingScreen>()
    for (agent in agents) {
        val screen = screens[agent.id] ?: continue
        when (agent.kind) {
            AgentKind.CLAUDE -> {
                val work = ClaudeScreens.background(screen) ?: continue
                found[agent.id] = AgentRestingScreen(work.count, asking = false)
            }
            AgentKind.CODEX -> {
                val look = CodexScreens.look(screen)
                found[agent.id] = AgentRestingScreen(look.background ?: 0, asking = look.dialog != null)
            }
            // Its trust question, which Herdr reads as idle.
            AgentKind.GROK -> found[agent.id] = AgentRestingScreen(0, asking = GrokScreens.dialog(screen) != null)
            AgentKind.AGY, null -> continue
        }
    }
    return found
}

// ---- Steps ----

/**
 * Types a slash command into an idle Claude Code whose box is empty. A box
 * with text in it is left alone: the command would join that text.
 */
private fun AgentRemote.openPicker(agent: HerdrAgent, command: String) {
    requireIdleAndEmpty(agent)
    type(agent, command)
}

private fun AgentRemote.requireIdleAndEmpty(agent: HerdrAgent) {
    val now = current(agent)
    if (!now.status.acceptsPrompt) throw HerdrError(HerdrError.AGENT_BLOCKED, "Claude Code is busy")
    val box = inputBox(agent) ?: throw menuUp()
    if (!box.isEmpty) throw HerdrError(HerdrError.INPUT_NOT_EMPTY, "Claude Code's input box holds text")
}

private fun AgentRemote.requireNotBlocked(agent: HerdrAgent) {
    val now = current(agent)
    if (now.status == HerdrAgentStatus.BLOCKED) throw HerdrError(HerdrError.AGENT_BLOCKED, "Claude Code is waiting at a question")
}

/** After `s`: the picker closes, or Claude Code asks first. */
private fun AgentRemote.afterPick(agent: HerdrAgent, effort: String?): ClaudeSwitchOutcome =
    waitFor(agent, tries = 15) { screen ->
        ClaudeScreens.question(screen)?.let { return@waitFor ClaudeSwitchOutcome.Question(it, effort) }
        if (ClaudeInputBox.parse(screen) != null) ClaudeSwitchOutcome.Done(effort) else null
    } ?: giveUp(agent)

/** The picker did not do what was asked: it is closed without a pick. */
private fun AgentRemote.giveUp(agent: HerdrAgent): Nothing {
    runCatching { sendKeys(agent, listOf("esc")) }
    throw menuUp()
}

private fun menuUp() = HerdrError(ClaudeLiveSwitch.MENU_MISSING, "Claude Code did not show its menu")

/**
 * Reads the screen until [parse] finds what it looks for; null when it never
 * does. The agent redraws a moment after a key lands.
 */
private fun <T : Any> AgentRemote.waitFor(agent: HerdrAgent, tries: Int = 10, parse: (String) -> T?): T? {
    for (attempt in 0 until tries) {
        if (attempt > 0) Thread.sleep(200)
        parse(screen(agent))?.let { return it }
    }
    return null
}
