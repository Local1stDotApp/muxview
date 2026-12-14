package app.local1st.muxview.agent

import app.local1st.muxview.ffi.AgentLiveSwitch as FfiAgentLiveSwitch
import app.local1st.muxview.ffi.liveLookOn
import app.local1st.muxview.ffi.liveModeSaves as ffiLiveModeSaves
import app.local1st.muxview.ffi.liveStepOn
import app.local1st.muxview.ffi.liveSwitchInfo
import app.local1st.muxview.ffi.liveSwitchSaves as ffiLiveSwitchSaves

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
val AgentKind.switchesLive: Boolean get() = liveSwitchInfo(toFfi()).switchesLive

/**
 * The modes Shift+Tab goes through in a running session, in its order. Grok
 * Build: Always-Approve, Normal, Plan, Auto-review. The Antigravity CLI: Auto,
 * Plan, its default, Accept edits.
 */
val AgentKind.liveModes: List<String>
    get() = liveSwitchInfo(toFfi()).liveModes

/**
 * The file the agent itself writes when a running session's mode or model is
 * switched, as it does at the desk; null when the switch stays with the
 * session. Grok Build 1.0.92 saves its mode (all but Plan), model and effort in
 * `config.toml`; the Antigravity CLI 1.5.22 its model and effort in
 * `settings.json`, never its mode.
 */
fun AgentKind.liveSwitchSaves(what: AgentLiveSwitch): String? = ffiLiveSwitchSaves(toFfi(), FfiAgentLiveSwitch.valueOf(what.name))

/**
 * The file Shift+Tab from [current] to [target] makes the agent save in: every
 * mode it stops at on the way is saved, but Grok Build's Plan. Null when none
 * is; the file when [current] is not known to be one of them, to be safe.
 */
fun AgentKind.liveModeSaves(current: String?, target: String): String? = ffiLiveModeSaves(toFfi(), current, target)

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
    fun look(kind: AgentKind, screen: String): AgentLiveLook? = liveLookOn(kind.toFfi(), screen)?.toLook()

    /** The picker step on the screen, if one of `/model` or `/effort` is up. */
    fun step(kind: AgentKind, screen: String): AgentLiveStep? = liveStepOn(kind.toFfi(), screen)?.toStep()
}

/** The mode, model and effort the screen shows; null while a picker or a dialog is up. */
fun AgentRemote.liveLook(agent: HerdrAgent, tries: Int = 1): AgentLiveLook? =
    core { it.liveLook(agent.toFfi(), tries) }?.toLook()

/** Presses Shift+Tab until the screen shows [mode]; throws when a whole round passes without it. */
fun AgentRemote.setLiveMode(agent: HerdrAgent, mode: String): AgentLiveLook =
    core { it.setLiveMode(agent.toFfi(), mode) }.toLook()

/**
 * Types `/model` (or `/effort`, for [AgentLiveChoice.EFFORT]) into an idle agent
 * whose box is empty and returns the first step of the picker it opens.
 */
fun AgentRemote.openLivePicker(agent: HerdrAgent, choice: AgentLiveChoice): AgentLiveStep =
    core { it.openLivePicker(agent.toFfi(), choice.toFfi()) }.toStep()

/**
 * Picks [row] of [shown], the step the app showed. Grok Build goes on to its
 * next step or switches; in the Antigravity CLI's `/model` a model only moves
 * the cursor, and its effort slider is the next step.
 */
fun AgentRemote.pickLiveRow(agent: HerdrAgent, shown: AgentLiveStep, row: Int): AgentLiveOutcome =
    core { it.pickLiveRow(agent.toFfi(), shown.toFfi(), row) }.toOutcome()

/**
 * Closes the picker without a pick, as at the desk: Esc, and for Grok Build the command it
 * leaves in its box taken out. Only the app's own `/model` or `/effort` is, with what Grok
 * wrote after it as its steps went on (`/model Grok 4.7`): anything else there was typed by
 * the person.
 */
fun AgentRemote.closeLivePicker(agent: HerdrAgent) {
    core { it.closeLivePicker(agent.toFfi()) }
}
