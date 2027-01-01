package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.HostFailure
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.toEntry
import app.local1st.muxview.agent.transcript.toTranscript
import app.local1st.muxview.ffi.AgentRuns
import app.local1st.muxview.ffi.FfiAgentConversation
import app.local1st.muxview.ffi.FfiAgentHostMemory
import app.local1st.muxview.ffi.FfiConversationBackground
import app.local1st.muxview.ffi.FfiConversationDialog
import app.local1st.muxview.ffi.FfiConversationLive
import app.local1st.muxview.ffi.FfiConversationTarget
import app.local1st.muxview.ffi.FfiOutboxMessage
import app.local1st.muxview.ffi.FfiResumed
import app.local1st.muxview.ffi.FfiTranscriptChange
import java.util.concurrent.ConcurrentHashMap

/**
 * What the core remembers about one server between screens: the sessions
 * opened from the app, the agents it started, and Herdr's word on its hook.
 * One per server ([of]), shared by every conversation on it.
 */
class AgentHostMemory private constructor(host: AgentHost) {
    private val failure = HostFailure()
    internal val native = FfiAgentHostMemory(HostBridge(host, failure))

    /** An agent the app started a moment ago. */
    fun noteStarted(agentId: String) = native.noteStarted(agentId)

    /** The app opened [sessionId] in [agent]'s pane: until Herdr names that session there, the pane is it. */
    fun opened(kind: AgentKind, sessionId: String, agent: HerdrAgent) = native.opened(kind.toFfi(), sessionId, agent.toFfi())

    /**
     * Runs `herdr integration install` for [kind]: only once the person has
     * read what it changes and said yes. Blocks.
     */
    fun installIntegration(kind: AgentKind) = failure.calling { native.installIntegration(kind.toFfi()) }

    companion object {
        private val servers = ConcurrentHashMap<String, AgentHostMemory>()

        /** The memory of [host]'s server, the same for every screen on it. */
        fun of(host: AgentHost): AgentHostMemory = servers.getOrPut(host.id) { AgentHostMemory(host) }
    }
}

/**
 * One conversation followed live, as a session screen shows it: its log read
 * from the end as the agent writes it, what Herdr shows of the agent, and the
 * messages typed here that the log does not show yet. The following itself is
 * Muxview's Rust core (`AgentConversation`). The screen holds the loop: it
 * calls [look] every couple of seconds while it shows, stops while it does
 * not, and [close]s the conversation when it goes. Every call blocks; run it
 * on `Dispatchers.IO`.
 */
class AgentConversation(remote: AgentRemote, home: AgentHome, target: Target) : AutoCloseable {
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
        data object Unreachable : Live

        data object NotInstalled : Live

        data object NotRunning : Live

        /** Herdr runs, but no agent there runs this conversation. */
        data object Running : Live

        data class Agent(
            val agent: HerdrAgent,
            /** Herdr's word, or blocked at a question Herdr reads as idle, or idle where only the side panel is up. */
            val status: HerdrAgentStatus,
            /** The screen of a terminal with no log, nor a session to look for. */
            val screen: String?,
            /** Whether Herdr's hook would tie this terminal to its log. */
            val offerHook: Boolean,
            val dialog: Dialog?,
            /** The line over the box while the agent works. */
            val working: ClaudeScreens.Activity?,
            val background: Background?,
        ) : Live
    }

    /** What the session runs, by its log and its screen, as the screen shows it. */
    data class Runs(
        /** Its permission mode by `--permission-mode`'s names, or the preset of Codex's `/permissions`. */
        val mode: String? = null,
        /** Its model, as the agent names it: "Opus 5.5", "GPT-6-Luna". */
        val model: String? = null,
        /** The model as Claude Code's `/model` lists it (`opus`). */
        val alias: String? = null,
        /** `low` … `max`; null when it isn't known, or the agent keeps to its default. */
        val effort: String? = null,
        /** Codex is in Plan mode. */
        val plan: Boolean = false,
        /** Claude Code's Ultracode is on: a workflow on every task, whatever the effort. */
        val ultracode: Boolean = false,
    )

    sealed interface Dialog {
        /** Claude Code's side-question panel, in its box's place. */
        data class Side(val panel: ClaudeScreens.SideQuestion) : Dialog

        /** A dialog, the keys that answer it, and Claude Code's sorted for a native card. */
        data class Asked(val text: String, val keys: List<Pair<String, String>>, val layout: AgentDialogLayout?) : Dialog
    }

    /** What the agent still runs in the background, as its screen shows it. */
    sealed interface Background {
        /**
         * Claude Code's agents and workflows, as it lists them under its
         * footer, those that ended a moment ago with them, and its shell
         * commands: how many, and the words its log has for them.
         */
        data class Claude(
            val agents: List<Agent>,
            /** Agents its list keeps out of sight ("↓ 7 more"). */
            val moreAgents: Int,
            val workflows: List<Workflow>,
            val shells: Int,
            val titles: List<String>,
        ) : Background {
            data class Agent(
                /** The agent's type, as Claude Code names it (`general-purpose`). */
                val name: String,
                /** What it is doing, in its own words; may be empty. */
                val activity: String,
                /** How long it has run and at what cost (`33m 25s · ↓ 31.2k tokens`, `stopped · 4s`); may be empty. */
                val stats: String,
            )

            /** Many agents run by one script, which Claude Code lists as one row with how far it has got. */
            data class Workflow(
                val name: String,
                val state: State,
                /** How far its bar goes, 0 to 100. */
                val percent: Int,
                /** What its row says after the bar (`8/9 · 49m06s · ↓ 2.2m tokens`); may be empty. */
                val stats: String,
            ) {
                enum class State {
                    RUNNING,
                    COMPLETED,

                    /** It failed or was stopped, or an agent of it failed and it goes on: Claude Code marks all three alike. */
                    FAILED,
                }
            }
        }

        /** Codex's background terminals: how many, and their commands once a `/ps` sent from here named them. */
        data class Codex(val shells: Int, val commands: List<String>?) : Background
    }

    /** Earlier text read on a look: whether found, why not, and how many entries it put in front. */
    data class Earlier(val found: Boolean, val error: String?, val entries: Int)

    data class CommandOutput(val after: Int, val command: String, val text: String)

    /** The line the agent took back after a Stop, and where it sits in the log. */
    data class TakenBack(val index: Int, val text: String)

    /** What `/resume` offers in a conversation. */
    data class Resumable(
        /** Newest first. */
        val sessions: List<AgentSession>,
        /** The agents that run some of them, by session id in lowercase. */
        val running: Map<String, HerdrAgent>,
        /** The folder holds more that match. */
        val more: Boolean,
    )

    /** Where the session picked from `/resume` was taken up. */
    sealed interface Resumed {
        /** In the conversation's own terminal: the next look moves there. */
        data object Here : Resumed

        /** Not there: the app opens that session's own page. [agent] runs it in another terminal; null when none does. */
        data class Apart(val agent: HerdrAgent?) : Resumed
    }

    /** One look, and the conversation as it stands after it. */
    data class Look(
        /** The session of a terminal started here, found on this look. */
        val found: String?,
        /** Where the conversation went: the screen moves there. */
        val movedTo: Target?,
        /** A `/new` is being followed; nothing else was looked at. */
        val following: Boolean,
        val hasSession: Boolean,
        /** What Herdr shows of the agent; null while it holds as last given. */
        val live: Live?,
        val runs: Runs,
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
        /** Messages queued at the desk, without those sent from here. */
        val queued: List<String>,
        /** The log goes back further than what was read. */
        val hasEarlier: Boolean,
        val commandOutputs: List<CommandOutput>,
        val takenBack: TakenBack?,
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
    private var transcript: SessionTranscript? = null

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
            live = found.live?.let(::live),
            runs = runs(found.runs),
            takeBack = found.takeBack,
            earlier = found.earlier?.let { Earlier(it.found, it.error, it.entries) },
            turnsFinished = found.turnsFinished,
            logChanged = found.logChanged,
            transcript = transcript,
            session = found.session?.toSession(),
            outbox = outbox(found.outbox),
            queued = found.queued,
            hasEarlier = found.hasEarlier,
            commandOutputs = found.commandOutputs.map { CommandOutput(it.after, it.command, it.text) },
            takenBack = found.takenBack?.let { TakenBack(it.index, it.text) },
        )
    }

    /** The conversation's session as the app has it already (from its list): the first look reads its log at once. */
    fun know(session: AgentSession) = native.know(session.toFfi())

    /** A message typed here, on its way. Its outbox id. */
    fun add(text: String): Int = native.add(text)

    /**
     * A message that waits for the agent to reach its prompt: a session's
     * first message, or one that resumes a session whose tab was closed.
     */
    fun addWaiting(text: String): Int = native.addWaiting(text)

    /** Message [id], which waited, goes to the agent now. */
    fun sending(id: Int) = native.sending(id)

    /** Message [id] waits again: the agent asked something first. */
    fun hold(id: Int) = native.hold(id)

    /** The messages on their way now, the line taken back and what commands printed: what a send changes, between looks. */
    data class Outgoing(
        val outbox: AgentOutbox,
        val takenBack: TakenBack?,
        val commandOutputs: List<CommandOutput>,
    )

    fun outgoing(): Outgoing = native.outbox().let { now ->
        Outgoing(
            outbox(now.messages),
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

    /** A model was picked in Claude Code's `/model` from here: the effort its picker said the model runs at. */
    fun picked(effort: String?) = native.picked(effort)

    /** Claude Code's Ultracode was turned on or off from here. */
    fun pickedUltracode(on: Boolean) = native.pickedUltracode(on)

    /** What the session runs, read off [agent]'s screen, where the desk may have switched it since the last look. */
    fun readScreen(agent: HerdrAgent): Runs = runs(failure.calling { native.readScreen(agent.toFfi()) })

    /** What a Claude Code that has to start again for Bypass permissions starts with on this conversation. */
    fun bypassOptions(): AgentStartOptions = native.bypassOptions().toOptions()

    /** The next look reads the stretch before what was read, or (with [matching]) back to the one that holds those words. */
    fun wantEarlier(matching: String? = null) = native.wantEarlier(matching)

    /**
     * A message that begins a new conversation in the same process: blocks
     * while the new one is looked for, and gives it once found (looks show it
     * then); null when none was, or none is to be followed.
     */
    fun followIfNew(agent: HerdrAgent, text: String, sentAtMs: Long): String? =
        failure.calling { native.followIfNew(agent.toFfi(), text, sentAtMs) }

    /** The sessions `/resume` offers here: the folder's others, newest first, those that hold [words], at most [limit]. */
    fun resumable(words: String, limit: Int): Resumable = failure.calling { native.resumable(words, limit) }.let { found ->
        Resumable(found.sessions.map { it.toSession() }, found.running.mapValues { it.value.toAgent() }, found.more)
    }

    /** Goes back to session [id]: in [agent]'s own terminal where it can, else the app opens that session by itself. */
    fun resume(agent: HerdrAgent?, id: String): Resumed = when (val went = failure.calling { native.resume(agent?.toFfi(), id) }) {
        FfiResumed.Here -> Resumed.Here
        is FfiResumed.Apart -> Resumed.Apart(went.agent?.toAgent())
    }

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

    private fun runs(runs: AgentRuns) = Runs(runs.mode, runs.model, runs.alias, runs.effort, runs.plan, runs.ultracode)

    private fun outbox(messages: List<FfiOutboxMessage>) = AgentOutbox(
        messages.map { AgentOutbox.Message(it.id, it.text, AgentOutbox.State.valueOf(it.state.name)) },
    )

    private fun target(target: FfiConversationTarget): Target = when (target) {
        is FfiConversationTarget.Session -> Target.Session(target.id)
        is FfiConversationTarget.Terminal -> Target.Terminal(target.agentId)
    }

    private fun live(live: FfiConversationLive): Live = when (live) {
        FfiConversationLive.Off -> Live.Off
        FfiConversationLive.Unreachable -> Live.Unreachable
        FfiConversationLive.NotInstalled -> Live.NotInstalled
        FfiConversationLive.NotRunning -> Live.NotRunning
        FfiConversationLive.Running -> Live.Running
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
                working = found.working?.toActivity(),
                background = when (val background = found.background) {
                    null -> null
                    is FfiConversationBackground.Claude -> Background.Claude(
                        agents = background.agents.map { Background.Claude.Agent(it.name, it.activity, it.stats) },
                        moreAgents = background.moreAgents,
                        workflows = background.workflows.map {
                            Background.Claude.Workflow(
                                it.name,
                                Background.Claude.Workflow.State.valueOf(it.state.name),
                                it.percent,
                                it.stats,
                            )
                        },
                        shells = background.shells,
                        titles = background.titles,
                    )
                    is FfiConversationBackground.Codex -> Background.Codex(background.shells, background.commands)
                },
            )
        }
    }
}
