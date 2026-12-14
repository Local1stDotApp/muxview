package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.HostFailure
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.toEntry
import app.local1st.muxview.agent.transcript.toTranscript
import app.local1st.muxview.ffi.FfiAgentConversation
import app.local1st.muxview.ffi.FfiAgentHostMemory
import app.local1st.muxview.ffi.FfiConversationBackground
import app.local1st.muxview.ffi.FfiConversationDialog
import app.local1st.muxview.ffi.FfiConversationLive
import app.local1st.muxview.ffi.FfiConversationTarget
import app.local1st.muxview.ffi.FfiOutboxMessage
import app.local1st.muxview.ffi.FfiTranscriptChange
import java.util.concurrent.ConcurrentHashMap

/**
 * What the core remembers about one server between screens: the sessions
 * opened from the app, the agents it started, the tabs it closed for sitting
 * idle. One per server ([of]), shared by every conversation on it.
 */
class AgentHostMemory private constructor(internal val native: FfiAgentHostMemory) {
    /** An agent the app started a moment ago. */
    fun noteStarted(agentId: String) = native.noteStarted(agentId)

    /** The app opened [sessionId] in [agent]'s pane: until Herdr names that session there, the pane is it. */
    fun opened(kind: AgentKind, sessionId: String, agent: HerdrAgent) = native.opened(kind.toFfi(), sessionId, agent.toFfi())

    fun forgetOpened(kind: AgentKind, sessionId: String) = native.forgetOpened(kind.toFfi(), sessionId)

    /** These sessions' tabs closed after sitting idle: a message resumes each in a new tab. */
    fun noteClosedIdle(kind: AgentKind, sessions: List<String>) = native.noteClosedIdle(kind.toFfi(), sessions)

    fun forgetClosedIdle(kind: AgentKind, session: String) = native.forgetClosedIdle(kind.toFfi(), session)

    fun closedIdle(kind: AgentKind, session: String): Boolean = native.closedIdle(kind.toFfi(), session)

    companion object {
        private val servers = ConcurrentHashMap<String, AgentHostMemory>()

        /** The memory of [host]'s server, the same for every screen on it. */
        fun of(host: AgentHost): AgentHostMemory =
            servers.getOrPut(host.id) { AgentHostMemory(FfiAgentHostMemory(HostBridge(host, HostFailure()))) }
    }
}

/**
 * One conversation followed live, as a session screen shows it: its log read
 * from the end as the agent writes it, what Herdr shows of the agent, and the
 * messages typed here that the log does not show yet. The following itself is
 * Muxview's Rust core (`AgentConversation`). The screen holds the loop: it
 * calls [look] every [Look.pauseMs] while it shows, stops while it does not,
 * and [close]s the conversation when it goes. Every call blocks; run it on
 * `Dispatchers.IO`.
 */
class AgentConversation(val remote: AgentRemote, val home: AgentHome, target: Target) : AutoCloseable {
    /** A session, or a terminal started here whose session is not known yet. */
    sealed interface Target {
        data class Session(val id: String) : Target

        data class Terminal(val agentId: String) : Target
    }

    /** What Herdr shows of the conversation's agent. */
    sealed interface Live {
        /** Herdr keeps no sessions running on this server. */
        data object Off : Live

        /** Herdr couldn't be asked. */
        data class Unreachable(val reason: String) : Live

        data object NotInstalled : Live

        /** [resumes]: a message resumes the session in a new tab. */
        data class NotRunning(val resumes: Boolean) : Live

        /** Herdr runs, but no agent there runs this conversation. */
        data class Running(val resumes: Boolean) : Live

        data class Agent(
            val agent: HerdrAgent,
            /** Herdr's word, or blocked at a question Herdr reads as idle, or idle where only the side panel is up. */
            val status: HerdrAgentStatus,
            /** The screen of a terminal with no log, nor a session to look for. */
            val screen: String?,
            /** Whether Herdr's hook would tie this terminal to its log. */
            val offerHook: Boolean,
            val dialog: Dialog?,
            val working: Working?,
            val background: Background?,
            val codexFooter: CodexScreens.Footer?,
            val liveLook: AgentLiveLook?,
        ) : Live
    }

    sealed interface Dialog {
        /** Claude Code's side-question panel, in its box's place. */
        data class Side(val panel: ClaudeScreens.SideQuestion) : Dialog

        /** A dialog, the keys that answer it, and Claude Code's sorted for a native card. */
        data class Asked(val text: String, val keys: List<Pair<String, String>>, val layout: AgentDialogLayout?) : Dialog
    }

    /** The line over the box while the agent works; [endsInCall]: the log ends in a call still running. */
    data class Working(val activity: ClaudeScreens.Activity, val endsInCall: Boolean)

    sealed interface Background {
        data class Claude(val agents: List<ClaudeScreens.Background.Agent>, val shells: Int, val titles: List<String>) : Background

        data class Codex(val shells: Int, val commands: List<String>?) : Background
    }

    /** Earlier text read on a look: whether found, why not, and how many entries it put in front. */
    data class Earlier(val found: Boolean, val error: String?, val entries: Int)

    data class CommandOutput(val after: Int, val command: String, val text: String)

    /** The line the agent took back after a Stop, and where it sits in the log. */
    data class TakenBack(val index: Int, val text: String)

    /** One look, and the conversation as it stands after it. */
    data class Look(
        /** The session of a terminal started here, found on this look. */
        val found: String?,
        /** Where the conversation went: the screen moves there. */
        val movedTo: Target?,
        /** A `/new` is being followed; nothing else was looked at. */
        val following: Boolean,
        val hasSession: Boolean,
        /** Earlier text came in: the rows before the ones shown changed too. */
        val fromStart: Boolean,
        /** What Herdr shows of the agent; null while it holds as last given. */
        val live: Live?,
        /** What the agent put back in its own box after a Stop from here. */
        val takeBack: String?,
        val earlier: Earlier?,
        /** How many turns sent from here have ended with an answer. */
        val turnsFinished: Int,
        /** The log changed on this look ([transcript] is it then). */
        val logChanged: Boolean,
        val transcript: SessionTranscript?,
        val session: AgentSession?,
        val outbox: AgentOutbox,
        /** Each message on its way's name here, by outbox id. */
        val outboxTags: Map<Int, String>,
        /** Counts the changes to the messages on their way. */
        val outboxRevision: Int,
        /** Messages queued at the desk, without those sent from here. */
        val queued: List<String>,
        /** The log goes back further than what was read. */
        val hasEarlier: Boolean,
        val commandOutputs: List<CommandOutput>,
        val takenBack: TakenBack?,
        /** How long to wait before the next look. */
        val pauseMs: Long,
    )

    private val failure = HostFailure()
    private val native = FfiAgentConversation(
        AgentHostMemory.of(remote.host).native,
        HostBridge(remote.host, failure),
        home.toFfi(),
        when (target) {
            is Target.Session -> FfiConversationTarget.Session(target.id)
            is Target.Terminal -> FfiConversationTarget.Terminal(target.agentId)
        },
    )
    private var held: List<SessionTranscript.Entry> = emptyList()
    private var heldVersion: Long? = null

    /** The log as last read; null until one was. */
    @Volatile
    var transcript: SessionTranscript? = null
        private set

    /** One look; one at a time. */
    @Synchronized
    fun look(): Look {
        val found = failure.calling { native.look(heldVersion) }
        if (found.logChanged) {
            transcript = apply(found.change, found.version)
        }
        return Look(
            found = found.found,
            movedTo = found.movedTo?.let(::target),
            following = found.following,
            hasSession = found.hasSession,
            fromStart = found.fromStart,
            live = found.live?.let(::live),
            takeBack = found.takeBack,
            earlier = found.earlier?.let { Earlier(it.found, it.error, it.entries) },
            turnsFinished = found.turnsFinished,
            logChanged = found.logChanged,
            transcript = transcript,
            session = found.session?.toSession(),
            outbox = outbox(found.outbox),
            outboxTags = found.outbox.mapNotNull { message -> message.tag?.let { message.message.id to it } }.toMap(),
            outboxRevision = found.outboxRevision,
            queued = found.queued,
            hasEarlier = found.hasEarlier,
            commandOutputs = found.commandOutputs.map { CommandOutput(it.after, it.command, it.text) },
            takenBack = found.takenBack?.let { TakenBack(it.index, it.text) },
            pauseMs = found.pauseMs,
        )
    }

    /** How long to wait before the next look. */
    val pauseMs: Long get() = native.pauseMs()

    /** The session shown; null while a terminal's log is looked for. */
    val sessionId: String? get() = native.sessionId()

    /** The conversation's session as the app has it already (from its list): the first look reads its log at once. */
    fun know(session: AgentSession) = native.know(session.toFfi())

    /** A message typed here, on its way; [tag] names it here. Its outbox id, and the revision with it. */
    fun add(text: String, tag: String? = null): Pair<Int, Int> = native.add(text, tag).let { it.id to it.revision }

    /**
     * A message that waits for the agent to reach its prompt: a session's
     * first message, or one that resumes a session whose tab was closed.
     */
    fun addWaiting(text: String, tag: String? = null): Pair<Int, Int> =
        native.addWaiting(text, tag).let { it.id to it.revision }

    /** Message [id], which waited, goes to the agent now. */
    fun sending(id: Int) = native.sending(id)

    /** Message [id] waits again: the agent asked something first. */
    fun hold(id: Int) = native.hold(id)

    /** The messages on their way now, the line taken back and what commands printed: what a send changes, between looks. */
    data class Outgoing(
        val outbox: AgentOutbox,
        val tags: Map<Int, String>,
        val revision: Int,
        val takenBack: TakenBack?,
        val commandOutputs: List<CommandOutput>,
    )

    fun outgoing(): Outgoing = native.outbox().let { now ->
        Outgoing(
            outbox(now.messages),
            now.messages.mapNotNull { message -> message.tag?.let { message.message.id to it } }.toMap(),
            now.revision,
            now.takenBack?.let { TakenBack(it.index, it.text) },
            now.commandOutputs.map { CommandOutput(it.after, it.command, it.text) },
        )
    }

    /** A message from here reached the agent. */
    fun noteSent(text: String) = native.noteSent(text)

    /** Message [id] reached the agent. */
    fun sent(id: Int) = native.sent(id)

    /** Message [id] did not reach the agent; it goes back in the box. */
    fun unsent(id: Int) = native.unsent(id)

    /** Stop went from here, the box empty. */
    fun stopped() = native.stopped()

    /** What the agent took back after a Stop went back in the box. */
    fun tookBack(text: String) = native.tookBack(text)

    /** A side question (`/btw`) went from here. */
    fun sideAsked() = native.sideAsked()

    /** The screen drives the agent's own pickers, or no longer. */
    fun setSwitching(on: Boolean) = native.setSwitching(on)

    /** The next look reads the stretch before what was read, or (with [matching]) back to the one that holds those words. */
    fun wantEarlier(matching: String? = null) = native.wantEarlier(matching)

    /**
     * A message that begins a new conversation in the same process: blocks
     * while the new one is looked for, and gives it once found (looks show it
     * then); null when none was, or none is to be followed.
     */
    fun followIfNew(agent: HerdrAgent, text: String, sentAtMs: Long): String? =
        failure.calling { native.followIfNew(agent.toFfi(), text, sentAtMs) }

    /** Codex began a new thread in the same process: looks follow the terminal until its log is written. */
    fun followFreshThread(agent: HerdrAgent, sentAtMs: Long) = native.followFreshThread(agent.toFfi(), sentAtMs)

    /** Reads what one of Codex's own slash commands printed, off its screen, once it settles. False when nothing came. */
    fun readCommandOutput(agent: HerdrAgent, command: String, before: List<String>?, outboxId: Int?, at: Int): Boolean =
        failure.calling { native.readCommandOutput(agent.toFfi(), command, before, outboxId, at) }

    override fun close() = native.close()

    /** The conversation a change makes of what is held, held from now on. */
    private fun apply(change: FfiTranscriptChange?, version: Long): SessionTranscript? {
        heldVersion = version
        if (change == null) {
            held = emptyList()
            return null
        }
        val tail = change.transcript.entries.map { it.toEntry() }
        val entries = if (change.keep == 0) tail else held.subList(0, change.keep) + tail
        held = entries
        return change.transcript.toTranscript(entries)
    }

    private fun outbox(messages: List<FfiOutboxMessage>) = AgentOutbox(
        messages = messages.map {
            AgentOutbox.Message(
                it.message.id,
                it.message.text,
                AgentOutbox.State.valueOf(it.message.state.name),
                it.message.after,
                it.message.takenBack,
                it.message.misses,
            )
        },
    )

    private fun target(target: FfiConversationTarget): Target = when (target) {
        is FfiConversationTarget.Session -> Target.Session(target.id)
        is FfiConversationTarget.Terminal -> Target.Terminal(target.agentId)
    }

    private fun live(live: FfiConversationLive): Live = when (live) {
        FfiConversationLive.Off -> Live.Off
        is FfiConversationLive.Unreachable -> Live.Unreachable(live.reason)
        FfiConversationLive.NotInstalled -> Live.NotInstalled
        is FfiConversationLive.NotRunning -> Live.NotRunning(live.resumes)
        is FfiConversationLive.Running -> Live.Running(live.resumes)
        is FfiConversationLive.Agent -> live.agent.let { found ->
            Live.Agent(
                agent = found.agent.toAgent(),
                status = HerdrAgentStatus.valueOf(found.status.name),
                screen = found.screen,
                offerHook = found.offerHook,
                dialog = when (val dialog = found.dialog) {
                    null -> null
                    is FfiConversationDialog.Side -> Dialog.Side(dialog.panel.toSideQuestion())
                    is FfiConversationDialog.Asked -> Dialog.Asked(
                        dialog.text,
                        dialog.keys.map { it.label to it.key },
                        dialog.layout?.toLayout(),
                    )
                },
                working = found.working?.let { Working(it.activity.toActivity(), it.endsInCall) },
                background = when (val background = found.background) {
                    null -> null
                    is FfiConversationBackground.Claude -> Background.Claude(
                        background.agents.map { ClaudeScreens.Background.Agent(it.name, it.activity, it.elapsed) },
                        background.shells,
                        background.titles,
                    )
                    is FfiConversationBackground.Codex -> Background.Codex(background.shells, background.commands)
                },
                codexFooter = found.codexFooter?.toFooter(),
                liveLook = found.liveLook?.toLook(),
            )
        }
    }
}
