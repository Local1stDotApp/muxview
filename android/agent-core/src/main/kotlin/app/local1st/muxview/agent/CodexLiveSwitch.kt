package app.local1st.muxview.agent

/** What comes after a pick in one of Codex's pickers. */
sealed interface CodexPickStep {
    /**
     * Codex shows another step (a model's reasoning levels, "More
     * reasoning…", the Full Access question, or the list again after Cancel).
     */
    data class Picker(val picker: CodexScreens.Picker) : CodexPickStep

    /** Codex is back at its box; its footer as it reads now. */
    data class Done(val footer: CodexScreens.Footer?) : CodexPickStep
}

/**
 * Changing a running Codex session from the phone through Codex's own
 * `/model` and `/permissions` pickers and Shift+Tab, as at the desk (see
 * [CodexScreens]). The app shows each step's rows in Codex's words and
 * presses the keys for the row picked. Nothing is written: where Codex's
 * Enter would also save the pick as the default (`enter default`), only `s`
 * (this session only) is pressed, and a step that offers no `s` is left.
 * Every call blocks; run it on `Dispatchers.IO`. Mirrors the `AgentRemote`
 * extension in `CodexLiveSwitch.swift` on iOS.
 *
 * Errors are [HerdrError]s with [ClaudeLiveSwitch]'s codes (the menu did not
 * show, or has no such row), [HerdrError.AGENT_BLOCKED],
 * [HerdrError.INPUT_NOT_EMPTY], or Herdr's own; the screen puts them in
 * Codex's words.
 */
object CodexLiveSwitch {
    /**
     * Whether the footer names the level and model just picked. Codex's
     * default level may read as "default".
     */
    fun footerShows(footer: CodexScreens.Footer, effort: String?, model: String?, isDefault: Boolean): Boolean {
        if (model != null && !footer.model.equals(model, ignoreCase = true)) return false
        if (effort == null) return true
        return footer.effort == effort || (footer.effort == null && isDefault)
    }

    /** The same step: what the app showed is what Codex still shows. */
    internal fun sameStep(a: CodexScreens.Picker, b: CodexScreens.Picker): Boolean =
        a.title == b.title && a.rows.map { it.label } == b.rows.map { it.label }
}

/**
 * Codex's footer now; null while its box is not on screen. [tries] reads
 * again while a picker is still closing.
 */
fun AgentRemote.codexFooter(agent: HerdrAgent, tries: Int = 1): CodexScreens.Footer? =
    codexWait(agent, tries) { CodexScreens.footer(it) }

/**
 * One look at a resting Codex's screen: a picker or question it waits at though
 * Herdr reads it as idle, what it runs in the background, and its footer.
 */
fun AgentRemote.codexScreen(agent: HerdrAgent): CodexScreens.Look = CodexScreens.look(screen(agent))

/**
 * Types [command] (`/model`, `/permissions`) into an idle Codex whose box is
 * empty and returns the picker it opens.
 */
fun AgentRemote.openCodexPicker(agent: HerdrAgent, command: String): CodexScreens.Picker {
    val now = current(agent)
    if (!now.status.acceptsPrompt) throw HerdrError(HerdrError.AGENT_BLOCKED, "Codex is busy")
    val ansi = readScreen(agent, ansi = true)
    // Without colours (herdr-core) its hint reads as text; see [AgentScreens].
    val read = if (!agent.screenHasColours) {
        AgentScreens.inputBox(AgentKind.CODEX, ansi, plain = true)?.isEmpty
    } else {
        CodexScreens.inputIsEmpty(ansi)
    }
    val empty = read ?: throw codexMenuUp()
    // The command would join what is typed there.
    if (!empty) throw HerdrError(HerdrError.INPUT_NOT_EMPTY, "Codex's input box holds text")
    type(agent, command)
    return codexWait(agent, tries = 15) { CodexScreens.picker(it) } ?: throw codexMenuUp()
}

/**
 * Picks [row] of [shown], the step the app showed: `s` where Codex offers
 * it, else Enter. Returns what Codex shows next.
 */
fun AgentRemote.pickCodexRow(agent: HerdrAgent, shown: CodexScreens.Picker, row: Int): CodexPickStep {
    val first = codexWait(agent) { CodexScreens.picker(it) }
    if (first == null || !CodexLiveSwitch.sameStep(first, shown) || row !in shown.rows.indices) throw codexMenuUp()
    var picker: CodexScreens.Picker = first
    for (attempt in 0 until 3) {
        val at = picker.cursor ?: break
        if (at == row) break
        sendKeys(agent, CodexScreens.moves(at, row))
        picker = codexWait(agent) { screen -> CodexScreens.picker(screen)?.takeIf { it.cursor != at } } ?: picker
    }
    val ready = picker
    if (ready.cursor != row) {
        runCatching { closeCodexPicker(agent) }
        throw codexMenuUp()
    }
    // The keys line as it reads with the cursor on the row. "More
    // reasoning…" opens the higher levels and saves nothing; on a level,
    // Enter would save it in config.toml, so only `s` is pressed.
    val key = when {
        ready.moreRow == row -> "enter"
        ready.offersSessionOnly -> "s"
        ready.enterSavesDefault -> {
            runCatching { closeCodexPicker(agent) }
            throw HerdrError(ClaudeLiveSwitch.CHOICE_MISSING, "Codex's menu has no \"${shown.rows[row].label}\" for this session only")
        }
        else -> "enter"
    }
    sendKeys(agent, listOf(key))
    // A level picked with `s`: Codex is back at its box a moment before its
    // footer names the new level (and model), so the footer is read until it does.
    val picked = if (key == "s") ready.levels[row] else null
    val pickedModel = if (key == "s") ready.reasoningModel else null
    val pickedDefault = ready.rows[row].isDefault
    var lastFooter: CodexScreens.Footer? = null
    // Up to about 5 s: Codex 0.173 shows a new effort big in the footer's
    // place (`M A X`) for about 2.5 s first.
    val next = codexWait<CodexPickStep>(agent, tries = 25) { screen ->
        val step = CodexScreens.picker(screen)
        if (step != null) return@codexWait if (CodexLiveSwitch.sameStep(step, ready)) null else CodexPickStep.Picker(step)
        val footer = CodexScreens.footer(screen) ?: return@codexWait null
        lastFooter = footer
        if (CodexLiveSwitch.footerShows(footer, picked, pickedModel, pickedDefault)) CodexPickStep.Done(footer) else null
    }
    if (next != null) return next
    // The box is back but its footer still reads otherwise: what it says.
    lastFooter?.let { return CodexPickStep.Done(it) }
    runCatching { closeCodexPicker(agent) }
    throw codexMenuUp()
}

/** Esc until Codex is back at its box, as at the desk; each Esc goes back one step. */
fun AgentRemote.closeCodexPicker(agent: HerdrAgent) {
    repeat(4) {
        // A question drawn over the conversation leaves the box under it.
        if (CodexScreens.picker(screen(agent)) == null) return
        sendKeys(agent, listOf("esc"))
        Thread.sleep(300)
    }
}

/**
 * Shift+Tab until the footer shows Plan mode [on] (or off). Codex cycles
 * Default and Plan. Returns the footer as it reads then.
 */
fun AgentRemote.setCodexPlan(agent: HerdrAgent, on: Boolean): CodexScreens.Footer {
    val now = current(agent)
    if (now.status == HerdrAgentStatus.BLOCKED) throw HerdrError(HerdrError.AGENT_BLOCKED, "Codex is waiting at a question")
    var footer = codexFooter(agent) ?: throw codexMenuUp()
    repeat(3) {
        if (footer.plan == on) return footer
        sendKeys(agent, listOf("shift+tab"))
        val before = footer.plan
        val flipped = codexWait(agent, tries = 25) { screen -> CodexScreens.footer(screen)?.takeIf { it.plan != before } } ?: throw codexMenuUp()
        footer = codexSettled(agent, flipped)
    }
    if (footer.plan != on) throw codexMenuUp()
    return footer
}

// ---- Steps ----

/**
 * The footer once Codex has redrawn it. Codex 0.169 keeps a model and effort
 * for each of Default and Plan mode: as Plan mode ends, the footer first loses
 * its "Plan mode" with Plan's effort still in it, slides away, and comes back
 * with Default's ("Model changed to gpt-6-luna max for Default mode."). Read
 * until three reads in a row agree, [first] being the first of them. Codex
 * 0.173 shows the new effort big in the footer's place for about 2.5 s on the way.
 */
private fun AgentRemote.codexSettled(agent: HerdrAgent, first: CodexScreens.Footer): CodexScreens.Footer {
    var last: CodexScreens.Footer? = first
    var same = 1
    repeat(25) {
        Thread.sleep(200)
        val now = CodexScreens.footer(screen(agent))
        same = if (now != null && now == last) same + 1 else 1
        last = now
        if (same >= 3 && now != null) return now
    }
    return last ?: first
}

private fun codexMenuUp() = HerdrError(ClaudeLiveSwitch.MENU_MISSING, "Codex did not show its menu")

/**
 * Reads the screen until [parse] finds what it looks for; null when it never
 * does. Codex redraws a moment after a key lands.
 */
private fun <T : Any> AgentRemote.codexWait(agent: HerdrAgent, tries: Int = 10, parse: (String) -> T?): T? {
    for (attempt in 0 until tries) {
        if (attempt > 0) Thread.sleep(200)
        parse(screen(agent))?.let { return it }
    }
    return null
}
