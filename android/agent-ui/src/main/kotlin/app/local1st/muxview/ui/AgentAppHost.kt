package app.local1st.muxview.ui

import android.app.Activity
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.CodexModelCatalog

/**
 * The app around one agent's screens on one host: what it keeps for them,
 * how they reach the agent's files, and what it adds beside them (a file
 * browser, a terminal, a guide to installing Herdr). Each extra is optional;
 * a screen offers only what the app has. Mirrors `AgentAppHost` in MuxviewUI
 * on iOS.
 */
interface AgentAppHost {
    /** The app's name, as the screens' copy names it ("… when you come back to XFiles"). */
    val appName: String

    /** What is kept for this agent on this host between visits. */
    val memory: AgentMemory

    /** The agent's files, for Setup's forms. */
    val files: AgentFiles

    /** Leaves the agent's screens: Back on the first one. */
    fun close()

    /**
     * Shows [path] on this host in the app's own file browser, or opens the
     * file when [open]. Null when the app has no browser; the screens then
     * offer no Show Files or View File.
     */
    val showFiles: ((path: String, open: Boolean) -> Unit)? get() = null

    /** Opens the app's terminal on this host, in Herdr's [session] when given. Null: no terminal. */
    val openTerminal: ((session: String?) -> Unit)? get() = null

    /**
     * Where the app keeps the conversations these screens open, beside its own
     * terminals. Null: the screens keep a row of them for themselves, which
     * lasts as long as they do.
     */
    val openPages: OpenPages? get() = null

    /** Shows how to install Herdr on this host. Null: the card says Herdr is missing, with no button. */
    val installHerdr: (() -> Unit)? get() = null

    /**
     * How the app keeps sessions running on this host, for Setup's "Keep
     * sessions running" row: its value and what a tap opens. Null hides the row.
     */
    val keepSessions: AgentHostSetting? get() = null

    /** A turn sent from these screens finished with an answer. */
    fun turnFinished() {}

    /**
     * The person left a conversation in which a turn finished, with no question
     * waiting: a calm moment, as for a store's rating card. [stillCalm] turns
     * false once another conversation shows.
     */
    fun sessionLeft(activity: Activity, stillCalm: () -> Boolean) {}
}

/** The name of the app around the screens, for copy that names it as `{app}`. */
internal val LocalAgentAppName = androidx.compose.runtime.staticCompositionLocalOf { "" }

/** A string whose copy names the app around the screens as `{app}`. */
@androidx.compose.runtime.Composable
internal fun appString(@androidx.annotation.StringRes id: Int, vararg args: Any): String =
    androidx.compose.ui.res.stringResource(id, *args).replace("{app}", LocalAgentAppName.current)

/** One of the app's own settings, shown as a row: its current [value], and what a tap opens. */
class AgentHostSetting(val value: String, val open: () -> Unit)

/**
 * What the screens keep for one agent on one host between visits. The app
 * decides where it lives; [AgentMemory.InMemory] keeps it for the run.
 */
interface AgentMemory {
    /** How New Session and Continue start the agent, until the person picks again. */
    var startOptions: AgentStartOptions

    /** The models Codex or Grok Build listed when last asked; null before that. */
    var models: CodexModelCatalog?

    /** The unsent message of one session. */
    fun draft(session: String): String

    fun setDraft(text: String, session: String)

    /** The app closed the session's Herdr tab after it sat idle; a message typed into it resumes it. */
    fun closedIdle(session: String): Boolean

    fun noteClosedIdle(sessions: List<String>)

    fun forgetClosedIdle(session: String)

    /** Kept only while the app runs. */
    class InMemory : AgentMemory {
        override var startOptions = AgentStartOptions()
        override var models: CodexModelCatalog? = null
        private val drafts = HashMap<String, String>()
        private val idle = HashSet<String>()

        @Synchronized override fun draft(session: String): String = drafts[session.lowercase()].orEmpty()

        @Synchronized override fun setDraft(text: String, session: String) {
            if (text.isEmpty()) drafts.remove(session.lowercase()) else drafts[session.lowercase()] = text
        }

        @Synchronized override fun closedIdle(session: String): Boolean = session.lowercase() in idle

        @Synchronized override fun noteClosedIdle(sessions: List<String>) {
            idle += sessions.map(String::lowercase)
        }

        @Synchronized override fun forgetClosedIdle(session: String) {
            idle -= session.lowercase()
        }
    }
}
