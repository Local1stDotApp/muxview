package app.local1st.muxview.agent

import app.local1st.muxview.ffi.herdrAgentArguments
import app.local1st.muxview.ffi.herdrConstants
import app.local1st.muxview.ffi.herdrSanitizeSessionName
import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import java.util.Locale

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
     * Whether its screen is read with its colours, which tell a hint from
     * what was typed: Herdr's TUI and Rex keep them, herdr-core does not.
     */
    val screenHasColours: Boolean get() = !isCore

    /**
     * Whether a terminal can show it: one attaches to its Herdr session or its
     * core terminal. Rex has no command that does.
     */
    val canOpenTerminal: Boolean get() = !isRex

    internal val runtime: TerminalRuntime?
        get() = when {
            isCore -> TerminalRuntime.CORE
            isRex -> TerminalRuntime.REX
            else -> null
        }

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

    /** The same agent, as found in [session]. */
    fun inSession(session: String): HerdrAgent = copy(session = session)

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
        const val AGENT_NOT_READY = "agent_not_ready"

        /** Claude Code's input box kept text XFiles could not clear, so the message was not typed after it. */
        const val INPUT_NOT_EMPTY = "input_not_empty"

        /** Herdr is missing, or it printed nothing this client understands. */
        const val NO_REPLY = "no_reply"

        /** Herdr handed back an agent that runs another session than the one asked for. */
        const val OTHER_SESSION = "other_session"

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
     * The dialog a blocked agent is waiting on: what follows the last
     * full-width rule on its screen, the same region Herdr reads to decide
     * the agent is blocked. Falls back to the last lines of the screen.
     * Claude Code's questions draw a rule inside their list of choices
     * ("6. Chat about this" sits under one), so a list that goes on below a
     * rule starts at the rule above it.
     */
    fun dialog(fromScreen: String, maxLines: Int = 40): String {
        // Dashed separators inside the dialog (around a diff, say) wrap into
        // several lines of dots on a phone; the text reads fine without them.
        val lines = dialogLines(fromScreen).map { if (isSeparator(it)) "" else it }
        // Blank runs waste a phone screen; keep one.
        var kept = ArrayList<String>()
        for (line in lines) {
            if (line.isEmpty() && (kept.lastOrNull()?.isEmpty() ?: true)) continue
            kept.add(line)
        }
        if (kept.size > maxLines) kept = ArrayList(kept.takeLast(maxLines))
        return kept.joinToString("\n")
    }

    /**
     * The dialog's lines as the screen has them, separators included, for
     * [dialog] and [AgentDialogLayout].
     */
    internal fun dialogLines(fromScreen: String): List<String> = dialogRegion(fromScreen).lines

    /**
     * The dialog's lines, and whether they start under a rule: false when the
     * dialog's top has scrolled off the screen.
     */
    internal class DialogRegion(val lines: List<String>, val afterRule: Boolean)

    internal fun dialogRegion(fromScreen: String): DialogRegion {
        var lines = AgentText.lines(fromScreen, omitEmpty = false).map { it.trimEnd(AgentText::isWhitespace) }
        lines = lines.dropLastWhile { it.isEmpty() }
        var rule = lines.indexOfLast(::isRule)
        while (rule >= 0) {
            val next = lines.subList(rule + 1, lines.size).firstOrNull { AgentText.trimSpaces(it).isNotEmpty() } ?: break
            val number = choiceNumber(next) ?: break
            if (number <= 1) break
            // No rule above: the screen's last lines, as with no rule at all.
            rule = lines.subList(0, rule).indexOfLast(::isRule)
        }
        if (rule < 0) {
            // Codex draws no rule above its question; it starts at Codex's own
            // last line ("• Running curl …"), not at the top of the screen.
            val first = lines.indexOfFirst { choiceNumber(it) == 1 }
            if (first > 0) rule = lines.subList(0, first).indexOfLast { AgentText.trimSpaces(it).startsWith("• ") } - 1
            if (rule < -1) rule = -1
        }
        var afterRule = false
        if (rule >= 0 && rule < lines.size - 1) {
            afterRule = isRule(lines[rule])
            lines = lines.subList(rule + 1, lines.size)
        }
        return DialogRegion(lines, afterRule)
    }

    /**
     * How wide the screen's rules are: the terminal's width, near enough to
     * tell a line it wrapped from one that ended. Null with no rule.
     */
    internal fun ruleWidth(ofScreen: String): Int? =
        AgentText.lines(ofScreen)
            .map { it.trimEnd(AgentText::isWhitespace) }
            .filter(::isRule)
            .maxOfOrNull { AgentText.characters(it).size }

    /** A full-width rule (`────`), as opposed to a dashed separator. */
    internal fun isRuleLine(line: String): Boolean = isRule(line)

    /** A separator line of any kind: a rule or dashes. */
    internal fun isSeparatorLine(line: String): Boolean = isSeparator(line)

    /**
     * The last lines a pane shows after a start that failed, without the
     * shell prompt it came back to: usually the agent's own error.
     */
    fun failureLines(screen: String, count: Int = 3): String {
        val lines = AgentText.lines(screen).map { it.trimEnd(AgentText::isWhitespace) }
            .filter { AgentText.trimSpaces(it).isNotEmpty() }.toMutableList()
        if (lines.isNotEmpty() && Regex("[%$#>] ?$").containsMatchIn(lines.last())) lines.removeAt(lines.size - 1)
        return lines.takeLast(count).joinToString("\n")
    }

    /** Digits the dialog offers as numbered choices (`❯ 1. Yes`, `2. No`). */
    fun choiceKeys(dialog: String): List<String> {
        val keys = ArrayList<String>()
        for (raw in AgentText.lines(dialog)) {
            val number = choiceNumber(raw) ?: continue
            if (number >= 10) continue
            val key = number.toString()
            if (key !in keys) keys.add(key)
        }
        return keys
    }

    /** The numbered choice the dialog's marker is on (`› 2. No`); null when none is marked. */
    fun markedChoice(dialog: String): Int? {
        for (raw in AgentText.lines(dialog)) {
            val line = AgentText.trimSpaces(raw)
            if (!(line.startsWith("❯") || line.startsWith("›") || line.startsWith(">"))) continue
            choiceNumber(raw)?.let { return it }
        }
        return null
    }

    /**
     * The line a dialog opens on when it is taller than its card: where its
     * question starts, above the first choice (`❯ 1. Yes`). An edit's
     * question sits under the whole diff; read from the top, the question and
     * its choices were out of sight. Up to four lines of the question show;
     * null when there is no numbered choice.
     */
    fun questionLine(dialog: String): Int? {
        val lines = dialog.split("\n")
        val first = lines.indexOfFirst { choiceNumber(it) == 1 }
        if (first < 0) return null
        fun blank(index: Int) = AgentText.trimSpaces(lines[index]).isEmpty()
        val last = (first - 1 downTo 0).firstOrNull { !blank(it) } ?: return first
        var start = last
        while (start > 0 && !blank(start - 1) && last - (start - 1) < 4) start -= 1
        return start
    }

    /** The number of a choice line (`❯ 2. No`, `  6. Chat about this`). */
    private fun choiceNumber(raw: String): Int? {
        var line = AgentText.trimSpaces(raw)
        // Claude Code marks the selected choice with ❯, Codex with ›.
        if (line.startsWith("❯") || line.startsWith("›") || line.startsWith(">")) {
            line = AgentText.trimSpaces(line.substring(1))
        }
        val digits = line.takeWhile { it in '0'..'9' }
        if (digits.isEmpty() || line.getOrNull(digits.length) != '.') return null
        return digits.toIntOrNull()
    }

    private fun isRule(line: String): Boolean {
        val trimmed = AgentText.trimSpaces(line)
        return trimmed.length >= 20 && trimmed.all { it == '─' }
    }

    private val separatorMarks: Set<Char> = setOf('╌', '╍', '┄', '┅', '┈', '┉', '─', '━', '═', '-', '·')

    private fun isSeparator(line: String): Boolean {
        val trimmed = AgentText.trimSpaces(line)
        return trimmed.length >= 20 && trimmed.all { it in separatorMarks }
    }
}
