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

    fun withState(state: State, id: Int): AgentOutbox =
        copy(messages = messages.map { if (it.id == id) it.copy(state = state, misses = 0) else it })

    fun removing(id: Int): AgentOutbox = copy(messages = messages.filter { it.id != id })

    /**
     * [userMessages] messages of the person's were read in before the ones the log
     * had: what was sent from here still waits after the same messages.
     */
    fun shifted(userMessages: Int): AgentOutbox =
        if (userMessages <= 0) this else copy(messages = messages.map { it.copy(after = it.after + userMessages) })

    /**
     * Takes out what the log now shows as the person's own message and
     * marks what the agent holds in its queue. [agentIdle] says the agent was
     * at its prompt (or gone) on this read, with the log read to its end.
     */
    fun reconciled(transcript: SessionTranscript?, agentIdle: Boolean): AgentOutbox = reconciling(transcript, agentIdle).first

    /** [reconciled], with the messages found in the log on this read, by id. */
    fun reconciling(transcript: SessionTranscript?, agentIdle: Boolean): Pair<AgentOutbox, Set<Int>> {
        if (messages.isEmpty()) return this to emptySet()
        val takenBack = transcript?.takenBackMessages ?: 0
        fun earliest(message: Message) = maxOf(0, message.after - maxOf(0, takenBack - message.takenBack))
        val first = messages.minOf(::earliest)
        val users = ArrayList<Pair<Int, String>>()
        var ordinal = 0
        for (entry in transcript?.entries.orEmpty()) {
            if (entry.kind != SessionTranscript.Entry.Kind.User) continue
            if (ordinal >= first) users.add(ordinal to normalized(entry.text))
            ordinal++
        }
        val claimed = HashSet<Int>()
        val landed = HashSet<Int>()
        val queue = transcript?.queued.orEmpty().map(::normalized).toMutableList()
        val kept = ArrayList<Message>()
        for (message in messages) {
            if (message.state == State.WAITING) {
                kept.add(message)
                continue
            }
            val text = normalized(message.text)
            val found = users.firstOrNull { (at, logged) ->
                at >= earliest(message) && at !in claimed && matches(logged, text)
            }
            if (found != null) {
                // In the conversation now; the log's own line takes its place.
                claimed.add(found.first)
                landed.add(message.id)
                continue
            }
            if (message.state != State.SENDING) {
                val index = queue.indexOfFirst { matches(it, text) }
                if (index >= 0) {
                    queue.removeAt(index)
                    kept.add(message.copy(state = State.QUEUED, misses = 0))
                    continue
                }
            }
            // Read off the queue; its line in the conversation may be a read away.
            var next = if (message.state == State.QUEUED) message.copy(state = State.SENT) else message
            if (next.state == State.SENT) {
                next = next.copy(misses = if (agentIdle) next.misses + 1 else 0)
                if (next.misses >= MISS_LIMIT) continue
            }
            kept.add(next)
        }
        return copy(messages = kept) to landed
    }

    companion object {
        /**
         * A sent message the agent sat idle over this many reads in a row went
         * somewhere the log does not show (a command such as /clear), and leaves.
         */
        const val MISS_LIMIT = 3

        private val PASTE_TAG = Regex("""</?pasted_content(\s[^>]*)?>""")

        /**
         * Runs of spaces and line breaks as one space: the agent may keep what
         * was typed with different spacing. Claude Code 2.1.3xx also logs a
         * message handed to it as a paste inside `<pasted_content id="…">`
         * tags; they are not part of what was typed.
         */
        internal fun normalized(raw: String): String {
            val text = if (raw.contains("pasted_content")) PASTE_TAG.replace(raw, " ") else raw
            val out = StringBuilder(text.length)
            var space = false
            for (ch in text) {
                if (AgentText.isWhitespace(ch)) {
                    space = out.isNotEmpty()
                } else {
                    if (space) out.append(' ')
                    space = false
                    out.append(ch)
                }
            }
            return out.toString()
        }

        /** The log keeps the start of a long message, cut with an ellipsis. */
        internal fun matches(logged: String, typed: String): Boolean {
            if (logged == typed) return true
            if (!logged.endsWith("…")) return false
            val start = AgentText.trimSpaces(logged.dropLast(1))
            return start.isNotEmpty() && typed.startsWith(start)
        }
    }
}
