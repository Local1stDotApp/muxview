package app.local1st.muxview.agent

import app.local1st.muxview.ffi.dialogQuestionLine
import app.local1st.muxview.ffi.herdrAgentArguments
import app.local1st.muxview.ffi.herdrConstants
import app.local1st.muxview.ffi.herdrSanitizeSessionName

/** What Herdr says an agent is doing. */
enum class HerdrAgentStatus(val rawValue: String) {
    IDLE("idle"),
    WORKING("working"),

    /** Waiting at an approval or question dialog. */
    BLOCKED("blocked"),

    /** Finished a turn nobody has looked at yet. */
    DONE("done"),
    UNKNOWN("unknown"),
    ;

    /** The agent is at its prompt and takes a message. */
    val acceptsPrompt: Boolean get() = this == IDLE || this == DONE

    companion object {
        fun fromRawValue(rawValue: String): HerdrAgentStatus? = entries.firstOrNull { it.rawValue == rawValue }
    }
}

/** One agent in a Herdr pane, as `herdr agent list` reports it. */
data class HerdrAgent(
    val paneId: String,
    val name: String? = null,
    /** Herdr's label for the agent, e.g. `claude`. */
    val agent: String? = null,
    val status: HerdrAgentStatus = HerdrAgentStatus.UNKNOWN,
    val cwd: String? = null,
    /** The agent's own terminal title; Claude Code puts the session title there. */
    val title: String? = null,
    /**
     * The agent's session id. Present only when the agent's Herdr integration
     * hook is installed; without it Herdr sees the screen but not the session.
     */
    val sessionId: String? = null,
    val sessionPath: String? = null,
    /**
     * The Herdr session the agent runs in: the location's own, the server's
     * default one (a plain `herdr` at the desk), or another named one.
     */
    val session: String? = null,
    /** The tab the pane sits in. */
    val tabId: String? = null,
    /** The pane Herdr has in front: the one an attached terminal shows. */
    val focused: Boolean = false,
    /** The agent's process, where the multiplexer says (herdr-core does). */
    val processId: Int? = null,
) {
    /** Pane ids repeat from one Herdr session to the next; the session tells them apart. */
    val id: String get() = session?.let { "$it/$paneId" } ?: paneId

    /** A terminal of herdr-core rather than a pane of Herdr's TUI. */
    val isCore: Boolean get() = session == HerdrCore.SESSION

    /** A terminal of Rex rather than a pane of Herdr's TUI. */
    val isRex: Boolean get() = session == Rex.SESSION

    /**
     * A terminal of herdr-core or Rex, which keep no session for it: its
     * agent is known by what it reports and by its process, and no hook tells
     * of it.
     */
    val knownByProcess: Boolean get() = isCore || isRex

    /**
     * Whether a terminal can show it: one attaches to its Herdr session or its
     * core terminal. Rex has no command that does.
     */
    val canOpenTerminal: Boolean get() = !isRex

    /**
     * What the SSH terminal attaches to show this agent: its Herdr session,
     * or its core terminal ([HerdrCore.attachSession]); nothing for a Rex
     * terminal.
     */
    val terminalSession: String?
        get() = when {
            isCore -> HerdrCore.attachSession(paneId)
            isRex -> null
            else -> session
        }

    /** The same agent, running [sessionId] now: Herdr was told, or its hook said so. */
    fun running(sessionId: String): HerdrAgent = copy(sessionId = sessionId, sessionPath = null)

    /** The same agent with no session: one whose pane moved on to a conversation that has no log yet (Codex after `/new`). */
    fun withoutSession(): HerdrAgent = copy(sessionId = null, sessionPath = null)

    /** The same agent in another state: a Codex waiting at a picker Herdr reads as idle is shown as waiting. */
    fun withStatus(status: HerdrAgentStatus): HerdrAgent = copy(status = status)

    /** What `herdr agent …` commands take: the name when there is one. */
    val target: String get() = name ?: paneId

    val kind: AgentKind? get() = agent?.let(AgentKind::fromRawValue)

    /**
     * The pane's title when it says something about the session. Until the
     * agent names its session the title is only the command ("claude").
     */
    val sessionTitle: String?
        get() {
            val title = title?.let(AgentText::trimSpaces)?.takeIf { it.isNotEmpty() } ?: return null
            val generic = AgentKind.entries.flatMap { listOf(it.displayName, it.binaryName, it.speakerName) }
            return if (generic.any { it.equals(title, ignoreCase = true) }) null else title
        }
}

/** An error Herdr answered with, e.g. `server_not_running`, `agent_blocked`. */
class HerdrError(val code: String, override val message: String) : Exception(message) {
    override fun equals(other: Any?): Boolean =
        other is HerdrError && other.code == code && other.message == message

    override fun hashCode(): Int = 31 * code.hashCode() + message.hashCode()

    override fun toString(): String = "HerdrError(code=$code, message=$message)"

    companion object {
        const val SERVER_NOT_RUNNING = "server_not_running"
        const val AGENT_BLOCKED = "agent_blocked"

        /** Claude Code's input box kept text XFiles could not clear, so the message was not typed after it. */
        const val INPUT_NOT_EMPTY = "input_not_empty"

        /** Herdr is missing, or it printed nothing this client understands. */
        const val NO_REPLY = "no_reply"

        /** The agent's terminal ended, or runs no agent now. */
        const val AGENT_GONE = "agent_not_found"
    }
}

enum class HerdrIntegrationState {
    NOT_INSTALLED,
    CURRENT,
    OUTDATED,
}

/**
 * One Herdr session on a server: the one a plain `herdr` at the desk uses, or
 * another an agent runs in. Muxview's Rust core builds and runs Herdr's
 * commands; this names the session, and the arguments an agent starts with.
 */
class HerdrCLI(session: String = HERDR_DEFAULT_SESSION) {
    val session: String = sanitizeSessionName(session, fallback = HERDR_DEFAULT_SESSION, maxLength = 32)

    override fun equals(other: Any?): Boolean = other is HerdrCLI && other.session == session

    override fun hashCode(): Int = session.hashCode()

    override fun toString(): String = "HerdrCLI(session=$session)"

    companion object {
        /**
         * `SshTerminalRecovery.defaultSessionName` on iOS: the session tmux and
         * Zellij attach unless the location names another. Not Herdr's.
         */
        val DEFAULT_SESSION_NAME: String get() = herdrConstants().defaultSessionName

        /**
         * The session a plain `herdr` attaches (`HerdrCLI.defaultSession` on
         * iOS). XFiles uses it too, so the desk, the phone and the agent apps
         * all see the same workspaces and agents.
         */
        val HERDR_DEFAULT_SESSION: String get() = herdrConstants().herdrDefaultSession

        /**
         * The agent's own arguments, before a first prompt: Codex resumes with a
         * subcommand (`codex resume <id>`), the Antigravity CLI with
         * `--conversation`, Claude Code and Grok with options in front.
         */
        fun agentArguments(
            kind: AgentKind,
            resume: String?,
            options: AgentStartOptions,
            newSessionId: String? = null,
        ): List<String> = herdrAgentArguments(kind.toFfi(), resume, options.toFfi(), newSessionId)

        /**
         * `HerdrCLI.sanitizeSessionName` on iOS
         * (`apple/Sources/MuxviewCore/Agents/HerdrCLI.swift`): lowercase
         * letters, digits, `-` and `_` only, so the name is safe unquoted in a
         * shell command.
         */
        fun sanitizeSessionName(raw: String, fallback: String = "session", maxLength: Int = 32): String =
            herdrSanitizeSessionName(raw, fallback, maxLength)
    }
}

/** The part of an agent's screen that asks the person something. */
object AgentScreenText {
    /**
     * The line a dialog opens on when it is taller than its card: where its
     * question starts, above the first choice (`❯ 1. Yes`). An edit's
     * question sits under the whole diff; read from the top, the question and
     * its choices were out of sight. Up to four lines of the question show;
     * null when there is no numbered choice.
     */
    fun questionLine(dialog: String): Int? = dialogQuestionLine(dialog)
}
