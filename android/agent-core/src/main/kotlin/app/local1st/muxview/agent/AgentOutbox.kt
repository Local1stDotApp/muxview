package app.local1st.muxview.agent

/**
 * Messages typed in the app that the agent's log does not show yet, as
 * Muxview's core holds them for a conversation ([AgentConversation]).
 *
 * The conversation is read from the agent's log, and the agent writes a
 * message there only once it takes it: at once when it is at its prompt,
 * after its current step when it is busy. A message sent here shows at once
 * instead, marked as on its way, and the core lets it go when the log has it.
 */
data class AgentOutbox(val messages: List<Message> = emptyList()) {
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

    data class Message(val id: Int, val text: String, val state: State)

    val isEmpty: Boolean get() = messages.isEmpty()
}
