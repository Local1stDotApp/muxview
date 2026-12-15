package app.local1st.muxview.agent

import java.io.IOException

/**
 * What can go wrong reading a session's log. The reading itself is Muxview's
 * Rust core's (`AgentLogReader`), and a session screen follows its log
 * through the core's `AgentConversation`.
 */
object AgentLogReader {
    /** The server's reply could not be read. */
    class BadReply : IOException("The server's reply could not be read")
}
