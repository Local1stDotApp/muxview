package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript

/**
 * Messages typed in XFiles that the agent's log does not show yet.
 *
 * The conversation is read from the agent's log, and the agent writes a
 * message there only once it takes it: at once when it is at its prompt,
 * after its current step when it is busy. A message sent here shows at once
 * instead, marked as on its way, and leaves the outbox when the log has it.
 *
 * An immutable value, like the Swift struct it ports
 * (`apple/Sources/MuxviewCore/Agents/AgentOutbox.swift`); keep the two in step.
 */
data class AgentOutbox(
    val messages: List<Message> = emptyList(),
    private val nextId: Int = 1,
) {
    enum class State {
        /** Held until the agent is at its prompt (a session just started). */
        WAITING,

        /** Being handed to the agent. */
        SENDING,

        /** Handed over; the agent has not written it down yet. */
        SENT,

        /** The agent is busy and holds it for its next step. */
        QUEUED,
    }

    data class Message(
        val id: Int,
        val text: String,
        val state: State,
        /** The person's messages the log had when this one was typed; only a later one can be this one. */
        internal val after: Int,
        /**
         * The messages Claude Code had taken back by then. Each one it takes
         * back later moves this one's place up by one: a message sent after
         * Stop takes the place of the stopped one.
         */
        internal val takenBack: Int = 0,
        /** Reads in a row that found the agent idle and this message nowhere. */
        internal val misses: Int = 0,
    )

    val isEmpty: Boolean get() = messages.isEmpty()

    /** Adds a message after everything the log has so far; gives the outbox and the message's id. */
    fun add(text: String, state: State, after: SessionTranscript?): Pair<AgentOutbox, Int> {
        val users = after?.entries?.count { it.kind == SessionTranscript.Entry.Kind.User } ?: 0
        val id = nextId
        val message = Message(id, text, state, users, takenBack = after?.takenBackMessages ?: 0)
        return copy(messages = messages + message, nextId = nextId + 1) to id
    }

    fun state(id: Int): State? = messages.firstOrNull { it.id == id }?.state

    fun removing(id: Int): AgentOutbox = copy(messages = messages.filter { it.id != id })
}
