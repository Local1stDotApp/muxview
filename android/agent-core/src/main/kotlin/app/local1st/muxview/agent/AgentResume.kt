package app.local1st.muxview.agent

import app.local1st.muxview.ffi.agentResumeAsked

/** What a message that goes back to an earlier session asks for. */
data class AgentResumeAsked(
    /** The session it names by its whole id, in lowercase. */
    val session: String?,
    /** Else the words after the command, to look for among the sessions. */
    val words: String,
)

/**
 * `/resume`, every CLI's own way back to an earlier session. On its own it
 * opens the CLI's picker, which the log never holds, so the app shows the
 * folder's sessions itself ([AgentConversation.resumable]) and goes back to
 * the one picked ([AgentConversation.resume]).
 */
object AgentResume {
    /** What [text] asks for, where it is [kind]'s command; null for any other message. */
    fun asked(text: String, kind: AgentKind): AgentResumeAsked? =
        agentResumeAsked(text, kind.toFfi())?.let { AgentResumeAsked(it.session, it.words) }
}
