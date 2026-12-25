package app.local1st.muxview.agent

import app.local1st.muxview.ffi.claudeSwitchCodes
import app.local1st.muxview.ffi.startConstants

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
 * saves. Every call blocks; run it on `Dispatchers.IO`.
 *
 * Errors are [HerdrError]s with these codes, or Herdr's own; the screen puts
 * them in words.
 */
object ClaudeLiveSwitch {
    /** The models Claude Code's `/model` lists by name. */
    val MODELS: List<String> get() = startConstants().liveModels

    /** Claude Code's menu, or its input box, did not show when expected; nothing was changed. */
    val MENU_MISSING: String get() = claudeSwitchCodes().menuMissing

    /** The menu has no row for the pick; nothing was changed. */
    val CHOICE_MISSING: String get() = claudeSwitchCodes().choiceMissing

    /** Claude Code did not exit for a restart; nothing was started. */
    val RESTART_FAILED: String get() = claudeSwitchCodes().restartFailed

    /**
     * Claude Code works, or waits for work in the background, so it was not
     * restarted. (At a question a switch fails with [HerdrError.AGENT_BLOCKED].)
     */
    val AGENT_BUSY: String get() = claudeSwitchCodes().agentBusy
}

/**
 * Presses Shift+Tab until the footer shows [mode]. False when a whole round
 * passes without it: Claude Code offers Bypass only when it was started with
 * it allowed.
 */
fun AgentRemote.switchPermissionMode(agent: HerdrAgent, mode: String): Boolean =
    core { it.switchPermissionMode(agent.toFfi(), mode) }

/**
 * Picks [alias] (`opus`, `sonnet`, `haiku`, `fable`) in Claude Code's
 * `/model` picker for this session only.
 */
fun AgentRemote.switchModel(agent: HerdrAgent, alias: String): ClaudeSwitchOutcome =
    core { it.switchModel(agent.toFfi(), alias) }.toOutcome()

/** Sets [level] (`low` … `max`) in Claude Code's `/effort` slider for this session only. */
fun AgentRemote.switchEffort(agent: HerdrAgent, level: String): ClaudeSwitchOutcome =
    core { it.switchEffort(agent.toFfi(), level) }.toOutcome()

/**
 * Turns Ultracode on or off with the switch in Claude Code's `/effort`, for
 * this session only; the effort stays as it was. Fails with
 * [ClaudeLiveSwitch.CHOICE_MISSING] where Claude Code has no such switch.
 */
fun AgentRemote.switchUltracode(agent: HerdrAgent, on: Boolean): ClaudeSwitchOutcome =
    core { it.switchUltracode(agent.toFfi(), on) }.toOutcome()

/**
 * Answers the question a switch brought up, by the choice's digit. Claude
 * Code's "No, go back" goes back to the picker it came from; that is closed
 * without a pick, as Esc does at the desk, so Claude Code is at its prompt
 * again either way.
 */
fun AgentRemote.answer(agent: HerdrAgent, key: String) {
    core { it.answer(agent.toFfi(), key) }
}

/**
 * Ends Claude Code in its pane with `/exit` and starts it again on the same
 * session with [options] on its command line: what a person does at the desk
 * to turn on something Claude Code takes only at start (Bypass permissions).
 * The conversation carries on.
 */
fun AgentRemote.restart(agent: HerdrAgent, sessionId: String, options: AgentStartOptions, label: String): HerdrAgent =
    core { it.restart(agent.toFfi(), sessionId, options.toFfi(), label) }.toAgent()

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
fun AgentRemote.restingScreens(agents: List<HerdrAgent>): Map<String, AgentRestingScreen> =
    core { remote -> remote.restingScreens(agents.map { it.toFfi() }) }.mapValues { it.value.toScreen() }
