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

    /**
     * Runs a POSIX `sh` script and returns what it printed, packed with gzip
     * on the way where the server has it (see [AgentPacked]).
     */
    fun runPacked(lines: List<String>, timeoutSeconds: Int = 60): ByteArray = core { it.runPacked(lines, timeoutSeconds) }

    // ---- The server and its sessions ----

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

    /** Fills in titles for [wanted], e.g. the rows that scrolled into view. */
    fun withDetails(sessions: List<AgentSession>, wanted: List<AgentSession>): List<AgentSession> =
        core { remote -> remote.withDetails(sessions.map { it.toFfi() }, wanted.map { it.toFfi() }) }.map { it.toSession() }

    /**
     * The sessions with these [ids], with their titles: what an app calls the
     * running agents it lists. One the agent has not written yet is left out.
     */
    fun sessions(home: AgentHome, ids: List<String>): List<AgentSession> =
        core { it.sessionsOf(home.toFfi(), ids) }.map { it.toSession() }

    /**
     * The agents of every Herdr session running on the server, not only the
     * location's own: one started at the desk with a plain `herdr` lives in
     * the default session.
     */
    fun liveState(): AgentLiveState = core { it.liveState() }.toState()

    /** The models Codex or Grok Build lists in `/model`, from the list it keeps in its folder; null where it has not fetched one. */
    fun codexModels(home: AgentHome): CodexModelCatalog? = core { it.codexModels(home.toFfi()) }?.toCatalog()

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
     * The folders in [path] on the server, for a session in one the agent has
     * not worked in yet: by name, the hidden ones last.
     */
    fun folders(path: String): List<AgentFolder> = core { it.folders(path) }.map { AgentFolder(it.name, it.path) }

    /**
     * Makes the folder [name] in [parent] and returns its path; one that is
     * there already is taken as it is.
     */
    fun makeFolder(parent: String, name: String): String = core { it.makeFolder(parent, name) }

    /** Brings the agent's pane to the front before the terminal attaches. */
    fun focus(agent: HerdrAgent) {
        core { it.focus(agent.toFfi()) }
    }

    fun sendKeys(agent: HerdrAgent, keys: List<String>) {
        core { it.sendKeys(agent.toFfi(), keys) }
    }

    /**
     * Stops the turn under way with the key the agent takes for it at the
     * desk: Esc, and Ctrl+C for Grok Build, whose Esc never stops a turn. A
     * Grok at rest gets no key, as a second Ctrl+C there quits it; one whose
     * subagents run asks whether they stop too.
     */
    fun stop(agent: HerdrAgent) {
        core { it.stop(agent.toFfi()) }
    }

    fun screen(agent: HerdrAgent): String = core { it.screen(agent.toFfi()) }

    /**
     * Codex's conversation as its screen shows it, read before a slash command
     * goes, so its output can be told from what was there.
     */
    fun codexConversation(agent: HerdrAgent): List<String>? = core { it.codexConversation(agent.toFfi()) }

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
}
