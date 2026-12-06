package app.local1st.muxview.agent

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

/** The screen text `herdr agent read` returns. */
enum class HerdrReadSource(val rawValue: String) {
    VISIBLE("visible"),
    RECENT("recent"),
    RECENT_UNWRAPPED("recent-unwrapped"),
}

/**
 * Commands for one Herdr session, each a complete SSH `exec` payload.
 *
 * Herdr 0.9.5 (protocol 22). Every command runs without a TTY and prints one
 * JSON object; errors go to stderr, which is folded into stdout here so one
 * parser reads both.
 */
class HerdrCLI(session: String = HERDR_DEFAULT_SESSION) {
    val session: String = sanitizeSessionName(session, fallback = HERDR_DEFAULT_SESSION, maxLength = 32)

    /** `herdr` for the default session, as at the desk; `herdr --session <name>` for another one an agent runs in. */
    internal val program: List<String>
        get() = if (session == HERDR_DEFAULT_SESSION) listOf("herdr") else listOf("herdr", "--session", session)

    private fun run(arguments: List<String>): String {
        val words = (program + arguments).map(AgentShell::quote)
        return AgentShell.login(
            listOf(
                NEEDS_HERDR,
                words.joinToString(" ") + " 2>&1",
            ),
        )
    }

    fun agentList(): String = run(listOf("agent", "list"))

    fun agentGet(target: String): String = run(listOf("agent", "get", target))

    /** Types `text` into the agent and presses Return. */
    fun prompt(target: String, text: String): String {
        // A leading dash would be read as an option; a space in front is not.
        val safe = if (text.startsWith("-")) " $text" else text
        return run(listOf("agent", "prompt", target, safe))
    }

    fun sendKeys(target: String, keys: List<String>): String = run(listOf("agent", "send-keys", target) + keys)

    /** What a pane shows, agent or not: a shell where the agent quit at once. */
    fun paneRead(paneId: String): String = run(listOf("pane", "read", paneId, "--source", "visible"))

    /** Which processes hold the pane's terminal; see [HerdrReply.shellIdle]. */
    fun paneProcessInfo(paneId: String): String = run(listOf("pane", "process-info", "--pane", paneId))

    /** Closes a pane XFiles opened for an agent that never came up. */
    fun paneClose(paneId: String): String = run(listOf("pane", "close", paneId))

    /** Plain text, not JSON; with [ansi], with the screen's colours and styles. */
    fun read(target: String, source: HerdrReadSource = HerdrReadSource.VISIBLE, lines: Int? = null, ansi: Boolean = false): String {
        val arguments = mutableListOf("agent", "read", target, "--source", source.rawValue)
        if (lines != null) arguments += listOf("--lines", lines.toString())
        if (ansi) arguments += listOf("--format", "ansi")
        return run(arguments)
    }

    /** Brings the agent's pane to the front, so the terminal opens on it. */
    fun focus(target: String): String = run(listOf("agent", "focus", target))

    fun workspaceList(): String = run(listOf("workspace", "list"))

    /** A new shell pane in `cwd`: a tab in `workspaceId`, or a first workspace. */
    fun createPane(workspaceId: String?, cwd: String, label: String): String {
        if (workspaceId != null) {
            return run(listOf("tab", "create", "--workspace", workspaceId, "--cwd", cwd, "--label", label, "--no-focus"))
        }
        return run(listOf("workspace", "create", "--cwd", cwd, "--label", label, "--no-focus"))
    }

    /**
     * Starts an agent in an idle shell pane. Returns once it is ready, or
     * with `agent_not_ready` when it stops at a dialog first.
     */
    fun startAgent(
        name: String,
        kind: AgentKind,
        paneId: String,
        arguments: List<String> = emptyList(),
        timeoutMs: Int = 45_000,
    ): String {
        val words = mutableListOf(
            "agent", "start", name, "--kind", kind.herdrKind, "--pane", paneId, "--timeout", timeoutMs.toString(),
        )
        if (arguments.isNotEmpty()) words += listOf("--") + arguments
        return run(words)
    }

    /**
     * Tells Herdr which session a pane runs, as Claude Code's integration
     * hook does at startup. Herdr keeps it in memory; no file is written.
     * Herdr takes it only from the hook's own source name.
     *
     * Herdr 0.9.5 keeps the report with the highest sequence number, as the
     * hook sends them (its time in nanoseconds), so the server's clock
     * numbers this one too. Once a pane has a session, Herdr moves it to
     * another only for a report that says how that one started:
     * [startSource] "clear" after a `/new`, as the hook says it.
     */
    fun reportSession(paneId: String, kind: AgentKind, sessionId: String, startSource: String? = null): String {
        val words = program + mutableListOf(
            "pane", "report-agent-session", paneId,
            "--source", kind.herdrSource, "--agent", kind.herdrKind,
            "--agent-session-id", sessionId,
        ).apply { if (startSource != null) addAll(listOf("--session-start-source", startSource)) }
        return AgentShell.login(
            listOf(
                NEEDS_HERDR,
                words.joinToString(" ") { AgentShell.quote(it) } + $$" --seq \"$(date +%s)999999999\" 2>&1",
            ),
        )
    }

    /**
     * Starts the session's server without a terminal attached, and waits
     * until it answers. A server already running is left alone.
     */
    fun startServer(): String {
        // The session name is letters, digits, `-` and `_`: safe unquoted.
        val herdr = program.joinToString(" ")
        return AgentShell.login(
            listOf(
                NEEDS_HERDR,
                // Not nohup: on a Mac it refuses to run without a terminal ("can't
                // detach from console"), as over this exec channel. An ignored
                // hangup survives the exec, and the login closing.
                "$herdr agent list >/dev/null 2>&1 || { (trap \"\" HUP; exec $herdr server </dev/null >/dev/null 2>&1) & }",
                $$"""i=0; while [ $i -lt 20 ]; do $${herdr} agent list >/dev/null 2>&1 && break; i=$((i+1)); sleep 0.25; done""",
                "$herdr agent list 2>&1",
            ),
        )
    }

    override fun equals(other: Any?): Boolean = other is HerdrCLI && other.session == session

    override fun hashCode(): Int = session.hashCode()

    override fun toString(): String = "HerdrCLI(session=$session)"

    companion object {
        /**
         * `SshTerminalRecovery.defaultSessionName` on iOS: the session tmux and
         * Zellij attach unless the location names another. Not Herdr's.
         */
        const val DEFAULT_SESSION_NAME = "xfiles"

        /**
         * The session a plain `herdr` attaches (`HerdrCLI.defaultSession` on
         * iOS). XFiles uses it too, so the desk, the phone and the agent apps
         * all see the same workspaces and agents.
         */
        const val HERDR_DEFAULT_SESSION = "default"

        private const val NEEDS_HERDR = "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }"

        const val DONE_MARKER = "xf-done"

        /** What the commands print where `herdr` is not installed. */
        const val NOT_INSTALLED_MARKER = "xf-no-herdr"

        /**
         * `agent list` for every Herdr session running on the server, each after
         * an `xf-session <name>` line. The default session, the one XFiles and
         * a plain `herdr` use, is asked first even when it is not running;
         * others (one an older XFiles started as `xfiles`, say) still have
         * agents to show. Then herdr-core's terminals (the Herdr app's), after
         * an `xf-core` line ([HerdrCore.LIST_LINES]), and Rex's, after an
         * `xf-rex` line ([Rex.LIST_LINES]); each where it is installed.
         * Without [herdr], neither Herdr nor core is asked; without [rex], Rex
         * is not.
         */
        fun liveAcrossSessions(herdr: Boolean = true, rex: Boolean = true): String {
            val own = HERDR_DEFAULT_SESSION
            // Session names are letters, digits, `_` and `-`; the JSON is one line.
            val running = $$"""herdr session list --json 2>/dev/null | tr '{' '\n' | grep -E '"running": ?true' | sed -n 's/.*"name": \{0,1\}"\([A-Za-z0-9_-]*\)".*/\1/p'"""
            val herdrLines = if (herdr) {
                listOf(
                    // A `while read` loop: zsh, a common login shell, does not split `$names`.
                    $$"""if command -v herdr >/dev/null 2>&1; then { echo $${own}; $${running}; } | awk '!seen[$0]++' | while IFS= read -r n; do """ +
                        $$"""echo "xf-session $n"; if [ "$n" = default ]; then herdr agent list </dev/null 2>&1; else herdr --session "$n" agent list </dev/null 2>&1; fi; echo; done; else echo $$NOT_INSTALLED_MARKER; fi""",
                ) + HerdrCore.LIST_LINES
            } else {
                listOf("echo $NOT_INSTALLED_MARKER", "echo ${HerdrCore.MISSING}")
            }
            val rexLines = if (rex) Rex.LIST_LINES else listOf("echo ${Rex.MISSING}")
            return AgentShell.login(herdrLines + rexLines + listOf("echo $DONE_MARKER"))
        }

        /**
         * The bottom of each agent's screen, each after an `xf-screen <id>`
         * line: Claude Code's footer and the background work listed under it.
         * One command for the lot, so a list of sessions costs one round trip.
         */
        fun screenBottoms(agents: List<HerdrAgent>, lines: Int = 24, ansi: Boolean = false): String {
            val script = mutableListOf<String>()
            if (agents.any { !it.knownByProcess }) script += NEEDS_HERDR
            if (agents.any { it.isCore }) script += HerdrCore.RESOLVE
            if (agents.any { it.isRex }) script += Rex.RESOLVE
            for (agent in agents) {
                val marker = "echo ${AgentShell.quote("xf-screen " + agent.id)}; "
                if (agent.isCore) {
                    // Core keeps no colours for a reader, and its screen is tall.
                    script += marker + $$"""[ -n "$hc" ] && "$hc" read """ + AgentShell.quote(agent.paneId) + " </dev/null 2>&1 | tail -n $lines"
                    continue
                }
                if (agent.isRex) {
                    // A capture holds the scrollback too, and ends with a line break.
                    val format = if (ansi) " --format vt" else ""
                    script += marker + $$"""[ -n "$rx" ] && REX_AUTOSTART=0 "$rx" capture -b """ + AgentShell.quote(agent.paneId) + format +
                        " </dev/null 2>/dev/null | tail -n $lines | tr -d '\\r'"
                    continue
                }
                val cli = HerdrCLI(agent.session ?: HERDR_DEFAULT_SESSION)
                val words = listOf("agent", "read", agent.target, "--source", "visible", "--lines", lines.toString()) +
                    (if (ansi) listOf("--format", "ansi") else emptyList())
                val read = (cli.program + words).joinToString(" ") { AgentShell.quote(it) }
                // An ANSI read ends without a line break; the next marker needs its own line.
                script += marker + "$read </dev/null 2>&1" + (if (ansi) "; echo" else "")
            }
            script += "echo $DONE_MARKER"
            return AgentShell.login(script)
        }

        /**
         * Closes the panes of agents XFiles started and no longer needs, each
         * in its own session, one `xf-closed <id>` line for each that went.
         * A tab with no other pane goes with its pane, a Rex window with its
         * terminal.
         */
        fun closePanes(agents: List<HerdrAgent>): String {
            val script = mutableListOf<String>()
            if (agents.any { !it.knownByProcess }) script += NEEDS_HERDR
            if (agents.any { it.isCore }) script += HerdrCore.RESOLVE
            if (agents.any { it.isRex }) script += listOf(Rex.RESOLVE, Rex.CALL)
            for (agent in agents) {
                val closed = "echo ${AgentShell.quote("xf-closed " + agent.id)}"
                if (agent.isCore) {
                    script += HerdrCore.closeLine(agent.paneId) + " && " + closed
                    continue
                }
                if (agent.isRex) {
                    script += $$"""[ -n "$rx" ] && """ + Rex.closeLine(agent.paneId) + " && " + closed
                    continue
                }
                val cli = HerdrCLI(agent.session ?: HERDR_DEFAULT_SESSION)
                val close = (cli.program + listOf("pane", "close", agent.paneId)).joinToString(" ") { AgentShell.quote(it) }
                script += "$close </dev/null >/dev/null 2>&1 && $closed"
            }
            script += "echo $DONE_MARKER"
            return AgentShell.login(script)
        }

        /** Text, one line per integration: `claude: current (v11) (/path)`. */
        fun integrationStatus(): String = AgentShell.login(
            listOf(
                NEEDS_HERDR,
                "herdr integration status 2>&1",
            ),
        )

        /**
         * Installs the hook that tells Herdr which session a pane is running.
         * It writes into the agent's own folder and does nothing outside Herdr.
         */
        fun integrationInstall(kind: AgentKind): String = AgentShell.login(
            listOf(
                NEEDS_HERDR,
                "herdr integration install ${kind.herdrKind} 2>&1 && echo xf-ok",
            ),
        )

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
        ): List<String> = when {
            // Claude Code and Grok take the id of a new session from the
            // caller, so its log is known before the agent writes it.
            resume == null && kind.takesSessionId && newSessionId != null ->
                options.arguments(kind) + listOf("--session-id", newSessionId)
            resume == null -> options.arguments(kind)
            kind == AgentKind.CODEX -> listOf("resume", resume) + options.arguments(kind)
            kind == AgentKind.AGY -> options.arguments(kind) + listOf("--conversation", resume)
            else -> options.arguments(kind) + listOf("--resume", resume)
        }

        /**
         * A name Herdr accepts for an agent: `[a-z][a-z0-9_-]{0,31}`, unique
         * among live agents. Built from the session id so a resume finds it again.
         */
        fun agentName(sessionId: String): String {
            val clean = AgentText.characters(sessionId.lowercase(Locale.ROOT)).filter(AgentText::isAsciiAlphanumeric)
            // Herdr allows 32 characters. The id's start and end both go in, so
            // ids that share a beginning (made by another tool, or by hand) do
            // not name the same agent.
            if (clean.size <= 29) return "xf-" + clean.joinToString("")
            return "xf-" + clean.take(12).joinToString("") + clean.takeLast(17).joinToString("")
        }

        /**
         * `HerdrCLI.sanitizeSessionName` on iOS
         * (`apple/Sources/MuxviewCore/Agents/HerdrCLI.swift`): lowercase
         * letters, digits, `-` and `_` only, so the name is safe unquoted in a
         * shell command.
         */
        fun sanitizeSessionName(raw: String, fallback: String = "session", maxLength: Int = 32): String {
            val kept = AgentText.characters(raw.lowercase(Locale.ROOT)).filter { character ->
                val first = character.codePointAt(0)
                Character.isAlphabetic(first) || isNumber(first) || character == "-" || character == "_"
            }
            var collapsed = kept.joinToString("")
            while (collapsed.contains("--")) {
                collapsed = collapsed.replace("--", "-")
            }
            collapsed = collapsed.trim('-', '_')
            if (collapsed.isEmpty()) return fallback
            return AgentText.prefix(collapsed, maxOf(1, maxLength))
        }

        private fun isNumber(codePoint: Int): Boolean = when (Character.getType(codePoint).toByte()) {
            Character.DECIMAL_DIGIT_NUMBER, Character.LETTER_NUMBER, Character.OTHER_NUMBER -> true
            else -> false
        }
    }
}

/** Reads what the commands in [HerdrCLI] print. */
object HerdrReply {
    /**
     * The JSON object in the output (`object(_:)` in the Swift original; the
     * word is reserved in Kotlin). A login shell may print a banner first,
     * so every line is tried. Throws [HerdrError] for an error reply.
     */
    @Throws(HerdrError::class)
    fun jsonObject(output: String): Map<String, JsonVal> {
        var sawMissing = false
        for (raw in AgentText.lines(output)) {
            val line = AgentText.trimSpaces(raw)
            if (line == "xf-no-herdr") sawMissing = true
            if (!line.startsWith("{")) continue
            val reply = parseObject(line) ?: continue
            val error = reply["error"] as? JsonVal.Obj
            if (error != null) {
                throw HerdrError(
                    code = error.map["code"].string() ?: "error",
                    message = error.map["message"].string() ?: "",
                )
            }
            if (reply["result"] != null) return reply
        }
        throw HerdrError(
            code = HerdrError.NO_REPLY,
            message = if (sawMissing) "herdr is not installed" else "no reply from herdr",
        )
    }

    /**
     * What [HerdrCLI.liveAcrossSessions] printed: the agents of every session
     * that answered, each tagged with its session, and those of herdr-core and
     * Rex. Not installed only where none of Herdr, core and Rex is.
     */
    @Throws(HerdrError::class)
    fun liveAcrossSessions(output: String): AgentLiveState {
        val blocks = ArrayList<Pair<String, MutableList<String>>>()
        var complete = false
        var herdrMissing = false
        var coreMissing = false
        var rexMissing = false
        var rexSaid = false
        for (raw in AgentText.lines(output, omitEmpty = false)) {
            val line = AgentText.trimSpaces(raw)
            when {
                line == HerdrCLI.NOT_INSTALLED_MARKER -> herdrMissing = true
                line == HerdrCore.MISSING -> coreMissing = true
                line == HerdrCore.STOPPED -> Unit
                line == Rex.MISSING -> rexMissing = true
                line == Rex.STOPPED -> rexSaid = true
                line == HerdrCLI.DONE_MARKER -> complete = true
                line == HerdrCore.LIST_MARKER -> blocks.add(HerdrCore.SESSION to mutableListOf())
                line == Rex.LIST_MARKER -> {
                    rexSaid = true
                    blocks.add(Rex.SESSION to mutableListOf())
                }
                line.startsWith("xf-session ") -> blocks.add(line.removePrefix("xf-session ") to mutableListOf())
                blocks.isNotEmpty() -> blocks.last().second.add(raw)
            }
        }
        // A script that says nothing of Rex asked no Rex.
        if (!rexSaid) rexMissing = true
        // An older script stops at a missing Herdr.
        if (herdrMissing && ((coreMissing && rexMissing) || !complete)) return AgentLiveState.NotInstalled
        if (!complete) throw HerdrError(HerdrError.NO_REPLY, "no reply from herdr")
        val agents = ArrayList<HerdrAgent>()
        var answered = false
        var failure: HerdrError? = null
        for ((session, text) in blocks) {
            if (session == HerdrCore.SESSION) {
                // A reply that is not herdr-core's counts as no core.
                try {
                    agents += HerdrCore.agents(text.joinToString("\n"))
                    answered = true
                } catch (_: HerdrError) {
                    coreMissing = true
                }
                continue
            }
            if (session == Rex.SESSION) {
                // Nor does one that is not Rex's count as Rex.
                try {
                    agents += Rex.agents(text.joinToString("\n"))
                    answered = true
                } catch (_: HerdrError) {
                    rexMissing = true
                }
                continue
            }
            try {
                agents += agents(text.joinToString("\n")).map { it.inSession(session) }
                answered = true
            } catch (error: HerdrError) {
                if (error.code == HerdrError.SERVER_NOT_RUNNING) continue
                if (failure == null) failure = error
            }
        }
        if (answered) return AgentLiveState.Running(agents)
        if (herdrMissing && coreMissing && rexMissing) return AgentLiveState.NotInstalled
        failure?.let { if (it.code != HerdrError.NO_REPLY) throw it }
        return AgentLiveState.NotRunning
    }

    /** What [HerdrCLI.screenBottoms] printed, by agent id. An agent whose read failed is left out. */
    fun screenBottoms(output: String): Map<String, String> {
        val screens = LinkedHashMap<String, String>()
        var current: String? = null
        val text = ArrayList<String>()
        fun close() {
            val id = current
            if (id != null && text.none { it.startsWith("{\"") && it.contains("\"error\"") }) screens[id] = text.joinToString("\n")
            text.clear()
        }
        for (raw in AgentText.lines(output, omitEmpty = false)) {
            when {
                raw.startsWith("xf-screen ") -> {
                    close()
                    current = raw.removePrefix("xf-screen ")
                }
                raw == HerdrCLI.DONE_MARKER -> {
                    close()
                    current = null
                }
                current != null -> text += raw
            }
        }
        return screens
    }

    @Throws(HerdrError::class)
    fun agents(output: String): List<HerdrAgent> = objects(result(output)["agents"]).mapNotNull(::agentFrom)

    /** The agent in a `get`, `prompt`, `start` or `wait` reply. */
    @Throws(HerdrError::class)
    fun agent(output: String): HerdrAgent {
        val raw = result(output)["agent"] as? JsonVal.Obj
        return raw?.let { agentFrom(it.map) }
            ?: throw HerdrError(code = HerdrError.NO_REPLY, message = "no agent in reply")
    }

    /** The pane a `workspace create` or `tab create` reply made. */
    @Throws(HerdrError::class)
    fun rootPaneId(output: String): String {
        val pane = result(output)["root_pane"] as? JsonVal.Obj
        return pane?.map?.get("pane_id").string()
            ?: throw HerdrError(code = HerdrError.NO_REPLY, message = "no pane in reply")
    }

    @Throws(HerdrError::class)
    fun workspaceIds(output: String): List<String> =
        objects(result(output)["workspaces"]).mapNotNull { it["workspace_id"].string() }

    /** Throws when the reply is an error; otherwise the command went through. */
    /**
     * True when only the pane's shell holds its terminal: whatever was
     * started in it has exited. Null when the output is not a process report.
     */
    fun shellIdle(output: String): Boolean? {
        val reply = runCatching { jsonObject(output) }.getOrNull() ?: return null
        val info = ((reply["result"] as? JsonVal.Obj)?.map?.get("process_info") as? JsonVal.Obj)?.map ?: return null
        val shell = (info["shell_pid"] as? JsonVal.Num)?.value ?: return null
        val group = (info["foreground_process_group_id"] as? JsonVal.Num)?.value ?: return null
        return group == shell
    }

    @Throws(HerdrError::class)
    fun check(output: String) {
        jsonObject(output)
    }

    fun integrationState(output: String, kind: AgentKind): HerdrIntegrationState? {
        val prefix = "${kind.herdrKind}: "
        for (raw in AgentText.lines(output)) {
            val line = AgentText.trimSpaces(raw)
            if (!line.startsWith(prefix)) continue
            val rest = line.substring(prefix.length)
            if (rest.startsWith("not installed")) return HerdrIntegrationState.NOT_INSTALLED
            if (rest.startsWith("current")) return HerdrIntegrationState.CURRENT
            if (rest.startsWith("outdated")) return HerdrIntegrationState.OUTDATED
        }
        return null
    }

    private fun result(output: String): Map<String, JsonVal> =
        (jsonObject(output)["result"] as? JsonVal.Obj)?.map ?: emptyMap()

    private fun agentFrom(raw: Map<String, JsonVal>): HerdrAgent? {
        val paneId = raw["pane_id"].string() ?: return null
        var sessionId: String? = null
        var sessionPath: String? = null
        val session = raw["agent_session"] as? JsonVal.Obj
        val value = session?.map?.get("value").string()
        if (session != null && value != null) {
            if (session.map["kind"].string() == "path") {
                sessionPath = value
            } else {
                sessionId = value
            }
        }
        return HerdrAgent(
            paneId = paneId,
            name = raw["name"].string(),
            agent = raw["agent"].string(),
            status = HerdrAgentStatus.fromRawValue(raw["agent_status"].string() ?: "") ?: HerdrAgentStatus.UNKNOWN,
            cwd = raw["cwd"].string(),
            title = raw["terminal_title_stripped"].string() ?: raw["title"].string(),
            sessionId = sessionId,
            sessionPath = sessionPath,
            tabId = raw["tab_id"].string(),
            focused = (raw["focused"] as? JsonVal.Bool)?.value ?: false,
        )
    }

    private fun parseObject(line: String): Map<String, JsonVal>? = try {
        (Json.parse(line) as? JsonVal.Obj)?.map
    } catch (_: Exception) {
        // The codec throws whatever it tripped over; a line that is not JSON is only a banner.
        null
    }

    /** Swift's `as? String`: a string and nothing coerced into one. */
    private fun JsonVal?.string(): String? = (this as? JsonVal.Str)?.value

    /** Swift's `as? [[String: Any]] ?? []`: one element of another type voids the list. */
    private fun objects(value: JsonVal?): List<Map<String, JsonVal>> {
        val items = (value as? JsonVal.Arr)?.items ?: return emptyList()
        if (items.any { it !is JsonVal.Obj }) return emptyList()
        return items.map { (it as JsonVal.Obj).map }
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
