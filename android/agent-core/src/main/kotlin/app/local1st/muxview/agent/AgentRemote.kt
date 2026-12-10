package app.local1st.muxview.agent

import app.local1st.muxview.json.JsonVal
import java.io.IOException
import java.util.UUID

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
 * Herdr, herdr-core or Rex. Every call blocks; run it on `Dispatchers.IO`.
 * Mirrors `AgentRemote` on iOS.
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

    // ---- Transport ----

    /**
     * Runs one command and returns what it printed. A transport that died
     * while the app was away is replaced once.
     */
    fun run(command: String, timeoutSeconds: Int = 25): String =
        String(runBytes(command, timeoutSeconds), Charsets.UTF_8)

    /** [run], with the bytes as printed. */
    fun runBytes(command: String, timeoutSeconds: Int = 25): ByteArray =
        host.exec(command, timeoutSeconds * 1000L)

    /**
     * Runs a POSIX `sh` script and returns what it printed, packed with gzip
     * on the way where the server has it (see [AgentPacked]).
     */
    fun runPacked(lines: List<String>, timeoutSeconds: Int = 60): ByteArray =
        AgentPacked.unpack(runBytes(AgentPacked.command(lines), timeoutSeconds))

    // ---- Files ----

    fun probe(): List<AgentHome> = probeServer().homes

    /** The agents' folders, and whether Rex is installed. */
    fun probeServer(): AgentServer =
        AgentProbe.parseServer(run(AgentProbe.command())) ?: throw IOException("The server did not answer the agent check")

    /**
     * Every session log, newest first, with titles for the first [firstPage]
     * a list shows; the rest are read a page at a time as they scroll into
     * view. Logs that have not changed since [known] was read keep what was
     * found in them then.
     */
    fun sessions(home: AgentHome, known: Map<String, AgentSession> = emptyMap(), firstPage: Int = 20): List<AgentSession> {
        val listing = String(runPacked(AgentSessionScan.listScript(home), timeoutSeconds = 40), Charsets.UTF_8)
        var listed = AgentSessionScan.parseList(listing, home)
            ?: throw IOException("The server did not finish listing sessions")
        listed = AgentSessionScan.carry(known, listed)
        // Codex's records give every session its folder and name in one go.
        // Without them the list still stands, titled by first prompts.
        if (home.kind == AgentKind.CODEX) {
            val index = runCatching { run(AgentSessionScan.codexIndexCommand(home), timeoutSeconds = 40) }
                .getOrNull()?.let(AgentSessionScan::parseCodexIndex)
            if (index != null) listed = AgentSessionScan.apply(index, listed, home)
        }
        return withDetails(listed, listed.take(firstPage))
    }

    /** One session's log, or null while the agent has not written it yet. */
    fun session(home: AgentHome, id: String): AgentSession? {
        val output = run(AgentSessionScan.findCommand(home, id), timeoutSeconds = 12)
        var found = AgentSessionScan.parseList(output, home)?.firstOrNull() ?: return null
        if (home.kind == AgentKind.CODEX) {
            val name = runCatching { run(AgentSessionScan.codexNameCommand(home, found.id), timeoutSeconds = 12) }
                .getOrNull()?.let(AgentSessionScan::parseCodexIndex)?.names?.get(found.id)
            if (name != null) found = found.copy(title = name)
        }
        return withDetails(listOf(found), listOf(found)).firstOrNull()
    }

    /** Fills in titles for [wanted], e.g. the rows that scrolled into view. */
    fun withDetails(sessions: List<AgentSession>, wanted: List<AgentSession>): List<AgentSession> {
        val missing = wanted.filter { it.needsDetails }
        val kind = missing.firstOrNull()?.agent ?: return sessions
        val details = AgentSessionScan.parseDetails(
            run(AgentSessionScan.detailCommand(missing.map { it.detailPath }, kind), timeoutSeconds = 40),
        )
        return AgentSessionScan.apply(details, sessions)
    }

    // ---- Herdr ----

    /**
     * The agents of every Herdr session running on the server, not only the
     * location's own: one started at the desk with a plain `herdr` lives in
     * the default session.
     */
    fun liveState(): AgentLiveState {
        val herdr = this.herdr != null
        if (!herdr && !rexAllowed) return AgentLiveState.NotInstalled
        val state = HerdrReply.liveAcrossSessions(
            run(HerdrCLI.liveAcrossSessions(herdr = herdr, rex = rexAllowed), timeoutSeconds = 15),
        )
        if (state !is AgentLiveState.Running) return state
        return AgentLiveState.Running(withProcessSessions(state.agents))
    }

    /**
     * Agents Herdr names no session for (their hook is missing), with the one
     * their process runs, read off the server's files ([AgentProcessSession]).
     * Herdr is told, as the hook would tell it; it keeps that in memory, no
     * file is written. herdr-core keeps none and names each terminal's
     * process, so its agents are looked up by process and remembered here.
     * Each one is looked up now and then, not on every poll; a Claude Code's
     * also while Herdr names a session, as without the hook its `/clear` and
     * `/resume` reach Herdr no other way.
     */
    private fun withProcessSessions(listed: List<HerdrAgent>): List<HerdrAgent> {
        val memory = CoreSessionMemory.shared
        val moved = PaneSessionMemory.shared
        memory.forget(host.id, listed.filter { it.knownByProcess })
        moved.forget(host.id, listed.filter { !it.knownByProcess })
        // What Herdr names for each pane, before a move found here replaces it.
        val named = HashMap<String, String?>()
        for (agent in listed) if (agent.id !in named) named[agent.id] = agent.sessionId?.lowercase()
        val agents = listed.map { agent ->
            if (agent.knownByProcess) {
                if (agent.sessionId != null) return@map agent
                return@map memory.session(host.id, agent)?.let { agent.running(it) } ?: agent
            }
            when (val look = moved.look(host.id, agent)) {
                PaneSessionMemory.Look.Herdr -> agent
                is PaneSessionMemory.Look.Session -> agent.running(look.id)
                PaneSessionMemory.Look.Unknown -> agent.withoutSession()
            }
        }
        val now = System.currentTimeMillis()
        // As with Herdr, a session once known stays until the process
        // changes; a `/new` is followed as it is without the hook. A Claude
        // Code, a Grok Build or an Antigravity CLI is asked again now and
        // then: Herdr does not follow their own `/new` without the hook.
        val due = agents.filter { agent ->
            val kind = agent.kind
            kind != null && AgentProcessSession.reads(kind) &&
                (agent.sessionId == null || AgentProcessSession.asksAgain(kind)) &&
                (!agent.knownByProcess || agent.processId != null) &&
                ProcessSessionClock.shared.claim(host.id, agent.id, now)
        }
        if (due.isEmpty()) return agents
        val panes = due.filter { !it.knownByProcess }
        val processes = due.mapNotNull { agent ->
            val kind = agent.kind
            val pid = agent.processId
            if (agent.knownByProcess && kind != null && pid != null) AgentProcessSession.Process(agent.id, kind, pid) else null
        }
        val found = HashMap<String, String>()
        if (panes.isNotEmpty()) {
            runCatching { run(AgentProcessSession.herdrCommand(panes), timeoutSeconds = 15) }.getOrNull()
                ?.let { output -> AgentProcessSession.parse(output).forEach { (id, session) -> found.putIfAbsent(id, session) } }
        }
        if (processes.isNotEmpty()) {
            runCatching { run(AgentProcessSession.pidCommand(processes), timeoutSeconds = 15) }.getOrNull()
                ?.let { output -> AgentProcessSession.parse(output).forEach { (id, session) -> found.putIfAbsent(id, session) } }
        }
        if (found.isEmpty()) return agents
        // Another pane already running that session keeps it: a second
        // process on one log is not something to follow.
        val claimed = agents.mapNotNull { agent -> if (found[agent.id] == null) agent.sessionId?.lowercase() else null }.toSet()
        return agents.map { agent ->
            val id = found[agent.id]
            val kind = agent.kind
            if (id == null || id in claimed || kind == null) return@map agent
            val herdrNames = named[agent.id]
            when {
                agent.knownByProcess -> memory.remember(host.id, agent, id)
                herdrNames != null -> {
                    if (herdrNames == id) {
                        moved.drop(host.id, agent)
                        return@map agent.running(id)
                    }
                    // Moved on with its own /new (or a Claude Code's /resume).
                    // Herdr moves a pane only for a report that says so; Grok
                    // Build's it does not take at all.
                    moved.remember(host.id, agent, herdrNames, id)
                    if (agent.sessionId?.lowercase() != id) runCatching { report(agent, kind, id, startSource = "clear") }
                }
                else -> runCatching { report(agent, kind, id) }
            }
            agent.running(id)
        }
    }

    /**
     * After a `/new` typed from the phone into a Grok Build or an Antigravity
     * CLI: the session its process runs now, once it is another than
     * [oldSessionId]; null until then. Herdr is told, as the hook would.
     */
    fun sessionAfterNew(agent: HerdrAgent, oldSessionId: String): String? {
        val kind = agent.kind ?: return null
        if (!AgentProcessSession.movesOn(kind)) return null
        val output = if (agent.knownByProcess) {
            val pid = agent.processId ?: return null
            run(AgentProcessSession.pidCommand(listOf(AgentProcessSession.Process(agent.id, kind, pid))), timeoutSeconds = 12)
        } else {
            run(AgentProcessSession.herdrCommand(listOf(agent)), timeoutSeconds = 12)
        }
        val id = AgentProcessSession.parse(output)[agent.id] ?: return null
        if (id == oldSessionId.lowercase()) return null
        if (agent.knownByProcess) {
            CoreSessionMemory.shared.remember(host.id, agent, id)
        } else {
            PaneSessionMemory.shared.remember(host.id, agent, named = null, session = id)
            runCatching { report(agent, kind, id, startSource = "clear") }
        }
        return id
    }

    /** The models Codex or Grok Build lists in `/model`, from the list it keeps in its folder; null where it has not fetched one. */
    fun codexModels(home: AgentHome): CodexModelCatalog? =
        CodexModelCatalog.parse(runPacked(CodexModelCatalog.commandLines(home), timeoutSeconds = 30).toString(Charsets.UTF_8))

    /** The commands for the session the agent runs in. */
    internal fun cli(agent: HerdrAgent): HerdrCLI {
        val herdr = herdr ?: throw notSetUp()
        if (agent.knownByProcess) throw notSetUp()
        return agent.session?.let(::HerdrCLI) ?: herdr
    }

    // ---- One agent, in Herdr's TUI, herdr-core or Rex ----

    /** The agent as it is now. A core or Rex agent keeps the session it was known to run. */
    internal fun current(agent: HerdrAgent): HerdrAgent {
        val runtime = agent.runtime ?: return HerdrReply.agent(run(cli(agent).agentGet(agent.target), timeoutSeconds = 12))
        val now = runtime.agent(run(runtime.get(agent.paneId), timeoutSeconds = 12))
            ?: throw HerdrError(HerdrError.AGENT_GONE, "The agent is no longer running in that terminal")
        val known = agent.sessionId ?: CoreSessionMemory.shared.session(host.id, now)
        return known?.let { now.running(it) } ?: now
    }

    /** Types [text] into the agent and presses Return. */
    internal fun type(agent: HerdrAgent, text: String) {
        val runtime = agent.runtime
        if (runtime != null) {
            runtime.check(run(runtime.send(agent.paneId, text), timeoutSeconds = 30))
        } else {
            HerdrReply.check(run(cli(agent).prompt(agent.target, text), timeoutSeconds = 20))
        }
    }

    /**
     * The agent's screen; with [ansi], with its colours where they are kept
     * (Herdr's TUI and Rex keep them; core does not, see [AgentScreens.inputBox]).
     */
    internal fun readScreen(agent: HerdrAgent, ansi: Boolean): String {
        agent.runtime?.let { return it.screen(run(it.read(agent.paneId), timeoutSeconds = 12), ansi) }
        val output = run(cli(agent).read(agent.target, HerdrReadSource.VISIBLE, ansi = ansi), timeoutSeconds = 12)
        if (output.startsWith("{") && output.contains("\"error\"")) HerdrReply.check(output)
        return output
    }

    /** [lines] of the agent's history and its screen; Herdr's TUI and Rex join the lines they wrapped. */
    internal fun readRecent(agent: HerdrAgent, lines: Int): String {
        agent.runtime?.let { return it.screen(run(it.read(agent.paneId, lines), timeoutSeconds = 12), ansi = false) }
        val output = run(cli(agent).read(agent.target, HerdrReadSource.RECENT_UNWRAPPED, lines = lines), timeoutSeconds = 12)
        if (output.startsWith("{") && output.contains("\"error\"")) HerdrReply.check(output)
        return output
    }

    fun integrationState(kind: AgentKind): HerdrIntegrationState? =
        HerdrReply.integrationState(run(HerdrCLI.integrationStatus(), timeoutSeconds = 12), kind)

    fun installIntegration(kind: AgentKind) {
        val output = run(HerdrCLI.integrationInstall(kind), timeoutSeconds = 30)
        if (!output.contains("xf-ok")) {
            val line = output.lines().lastOrNull { it.isNotBlank() }.orEmpty()
            throw IOException(line.ifEmpty { "Herdr could not install the integration" })
        }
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
        emptyInputBox(agent)
        // A message that ends on an `@` mention gets a space, or the agent's file completion (Claude Code's and Codex's) takes the Enter.
        type(agent, ClaudeInputBox.submittable(text))
    }

    /**
     * What the agent's own input box holds; null for an agent whose box XFiles
     * cannot read, or a screen without the box (a dialog, a menu over it).
     */
    fun inputBox(agent: HerdrAgent): ClaudeInputBox? {
        val kind = agent.kind ?: return null
        return AgentScreens.inputBox(kind, ansiScreen(agent), plain = !agent.screenHasColours)
    }

    /**
     * The next message Claude Code suggests in its empty box, or null. Only a
     * screen read with its colours tells the dim suggestion from typed text
     * (herdr-core keeps none).
     */
    fun promptSuggestion(agent: HerdrAgent): String? {
        if (agent.kind != AgentKind.CLAUDE || !agent.screenHasColours) return null
        return ClaudeInputBox.parse(ansiScreen(agent))?.suggestion
    }

    // ---- Completion ----

    /**
     * The commands `/` offers for [home]'s agent working in [cwd]: the CLI's
     * own, then those its files add (see [AgentCommandFiles]).
     */
    fun commands(home: AgentHome, cwd: String?): List<AgentCommand> {
        val command = AgentCommandFiles.listCommand(home, cwd) ?: return AgentCompletion.builtIn(home.kind)
        val custom = AgentCommandFiles.parse(run(command, 20), home, cwd)
            ?: throw IOException("The server did not finish listing the commands")
        return AgentCompletion.merged(home.kind, custom)
    }

    /** The paths `@` offers in [cwd] for [query], the word typed after it (see [AgentFileSearch]). */
    fun completionFiles(cwd: String, query: String): List<String> =
        AgentFileSearch.parse(run(AgentFileSearch.command(cwd, query), 15))
            ?: throw IOException("The server did not finish listing the files")

    /**
     * The agent's screen with its colours where they are kept (Herdr's TUI
     * and Rex keep them, core does not): they tell a step Claude Code draws as under
     * way from a call that has ended (`ClaudeScreens.activityFromAnsi`).
     */
    fun ansiScreen(agent: HerdrAgent): String = readScreen(agent, ansi = true)

    private fun emptyInputBox(agent: HerdrAgent) {
        if (agent.status == HerdrAgentStatus.BLOCKED) return
        val kind = agent.kind ?: return
        var shown = runCatching { ansiScreen(agent) }.getOrNull() ?: return
        if (kind == AgentKind.CLAUDE && ClaudeScreens.sideQuestion(ClaudeInputBox.plainText(shown)) != null) {
            // Claude Code's `/btw` panel takes every key while it is up, and a
            // message typed then is lost. Esc closes it, as at the desk.
            sendKeys(agent, listOf("esc"))
            for (attempt in 0 until 8) {
                Thread.sleep(120)
                val after = runCatching { ansiScreen(agent) }.getOrNull() ?: continue
                shown = after
                if (ClaudeScreens.sideQuestion(ClaudeInputBox.plainText(after)) == null) break
            }
        }
        // A box that cannot be read is left as it is, as before.
        var box = AgentScreens.inputBox(kind, shown, plain = !agent.screenHasColours)?.takeIf { !it.isEmpty } ?: return
        // Keys must never land on a dialog that came up since the last look;
        // Herdr's prompt turns a blocked agent away on its own.
        val now = runCatching { current(agent) }.getOrNull()
        if (now?.status == HerdrAgentStatus.BLOCKED) return
        repeat(3) {
            sendKeys(agent, box.clearingKeys)
            // The agent redraws a moment after the keys land.
            var after: ClaudeInputBox? = null
            for (attempt in 0 until 5) {
                Thread.sleep(120)
                after = runCatching { inputBox(agent) }.getOrNull()
                if (after != box) break
            }
            val next = after?.takeIf { !it.isEmpty } ?: return
            // Read without colours, a hint XFiles does not know looks typed;
            // keys that change nothing found no text to clear. Rex's colours
            // are newer to XFiles than Herdr's: the same holds there.
            if (agent.knownByProcess && next == box) return
            box = next
        }
        throw HerdrError(HerdrError.INPUT_NOT_EMPTY, "The agent's input box still holds text")
    }

    /** Brings the agent's pane to the front before the terminal attaches. */
    fun focus(agent: HerdrAgent) {
        // `herdr-core attach` takes the terminal itself; Rex has no terminal to attach.
        if (herdr == null || agent.knownByProcess) return
        HerdrReply.check(run(cli(agent).focus(agent.target), timeoutSeconds = 12))
    }

    fun sendKeys(agent: HerdrAgent, keys: List<String>) {
        val runtime = agent.runtime
        if (runtime != null) {
            runtime.check(run(runtime.keys(agent.paneId, keys), timeoutSeconds = 12))
        } else {
            HerdrReply.check(run(cli(agent).sendKeys(agent.target, keys), timeoutSeconds = 12))
        }
    }

    /**
     * The dialog a blocked agent shows, as its terminal draws it. Codex's
     * question tool ("Question 1/1") opens at its question, without the message
     * it answers.
     */
    fun dialog(agent: HerdrAgent): String {
        val shown = screen(agent)
        val kind = agent.kind ?: return AgentScreenText.dialog(shown)
        return AgentScreens.dialog(kind, shown)
    }

    /**
     * The dialog a blocked agent shows, as its terminal draws it, and for
     * Claude Code also sorted for a native card when it sorts cleanly: one
     * read of the screen for both.
     */
    fun dialogRead(agent: HerdrAgent): AgentDialogRead {
        val shown = screen(agent)
        val kind = agent.kind ?: return AgentDialogRead(AgentScreenText.dialog(shown), null)
        return AgentDialogRead(
            text = AgentScreens.dialog(kind, shown),
            layout = if (kind == AgentKind.CLAUDE) AgentDialogLayout.claude(shown) else null,
        )
    }

    fun screen(agent: HerdrAgent): String {
        if (agent.knownByProcess) return readScreen(agent, ansi = false)
        val output = run(cli(agent).read(agent.target, HerdrReadSource.VISIBLE), timeoutSeconds = 12)
        // A read prints text; only an error is JSON.
        if (output.contains("\"error\"")) HerdrReply.check(output)
        return output
    }

    // ---- What a Codex command printed ----

    /**
     * Codex's conversation as its screen shows it, read before a slash command
     * goes, so its output can be told from what was there.
     */
    fun codexConversation(agent: HerdrAgent): List<String>? =
        CodexScreens.conversation(readRecent(agent, COMMAND_READ_LINES))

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
    ): String? {
        val end = System.currentTimeMillis() + timeoutMs
        var last: String? = null
        while (System.currentTimeMillis() < end) {
            Thread.sleep(700)
            if (cancelled()) return null
            val screen = readRecent(agent, COMMAND_READ_LINES)
            if (CodexCommandOutput.page(screen) != null) return readCodexView(agent)
            if (CodexScreens.dialog(screen) != null || CodexScreens.isWorking(screen)) return null
            if (before == null) continue
            val now = CodexScreens.conversation(screen) ?: continue
            val printed = CodexCommandOutput.printed(before, now, command) ?: continue
            // Codex prints the block at once; one more read the same says it is all there.
            if (printed == last) return printed
            last = printed
        }
        return last
    }

    /** Reads Codex's full-screen view to its end, then closes it. */
    private fun readCodexView(agent: HerdrAgent): String? {
        var lines = emptyList<String>()
        for (attempt in 0 until 40) {
            val page = CodexCommandOutput.page(readScreen(agent, ansi = false)) ?: break
            lines = CodexCommandOutput.appending(page.lines, lines)
            if (page.percent >= 100 || lines.size > CodexCommandOutput.LINE_LIMIT) break
            // Herdr has no Page Down key: a page of ↓, keeping one line to line them up.
            sendKeys(agent, List(maxOf(1, page.lines.size - 1)) { "down" })
            Thread.sleep(250)
        }
        // Only onto the view: a `q` in the box would go out with the next message.
        if (CodexCommandOutput.page(readScreen(agent, ansi = false)) != null) sendKeys(agent, listOf("q"))
        return CodexCommandOutput.viewText(lines)
    }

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
    ): HerdrAgent {
        if (herdr == null && !rexAllowed) throw notSetUp()
        // Already running, in this session or another (the desk's): that one, not a second copy.
        val everywhere = if (resume == null) emptyList() else {
            (runCatching { liveState() }.getOrNull() as? AgentLiveState.Running)?.agents.orEmpty()
        }
        if (resume != null) {
            everywhere.firstOrNull { it.sessionId?.lowercase() == resume.lowercase() }?.let { return it }
        }
        val newId = if (resume == null && kind.takesSessionId) UUID.randomUUID().toString().lowercase() else null
        val arguments = HerdrCLI.agentArguments(kind, resume, options, newSessionId = newId).toMutableList()
        if (!prompt.isNullOrEmpty()) {
            // The agent reads a leading dash as an option.
            arguments += if (prompt.startsWith("-")) " $prompt" else prompt
        }
        var name = HerdrCLI.agentName(resume ?: newId ?: UUID.randomUUID().toString())
        // The tab the session ran in keeps its name after a /clear typed
        // there and runs the new session now; Herdr would refuse the name.
        if (everywhere.any { it.name == name && it.sessionId != null }) {
            name = HerdrCLI.agentName(UUID.randomUUID().toString())
        }

        val herdr = herdr ?: return startInRex(kind, cwd, label, name, arguments, known = resume ?: newId)
        val server = run(herdr.startServer(), timeoutSeconds = 30)
        if (said(server, HerdrCLI.NOT_INSTALLED_MARKER)) {
            startInCore(kind, cwd, name, arguments, known = resume ?: newId)?.let { return it }
            if (!rexAllowed) throw HerdrError(HerdrError.NO_REPLY, "Herdr is not installed")
            return startInRex(kind, cwd, label, name, arguments, known = resume ?: newId)
        }
        val running = HerdrReply.agents(server).map { it.inSession(herdr.session) }
        if (resume != null) {
            running.firstOrNull { it.sessionId?.lowercase() == resume.lowercase() }?.let { return it }
        }
        val workspaces = HerdrReply.workspaceIds(run(herdr.workspaceList(), timeoutSeconds = 12))
        val paneId = HerdrReply.rootPaneId(run(herdr.createPane(workspaces.firstOrNull(), cwd, label), timeoutSeconds = 15))
        return startAgent(herdr, name, kind, paneId, arguments, known = resume ?: newId)
    }

    /**
     * Starts the agent in an idle shell pane and returns it. Without the
     * integration hook Herdr cannot tell which log the pane writes; when
     * XFiles chose or knows the id ([known]), it says so itself.
     */
    internal fun startAgent(
        herdr: HerdrCLI,
        name: String,
        kind: AgentKind,
        paneId: String,
        arguments: List<String>,
        known: String?,
    ): HerdrAgent {
        val command = herdr.startAgent(name, kind, paneId, arguments)
        fun started(agent: HerdrAgent): HerdrAgent {
            val id = agent.sessionId
            if (known != null && id != null && !id.equals(known, ignoreCase = true)) {
                // Following it would show another conversation, or none.
                closeIdlePane(herdr, paneId)
                throw HerdrError(HerdrError.OTHER_SESSION, "Herdr returned the agent of session $id, not $known.")
            }
            if (known == null || !kind.takesSessionId || agent.sessionId != null) return agent.inSession(herdr.session)
            runCatching { run(herdr.reportSession(agent.paneId, kind, known), timeoutSeconds = 12) }
            return agent.inSession(herdr.session).running(known)
        }
        var lastError: Exception? = null
        // A new pane's shell needs a moment to reach its prompt.
        for (attempt in 0 until 4) {
            if (attempt > 0) Thread.sleep(1000)
            try {
                return started(HerdrReply.agent(run(command, timeoutSeconds = 60)))
            } catch (error: HerdrError) {
                when (error.code) {
                    // Stopped at a dialog; the name is kept so it can be answered.
                    HerdrError.AGENT_NOT_READY -> return started(HerdrReply.agent(run(herdr.agentGet(name), timeoutSeconds = 12)))
                    HerdrError.OTHER_SESSION -> throw error
                    "timeout" -> throw failedStart(herdr, paneId, error)
                    else -> lastError = error
                }
            } catch (error: Exception) {
                lastError = error
            }
        }
        // A start that was reported as failed may still have gone through,
        // in this pane; an agent elsewhere holding the name is not this one.
        runCatching { HerdrReply.agent(run(herdr.agentGet(name), timeoutSeconds = 12)) }.getOrNull()
            ?.takeIf { it.paneId == paneId }
            ?.let { return started(it) }
        throw failedStart(herdr, paneId, lastError ?: HerdrError(HerdrError.NO_REPLY, "Herdr did not start the agent"))
    }

    /**
     * A start that failed. The pane's last lines say why (a config error, a
     * missing login) and go with the error. A pane left at its shell prompt
     * is closed so a failed start leaves nothing behind; one still running
     * something is the person's to keep.
     */
    internal fun failedStart(herdr: HerdrCLI, paneId: String, error: Exception): Exception {
        val screen = runCatching { run(herdr.paneRead(paneId), timeoutSeconds = 12) }.getOrDefault("")
        closeIdlePane(herdr, paneId)
        val said = AgentScreenText.failureLines(screen)
        val herdrError = error as? HerdrError
        if (said.isEmpty() || herdrError == null) return error
        return HerdrError(herdrError.code, herdrError.message + "\n\n" + said)
    }

    /** Closes the pane if it sits at its shell prompt; one running something is the person's to keep. */
    private fun closeIdlePane(herdr: HerdrCLI, paneId: String) {
        val info = runCatching { run(herdr.paneProcessInfo(paneId), timeoutSeconds = 12) }.getOrNull()
        if (info != null && HerdrReply.shellIdle(info) == true) runCatching { run(herdr.paneClose(paneId), timeoutSeconds = 12) }
    }

    /** The log a Codex started a moment ago in [cwd] writes, if it is there yet. */
    /**
     * [bornWithinSeconds]: the conversation began no more than that long ago (a
     * `/new` sent from here), on the server's clock.
     */
    fun newCodexSession(home: AgentHome, cwd: String, minutes: Int, excluding: Set<String>, bornWithinSeconds: Double? = null): String? {
        val output = run(AgentSessionScan.codexRecentCommand(home, minutes))
        val index = AgentSessionScan.parseCodexIndex(output) ?: return null
        var bornAfter: Double? = null
        if (bornWithinSeconds != null) {
            // Without the server's time a thread cannot be told apart from an older one.
            val now = AgentSessionScan.serverNow(output) ?: return null
            // A little slack for the time the command took to arrive.
            bornAfter = now - bornWithinSeconds - 5
        }
        return AgentSessionScan.newCodexSession(index, cwd, excluding, bornAfter)
    }

    /**
     * The conversation in [cwd] that holds [text], sent from here a moment ago,
     * when it is not one of [excluding]: after a `/new` typed at the desk Herdr
     * goes on naming the conversation before it, and the message went to the
     * new one.
     */
    fun codexSessionHolding(home: AgentHome, text: String, cwd: String, excluding: Set<String>, sentAtMs: Long, minutes: Int): String? {
        val needle = CodexNewSession.needle(text) ?: return null
        val output = run(CodexNewSession.holdingCommand(home, needle, minutes), timeoutSeconds = 20)
        // Only a log line written since the message was sent counts.
        return CodexNewSession.parseHolding(output, cwd, excluding, (System.currentTimeMillis() - sentAtMs) / 1000.0)
    }

    /**
     * Tells Herdr which session an agent runs, as its hook would; the app
     * knows it once it found the log. Herdr's own state, no file changes.
     */
    fun report(agent: HerdrAgent, kind: AgentKind, sessionId: String, startSource: String? = null) {
        // Core and Rex keep no sessions; XFiles remembers it.
        if (agent.knownByProcess) {
            CoreSessionMemory.shared.remember(host.id, agent, sessionId.lowercase())
            return
        }
        HerdrReply.check(run(cli(agent).reportSession(agent.paneId, kind, sessionId, startSource), timeoutSeconds = 12))
    }

    // ---- Idle tabs ----

    /**
     * Closes the tabs XFiles opened whose agents have sat idle past their
     * prompt cache (see [AgentIdleTabs]), at most every few minutes for a
     * server unless [force]d. Returns the session ids whose tabs closed.
     * [keep] holds agent or session ids to leave alone, e.g. the one on screen.
     *
     * The same look tells Herdr about a `/new` typed at the desk without its
     * hook, which left it naming the old session for one of XFiles' own panes
     * ([followClears] does it for every pane).
     */
    fun closeIdleTabs(home: AgentHome, keep: Set<String> = emptySet(), force: Boolean = false, nowMs: Long = System.currentTimeMillis()): List<String> {
        if ((herdr == null && !rexAllowed) || !IdleTabClock.claim(host.id + "/" + home.kind.rawValue, nowMs, force)) return emptyList()
        val agents = (liveState() as? AgentLiveState.Running)?.agents ?: return emptyList()
        val own = AgentIdleTabs.own(agents, home.kind)
        if (own.isEmpty()) return emptyList()
        val logs = AgentIdleTabs.parseLogs(
            run(AgentIdleTabs.logCommand(home, own.mapNotNull { it.sessionId }), timeoutSeconds = 20),
            home.kind,
        ) ?: return emptyList()
        val claimed = agents.mapNotNull { it.sessionId?.lowercase() }.toSet()
        reportMoves(agents, logs)
        val nowSeconds = nowMs / 1000
        val idle = AgentIdleTabs.candidates(agents, keep, home.kind).filter { agent ->
            val id = agent.sessionId?.lowercase() ?: return@filter false
            val log = logs[id] ?: return@filter false
            AgentIdleTabs.current(log, claimed - id).id !in keep && AgentIdleTabs.isIdle(log, claimed - id, nowSeconds)
        }
        if (idle.isEmpty()) return emptyList()
        val screens = HerdrReply.screenBottoms(run(HerdrCLI.screenBottoms(idle, ansi = true), timeoutSeconds = 20))
        val closing = AgentIdleTabs.closable(idle, logs, screens, claimed, nowSeconds)
        if (closing.isEmpty()) return emptyList()
        val output = run(HerdrCLI.closePanes(closing), timeoutSeconds = 20)
        val closed = AgentText.lines(output).filter { it.startsWith("xf-closed ") }.map { it.removePrefix("xf-closed ").trim() }.toSet()
        // The conversation each pane ran, which after a /new is not the one Herdr named.
        // A Codex's next log is a guess (see AgentIdleTabs.current): the one Herdr named.
        return closing.filter { it.id in closed }.mapNotNull { agent ->
            val id = agent.sessionId?.lowercase() ?: return@mapNotNull null
            if (home.kind != AgentKind.CLAUDE) return@mapNotNull id
            logs[id]?.let { AgentIdleTabs.current(it, claimed - id).id } ?: id
        }
    }

    // ---- A /new typed at the desk ----

    /**
     * [agents], as [liveState] listed them, with the session each Claude Code
     * pane runs now where a `/new` (or `/clear`) typed at the desk moved it on:
     * without its hook Herdr goes on naming the session before, and the one the
     * pane runs would look as if nothing ran it, so Continue would start a
     * second Claude Code on it. XFiles' own panes and the desk's alike. Each
     * move is followed through the logs (see [AgentIdleTabs.current]); Claude
     * Code's record of its process says it sooner, but a record that is not
     * whole JSON says nothing ([AgentProcessSession.recordSession]). Herdr is
     * told, as the hook would tell it, and the move is remembered until Herdr
     * names it.
     *
     * Where the logs end in one Claude Code has left, the pane went on
     * elsewhere, with a `/resume` say: the session it took up is the one log
     * since then whose title is the pane's title (see [AgentIdleTabs.resumed]),
     * and Herdr is told so. Without one, the pane comes back with no session
     * rather than one it no longer runs, until Herdr names another.
     *
     * The logs are read at most every few seconds for a server unless
     * [force]d; in between, [agents] come back as they are.
     */
    fun followClears(home: AgentHome, agents: List<HerdrAgent>, force: Boolean = false, nowMs: Long = System.currentTimeMillis()): List<HerdrAgent> {
        if (home.kind != AgentKind.CLAUDE) return agents
        // A pane found running a session nothing names comes without one: its
        // logs are read from the session Herdr names for it.
        val bases = HashMap<String, String>()
        for (agent in agents) {
            if (agent.knownByProcess || agent.kind != AgentKind.CLAUDE || agent.sessionId != null || agent.id in bases) continue
            PaneSessionMemory.shared.unknownBasis(host.id, agent.id)?.let { bases[agent.id] = it }
        }
        val looked = agents.map { agent -> bases[agent.id]?.let { agent.running(it) } ?: agent }
        val panes = AgentIdleTabs.followed(looked)
        if (panes.isEmpty()) return agents
        if (!IdleTabClock.claim("follow/" + host.id + "/" + home.path, nowMs, force, AgentIdleTabs.FOLLOW_INTERVAL_MS)) return agents
        val output = runCatching {
            run(AgentIdleTabs.logCommand(home, panes.mapNotNull { it.sessionId }, tokens = false), timeoutSeconds = 20)
        }.getOrNull() ?: return agents
        val logs = AgentIdleTabs.parseLogs(output, AgentKind.CLAUDE) ?: return agents
        val found = LinkedHashMap<String, String?>()
        found.putAll(reportMoves(looked, logs))
        found.putAll(resolveStranded(looked, logs, home))
        // Back on the session Herdr names (taken up again in the same pane).
        for (agent in looked) {
            if (agent.id !in bases || agent.id in found) continue
            PaneSessionMemory.shared.drop(host.id, agent)
            found[agent.id] = agent.sessionId
        }
        if (found.isEmpty()) return agents
        return agents.map { agent ->
            if (agent.id !in found) return@map agent
            found[agent.id]?.let { agent.running(it) } ?: agent.withoutSession()
        }
    }

    /**
     * Tells Herdr about each pane [logs] show moved on with a `/new` it was not
     * told of, and remembers the move until Herdr names it. By agent id, the
     * session each runs now.
     */
    private fun reportMoves(agents: List<HerdrAgent>, logs: Map<String, AgentIdleTabs.Log>): Map<String, String> {
        val claimed = agents.mapNotNull { it.sessionId?.lowercase() }.toSet()
        val moves = LinkedHashMap<String, String>()
        for ((agent, sessionId) in AgentIdleTabs.moved(agents, logs, claimed)) {
            if (!agent.knownByProcess) PaneSessionMemory.shared.remember(host.id, agent, named = null, session = sessionId)
            // Core keeps no sessions: XFiles remembers this one.
            runCatching { report(agent, AgentKind.CLAUDE, sessionId, startSource = "clear") }
            moves[agent.id] = sessionId
        }
        return moves
    }

    /**
     * The panes whose logs end in one Claude Code has left
     * ([AgentIdleTabs.stranded]), by agent id: the session each took up, where
     * its title tells (Herdr is told, and the move remembered), else null,
     * remembered until Herdr names another session.
     */
    private fun resolveStranded(agents: List<HerdrAgent>, logs: Map<String, AgentIdleTabs.Log>, home: AgentHome): Map<String, String?> {
        val claimed = agents.mapNotNull { it.sessionId?.lowercase() }.toSet()
        val stranded = AgentIdleTabs.stranded(agents, logs, claimed)
        if (stranded.isEmpty()) return emptyMap()
        // Only a pane whose title says something can be matched.
        val ends = stranded.filter { (agent, _) -> agent.sessionTitle != null }.map { (_, end) -> end.id }
        val candidates = if (ends.isEmpty()) {
            emptyMap()
        } else {
            runCatching { run(AgentIdleTabs.resumeCommand(home, ends), timeoutSeconds = 20) }.getOrNull()
                ?.let { AgentIdleTabs.parseResumable(it) }.orEmpty()
        }
        val picks = AgentIdleTabs.resumed(stranded, candidates, claimed)
        val found = LinkedHashMap<String, String?>()
        for ((agent, _) in stranded) {
            val id = picks[agent.id]
            when {
                id != null -> {
                    if (!agent.knownByProcess) PaneSessionMemory.shared.remember(host.id, agent, named = null, session = id)
                    runCatching { report(agent, AgentKind.CLAUDE, id, startSource = "resume") }
                    found[agent.id] = id
                }
                agent.knownByProcess -> {
                    CoreSessionMemory.shared.drop(host.id, agent)
                    found[agent.id] = null
                }
                else -> {
                    val named = agent.sessionId ?: continue
                    PaneSessionMemory.shared.rememberUnknown(host.id, agent, named)
                    found[agent.id] = null
                }
            }
        }
        return found
    }

    // ---- New conversation in the same process ----

    /**
     * The session a `/new` (or `/clear`, `/reset`) sent to [agent] a moment ago
     * started, once there is one: what Herdr reports for the pane when its hook
     * told it, or else the log Claude Code began next to the old one. Herdr is
     * told about a log found that way, as the hook would.
     */
    fun sessionAfterClear(agent: HerdrAgent, oldSessionId: String, oldLogPath: String, sentAtMs: Long): String? {
        val old = oldSessionId.lowercase()
        val now = if (agent.knownByProcess) null else runCatching { current(agent) }.getOrNull()
        now?.sessionId?.lowercase()?.let { if (it != old) return it }
        val elapsed = (System.currentTimeMillis() - sentAtMs) / 1000.0
        val claimed = mutableSetOf(old)
        (runCatching { liveState() }.getOrNull() as? AgentLiveState.Running)?.agents
            ?.filter { it.id != agent.id }?.mapNotNullTo(claimed) { it.sessionId?.lowercase() }
        val found = ClaudeNewSession.parse(
            run(ClaudeNewSession.findCommand(oldLogPath, (elapsed / 60).toInt() + 2), timeoutSeconds = 12),
            claimed, elapsed,
        ) ?: return null
        runCatching { report(agent, AgentKind.CLAUDE, found, startSource = "clear") }
        return found
    }

    private fun notSetUp() = HerdrError(HerdrError.NO_REPLY, "Herdr is not set up")

    // ---- herdr-core and Rex ----

    /**
     * Starts the agent in a new herdr-core terminal: a login shell, as the
     * Herdr app opens one, with the agent's command typed into it, as Herdr
     * types it into a pane. Returns once the agent is up, which may be at a
     * dialog (the folder trust question); null where core is not installed.
     */
    internal fun startInCore(kind: AgentKind, cwd: String, name: String, arguments: List<String>, known: String?): HerdrAgent? {
        val opened = try {
            val output = run(HerdrCore.openShell(name, cwd), timeoutSeconds = 30)
            if (said(output, HerdrCore.MISSING)) return null
            HerdrCore.jsonObject(output)
        } catch (error: HerdrError) {
            if (error.code != "name_taken") throw error
            // XFiles' terminal for this session is still there; its agent
            // quit to the shell, or it would have been found running.
            val output = run(HerdrCore.get(name), timeoutSeconds = 12)
            val address = runCatching { (HerdrCore.jsonObject(output)["address"] as? JsonVal.Str)?.value }.getOrNull()
            if (HerdrCore.terminalState(output)?.shellOnly != true || address.isNullOrEmpty()) throw error
            return typeAgent(TerminalRuntime.CORE, kind, address, arguments, known, closeOnFailure = false)
        }
        val address = (opened["address"] as? JsonVal.Str)?.value
        if (address.isNullOrEmpty()) throw HerdrError(HerdrError.NO_REPLY, "herdr-core opened no terminal")
        return typeAgent(TerminalRuntime.CORE, kind, address, arguments, known, closeOnFailure = true)
    }

    /**
     * Starts the agent in a new Rex terminal, in a window of its own labelled
     * [label] in the first Rex session ([Rex.open]): a login shell, as Rex opens one,
     * with the agent's command typed into it once it starts. Returns once the
     * agent is up, which may be at a dialog.
     */
    internal fun startInRex(kind: AgentKind, cwd: String, label: String, name: String, arguments: List<String>, known: String?): HerdrAgent {
        val line = HerdrCore.commandLine(kind, arguments)
        val opened = Rex.jsonObject(run(Rex.open(name, label, cwd, line + "\r"), timeoutSeconds = 30))
        val block = (opened["block"] as? JsonVal.Str)?.value
        if (block.isNullOrEmpty()) throw HerdrError(HerdrError.NO_REPLY, "Rex opened no terminal")
        if ((opened["existing"] as? JsonVal.Bool)?.value != true) {
            return awaitAgent(TerminalRuntime.REX, kind, block, known, closeOnFailure = true)
        }
        // XFiles' terminal for this session is still there; its agent quit
        // to the shell, or it would have been found running.
        if (Rex.terminalState(run(Rex.get(block), timeoutSeconds = 12))?.shellOnly != true) {
            throw HerdrError("name_taken", "Rex’s terminal $name is running something else.")
        }
        return typeAgent(TerminalRuntime.REX, kind, block, arguments, known, closeOnFailure = false)
    }

    /**
     * Types the agent's command into the shell of terminal [address] and
     * waits for it to come up ([awaitAgent]).
     */
    internal fun typeAgent(
        runtime: TerminalRuntime,
        kind: AgentKind,
        address: String,
        arguments: List<String>,
        known: String?,
        closeOnFailure: Boolean,
    ): HerdrAgent {
        val line = HerdrCore.commandLine(kind, arguments)
        return awaitAgent(runtime, kind, address, known, closeOnFailure) {
            runtime.check(run(runtime.send(address, line), timeoutSeconds = 40))
        }
    }

    /**
     * Waits for the agent typed into terminal [address] to come up, after
     * [typing] it. A terminal XFiles just opened is closed again when the
     * agent does not start; its last lines say why.
     */
    internal fun awaitAgent(
        runtime: TerminalRuntime,
        kind: AgentKind,
        address: String,
        known: String?,
        closeOnFailure: Boolean,
        typing: () -> Unit = {},
    ): HerdrAgent {
        try {
            typing()
            val end = System.currentTimeMillis() + 45_000
            var seen: HerdrAgent? = null
            while (System.currentTimeMillis() < end) {
                Thread.sleep(500)
                val output = run(runtime.get(address), timeoutSeconds = 12)
                if (runtime.terminalState(output)?.finished == true) break
                val agent = runtime.agent(output)
                if (agent != null) {
                    seen = agent
                    // Up once it says what it does, or shows its box or a dialog.
                    if (agent.status != HerdrAgentStatus.UNKNOWN || terminalAgentShows(agent)) return started(agent, kind, known)
                } else if (runtime.terminalState(output)?.shellOnly == true && seen != null) {
                    break
                }
            }
            seen?.let { return started(it, kind, known) }
            throw HerdrError("timeout", "The agent did not start")
        } catch (error: Exception) {
            val screen = runCatching { runtime.screen(run(runtime.read(address), timeoutSeconds = 12), ansi = false) }.getOrDefault("")
            if (closeOnFailure) runCatching { run(runtime.close(address), timeoutSeconds = 20) }
            val said = AgentScreenText.failureLines(screen)
            val herdrError = error as? HerdrError
            if (said.isEmpty() || herdrError == null) throw error
            throw HerdrError(herdrError.code, herdrError.message + "\n\n" + said)
        }
    }

    private fun started(agent: HerdrAgent, kind: AgentKind, known: String?): HerdrAgent {
        if (known == null || !kind.takesSessionId) return agent
        CoreSessionMemory.shared.remember(host.id, agent, known.lowercase())
        return agent.running(known.lowercase())
    }

    /**
     * An agent that reports nothing (one too old for OSC 7501) is up once its
     * screen shows its box or a dialog.
     */
    private fun terminalAgentShows(agent: HerdrAgent): Boolean {
        val kind = agent.kind ?: return false
        val screen = runCatching { screen(agent) }.getOrNull() ?: return false
        return AgentScreens.inputBox(kind, screen, plain = true) != null || AgentScreens.idleDialog(kind, screen) != null
    }

    /**
     * Ends the agent in its core or Rex terminal with `/exit`, as at the
     * desk, and starts it again with [arguments]: in the terminal's shell,
     * or in a new terminal (a new window labelled [label] in Rex) when the
     * agent was the terminal's own program.
     */
    internal fun restartInTerminal(
        agent: HerdrAgent,
        kind: AgentKind,
        sessionId: String,
        arguments: List<String>,
        cwd: String?,
        label: String,
    ): HerdrAgent {
        val runtime = agent.runtime ?: throw HerdrError(HerdrError.NO_REPLY, "Not a terminal agent")
        type(agent, "/exit")
        var shell = false
        var finished = false
        for (attempt in 0 until 40) {
            Thread.sleep(250)
            val output = runCatching { run(runtime.get(agent.paneId), timeoutSeconds = 12) }.getOrNull() ?: continue
            val state = runtime.terminalState(output) ?: continue
            if (state.finished) {
                finished = true
                break
            }
            if (state.shellOnly) {
                shell = true
                break
            }
        }
        if (shell) return typeAgent(runtime, kind, agent.paneId, arguments, sessionId, closeOnFailure = false)
        val folder = agent.cwd ?: cwd
        if (!finished || folder == null) {
            throw HerdrError(ClaudeLiveSwitch.RESTART_FAILED, "${kind.displayName} did not exit, so it was not restarted")
        }
        val name = HerdrCLI.agentName(sessionId)
        return when (runtime) {
            TerminalRuntime.CORE -> startInCore(kind, folder, name, arguments, sessionId)
                ?: throw HerdrError(HerdrError.NO_REPLY, "herdr-core is not installed")
            TerminalRuntime.REX -> startInRex(kind, folder, label, name, arguments, sessionId)
        }
    }

    companion object {
        /** The lines read back to find a command's output: enough for `/status` or `/mcp verbose` on a phone-sized terminal. */
        internal const val COMMAND_READ_LINES = 400

        internal fun said(output: String, marker: String): Boolean =
            AgentText.lines(output).any { AgentText.trimSpaces(it) == marker }
    }
}

/**
 * When each server was last looked over: for idle tabs, or for a `/new` typed
 * at the desk (keyed apart).
 */
internal object IdleTabClock {
    private val last = HashMap<String, Long>()

    @Synchronized
    fun claim(connectionId: String, nowMs: Long, force: Boolean, intervalMs: Long = AgentIdleTabs.INTERVAL_MS): Boolean {
        val previous = last[connectionId]
        if (!force && previous != null && nowMs - previous < intervalMs) return false
        last[connectionId] = nowMs
        return true
    }
}
