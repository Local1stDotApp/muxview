package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentLiveState
import app.local1st.muxview.agent.AgentLogReader
import app.local1st.muxview.agent.AgentRemote
import app.local1st.muxview.agent.AgentScreens
import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrAgentStatus
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.json.Json
import app.local1st.muxview.ssh.HostKeys
import app.local1st.muxview.ssh.KnownHostsFile
import app.local1st.muxview.ssh.SshHost
import app.local1st.muxview.ssh.SshLogin
import kotlinx.coroutines.channels.Channel
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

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
     * so the terminal is the session's identity, as in XFiles' apps.
     */
    fun bySession(kind: AgentKind, agents: List<HerdrAgent>): Map<String, HerdrAgent> {
        val listedIds = agents.map { it.id }.toSet()
        opened.values.removeIf { it !in listedIds }
        val mine = agents.filter { it.kind == kind }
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

    fun agent(kind: AgentKind, sessionId: String): HerdrAgent? = liveAgents(kind)[sessionId.lowercase()]

    override fun close() = ssh.close()

    private companion object {
        const val FIRST_PAGE = 40
    }
}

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

/** One server-sent event, as written on the wire. */
data class SseEvent(val name: String, val data: String) {
    val text: String get() = "event: $name\ndata: $data\n\n"
}

/**
 * One open conversation on the page: its log read from the end as the agent
 * writes it, and what Herdr shows of the agent running it. Each look sends
 * only what changed.
 */
class SessionStream(
    val id: String,
    val host: Host,
    val home: AgentHome,
    val sessionId: String,
) {
    private val kind = home.kind
    private val remote = host.remote
    private val reader = AgentLogReader()
    private val lock = Any()
    private var session: AgentSession? = null
    private var looks = 0
    private var sentItems: List<String> = emptyList()
    private var sentHead: String? = null
    private var sentLive: String? = null

    /** Wakes the stream before its next look is due: something was sent, or earlier text asked for. */
    val wake = Channel<Unit>(Channel.CONFLATED)
    val earlierWanted = AtomicBoolean(false)

    /** What changed since the last look. Blocking. */
    fun look(): List<SseEvent> = synchronized(lock) {
        val events = ArrayList<SseEvent>()
        // Codex begins a new file when a thread is opened again, so its files
        // are listed again now and then.
        if (session == null || (kind == AgentKind.CODEX && looks % 15 == 14)) {
            session = remote.session(home, sessionId) ?: session
        }
        looks++
        val current = session
        if (current == null) {
            if (sentHead != MISSING) {
                sentHead = MISSING
                events += SseEvent("missing", "{}")
            }
        } else {
            when (val outcome = reader.readMore(current.parts) { remote.runPacked(it) }) {
                is AgentLogReader.Outcome.Read -> transcriptEvent(outcome.transcript, fromStart = false)?.let(events::add)
                AgentLogReader.Outcome.Missing -> session = null
                AgentLogReader.Outcome.Unchanged -> Unit
            }
            if (earlierWanted.getAndSet(false)) {
                val earlier = reader.readEarlier { remote.runPacked(it) }
                if (earlier != null) transcriptEvent(earlier.transcript, fromStart = true)?.let(events::add)
            }
        }
        (if (host.config.herdr) liveEvent() else changed(mapOf("herdr" to "off")))?.let(events::add)
        events
    }

    private fun transcriptEvent(transcript: SessionTranscript?, fromStart: Boolean): SseEvent? {
        val items = transcript?.let { Views.items(it.entries).map(Json::stringify) }.orEmpty()
        val head = Json.stringify(
            mapOf(
                // Codex keeps a thread's name in its index, not in the log.
                "title" to (transcript?.title ?: session?.displayTitle),
                "run" to transcript?.let(Views::run),
                "queued" to transcript?.queued.orEmpty(),
                "earlier" to reader.hasEarlier,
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
            return changed(mapOf("herdr" to "unreachable", "error" to error.message))
        }
        val payload = when (state) {
            AgentLiveState.NotInstalled -> mapOf("herdr" to "missing")
            AgentLiveState.NotRunning -> mapOf("herdr" to "stopped")
            is AgentLiveState.Running -> {
                host.bySession(kind, state.agents)[sessionId.lowercase()]?.let(::agentLive) ?: mapOf("herdr" to "running")
            }
        }
        return changed(payload)
    }

    private fun changed(payload: Map<String, Any?>): SseEvent? {
        val text = Json.stringify(payload)
        if (text == sentLive) return null
        sentLive = text
        return SseEvent("live", text)
    }

    /**
     * The agent as its terminal shows it: the dialog it waits at, with the
     * keys that answer it, or the working line its log never holds.
     */
    private fun agentLive(agent: HerdrAgent): Map<String, Any?> {
        var status = agent.status
        var dialog: String? = null
        var working: Map<String, Any?>? = null
        when {
            status == HerdrAgentStatus.BLOCKED -> dialog = runCatching { remote.dialog(agent) }.getOrNull()
            status.acceptsPrompt && (kind == AgentKind.CODEX || kind == AgentKind.GROK) -> {
                // Codex's pickers and questions, Grok's trust question: Herdr reads them as idle.
                val shown = runCatching { remote.screen(agent) }.getOrNull()
                shown?.let { AgentScreens.idleDialog(kind, it) }?.let {
                    dialog = it
                    status = HerdrAgentStatus.BLOCKED
                }
            }
            status == HerdrAgentStatus.WORKING -> {
                val shown = runCatching { remote.screen(agent) }.getOrNull()
                shown?.let { AgentScreens.activity(kind, it) }?.let { activity ->
                    working = mapOf("line" to activity.line(), "notes" to activity.notes, "progress" to activity.progress)
                }
            }
        }
        return mapOf(
            "herdr" to "running",
            "agent" to agent.id,
            "status" to status.rawValue,
            "dialog" to dialog?.let { text ->
                mapOf(
                    "text" to text,
                    "keys" to AgentScreens.dialogKeys(kind, text).map { (label, key) -> mapOf("label" to label, "key" to key) },
                )
            },
            "working" to working,
        )
    }

    private companion object {
        const val MISSING = "missing"
    }
}

/** The conversations open on pages right now. */
class SessionStreams {
    private val open = ConcurrentHashMap<String, SessionStream>()

    fun open(host: Host, home: AgentHome, sessionId: String): SessionStream =
        SessionStream(UUID.randomUUID().toString(), host, home, sessionId).also { open[it.id] = it }

    operator fun get(id: String): SessionStream? = open[id]

    fun close(id: String) {
        open.remove(id)
    }

    /** The sessions of [kind] on host [hostId] that a page shows now. */
    fun shown(hostId: String, kind: AgentKind): Set<String> =
        open.values.filter { it.host.config.id == hostId && it.home.kind == kind }.map { it.sessionId.lowercase() }.toSet()

    /** Looks again at once on every page that shows the session. */
    fun wake(hostId: String, kind: AgentKind, sessionId: String) {
        open.values
            .filter { it.host.config.id == hostId && it.home.kind == kind && it.sessionId.equals(sessionId, ignoreCase = true) }
            .forEach { it.wake.trySend(Unit) }
    }
}
