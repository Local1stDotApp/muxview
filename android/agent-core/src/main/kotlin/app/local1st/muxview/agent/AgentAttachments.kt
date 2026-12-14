package app.local1st.muxview.agent

import app.local1st.muxview.ffi.attachmentConstants
import app.local1st.muxview.ffi.attachmentInserting
import app.local1st.muxview.ffi.attachmentPlan
import app.local1st.muxview.ffi.attachmentReference
import app.local1st.muxview.ffi.attachmentRemoteName
import app.local1st.muxview.ffi.attachmentToken

/**
 * Images and files the person adds to a message. The agent runs on the server
 * and cannot see the phone's clipboard, so each file is uploaded to the
 * server's `/tmp` (`xfiles-<token>-<name>`, 0600, as the iOS terminal's paste
 * does) and the message names it. Claude Code takes an `@/path` mention as the
 * file itself, an image included, without asking to read outside the project;
 * Codex is given the path. The naming is Muxview's Rust core
 * (`AgentAttachments`).
 */
object AgentAttachments {
    private val constants by lazy { attachmentConstants() }

    val DIRECTORY: String get() = constants.directory

    /** `/tmp` is shared; what was on the phone must not be world-readable. */
    val FILE_MODE: Int get() = constants.fileMode.toInt()

    /** Each file is read into memory before it uploads. */
    val MAX_BYTES: Int get() = constants.maxBytes

    /** A name with no blanks or separators, so the mention ends where the path does. */
    fun remoteName(preferred: String): String = attachmentRemoteName(preferred)

    fun token(): String = attachmentToken()

    /** Where each file goes: unique without listing the folder. */
    fun plan(directory: String, names: List<String>, token: String = token()): List<String> =
        attachmentPlan(directory, names, token)

    /** What goes into the message for a file at [path]. */
    fun reference(path: String, kind: AgentKind): String = attachmentReference(path, kind.toFfi())

    /** [reference] placed between `start` and `end` of [text], set apart from the words around it. */
    fun inserting(reference: String, text: String, start: Int = text.length, end: Int = start): Pair<String, Int> =
        attachmentInserting(reference, text, start, end).let { it.text to it.cursor }
}
