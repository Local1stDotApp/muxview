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
    core { it.codexFooter(agent.toFfi(), tries) }?.toFooter()

/**
 * One look at a resting Codex's screen: a picker or question it waits at though
 * Herdr reads it as idle, what it runs in the background, and its footer.
 */
fun AgentRemote.codexScreen(agent: HerdrAgent): CodexScreens.Look = core { it.codexScreen(agent.toFfi()) }.toLook()

/**
 * Types [command] (`/model`, `/permissions`) into an idle Codex whose box is
 * empty and returns the picker it opens.
 */
fun AgentRemote.openCodexPicker(agent: HerdrAgent, command: String): CodexScreens.Picker =
    core { it.openCodexPicker(agent.toFfi(), command) }.toPicker()

/**
 * Picks [row] of [shown], the step the app showed: `s` where Codex offers
 * it, else Enter. Returns what Codex shows next.
 */
fun AgentRemote.pickCodexRow(agent: HerdrAgent, shown: CodexScreens.Picker, row: Int): CodexPickStep =
    core { it.pickCodexRow(agent.toFfi(), shown.toFfi(), row) }.toStep()

/** Esc until Codex is back at its box, as at the desk; each Esc goes back one step. */
fun AgentRemote.closeCodexPicker(agent: HerdrAgent) {
    core { it.closeCodexPicker(agent.toFfi()) }
}

/**
 * Shift+Tab until the footer shows Plan mode [on] (or off). Codex cycles
 * Default and Plan. Returns the footer as it reads then.
 */
fun AgentRemote.setCodexPlan(agent: HerdrAgent, on: Boolean): CodexScreens.Footer =
    core { it.setCodexPlan(agent.toFfi(), on) }.toFooter()
