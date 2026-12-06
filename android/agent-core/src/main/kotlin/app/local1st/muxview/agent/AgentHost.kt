package app.local1st.muxview.agent

/**
 * One server the agents run on, as a client reaches it. [AgentRemote] runs
 * every command and writes every file through this; how the client gets
 * there (an SSH session, a shell on the same machine) is the client's own.
 * Every call blocks; run it off the main thread.
 */
interface AgentHost {
    /** A stable key for what a client keeps about this server between calls. */
    val id: String

    /** The server's name as the person knows it, for titles. */
    val name: String

    /**
     * Whether Herdr keeps sessions running here; the live side of Herdr's TUI
     * and herdr-core exists only then.
     */
    val usesHerdr: Boolean

    /**
     * Whether the agents in Rex's terminals are reached here, where Rex is
     * installed. Yes unless a client says otherwise.
     */
    val usesRex: Boolean
        get() = true

    /**
     * Runs one POSIX `sh` command and returns what it printed on stdout. A
     * connection that died while the client was away is replaced once.
     */
    fun exec(command: String, timeoutMillis: Long): ByteArray

    /**
     * Runs [block] with the server's files. A connection that died while the
     * client was away is replaced once, and [block] runs again on the new one.
     */
    fun <T> withFiles(block: (AgentHostFiles) -> T): T
}

/** The few file operations an attachment upload needs. */
interface AgentHostFiles {
    /** Whether anything exists at [path]. */
    fun exists(path: String): Boolean

    /** The login's home folder; "/" when it has none. */
    fun homeDirectory(): String

    /** Creates [path] with [mode] permissions and writes [bytes]; fails if it already exists. */
    fun createNew(path: String, bytes: ByteArray, mode: Int)

    fun remove(path: String)
}
