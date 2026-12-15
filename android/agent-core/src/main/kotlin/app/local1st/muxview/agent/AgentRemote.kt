package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.HostFailure
import app.local1st.muxview.ffi.FfiAgentRemote
import java.io.IOException

/** What Herdr (or herdr-core, or Rex) says about the agents on the server. */
sealed interface AgentLiveState {
    /** At least one Herdr session, core or Rex on the server answered; its agents, and those of the others. */
    data class Running(val agents: List<HerdrAgent>) : AgentLiveState

    /** Herdr, core or Rex is installed; none of them has a server running. */
    data object NotRunning : AgentLiveState

    data object NotInstalled : AgentLiveState
}

/**
 * The agents on one server: their logs through `exec`, their live side through
 * Herdr, herdr-core or Rex. The work is Muxview's Rust core (`AgentRemote`),
 * which reaches the server through [host]. Every call blocks; run it on
 * `Dispatchers.IO`.
 */
class AgentRemote(val host: AgentHost) {
    /**
     * Herdr's default session on this server, the one a plain `herdr` at the
     * desk uses, or null when Herdr doesn't keep sessions running there.
     */
    val herdr: HerdrCLI?
        get() = if (host.usesHerdr) HerdrCLI() else null

    /** Whether the agents in Rex's terminals are reached here, where Rex is installed. */
    val rexAllowed: Boolean
        get() = host.usesRex

    /**
     * The live features can work here: Herdr keeps sessions running, or Rex's
     * terminals are looked at. Whether either is installed, the live state says.
     */
    val liveAllowed: Boolean
        get() = herdr != null || rexAllowed

    /**
     * Runs [block] with the core's remote for [host]. A failure the host threw
     * comes back out as it was thrown; the core's own as [HerdrError] or
     * [IOException]. Each call has its own remote: what the core remembers
     * between calls (a core session's agent, a pane moved on) is the process's.
     */
    internal fun <T> core(block: (FfiAgentRemote) -> T): T {
        val failure = HostFailure()
        return FfiAgentRemote(HostBridge(host, failure)).use { remote -> failure.calling { block(remote) } }
    }

    // ---- Transport ----

    /**
     * Runs one command and returns what it printed. A transport that died
     * while the app was away is replaced once.
     */
    fun run(command: String, timeoutSeconds: Int = 25): String = core { it.run(command, timeoutSeconds) }

    /** [run], with the bytes as printed. */
    fun runBytes(command: String, timeoutSeconds: Int = 25): ByteArray = core { it.runBytes(command, timeoutSeconds) }

    /**
     * Runs a POSIX `sh` script and returns what it printed, packed with gzip
     * on the way where the server has it (see [AgentPacked]).
     */
    fun runPacked(lines: List<String>, timeoutSeconds: Int = 60): ByteArray = core { it.runPacked(lines, timeoutSeconds) }

    // ---- The server and its sessions ----

    fun probe(): List<AgentHome> = probeServer().homes

    /** The agents' folders, and whether Rex is installed. */
    fun probeServer(): AgentServer = core { it.probeServer() }.toServer()

    /**
     * Every session log, newest first, with titles for the first [firstPage]
     * a list shows; the rest are read a page at a time as they scroll into
     * view. Logs that have not changed since [known] was read keep what was
     * found in them then.
     */
    fun sessions(home: AgentHome, known: Map<String, AgentSession> = emptyMap(), firstPage: Int = 20): List<AgentSession> =
        core { remote -> remote.sessions(home.toFfi(), known.mapValues { it.value.toFfi() }, firstPage) }.map { it.toSession() }

    /** One session's log, or null while the agent has not written it yet. */
    fun session(home: AgentHome, id: String): AgentSession? = core { it.session(home.toFfi(), id) }?.toSession()

    /** Fills in titles for [wanted], e.g. the rows that scrolled into view. */
    fun withDetails(sessions: List<AgentSession>, wanted: List<AgentSession>): List<AgentSession> =
        core { remote -> remote.withDetails(sessions.map { it.toFfi() }, wanted.map { it.toFfi() }) }.map { it.toSession() }

    /**
     * The agents of every Herdr session running on the server, not only the
     * location's own: one started at the desk with a plain `herdr` lives in
     * the default session.
     */
    fun liveState(): AgentLiveState = core { it.liveState() }.toState()

    /**
     * After a `/new` typed from the phone into a Grok Build or an Antigravity
     * CLI: the session its process runs now, once it is another than
     * [oldSessionId]; null until then. Herdr is told, as the hook would.
     */
    fun sessionAfterNew(agent: HerdrAgent, oldSessionId: String): String? =
        core { it.sessionAfterNew(agent.toFfi(), oldSessionId) }

    /** The models Codex or Grok Build lists in `/model`, from the list it keeps in its folder; null where it has not fetched one. */
    fun codexModels(home: AgentHome): CodexModelCatalog? = core { it.codexModels(home.toFfi()) }?.toCatalog()

    fun integrationState(kind: AgentKind): HerdrIntegrationState? = core { it.integrationState(kind.toFfi()) }?.toState()

    fun installIntegration(kind: AgentKind) {
        core { it.installIntegration(kind.toFfi()) }
    }

    /**
     * Uploads files for a message and returns their paths, in order: to `/tmp`,
     * or the home folder when the server has no `/tmp`. See [AgentAttachments].
     * A file that fails takes the ones before it along.
     */
    fun upload(files: List<Pair<String, ByteArray>>): List<String> = host.withFiles { remote ->
        val tmp = runCatching { remote.exists(AgentAttachments.DIRECTORY) }.getOrDefault(false)
        val directory = if (tmp) AgentAttachments.DIRECTORY else remote.homeDirectory().takeIf { it != "/" }
            ?: throw IOException("The server has no /tmp and no home folder to put the file in")
        val paths = AgentAttachments.plan(directory, files.map { it.first })
        val written = mutableListOf<String>()
        try {
            for ((file, path) in files.zip(paths)) {
                remote.createNew(path, file.second, AgentAttachments.FILE_MODE)
                written += path
            }
        } catch (e: Exception) {
            written.asReversed().forEach { runCatching { remote.remove(it) } }
            throw e
        }
        written
    }

    // ---- A running agent ----

    /**
     * Types a message into a running agent. Throws `agent_blocked` when the
     * agent is waiting at a dialog; nothing is typed then.
     *
     * Herdr types after whatever the agent's input box holds: text typed at the
     * desk, or the message Claude Code puts back when it is stopped before it
     * answers. The box is emptied first, so only [text] goes. A box that will
     * not empty stops the message (`input_not_empty`). Claude Code's
     * side-question panel (`/btw`) is closed first: it would take the
     * message's keys.
     */
    fun prompt(agent: HerdrAgent, text: String) {
        core { it.prompt(agent.toFfi(), text) }
    }

    /**
     * What the agent's own input box holds; null for an agent whose box XFiles
     * cannot read, or a screen without the box (a dialog, a menu over it).
     */
    fun inputBox(agent: HerdrAgent): ClaudeInputBox? = core { it.inputBox(agent.toFfi()) }?.toBox()

    /**
     * The next message Claude Code suggests in its empty box, or null. Only a
     * screen read with its colours tells the dim suggestion from typed text
     * (herdr-core keeps none).
     */
    fun promptSuggestion(agent: HerdrAgent): String? = core { it.promptSuggestion(agent.toFfi()) }

    /**
     * The commands `/` offers for [home]'s agent working in [cwd]: the CLI's
     * own, then those its files add (see [AgentCommandFiles]).
     */
    fun commands(home: AgentHome, cwd: String?): List<AgentCommand> =
        core { it.commands(home.toFfi(), cwd) }.map { it.toCommand() }

    /** The paths `@` offers in [cwd] for [query], the word typed after it (see [AgentFileSearch]). */
    fun completionFiles(cwd: String, query: String): List<String> = core { it.completionFiles(cwd, query) }

    /**
     * The agent's screen with its colours where they are kept (Herdr's TUI
     * and Rex keep them, core does not): they tell a step Claude Code draws as under
     * way from a call that has ended (`ClaudeScreens.activityFromAnsi`).
     */
    fun ansiScreen(agent: HerdrAgent): String = core { it.ansiScreen(agent.toFfi()) }

    /** Brings the agent's pane to the front before the terminal attaches. */
    fun focus(agent: HerdrAgent) {
        core { it.focus(agent.toFfi()) }
    }

    fun sendKeys(agent: HerdrAgent, keys: List<String>) {
        core { it.sendKeys(agent.toFfi(), keys) }
    }

    /**
     * The dialog a blocked agent shows, as its terminal draws it. Codex's
     * question tool ("Question 1/1") opens at its question, without the message
     * it answers.
     */
    fun dialog(agent: HerdrAgent): String = core { it.dialog(agent.toFfi()) }

    /**
     * The dialog a blocked agent shows, as its terminal draws it, and for
     * Claude Code also sorted for a native card when it sorts cleanly: one
     * read of the screen for both.
     */
    fun dialogRead(agent: HerdrAgent): AgentDialogRead = core { it.dialogRead(agent.toFfi()) }.toRead()

    fun screen(agent: HerdrAgent): String = core { it.screen(agent.toFfi()) }

    /**
     * Codex's conversation as its screen shows it, read before a slash command
     * goes, so its output can be told from what was there.
     */
    fun codexConversation(agent: HerdrAgent): List<String>? = core { it.codexConversation(agent.toFfi()) }

    /**
     * What a slash command sent from here printed (see [CodexCommandOutput]),
     * once the screen settles. A full-screen view it opened (`/diff`) is read
     * page by page and closed with `q`, as at the desk, so the next message
     * reaches Codex's box. Null when the command printed nothing, opened a
     * picker, started a turn, or [cancelled] says something else was sent since.
     */
    fun codexCommandOutput(
        agent: HerdrAgent,
        command: String,
        before: List<String>?,
        timeoutMs: Long = 20_000,
        cancelled: () -> Boolean = { false },
    ): String? = core { it.codexCommandOutput(agent.toFfi(), command, before, timeoutMs, Cancelled(cancelled)) }

    // ---- Starting and following sessions ----

    /**
     * Starts the agent in a new Herdr pane, or returns the pane that already
     * runs [resume]. The agent may come back blocked: a first run in a folder
     * asks whether to trust it. [options] go on the new process's command
     * line; an agent already running keeps the ones it has. Where Herdr's TUI
     * is not installed, herdr-core's terminal (the Herdr app's) takes it, and
     * where core is not either, Rex's; where the host keeps no Herdr, Rex's.
     */
    fun start(
        kind: AgentKind,
        cwd: String,
        label: String,
        resume: String? = null,
        prompt: String? = null,
        options: AgentStartOptions = AgentStartOptions(),
    ): HerdrAgent = core { it.start(kind.toFfi(), cwd, label, resume, prompt, options.toFfi()) }.toAgent()

    /**
     * The log a Codex started a moment ago in [cwd] writes, if it is there yet.
     * [bornWithinSeconds]: the conversation began no more than that long ago (a
     * `/new` sent from here), on the server's clock.
     */
    fun newCodexSession(home: AgentHome, cwd: String, minutes: Int, excluding: Set<String>, bornWithinSeconds: Double? = null): String? =
        core { it.newCodexSession(home.toFfi(), cwd, minutes, excluding.toList(), bornWithinSeconds) }

    /**
     * The conversation in [cwd] that holds [text], sent from here a moment ago,
     * when it is not one of [excluding]: after a `/new` typed at the desk Herdr
     * goes on naming the conversation before it, and the message went to the
     * new one.
     */
    fun codexSessionHolding(home: AgentHome, text: String, cwd: String, excluding: Set<String>, sentAtMs: Long, minutes: Int): String? =
        core { it.codexSessionHolding(home.toFfi(), text, cwd, excluding.toList(), sentAtMs, minutes) }

    /**
     * Tells Herdr which session an agent runs, as its hook would; the app
     * knows it once it found the log. Herdr's own state, no file changes.
     */
    fun report(agent: HerdrAgent, kind: AgentKind, sessionId: String, startSource: String? = null) {
        core { it.report(agent.toFfi(), kind.toFfi(), sessionId, startSource) }
    }

    /**
     * Closes the tabs XFiles opened whose agents have sat idle past their
     * prompt cache (Muxview's core decides which), at most every few minutes for a
     * server unless [force]d. Returns the session ids whose tabs closed.
     * [keep] holds agent or session ids to leave alone, e.g. the one on screen.
     *
     * The same look tells Herdr about a `/new` typed at the desk without its
     * hook, which left it naming the old session for one of XFiles' own panes
     * ([followClears] does it for every pane).
     */
    fun closeIdleTabs(home: AgentHome, keep: Set<String> = emptySet(), force: Boolean = false, nowMs: Long = System.currentTimeMillis()): List<String> =
        core { it.closeIdleTabs(home.toFfi(), keep.toList(), force, nowMs) }

    /**
     * [agents], as [liveState] listed them, with the session each Claude Code
     * pane runs now where a `/new` (or `/clear`) typed at the desk moved it on:
     * without its hook Herdr goes on naming the session before, and the one the
     * pane runs would look as if nothing ran it, so Continue would start a
     * second Claude Code on it. XFiles' own panes and the desk's alike. Herdr is
     * told, as the hook would tell it, and the move is remembered until Herdr
     * names it. Where the logs end in one Claude Code has left, the pane went
     * on elsewhere, with a `/resume` say: the session it took up is the one log
     * since then whose title is the pane's title.
     *
     * The logs are read at most every few seconds for a server unless
     * [force]d; in between, [agents] come back as they are.
     */
    fun followClears(home: AgentHome, agents: List<HerdrAgent>, force: Boolean = false, nowMs: Long = System.currentTimeMillis()): List<HerdrAgent> =
        core { remote -> remote.followClears(home.toFfi(), agents.map { it.toFfi() }, force, nowMs) }.map { it.toAgent() }

    /**
     * The session a `/new` (or `/clear`, `/reset`) sent to [agent] a moment ago
     * started, once there is one: what Herdr reports for the pane when its hook
     * told it, or else the log Claude Code began next to the old one. Herdr is
     * told about a log found that way, as the hook would.
     */
    fun sessionAfterClear(agent: HerdrAgent, oldSessionId: String, oldLogPath: String, sentAtMs: Long): String? =
        core { it.sessionAfterClear(agent.toFfi(), oldSessionId, oldLogPath, sentAtMs) }
}
