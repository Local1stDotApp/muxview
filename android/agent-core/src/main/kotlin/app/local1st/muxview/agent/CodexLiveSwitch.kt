package app.local1st.muxview.agent

/** What comes after a pick in one of Codex's pickers. */
sealed interface CodexPickStep {
    /**
     * Codex shows another step (a model's reasoning levels, "More
     * reasoning…", the Full Access question, or the list again after Cancel).
     */
    data class Picker(val picker: CodexScreens.Picker) : CodexPickStep

    /** Codex is back at its box. */
    data object Done : CodexPickStep
}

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

/** Shift+Tab until the footer shows Plan mode [on] (or off). Codex cycles Default and Plan. */
fun AgentRemote.setCodexPlan(agent: HerdrAgent, on: Boolean) = core { it.setCodexPlan(agent.toFfi(), on) }
