package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind

/**
 * The turns the person starts from the phone on one session screen, and which of them ended
 * the way a turn should: the agent back at its prompt with its answer under the message. A
 * turn stopped from here or at the desk, one that ended in an error, and a message the log
 * never shows do not count. A finished turn counts towards the rating prompt like a finished
 * copy does.
 *
 * An immutable value, like the Swift struct it ports
 * (`apple/Sources/MuxviewCore/Agents/AgentTurnWatch.swift`); keep the two in step.
 */
data class AgentTurnWatch(
    /** The message sent from here whose turn is under way, as typed. */
    val awaiting: String? = null,
    /** Its place in the outbox, which says when the log has it. */
    private val outboxId: Int? = null,
    /**
     * The turn is known to have begun: the log has the message, or the agent was seen at work
     * (or at a question) since it went. Until then the log's last answer may belong to the turn
     * before, which can have been sent with the same words ("go on").
     */
    private val begun: Boolean = false,
    /** Looks in a row that found the agent resting with no answer to count. */
    private val restingLooks: Int = 0,
    /** Turns sent from here that ended with the agent's answer. */
    val finished: Int = 0,
) {
    enum class Ending {
        /** The agent answered the message, and nothing stopped it after. */
        ANSWERED,

        /** Stopped (Esc at the desk, a refused permission) or ended in an error. */
        STOPPED,

        /** No answer yet, or the message is not the log's latest. */
        OPEN,
    }

    /**
     * A message reached the agent from here: typed, or the first message of a New Session or a
     * Continue. [outboxId] is its place in the outbox; [inLog] says the log already had it when
     * the send returned.
     */
    fun sent(text: String, outboxId: Int?, inLog: Boolean = false): AgentTurnWatch =
        copy(awaiting = text, outboxId = outboxId, begun = inLog, restingLooks = 0)

    /** Stop was tapped: the turn under way does not count. */
    fun cancelled(): AgentTurnWatch = copy(awaiting = null, outboxId = null, begun = false, restingLooks = 0)

    /**
     * One look at the agent and its log, after the outbox was reconciled with it ([landed]: the
     * outbox messages it found in the log). [finished] goes up by one when the turn sent from
     * here has just ended with the agent's answer.
     */
    fun looked(status: HerdrAgentStatus?, transcript: SessionTranscript?, landed: Set<Int> = emptySet()): AgentTurnWatch {
        val text = awaiting ?: return this
        val begun = begun || (outboxId != null && outboxId in landed)
        // The agent is gone: the session ended or never came up.
        if (status == null) return cancelled()
        when (status) {
            // At work, or at a question: the turn goes on.
            HerdrAgentStatus.WORKING, HerdrAgentStatus.BLOCKED -> return copy(begun = true, restingLooks = 0)
            HerdrAgentStatus.UNKNOWN -> return copy(begun = begun)
            HerdrAgentStatus.IDLE, HerdrAgentStatus.DONE -> Unit
        }
        if (begun) {
            when (ending(transcript, text)) {
                Ending.ANSWERED -> return cancelled().copy(finished = finished + 1)
                Ending.STOPPED -> return cancelled()
                Ending.OPEN -> Unit
            }
        }
        val looks = restingLooks + 1
        return if (looks >= RESTING_LIMIT) cancelled() else copy(begun = begun, restingLooks = looks)
    }

    companion object {
        /**
         * A resting agent that shows no answer after this many looks (two seconds apart on the
         * session screen) ended its turn another way, or took the message somewhere the log does
         * not show (a command).
         */
        const val RESTING_LIMIT = 5

        /** How the turn of [sent], the person's latest message in the log, ended. */
        fun ending(transcript: SessionTranscript?, sent: String): Ending {
            val entries = transcript?.entries ?: return Ending.OPEN
            val user = entries.indexOfLast { it.kind == Kind.User }
            if (user < 0) return Ending.OPEN
            val logged = AgentOutbox.normalized(entries[user].text)
            if (!AgentOutbox.matches(logged, AgentOutbox.normalized(sent))) return Ending.OPEN
            for (entry in entries.subList(user + 1, entries.size).asReversed()) {
                when (entry.kind) {
                    Kind.Assistant -> return if (isError(entry)) Ending.STOPPED else Ending.ANSWERED
                    Kind.Note -> if (isStop(entry)) return Ending.STOPPED
                    // Ended in a call: still at work, or stopped in the middle of it.
                    is Kind.Tool, is Kind.ToolResult -> return Ending.OPEN
                    Kind.User -> return Ending.OPEN
                    // Grok Build's "Turn cancelled by user in 3.2s.".
                    is Kind.Turn -> if (GrokTurnEnds.isStop(entry.text)) return Ending.STOPPED
                    Kind.Thinking, is Kind.Compacted -> Unit
                }
            }
            return Ending.OPEN
        }

        /**
         * Claude Code writes its errors as answers of its own ("API Error: …", model
         * `<synthetic>`), and its "No response requested." the same way.
         */
        private fun isError(entry: SessionTranscript.Entry): Boolean =
            entry.reply?.model?.startsWith("<") == true || entry.text.startsWith("API Error")

        /**
         * Claude Code's "Interrupted · What should Claude do instead?", Codex's red "■" lines
         * (an interrupted turn, an error at its end) and Grok Build's failed turns, set off with a
         * bar.
         */
        private fun isStop(entry: SessionTranscript.Entry): Boolean =
            entry.mark == "■" || entry.mark == "┃" || entry.text.startsWith("Interrupted")
    }
}
