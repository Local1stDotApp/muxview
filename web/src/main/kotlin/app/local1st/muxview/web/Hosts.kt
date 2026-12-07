package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentLiveMatch
import app.local1st.muxview.agent.AgentLiveState
import app.local1st.muxview.agent.AgentLogReader
import app.local1st.muxview.agent.AgentOutbox
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentProcessSession
import app.local1st.muxview.agent.AgentProject
import app.local1st.muxview.agent.AgentRemote
import app.local1st.muxview.agent.AgentRestingScreen
import app.local1st.muxview.agent.AgentScreens
import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.agent.AgentSessionScan
import app.local1st.muxview.agent.ClaudeInputBox
import app.local1st.muxview.agent.ClaudeNewSession
import app.local1st.muxview.agent.ClaudeScreens
import app.local1st.muxview.agent.CodexCommandOutput
import app.local1st.muxview.agent.CodexNewSession
import app.local1st.muxview.agent.CodexScreens
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrAgentStatus
import app.local1st.muxview.agent.HerdrIntegrationState
import app.local1st.muxview.agent.restingScreens
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.json.Json
import app.local1st.muxview.ssh.HostKeys
import app.local1st.muxview.ssh.KnownHostsFile
import app.local1st.muxview.ssh.SshHost
import app.local1st.muxview.ssh.SshLogin
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

/**
 * The running agents a session list shows: [bySession] by the session each
 * runs, [others] (with the id the page opens them by) those whose log is not
 * listed, and [resting] what the screens of those that ended their turn say,
 * by agent id.
 */
data class ListLive(
    val bySession: Map<String, HerdrAgent>,
    val others: List<Pair<String, HerdrAgent>>,
    val resting: Map<String, AgentRestingScreen>,
)

/** One configured host: its SSH connection, the agent core on it, and what was read there. */
class Host(val config: HostConfig, knownHosts: KnownHostsFile) : AutoCloseable {
    private val ssh = SshHost(
        id = config.id,
        name = config.name,
        address = config.address,
        port = config.port,
        login = config.privateKey?.let { SshLogin.KeyFile(config.user, it, config.passphrase) }
            ?: SshLogin.Password(config.user, config.password.orEmpty()),
        hostKeys = config.hostKey?.let(HostKeys::pinned) ?: knownHosts,
        usesHerdr = config.herdr,
    )
    val remote = AgentRemote(ssh)

    private var homes: List<AgentHome>? = null
    private var homesAt = 0L
    private val listed = ConcurrentHashMap<AgentKind, List<AgentSession>>()

    /** The terminal this server opened for a session, by "kind|session id". */
    private val opened = ConcurrentHashMap<String, String>()

    /** What the screens of agents that ended their turn last said, by agent id, and when they were read. */
    private val resting = ConcurrentHashMap<AgentKind, Pair<Long, Map<String, AgentRestingScreen>>>()

    /** When a page started each agent, by agent id. */
    private val started = ConcurrentHashMap<String, Long>()

    /** Herdr's integration hook for each agent, and when that was asked. */
    private val integrations = ConcurrentHashMap<AgentKind, Pair<Long, HerdrIntegrationState?>>()

    fun noteStarted(agentId: String) {
        started[agentId] = System.currentTimeMillis()
    }

    /** A page started [agentId] within the last minute. */
    fun startedRecently(agentId: String): Boolean = started[agentId]?.let { System.currentTimeMillis() - it < 60_000 } == true

    /** Whether Herdr's hook for [kind] is installed and current, asked again after a while; null if Herdr didn't say. Blocking. */
    fun integration(kind: AgentKind): HerdrIntegrationState? {
        val now = System.currentTimeMillis()
        integrations[kind]?.takeIf { now - it.first < INTEGRATION_LOOK_MS }?.let { return it.second }
        val state = runCatching { remote.integrationState(kind) }.getOrNull()
        integrations[kind] = now to state
        return state
    }

    /** Runs `herdr integration install` for [kind]: only once the person has read what it changes and said yes. Blocking. */
    fun installIntegration(kind: AgentKind) {
        remote.installIntegration(kind)
        integrations[kind] = System.currentTimeMillis() to HerdrIntegrationState.CURRENT
    }

    /** Sessions whose idle tab this server closed, by kind and id, while it runs: a message typed into one resumes it. */
    private val closedIdle = ConcurrentHashMap.newKeySet<String>()

    /**
     * Closes the idle tabs that pages and XFiles opened ([AgentRemote.closeIdleTabs])
     * and notes the sessions they ran. Blocking.
     */
    fun closeIdleTabs(home: AgentHome, keep: Set<String> = emptySet(), force: Boolean = false): List<String> =
        remote.closeIdleTabs(home, keep, force).onEach { closedIdle += home.kind.rawValue + "/" + it.lowercase() }

    fun closedIdle(kind: AgentKind, session: String): Boolean = (kind.rawValue + "/" + session.lowercase()) in closedIdle

    fun forgetClosedIdle(kind: AgentKind, session: String) {
        closedIdle -= kind.rawValue + "/" + session.lowercase()
    }

    /**
     * The running agents of [kind] a session list shows, as the apps match
     * them: by the session each runs (from Herdr's word, a session opened
     * here, the log's path, or the folder and title), the rest on their own;
     * with what the screens of those that ended their turn say.
     */
    fun listLive(kind: AgentKind, sessions: List<AgentSession>, agents: List<HerdrAgent>): ListLive {
        val bySession = LinkedHashMap(bySession(kind, agents))
        val claimed = bySession.values.map { it.id }.toSet()
        val matched = AgentLiveMatch.match(sessions, agents.filter { it.kind == kind && it.id !in claimed }, kind)
        for ((id, agent) in matched.bySession) bySession.putIfAbsent(id, agent)
        val listedIds = sessions.map { it.id.lowercase() }.toSet()
        // Running, but its log is not listed (a session started a moment ago), or no log is known for it.
        val others = bySession.filterKeys { it !in listedIds }.toList() + matched.unmatched.map { "agent:" + it.id to it }
        return ListLive(bySession, others, restingScreens(kind, bySession.values + matched.unmatched))
    }

    /**
     * Herdr calls an agent that ended its turn finished, even while it runs
     * work in the background, and a Codex waiting at one of its pickers idle;
     * their screens say. They are read at most every [RESTING_LOOK_MS], every
     * other look of a list that looks every 3 seconds, as the apps read them.
     */
    private fun restingScreens(kind: AgentKind, agents: Collection<HerdrAgent>): Map<String, AgentRestingScreen> {
        val now = System.currentTimeMillis()
        val last = resting[kind]
        if (last != null && now - last.first < RESTING_LOOK_MS) return last.second
        val atRest = agents.filter { it.status.acceptsPrompt }.distinctBy { it.id }
        val read = if (atRest.isEmpty()) emptyMap() else runCatching { remote.restingScreens(atRest) }.getOrNull() ?: return last?.second.orEmpty()
        resting[kind] = now to read
        return read
    }

    /** The agents' folders on the host, looked up again after a minute. Blocking. */
    fun homes(fresh: Boolean = false): List<AgentHome> = synchronized(this) {
        val now = System.currentTimeMillis()
        homes?.takeIf { !fresh && now - homesAt < 60_000 }?.let { return it }
        remote.probe().also {
            homes = it
            homesAt = now
        }
    }

    fun home(kind: AgentKind): AgentHome? =
        homes().firstOrNull { it.kind == kind } ?: homes(fresh = true).firstOrNull { it.kind == kind }

    /** Every session, newest first; titles for the first ones, the rest through [details]. Blocking. */
    fun sessions(home: AgentHome): List<AgentSession> {
        val known = listed[home.kind].orEmpty().associateBy { it.id }
        return remote.sessions(home, known, firstPage = FIRST_PAGE).also { listed[home.kind] = it }
    }

    /** The host's files over SFTP, for Setup. Blocking. */
    internal fun <T> files(block: (SetupFiles) -> T): T = ssh.withSftp { block(SetupFiles(it)) }

    /** Reads the agent's `settings.json` again, changes it, and writes it back. Blocking. */
    internal fun editSettings(home: AgentHome, change: (ByteArray) -> ByteArray) = files { files ->
        val path = AgentPath.appending(home.path, "settings.json")
        files.write(path, change(files.read(path) ?: ByteArray(0)))
    }

    /** Reads the agent's `config.toml` again, changes it, and writes it back. Blocking. */
    internal fun editConfig(home: AgentHome, change: (String) -> String) = files { files ->
        val path = AgentPath.appending(home.path, "config.toml")
        files.write(path, change(files.read(path)?.toString(Charsets.UTF_8).orEmpty()).toByteArray(Charsets.UTF_8))
    }

    /** The sessions as last listed, or listed now. Blocking. */
    fun known(home: AgentHome): List<AgentSession> = listed[home.kind] ?: sessions(home)

    /**
     * The folders the agent's sessions ran in, the newest first. As in the
     * apps, a project's name and folder come from its newest log, read now
     * where it was not read yet. Blocking.
     */
    fun projects(home: AgentHome): List<AgentProject> {
        val projects = AgentSessionScan.projects(sessions(home))
        val unread = projects.mapNotNull { project -> project.sessions.firstOrNull()?.takeIf { it.needsDetails }?.id }.toSet()
        if (unread.isEmpty()) return projects
        details(home, unread)
        return AgentSessionScan.projects(known(home))
    }

    /** The sessions named, with their titles read. Blocking. */
    fun details(home: AgentHome, ids: Set<String>): List<AgentSession> {
        val all = listed[home.kind] ?: sessions(home)
        val filled = remote.withDetails(all, all.filter { it.id in ids })
        listed[home.kind] = filled
        return filled.filter { it.id in ids }
    }

    /** The Herdr agents running [kind], by the session each one runs. Blocking. */
    fun liveAgents(kind: AgentKind): Map<String, HerdrAgent> {
        if (!config.herdr) return emptyMap()
        val state = runCatching { remote.liveState() }.getOrNull() as? AgentLiveState.Running ?: return emptyMap()
        return bySession(kind, state.agents)
    }

    /**
     * [agents] of [kind] by the session each one runs: the one Herdr names,
     * or, for a terminal this server opened that Herdr names no session for,
     * the session it was opened on. herdr-core hears no session id from Codex,
     * so the terminal is the session's identity, as in XFiles' apps. A Claude
     * Code pane that a `/new` or `/clear` typed at the desk moved on counts
     * for the session it runs now, as in the apps: otherwise the one before
     * would look as if it still ran there. Blocking.
     */
    fun bySession(kind: AgentKind, agents: List<HerdrAgent>): Map<String, HerdrAgent> {
        val listedIds = agents.map { it.id }.toSet()
        opened.values.removeIf { it !in listedIds }
        // Without the logs (a host that can't be reached), Herdr's word stands.
        val followed = if (kind == AgentKind.CLAUDE) {
            runCatching { homes().firstOrNull { it.kind == kind }?.let { home -> remote.followClears(home, agents) } }.getOrNull() ?: agents
        } else {
            agents
        }
        val mine = followed.filter { it.kind == kind }
        val found = LinkedHashMap<String, HerdrAgent>()
        for (agent in mine) agent.sessionId?.lowercase()?.let { found.putIfAbsent(it, agent) }
        for ((key, agentId) in opened) {
            val session = key.removePrefix(kind.rawValue + "|").takeIf { it != key } ?: continue
            if (session in found) continue
            mine.firstOrNull { it.id == agentId && it.sessionId == null }?.let { found[session] = it }
        }
        return found
    }

    /** Remembers that [agent] was opened here to run [sessionId]. */
    fun opened(kind: AgentKind, sessionId: String, agent: HerdrAgent) {
        opened[kind.rawValue + "|" + sessionId.lowercase()] = agent.id
    }

    /** The terminal opened for [sessionId] runs another conversation now. */
    fun forgetOpened(kind: AgentKind, sessionId: String) {
        opened.remove(kind.rawValue + "|" + sessionId.lowercase())
    }

    /**
     * A terminal whose agent began a new conversation from a page, by agent
     * id: Codex writes its log with the first message, so until then the page
     * follows the terminal. Its log is not the conversation [cleared], which
     * Herdr may go on naming, and was begun since [sinceMs].
     */
    data class Awaiting(val cleared: String?, val sinceMs: Long)

    private val awaiting = ConcurrentHashMap<String, Awaiting>()

    fun awaitNew(agentId: String, cleared: String?, sinceMs: Long) {
        awaiting[agentId] = Awaiting(cleared?.lowercase(), sinceMs)
    }

    fun awaiting(agentId: String): Awaiting? =
        awaiting[agentId]?.takeIf { System.currentTimeMillis() - it.sinceMs < AWAITING_MS }

    fun awaited(agentId: String) {
        awaiting.remove(agentId)
    }

    /**
     * The agent running [id]: a session id, or `agent:<id>` for a terminal
     * started here whose log is not known yet. Blocking.
     */
    fun agent(kind: AgentKind, id: String): HerdrAgent? {
        val terminal = terminalId(id) ?: return liveAgents(kind)[id.lowercase()]
        if (!config.herdr) return null
        val state = runCatching { remote.liveState() }.getOrNull() as? AgentLiveState.Running ?: return null
        return state.agents.firstOrNull { it.id == terminal }
    }

    /**
     * Whether a session of [home]'s agent can start here: through Herdr, with
     * the agent on PATH, and Herdr installed ([live] as last read).
     */
    fun canStart(home: AgentHome, live: AgentLiveState?): Boolean =
        config.herdr && home.binaryInstalled && live != null && live != AgentLiveState.NotInstalled

    override fun close() = ssh.close()

    private companion object {
        const val FIRST_PAGE = 40

        /** How long what resting agents' screens said holds for a session list. */
        const val RESTING_LOOK_MS = 5_000L

        /** How long Herdr's word on its hook holds. */
        const val INTEGRATION_LOOK_MS = 60_000L

        /** How long a terminal waits for the log of the conversation a page began in it. */
        const val AWAITING_MS = 12 * 60 * 60 * 1000L
    }
}

/** How a page names a terminal started here before its session is known. */
const val AGENT_PREFIX = "agent:"

/** The agent id in `agent:<id>`; null for a session id. */
fun terminalId(id: String): String? = id.takeIf { it.startsWith(AGENT_PREFIX) }?.removePrefix(AGENT_PREFIX)?.takeIf { it.isNotEmpty() }

class Hosts(configs: List<HostConfig>, knownHosts: KnownHostsFile) : AutoCloseable {
    private val byId: Map<String, Host> = configs.associate { it.id to Host(it, knownHosts) }

    val all: List<Host> get() = byId.values.toList()

    operator fun get(id: String): Host? = byId[id]

    override fun close() = byId.values.forEach { runCatching { it.close() } }
}

/**
 * Where a conversation's rows first differ from the ones the page has: the
 * page keeps the rows before it and replaces the rest. Rows are compared as
 * the JSON they are sent as.
 */
object ItemDiff {
    fun firstChange(sent: List<String>, items: List<String>): Int {
        var index = 0
        while (index < items.size && index < sent.size && items[index] == sent[index]) index++
        return index
    }
}

/** One server-sent event, as written on the wire; [id] names the stream a reconnecting browser asks for again. */
data class SseEvent(val name: String, val data: String, val id: String? = null) {
    val text: String get() = (id?.let { "id: $it\n" } ?: "") + "event: $name\ndata: $data\n\n"
}

/**
 * One open conversation on the page: its log read from the end as the agent
 * writes it, what Herdr shows of the agent running it, and the messages typed
 * on the page that the log does not show yet. Each look sends only what
 * changed. A page whose connection drops takes the same stream up again when
 * its browser reconnects, with its earlier text and its messages on their way.
 */
class SessionStream(
    val id: String,
    val host: Host,
    val home: AgentHome,
    /** What the page opened: a session id, or `agent:<id>` for a terminal started here. */
    val opened: String,
) {
    private val kind = home.kind
    private val remote = host.remote
    private val reader = AgentLogReader()

    /** The terminal followed until its session is known. */
    private val terminal: String? = terminalId(opened)
    private val openedAt = System.currentTimeMillis()

    /** The session shown; for a terminal started here, null until its log is found. */
    @Volatile var sessionId: String? = if (terminal == null) opened else null
        private set

    /** One look at a time. */
    private val lock = Any()
    @Volatile private var session: AgentSession? = null
    private var looks = 0
    private var items: List<String> = emptyList()
    private var sentItems: List<String> = emptyList()
    private var sentHead: String? = null
    private var sentLive: String? = null
    private var sentMissing = false

    /**
     * What a message sent from the page needs, held only briefly so a send
     * never waits for a look's reads: the conversation as last read, the
     * messages on their way, and a revision that counts their changes.
     */
    private val outgoing = Any()
    private var transcript: SessionTranscript? = null
    private var outbox = AgentOutbox()
    private val nonces = HashMap<Int, String>()
    private var revision = 0

    /** What Codex's own slash commands sent from the page printed, where each went. */
    private var commandOutputs = emptyList<Views.CommandOutput>()

    /** The screen read for the last command's output, while it runs. */
    private var commandRead: Job? = null

    /** A command's output came in since the rows were last made. */
    @Volatile private var outputsChanged = false

    /**
     * Where the page goes next: the conversation a `/new` (or the like) sent
     * from it began, or `agent:<id>` while that one has no log yet.
     */
    @Volatile private var movedTo: String? = null
    private var sentMoved = false

    /** A `/new` sent from the page is being followed; the conversation before it is not looked at meanwhile. */
    @Volatile private var following = false

    /** Whether the agent sat at its prompt (or was gone) on the last look. */
    @Volatile private var agentIdle = false

    /** Herdr's word on the agent at the last look, and since when a blocked one has read unknown. */
    @Volatile private var lastStatus: HerdrAgentStatus? = null
    @Volatile private var blockedUnknownSince: Long? = null

    /** Stop went from the page: once the agent is back at its prompt, what it put back in its own box goes to the page's. */
    @Volatile private var takeBackAfterStop = false

    /** The last message sent from the page, exactly as typed. */
    @Volatile private var lastSent: String? = null

    /** What the agent put back in its box after a Stop, for the page's box; sent once. */
    @Volatile private var takeBackText: String? = null

    /**
     * The message the agent took back after a Stop, as its log line reads,
     * and where the line sits. The log keeps it until the next message
     * replaces it; it is left out meanwhile, as the agent's own screen leaves
     * it out.
     */
    private var takenBack: TakenBack? = null

    @Volatile private var agentWorking = false

    /**
     * What Claude Code's screen last showed running in the background, under
     * its footer; null until a read found its box.
     */
    @Volatile private var claudeBackground: ClaudeScreens.Background? = null
    private var backgroundLooked = false

    /** Codex's count of background terminals over its box, as last read at rest. */
    @Volatile private var codexBackground = 0

    /** What a `/ps` sent from the page named; it holds while Codex's count stays the same. */
    @Volatile private var codexBackgroundCommands = emptyList<String>()

    /**
     * When a side question (`/btw`) went from the page: Claude Code's panel
     * for it is looked for even while Herdr calls the agent idle.
     */
    @Volatile private var sideAskedAt: Long? = null

    /** Claude Code's side-question panel showed on the last read of its screen. */
    @Volatile private var sideShown = false

    /** Counts the connections that took the stream; only the latest one looks. */
    @Volatile var generation = 0
        private set

    /** When its last connection closed; null while one is open. */
    @Volatile var closedAt: Long? = null
        private set

    /** For Find: the words the earlier text asked for holds; null for the stretch before. */
    val earlierMatching = AtomicReference<String?>(null)

    /** Wakes the stream before its next look is due: something was sent, or earlier text asked for. */
    val wake = Channel<Unit>(Channel.CONFLATED)
    val earlierWanted = AtomicBoolean(false)

    /** Takes the stream for a new connection, which is sent everything again. */
    fun attach(): Int = synchronized(lock) {
        generation++
        closedAt = null
        sentItems = emptyList()
        sentHead = null
        sentLive = null
        sentMissing = false
        sentMoved = false
        generation
    }

    /** Connection [generation] closed; a newer one may have taken the stream already. */
    fun detach(generation: Int) {
        synchronized(lock) { if (generation == this.generation) closedAt = System.currentTimeMillis() }
    }

    fun shows(hostId: String, kind: AgentKind, id: String): Boolean =
        host.config.id == hostId && home.kind == kind &&
            (opened.equals(id, ignoreCase = true) || sessionId?.equals(id, ignoreCase = true) == true)

    /** How long until the next look: sooner while the agent works or a message is on its way. */
    val pause: Long
        get() = if (agentWorking || synchronized(outgoing) { !outbox.isEmpty }) FAST_LOOK else SLOW_LOOK

    /**
     * A message typed on the page, shown at once as on its way until the log
     * has it. [nonce] is the page's own name for it. Gives its id in the
     * outbox and the first revision that holds it.
     */
    fun add(text: String, nonce: String?): Pair<Int, Int> = synchronized(outgoing) {
        // Sent since a command's output was asked for: the screen may show either.
        commandRead?.cancel()
        commandRead = null
        val (next, id) = outbox.add(text, AgentOutbox.State.SENDING, transcript)
        outbox = next
        nonce?.let { nonces[id] = it }
        // It replaces a message the agent took back: that one stays out until this one is in the log.
        takenBack = takenBack?.copy(replacedBy = id)
        id to ++revision
    }

    /** A message from the page reached the agent. */
    fun noteSent(text: String) {
        lastSent = text
    }

    /** Stop went from the page, its box empty. */
    fun stopped() {
        takeBackAfterStop = true
        wake.trySend(Unit)
    }

    /**
     * The page put what the agent took back after a Stop in its box: a
     * message still waiting in the agent's queue came back with it and is no
     * longer on its way, and the log's line for it is left out.
     */
    fun tookBack(text: String) {
        synchronized(outgoing) {
            outbox.messages
                .filter { (it.state == AgentOutbox.State.QUEUED || it.state == AgentOutbox.State.SENT) && sameText(it.text, text) }
                .forEach {
                    outbox = outbox.removing(it.id)
                    nonces.remove(it.id)
                }
            val all = transcript?.entries.orEmpty()
            val last = all.lastOrNull()
            if (last != null && last.kind == SessionTranscript.Entry.Kind.User && sameText(last.text, text)) {
                takenBack = TakenBack(all.size - 1, last.text)
            }
            revision++
        }
        outputsChanged = true
        wake.trySend(Unit)
    }

    /** Message [id] reached the agent. */
    fun sent(id: Int) {
        synchronized(outgoing) {
            if (outbox.state(id) == AgentOutbox.State.SENDING) {
                outbox = outbox.withState(AgentOutbox.State.SENT, id)
                revision++
            }
        }
    }

    /** A side question (`/btw`) went from the page: its panel shows on Claude Code's screen only. */
    fun sideAsked() {
        sideAskedAt = System.currentTimeMillis()
        wake.trySend(Unit)
    }

    /** How many entries the conversation had when last read: where a command sent now goes. */
    fun entries(): Int = synchronized(outgoing) { transcript?.entries?.size ?: 0 }

    /**
     * Reads what a Codex slash command sent from the page ([CodexCommandOutput])
     * printed on its screen, read [before] it was sent too, and shows it where
     * the command went: the command as the person's message from then on, its
     * output as a note under it.
     */
    fun readCommandOutput(agent: HerdrAgent, command: String, before: List<String>?, outboxId: Int?, at: Int, scope: CoroutineScope) {
        synchronized(outgoing) {
            commandRead?.cancel()
            commandRead = scope.launch(Dispatchers.IO) {
                val output = runCatching { remote.codexCommandOutput(agent, command, before, cancelled = { !isActive }) }.getOrNull()
                synchronized(outgoing) {
                    if (!isActive) return@launch
                    commandRead = null
                    if (output != null) {
                        outboxId?.let {
                            outbox = outbox.removing(it)
                            nonces.remove(it)
                        }
                        commandOutputs = commandOutputs + Views.CommandOutput(at, command, output)
                        if (command.split(" ").first() == "/ps") codexBackgroundCommands = CodexCommandOutput.backgroundCommands(output).orEmpty()
                    }
                    revision++
                }
                outputsChanged = true
                wake.trySend(Unit)
            }
        }
    }

    /** Message [id] did not reach the agent; the page puts it back in its box. */
    fun unsent(id: Int) {
        synchronized(outgoing) {
            outbox = outbox.removing(id)
            nonces.remove(id)
            if (takenBack?.replacedBy == id) takenBack = takenBack?.copy(replacedBy = null)
            revision++
        }
    }

    /**
     * A message sent from the page that begins a new conversation in the same
     * process: Claude Code's `/new`, `/clear` or `/reset`, Grok Build's
     * `/new`, the Antigravity CLI's `/new` or `/clear`, Codex's `/new`,
     * `/clear` or `/fork`. The page moves to that conversation once it is
     * found, as the apps' screen gives way to it; the one before stays in the
     * list. Codex writes the new log with the first message, so its page
     * follows the terminal until then.
     */
    fun followIfNew(agent: HerdrAgent, text: String, sentAtMs: Long, scope: CoroutineScope) {
        val before = sessionId
        when {
            kind == AgentKind.CODEX && CodexNewSession.starts(text) -> followFreshThread(agent, sentAtMs)
            AgentProcessSession.movesOn(kind) && AgentProcessSession.startsNew(text, kind) -> {
                val old = before ?: return
                follow(scope, tries = 10) { remote.sessionAfterNew(agent, old) }
            }
            kind == AgentKind.CLAUDE && ClaudeNewSession.starts(text) -> {
                val old = before ?: return
                val log = session?.path ?: return
                // Claude Code writes the new log at once; a slow link gets a few looks.
                follow(scope, tries = 8) { remote.sessionAfterClear(agent, old, log, sentAtMs) }
            }
        }
    }

    /**
     * Codex began a new thread in the same process: `/new`, `/clear` or
     * `/fork`, or "Yes, clear context and implement" under its plan. It writes
     * the new log with the thread's first message, so the page follows the
     * terminal until then.
     */
    fun followFreshThread(agent: HerdrAgent, sentAtMs: Long) {
        val before = sessionId
        host.awaitNew(agent.id, cleared = before, sinceMs = sentAtMs)
        before?.let { host.forgetOpened(kind, it) }
        moveTo(AGENT_PREFIX + agent.id)
    }

    private fun follow(scope: CoroutineScope, tries: Int, find: () -> String?) {
        following = true
        scope.launch(Dispatchers.IO) {
            var found: String? = null
            try {
                for (attempt in 0 until tries) {
                    if (attempt > 0) delay(750)
                    found = runCatching(find).getOrNull()
                    if (found != null) break
                }
            } finally {
                following = false
            }
            // Not found: the page goes on with the conversation it has.
            found?.let(::moveTo) ?: wake.trySend(Unit)
        }
    }

    private fun moveTo(target: String) {
        movedTo = target
        wake.trySend(Unit)
    }

    /** What changed since the last look; null once a newer connection took the stream. Blocking. */
    fun look(generation: Int): List<SseEvent>? = synchronized(lock) {
        if (generation != this.generation) return null
        movedTo?.let { target ->
            if (sentMoved) return emptyList()
            sentMoved = true
            return listOf(SseEvent("moved", Json.stringify(mapOf("id" to target))))
        }
        if (following) return emptyList()
        val events = ArrayList<SseEvent>()
        if (sessionId == null) runCatching { findSession() }.getOrNull()?.let { found ->
            events += SseEvent("session", Json.stringify(mapOf("id" to found)))
        }
        val wanted = sessionId
        // Codex begins a new file when a thread is opened again, so its files
        // are listed again now and then.
        if (wanted != null && (session == null || (kind == AgentKind.CODEX && looks % 15 == 14))) {
            session = remote.session(home, wanted) ?: session
        }
        looks++
        val current = session
        var fromStart = false
        var earlierRead: Boolean? = null
        var earlierFailed: String? = null
        if (current == null) {
            if (!sentMissing) {
                sentMissing = true
                events += SseEvent("missing", "{}")
            }
        } else {
            sentMissing = false
            var readToEnd = false
            when (val outcome = reader.readMore(current.parts) { remote.runPacked(it) }) {
                is AgentLogReader.Outcome.Read -> {
                    read(outcome.transcript)
                    readToEnd = true
                }
                AgentLogReader.Outcome.Missing -> session = null
                AgentLogReader.Outcome.Unchanged -> readToEnd = true
            }
            if (earlierWanted.getAndSet(false)) {
                val matching = earlierMatching.getAndSet(null)
                val run = AgentLogReader.Runner { remote.runPacked(it) }
                val earlier = runCatching { if (matching != null) reader.readEarlier(run, matching) else reader.readEarlier(run) }
                    .getOrElse { error ->
                        earlierFailed = error.message ?: error.javaClass.simpleName
                        null
                    }
                // Find waits for this answer, even when nothing further back holds its words.
                earlierRead = earlier != null
                if (earlier != null) {
                    val before = users(synchronized(outgoing) { transcript })
                    // What a command printed stays where it was sent.
                    synchronized(outgoing) {
                        commandOutputs = commandOutputs.map { it.copy(after = it.after + earlier.entries) }
                        // The line taken back moves down with the rest.
                        takenBack = takenBack?.let { it.copy(index = it.index + earlier.entries) }
                    }
                    read(earlier.transcript)
                    // What was sent from here still waits after the same messages.
                    synchronized(outgoing) { outbox = outbox.shifted(users(transcript) - before) }
                    fromStart = true
                }
            }
            if (readToEnd) {
                synchronized(outgoing) {
                    // A command whose output is being read waits for it, rather
                    // than leaving as a message the log never got.
                    val (next, landed) = outbox.reconciling(transcript, agentIdle && commandRead == null)
                    if (next != outbox) revision++
                    outbox = next
                    landed.forEach(nonces::remove)
                }
                // The message sent after the one taken back is in the log now, in its place; or the log moved on.
                val back = synchronized(outgoing) {
                    takenBack?.takeIf { back ->
                        val all = transcript?.entries.orEmpty()
                        back.replacedBy?.let { outbox.state(it) == null } == true || all.size != back.index + 1 || all.last().text != back.text
                    }?.also { takenBack = null }
                }
                if (back != null) render()
            }
        }
        if (outputsChanged) render()
        if (current != null || synchronized(outgoing) { !outbox.isEmpty || commandOutputs.isNotEmpty() }) transcriptEvent(fromStart)?.let(events::add)
        (if (host.config.herdr) liveEvent() else offEvent())?.let(events::add)
        takeBackText?.let { text ->
            takeBackText = null
            events += SseEvent("takeBack", Json.stringify(mapOf("text" to text)))
        }
        // After the rows it read, so the page counts its matches in them first.
        earlierRead?.let { events += SseEvent("earlier", Json.stringify(mapOf("found" to it, "error" to earlierFailed))) }
        // A failed read is the stream's problem too, as any failed look is.
        earlierFailed?.let { events += SseEvent("problem", Json.stringify(mapOf("error" to it))) }
        events
    }

    /**
     * The session of the terminal started here, once there is one: the one
     * Herdr names, or for a Codex, which takes no session id, the thread
     * begun in its folder since it started that no other agent runs; Herdr
     * is then told, as its hook would. Blocking.
     */
    private fun findSession(): String? {
        val id = terminal ?: return null
        val state = remote.liveState() as? AgentLiveState.Running ?: return null
        val agent = state.agents.firstOrNull { it.id == id } ?: return null
        // After a /new sent from a page Herdr may go on naming the conversation before it.
        val waiting = host.awaiting(id)
        val found = agent.sessionId?.lowercase()?.takeIf { it != waiting?.cleared } ?: run {
            val cwd = agent.cwd
            if (kind != AgentKind.CODEX || cwd == null) return null
            // Only a thread begun since the /new, or for a Codex started here,
            // since a little before this page opened (its start comes first).
            val since = (System.currentTimeMillis() - (waiting?.sinceMs ?: openedAt)) / 1000.0
            val claimed = state.agents.mapNotNull { it.sessionId?.lowercase() }.toSet() + listOfNotNull(waiting?.cleared)
            val thread = remote.newCodexSession(home, cwd, (since / 60).toInt() + 2, claimed, bornWithinSeconds = if (waiting != null) since else since + 10)
                ?.lowercase() ?: return null
            // A pane that has a session moves on only with "clear".
            runCatching { remote.report(agent, kind, thread, startSource = if (agent.sessionId == null) null else "clear") }
            thread
        }
        host.awaited(id)
        host.opened(kind, found, agent)
        sessionId = found
        return found
    }

    private fun read(next: SessionTranscript?) {
        synchronized(outgoing) { transcript = next }
        render()
    }

    /** The page's rows: the log, with what Codex's commands printed where they were sent. */
    private fun render() {
        outputsChanged = false
        val (shown, outputs, back) = synchronized(outgoing) { Triple(transcript, commandOutputs, takenBack) }
        val entries = shown?.entries.orEmpty().let { all ->
            if (back != null && all.size == back.index + 1 && all.last().text == back.text) all.dropLast(1) else all
        }
        items = if (shown == null && outputs.isEmpty()) {
            emptyList()
        } else {
            Views.items(Views.withCommandOutputs(entries, outputs)).map(Json::stringify)
        }
    }

    private fun transcriptEvent(fromStart: Boolean): SseEvent? {
        val (shown, outboxRows, rev) = synchronized(outgoing) {
            Triple(
                transcript,
                outbox.messages.map {
                    mapOf("id" to it.id, "nonce" to nonces[it.id], "text" to it.text, "state" to it.state.name.lowercase())
                },
                revision,
            )
        }
        val head = Json.stringify(
            mapOf(
                // Codex keeps a thread's name in its index, not in the log.
                "title" to (shown?.title ?: session?.displayTitle),
                "run" to shown?.let(Views::run),
                "queued" to deskQueued(shown, outboxRows),
                "earlier" to reader.hasEarlier,
                // When the log was last written, in seconds: Continue asks first when that was recent.
                "mtime" to session?.mtime,
                "outbox" to outboxRows,
                "rev" to rev,
            ),
        )
        val from = if (fromStart) 0 else ItemDiff.firstChange(sentItems, items)
        if (!fromStart && from == items.size && items.size == sentItems.size && head == sentHead) return null
        sentItems = items
        sentHead = head
        val data = buildString {
            append("{\"from\":").append(from)
            append(",\"total\":").append(items.size)
            append(",\"reset\":").append(fromStart)
            append(",\"head\":").append(head)
            append(",\"items\":[")
            items.subList(from, items.size).joinTo(this, ",")
            append("]}")
        }
        return SseEvent("transcript", data)
    }

    private fun liveEvent(): SseEvent? {
        val state = runCatching { remote.liveState() }.getOrElse { error ->
            // Unknown, so a message on its way is not given up on.
            agentIdle = false
            agentWorking = false
            return changed(mapOf("herdr" to "unreachable", "error" to error.message))
        }
        val agent = (state as? AgentLiveState.Running)?.let { running ->
            sessionId?.let { host.bySession(kind, running.agents)[it.lowercase()] }
                ?: terminal?.let { id -> running.agents.firstOrNull { it.id == id } }
        }
        // Herdr reports a blocked agent as unknown for 3–4 s now and then
        // (seen ~20 s after a start): for up to 5 s the question stays.
        if (agent?.status == HerdrAgentStatus.UNKNOWN && lastStatus == HerdrAgentStatus.BLOCKED) {
            val now = System.currentTimeMillis()
            val since = blockedUnknownSince ?: now.also { blockedUnknownSince = it }
            if (now - since < 5_000) return null
        } else {
            blockedUnknownSince = null
        }
        lastStatus = agent?.status
        // A turn that ended may have left work running in the background.
        val ended = agentWorking && agent?.status?.acceptsPrompt == true
        agentIdle = agent == null || agent.status.acceptsPrompt
        agentWorking = agent?.status == HerdrAgentStatus.WORKING
        val payload = when (state) {
            AgentLiveState.NotInstalled -> mapOf("herdr" to "missing")
            AgentLiveState.NotRunning -> mapOf("herdr" to "stopped", "resumes" to resumes())
            is AgentLiveState.Running -> agent?.let { agentLive(it, ended) } ?: mapOf("herdr" to "running", "resumes" to resumes())
        }
        return changed(payload)
    }

    /**
     * This server closed the session's tab after it sat idle past the prompt
     * cache: the box stays, as if the tab had, and a message resumes the
     * session in a new one, as in the apps.
     */
    private fun resumes(): Boolean {
        val id = sessionId ?: return false
        return session?.cwd != null && host.closedIdle(kind, id)
    }

    /** What the agent put back in its own box after a Stop, to go back to the page's; null if nothing should. */
    private fun takeBack(box: ClaudeInputBox?): String? {
        if (box == null || box.isEmpty) return null
        val sent = lastSent
        return when {
            sent != null && box.shows(sent) -> sent
            // Typed at the desk: as close as the screen shows it.
            !box.hasStandIns -> box.text
            else -> null
        }
    }

    private fun offEvent(): SseEvent? {
        agentIdle = true
        agentWorking = false
        return changed(mapOf("herdr" to "off"))
    }

    private fun changed(payload: Map<String, Any?>): SseEvent? {
        val text = Json.stringify(payload)
        if (text == sentLive) return null
        sentLive = text
        return SseEvent("live", text)
    }

    /**
     * The agent as its terminal shows it: the dialog it waits at, with the
     * keys that answer it, or the working line its log never holds, in parts
     * so the page can count its time on between looks.
     */
    private fun agentLive(agent: HerdrAgent, ended: Boolean): Map<String, Any?> {
        var status = agent.status
        var dialog: String? = null
        var working: Map<String, Any?>? = null
        var side: ClaudeScreens.SideQuestion? = null
        when {
            status == HerdrAgentStatus.BLOCKED -> dialog = runCatching { remote.dialog(agent) }.getOrNull()
            status.acceptsPrompt && (kind == AgentKind.CODEX || kind == AgentKind.GROK) -> {
                // Codex's pickers and questions, Grok's trust question: Herdr reads them as idle.
                val shown = runCatching { remote.screen(agent) }.getOrNull()
                shown?.let { AgentScreens.idleDialog(kind, it) }?.let {
                    dialog = it
                    status = HerdrAgentStatus.BLOCKED
                }
                // Codex's line over its box: "1 background terminal running".
                if (kind == AgentKind.CODEX) shown?.let(CodexScreens::backgroundTerminals)?.let { count ->
                    // Another count: the list `/ps` gave no longer holds.
                    if (count != codexBackgroundCommands.size) codexBackgroundCommands = emptyList()
                    codexBackground = count
                }
            }
            status.acceptsPrompt && kind == AgentKind.CLAUDE && (watchesSide() || watchesBackground(ended)) -> {
                backgroundLooked = true
                val shown = runCatching { remote.screen(agent) }.getOrNull()
                shown?.let(ClaudeScreens::background)?.let { claudeBackground = it }
                if (shown != null) side = noteSide(ClaudeScreens.sideQuestion(shown))
            }
            status == HerdrAgentStatus.WORKING -> {
                // Claude Code's screen with its colours: they tell the steps under
                // way over the working line from calls that have ended.
                val coloured = if (kind == AgentKind.CLAUDE) runCatching { remote.ansiScreen(agent) }.getOrNull() else null
                val shown = coloured?.let(ClaudeInputBox::plainText) ?: runCatching { remote.screen(agent) }.getOrNull()
                if (kind == AgentKind.CLAUDE) {
                    shown?.let(ClaudeScreens::background)?.let { claudeBackground = it }
                    if (shown != null) side = noteSide(ClaudeScreens.sideQuestion(shown))
                }
                val read = coloured?.let(ClaudeScreens::activityFromAnsi) ?: shown?.let { AgentScreens.activity(kind, it) }
                read?.let { activity ->
                    val log = synchronized(outgoing) { transcript }
                    // What the terminal draws under a call still running shows with it.
                    val endsInCall = log?.entries?.lastOrNull()?.kind is SessionTranscript.Entry.Kind.Tool
                    working = mapOf(
                        "line" to activity.line(),
                        "verb" to activity.verb,
                        "elapsed" to activity.elapsed,
                        "details" to activity.details,
                        "codex" to activity.codex,
                        "trailing" to activity.trailing,
                        "notes" to activity.notes,
                        "progress" to (if (endsInCall) activity.progress else emptyList()),
                        // The steps the terminal draws as under way, but those whose
                        // call has come back and shows in the conversation.
                        "steps" to ClaudeScreens.unlogged(activity.steps, log).map { mapOf("title" to it.title, "under" to it.under) },
                    )
                }
                // Only the panel is up: the turn before it ended, and Claude Code waits there as at its prompt.
                if (side != null && working == null) status = HerdrAgentStatus.IDLE
            }
        }
        // After a Stop from the page, what the agent put back in its own box goes to the page's.
        if (takeBackAfterStop && status.acceptsPrompt) {
            takeBackAfterStop = false
            takeBackText = takeBack(runCatching { remote.inputBox(agent) }.getOrNull())
        }
        // A terminal with no log, nor a session to look for, shows its screen, as in the apps.
        val screen = if (terminal != null && sessionId == null && host.awaiting(terminal) == null) {
            runCatching { remote.screen(agent) }.getOrNull()
        } else {
            null
        }
        return mapOf(
            "herdr" to "running",
            "agent" to agent.id,
            "status" to status.rawValue,
            "screen" to screen,
            "offerHook" to (screen != null && hookHelps(agent)),
            // Claude Code's side-question panel takes its box's place, as a dialog does, with its own keys.
            "dialog" to (
                side?.let { panel ->
                    mapOf(
                        "text" to panel.text,
                        "keys" to panel.keys.map { mapOf("label" to it.label, "key" to it.key) },
                        "answer" to panel.answer,
                    )
                } ?: dialog?.let { text ->
                    mapOf(
                        "text" to text,
                        "keys" to AgentScreens.dialogKeys(kind, text).map { (label, key) -> mapOf("label" to label, "key" to key) },
                    )
                }
                ),
            "working" to working,
            "background" to background(),
        )
    }

    /**
     * Whether Herdr's hook would tie this terminal to its log, as the apps
     * offer it: for Claude Code and Codex in Herdr's TUI (herdr-core and Rex
     * have no hooks), and not for a Codex started here, which is being matched
     * to its log, in its first minute.
     */
    private fun hookHelps(agent: HerdrAgent): Boolean {
        if (kind != AgentKind.CLAUDE && kind != AgentKind.CODEX) return false
        if (agent.knownByProcess) return false
        if (kind == AgentKind.CODEX && host.startedRecently(agent.id)) return false
        val state = host.integration(kind)
        return state == HerdrIntegrationState.NOT_INSTALLED || state == HerdrIntegrationState.OUTDATED
    }

    /** Whether a resting Claude Code's screen is read for its side-question panel: while one shows, or was just asked. */
    private fun watchesSide(): Boolean = sideShown || sideAskedAt?.let { System.currentTimeMillis() - it < SIDE_WAIT_MS } == true

    /** Notes what a read of Claude Code's screen showed of its side-question panel; gives the panel. */
    private fun noteSide(side: ClaudeScreens.SideQuestion?): ClaudeScreens.SideQuestion? {
        sideShown = side != null
        if (side != null) {
            sideAskedAt = null
            // The panel shows the side question sent from here; the log never will.
            synchronized(outgoing) {
                val asked = outbox.messages.filter { ClaudeScreens.isSideQuestion(it.text) }
                asked.forEach {
                    outbox = outbox.removing(it.id)
                    nonces.remove(it.id)
                }
                if (asked.isNotEmpty()) revision++
            }
        }
        return side
    }

    /**
     * Whether a resting Claude Code's screen is read for what it runs in the
     * background, as the apps read it: at first, when a turn ends, and every
     * other look while the log or the screen says work went there.
     */
    private fun watchesBackground(ended: Boolean): Boolean {
        if (!backgroundLooked || ended) return true
        val logged = synchronized(outgoing) { transcript?.background.orEmpty().isNotEmpty() }
        return looks % 2 == 0 && (logged || (claudeBackground?.count ?: 0) > 0)
    }

    /**
     * What the agent still runs in the background, for the block under the
     * conversation; null when nothing. Claude Code's screen counts the shell
     * commands and lists the agents, and the log gives the commands' words
     * (the log alone can't tell work that ended with an earlier process).
     * Codex's screen counts its background terminals, and a `/ps` sent from
     * the page names them.
     */
    private fun background(): Map<String, Any?>? = when (kind) {
        AgentKind.CLAUDE -> claudeBackground?.takeIf { it.count > 0 }?.let { work ->
            val titles = if (work.shells == 0) {
                emptyList()
            } else {
                synchronized(outgoing) { transcript?.background.orEmpty() }
                    .filter { it.kind == SessionTranscript.BackgroundTask.Kind.SHELL && it.title.isNotEmpty() }.map { it.title }
            }
            mapOf(
                "agents" to work.agents.map { mapOf("name" to it.name, "activity" to it.activity.ifEmpty { null }, "elapsed" to it.elapsed) },
                "shells" to work.shells,
                "titles" to titles,
            )
        }
        AgentKind.CODEX -> codexBackground.takeIf { it > 0 }?.let { count ->
            mapOf("shells" to count, "commands" to codexBackgroundCommands.takeIf { it.size == count })
        }
        else -> null
    }

    companion object {
        /** Between looks while the agent works or a message is on its way, and otherwise. */
        const val FAST_LOOK = 700L
        const val SLOW_LOOK = 2_000L

        /** How long after a side question went from the page its panel is looked for while Claude Code rests. */
        const val SIDE_WAIT_MS = 30_000L

        private fun users(transcript: SessionTranscript?): Int =
            transcript?.entries?.count { it.kind == SessionTranscript.Entry.Kind.User } ?: 0

        private val pasteTag = Regex("""</?pasted_content(\s[^>]*)?>""")
        private val spaces = Regex("""\s+""")

        private fun squashed(text: String): String = pasteTag.replace(text, " ").trim().replace(spaces, " ")

        /**
         * The messages the agent holds in its queue that were not sent from
         * this page: typed at the desk, or on another device. The page's own
         * show as its messages on their way.
         */
        internal fun deskQueued(transcript: SessionTranscript?, outbox: List<Map<String, Any?>>): List<String> {
            val queue = transcript?.queued.orEmpty().toMutableList()
            for (message in outbox) {
                if (message["state"] != "queued") continue
                val typed = squashed(message["text"] as String)
                val index = queue.indexOfFirst { logged ->
                    val held = squashed(logged)
                    held == typed || (held.endsWith("…") && held.length > 1 && typed.startsWith(held.dropLast(1).trim()))
                }
                if (index >= 0) queue.removeAt(index)
            }
            return queue
        }
    }
}

/** The conversations open on pages right now, and for a while those whose page lost its connection. */
class SessionStreams {
    private val open = ConcurrentHashMap<String, SessionStream>()

    /**
     * The stream for a page's connection and the connection's generation: the
     * stream the page had before ([resume], the last event id its browser sends
     * when it connects again) when it shows the same session, or a new one.
     */
    fun open(host: Host, home: AgentHome, opened: String, resume: String? = null): Pair<SessionStream, Int> {
        tidy()
        val stream = resume?.let { open[it] }?.takeIf { it.shows(host.config.id, home.kind, opened) }
            ?: SessionStream(UUID.randomUUID().toString(), host, home, opened).also { open[it.id] = it }
        return stream to stream.attach()
    }

    operator fun get(id: String): SessionStream? = open[id]

    fun close(stream: SessionStream, generation: Int) {
        stream.detach(generation)
        tidy()
    }

    /** A page gone longer than this does not come back to its stream; it opens a new one. */
    private fun tidy() {
        val now = System.currentTimeMillis()
        open.values.removeIf { stream -> stream.closedAt?.let { now - it > KEEP_MILLIS } == true }
    }

    /** The sessions of [kind] on host [hostId] that a page shows now. */
    fun shown(hostId: String, kind: AgentKind): Set<String> =
        open.values.filter { it.closedAt == null && it.host.config.id == hostId && it.home.kind == kind }
            .mapNotNull { it.sessionId?.lowercase() }.toSet()

    /** Looks again at once on every page that shows the session. */
    fun wake(hostId: String, kind: AgentKind, sessionId: String) {
        open.values.filter { it.shows(hostId, kind, sessionId) }.forEach { it.wake.trySend(Unit) }
    }

    private companion object {
        const val KEEP_MILLIS = 5 * 60_000L
    }
}

/** A message the agent took back after a Stop: its log line, where it sits, and the message sent in its place. */
private data class TakenBack(val index: Int, val text: String, val replacedBy: Int? = null)

/** Two texts alike but for tags and spaces, as a log may keep what was typed. */
private fun sameText(logged: String, typed: String): Boolean {
    fun squeezed(text: String) = text.replace(Regex("<[^>\n]*>"), "").filterNot { it.isWhitespace() }
    return squeezed(logged) == squeezed(typed)
}
