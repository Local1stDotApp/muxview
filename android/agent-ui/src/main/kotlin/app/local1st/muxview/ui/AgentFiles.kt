package app.local1st.muxview.ui

/**
 * The agent's files, as Setup's forms read and change them. The app decides
 * how: XFiles goes through the location's own file system, with its Recycle
 * Bin; an app with only SSH can use SFTP. Paths are absolute on the host.
 * Mirrors `AgentFiles` in MuxviewUI on iOS.
 */
interface AgentFiles {
    /** Whether anything exists at [path]. */
    suspend fun exists(path: String): Boolean

    /** When the file at [path] last changed, in milliseconds since 1970; null when it is not there. */
    suspend fun modifiedAt(path: String): Long?

    /** The file's bytes; null when it does not exist. Fails when it is larger than [limit]. */
    suspend fun read(path: String, limit: Int = 4 * 1024 * 1024): ByteArray?

    /**
     * Writes [bytes] to `folder/name`. When [makeFolder], [folder] is made
     * first, level by level from the agent's folder down.
     */
    suspend fun write(bytes: ByteArray, folder: String, name: String, makeFolder: Boolean = false)

    /** Renames the file or folder at [path]; returns the new path. */
    suspend fun rename(path: String, name: String): String

    /** Whether a delete goes to a Recycle Bin, so it can be undone. */
    suspend fun deletesToBin(): Boolean = false

    /**
     * The Recycle Bin a delete of [path] would make first, which the person is
     * asked about before anything is made. Null when nothing new would be made.
     */
    suspend fun newBin(path: String): AgentNewBin? = null

    /** The person said yes to [bin]. */
    suspend fun agreeToBin(bin: AgentNewBin) {}

    /** Moves [path] to the Recycle Bin, or deletes it when there is none or [permanently]. */
    suspend fun trash(path: String, permanently: Boolean = false)
}

/** A Recycle Bin a delete would make, worded by the app that keeps it. */
class AgentNewBin(val id: String, val title: String, val message: String)
