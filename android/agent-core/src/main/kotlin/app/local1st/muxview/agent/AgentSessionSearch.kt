package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.TranscriptSearch
import app.local1st.muxview.ffi.AgentSessionSearchHit as FfiSessionSearchHit
import app.local1st.muxview.ffi.sessionSearchBatches
import app.local1st.muxview.ffi.sessionSearchIsSearchable
import app.local1st.muxview.ffi.sessionSearchParse
import app.local1st.muxview.ffi.sessionSearchScript
import app.local1st.muxview.ffi.sessionSearchTitleMatches
import app.local1st.muxview.ffi.sessionSearchVerify

/**
 * Finds the sessions that mention some text where the conversation shows it.
 * The server reads the logs where they are and sends back, for each log that
 * matches, its newest few matching lines among those the transcript may show;
 * the app reads them as the session screen does ([verify]), so a session is
 * listed only when opening it finds the words, and the words shown with the
 * row are the ones on screen. A tool's output, a request dump or a note the
 * CLI wrote for the model holds text the conversation never shows. A title is
 * in the log too (Claude Code's `aiTitle`); Codex keeps its titles in its
 * thread index, which the list has already read.
 *
 * Logs are searched newest first in batches ([batches]), so recent sessions
 * show while older ones are still being read. Mirrors `AgentSessionSearch` in
 * `apple/Sources/MuxviewCore/Agents/AgentSessionSearch.swift`; the script is the
 * same byte for byte.
 */
object AgentSessionSearch {
    data class Hit(
        /** The log file that matched. */
        val path: String,
        /**
         * Its newest matching lines the transcript may show, oldest first:
         * messages and titles, and apart from them tool calls and output, so a
         * run of tools does not crowd out what was said.
         */
        val lines: List<String> = emptyList(),
        val toolLines: List<String> = emptyList(),
        /** The words around the newest mention, as the person would read them; set by [verify]. */
        val snippet: String? = null,
    )

    /**
     * Long enough to search for: two characters, or one that is not ASCII (a
     * word in Chinese or Japanese can be one character).
     */
    fun isSearchable(query: String): Boolean = sessionSearchIsSearchable(query)

    /** Whether the session's own title, as the list shows it, holds the text. */
    fun titleMatches(session: AgentSession, query: String): Boolean = sessionSearchTitleMatches(session.toFfi(), query)

    /**
     * The logs to search, newest first, a batch per server call. The first
     * batch is small so the newest matches come back quickly.
     */
    fun batches(
        sessions: List<AgentSession>,
        sizes: List<Long> = listOf(96L shl 20, 384L shl 20, 1L shl 30),
        maxFiles: Int = 150,
    ): List<List<String>> = sessionSearchBatches(sessions.map { it.toFfi() }, sizes, maxFiles)

    /**
     * Searches [paths] for [query]. Prints, for each log that matches, in the
     * order given, `xf-hit <path>` and then its newest matching lines the
     * transcript may show, as `xf-line <line>` for messages and titles and
     * `xf-tool <line>` for tool calls and output (base64 emptied, as
     * [AgentLogRange] does), then `xf-done`. A log whose matches are all in
     * lines the transcript never shows is left out.
     *
     * GNU grep (`ggrep` on a Mac with Homebrew's) reads the logs where the
     * server has it. BSD grep, the one macOS has, read 1.8 GB of logs in 45 s
     * without regard to case; Perl took 1.9 s, so it stands in there. Plain
     * grep is last.
     */
    fun script(query: String, paths: List<String>): List<String> = sessionSearchScript(query, paths)

    /** The hits, and whether the server finished the batch. */
    fun parse(output: String): Pair<List<Hit>, Boolean> = sessionSearchParse(output).let { out ->
        out.hits.map { Hit(it.path, it.lines, it.toolLines, it.snippet) } to out.complete
    }

    /**
     * The words around the newest mention the conversation shows, read from
     * the hit's lines as the session screen reads them, with the rules of Find
     * ([TranscriptSearch]). Null when no line shows it: the words were in a
     * part the screen leaves out (a note the CLI wrote for the model, the cut
     * end of a tool's output or of a long message).
     */
    fun verify(hit: Hit, query: String): String? =
        sessionSearchVerify(FfiSessionSearchHit(hit.path, hit.lines, hit.toolLines, hit.snippet), query)

}
