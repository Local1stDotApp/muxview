package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.ClaudeTranscriptRules
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscriptScanner
import app.local1st.muxview.agent.transcript.TranscriptSearch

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
     * An awk condition true for the log lines the transcript may show: not the
     * lines [AgentLogRange] drops, nor notes for the model, a subagent's turns,
     * queue bookkeeping, attachments other than a message sent mid-turn, or
     * text from an origin that is not the person's ([ClaudeTranscriptRules]);
     * for Codex, not its session records. Thinking and Codex's reasoning show,
     * so they count. What is left is read by the app before it counts
     * ([verify]): a tool's output shows only its start, for one.
     */
    val shownLines: String
        get() {
            val dropped = AgentLogRange.droppedLineTypes.joinToString("|")
            val hidden = listOf("queue-operation", "session_meta", "turn_context").joinToString("|")
            val shownOrigins = (listOf("human") + ClaudeTranscriptRules.noteOrigins.keys.sorted()).joinToString("|")
            // Attachments the screen prints (a file read in, a task checked on), and queued messages.
            val attachments = (listOf("queued_command") + SessionTranscriptScanner.SHOWN_ATTACHMENT_TYPES).joinToString("|")
            // A message from another session is a meta line the screen still shows.
            return $$"""!(/^\{"type":"($$dropped)/ || (/"isMeta":true/ && !/"origin":\{"kind":"peer"/) || /"isSidechain":true|"type":"($$hidden)"/""" +
                $$""" || (/"type":"attachment"/ && !/"type":"($$attachments)"/) || (/"origin":\{"kind":"/ && !/"origin":\{"kind":"($$shownOrigins)"/))"""
        }

    /** An awk condition true for a tool call or a tool's output. */
    const val TOOL_LINE =
        """/"tool_use_id":"|"type":"(tool_use|function_call|function_call_output|custom_tool_call|custom_tool_call_output|local_shell_call)"/"""

    /** Matching lines sent back per log, of each kind, newest last. */
    const val LINES_PER_HIT = 3

    /** A longer line is not sent: a long paste or a report, past what a message shows anyway. */
    const val LINE_LIMIT = 256 * 1024

    /** The awk program that picks the lines sent back: the newest few messages and, apart from them, the newest few tool lines. */
    val selection: String
        get() {
            val k = LINES_PER_HIT
            return $$"""$${shownLines} && length($0) <= $$LINE_LIMIT { if ($$TOOL_LINE) t[nt++ % $$k] = $0; else m[nm++ % $$k] = $0 } """ +
                $$"""END { for (i = (nm > $$k ? nm - $$k : 0); i < nm; i++) print "xf-line " m[i % $$k]; """ +
                $$"""for (i = (nt > $$k ? nt - $$k : 0); i < nt; i++) print "xf-tool " t[i % $$k] }"""
        }

    /**
     * Long enough to search for: two characters, or one that is not ASCII (a
     * word in Chinese or Japanese can be one character).
     */
    fun isSearchable(query: String): Boolean {
        val trimmed = query.trim()
        return trimmed.codePointCount(0, trimmed.length) >= 2 || trimmed.any { it.code >= 0x80 }
    }

    /** Whether the session's own title, as the list shows it, holds the text. */
    fun titleMatches(session: AgentSession, query: String): Boolean {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) return false
        return listOf(session.title, session.lastPrompt, session.firstPrompt, session.displayTitle).any { text ->
            text != null && TranscriptSearch.ranges(trimmed, text).isNotEmpty()
        }
    }

    /**
     * The logs to search, newest first, a batch per server call. The first
     * batch is small so the newest matches come back quickly.
     */
    fun batches(
        sessions: List<AgentSession>,
        sizes: List<Long> = listOf(96L shl 20, 384L shl 20, 1L shl 30),
        maxFiles: Int = 150,
    ): List<List<String>> {
        val out = ArrayList<List<String>>()
        var current = ArrayList<String>()
        var bytes = 0L
        for (session in sessions) {
            // A Codex thread kept in several files is searched in all of them.
            for (path in session.parts.reversed()) {
                current.add(path)
                // Earlier files' sizes are not listed; the newest one's stands in.
                bytes += maxOf(session.size, 1L)
                if (bytes >= sizes[minOf(out.size, sizes.size - 1)] || current.size >= maxFiles) {
                    out.add(current)
                    current = ArrayList()
                    bytes = 0
                }
            }
        }
        if (current.isNotEmpty()) out.add(current)
        return out
    }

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
    fun script(query: String, paths: List<String>): List<String> {
        val trimmed = query.trim()
        val literal = jsonEscaped(trimmed)
        val folds = ignoresCase(trimmed)
        val ignore = if (folds) " -i" else ""
        val files = paths.joinToString(" ") { AgentShell.quote(it) }
        val regex = $$"""my $q = quotemeta $ENV{XFQ}; my $re = $ENV{XFI} ? qr/$q/i : qr/$q/; """
        val find = regex +
            $$"""for my $f (@ARGV) { open(my $h, "<", $f) or next; while (my $l = <$h>) { if ($l =~ $re) { print "$f\n"; last } } close $h }"""
        val lines = regex + $$"""while (my $l = <STDIN>) { print $l if $l =~ $re }"""
        val keys = AgentLogRange.base64Keys.joinToString("|")
        val perl = $$"""XFQ="$q" XFI=$${if (folds) "1" else ""} perl -e"""
        return listOf(
            AgentShell.PATH_EXPORT,
            "g=grep; command -v ggrep >/dev/null 2>&1 && g=ggrep",
            "q=${AgentShell.quote(literal)}; v=${AgentShell.quote(selection)}",
            $$"""if $g --version 2>/dev/null | head -n 1 | grep -q GNU || ! command -v perl >/dev/null 2>&1;""" +
                $$""" then xf_find() { LC_ALL=C $g -l -F$$ignore -e "$q" -- "$@" 2>/dev/null; }; xf_lines() { LC_ALL=C $g -F$$ignore -e "$q" < "$1" 2>/dev/null; };""" +
                $$""" else xf_find() { $$perl $${AgentShell.quote(find)} -- "$@" 2>/dev/null; }; xf_lines() { $$perl $${AgentShell.quote(lines)} < "$1" 2>/dev/null; }; fi""",
            $$"""xf_find $$files | while IFS= read -r f; do""" +
                $$""" l=$(xf_lines "$f" | LC_ALL=C sed -E -e 's/"($$keys)":"[A-Za-z0-9+\/=_-]{64,}"/"\1":""/g' -e 's/"image_url":"data:[^"]*"/"image_url":""/g'""" +
                // Still a match once the base64 is gone: a thought's signature is not one.
                $$""" | LC_ALL=C $g -F$$ignore -e "$q" | LC_ALL=C awk "$v");""" +
                $$""" [ -n "$l" ] && printf 'xf-hit %s\n%s\n' "$f" "$l";""" +
                " done",
            "echo xf-done",
        )
    }

    /** The hits, and whether the server finished the batch. */
    fun parse(output: String): Pair<List<Hit>, Boolean> {
        val hits = ArrayList<Hit>()
        var complete = false
        for (line in output.split('\n')) {
            when {
                line == "xf-done" -> complete = true
                line.startsWith("xf-hit ") -> hits += Hit(line.removePrefix("xf-hit "))
                line.startsWith("xf-line ") && hits.isNotEmpty() ->
                    hits[hits.lastIndex] = hits.last().let { it.copy(lines = it.lines + line.removePrefix("xf-line ")) }
                line.startsWith("xf-tool ") && hits.isNotEmpty() ->
                    hits[hits.lastIndex] = hits.last().let { it.copy(toolLines = it.toolLines + line.removePrefix("xf-tool ")) }
            }
        }
        return hits to complete
    }

    /**
     * The words around the newest mention the conversation shows, read from
     * the hit's lines as the session screen reads them, with the rules of Find
     * ([TranscriptSearch]). Null when no line shows it: the words were in a
     * part the screen leaves out (a note the CLI wrote for the model, the cut
     * end of a tool's output or of a long message).
     */
    fun verify(hit: Hit, query: String): String? {
        val needle = query.trim()
        if (needle.isEmpty()) return null
        // What was said first, newest first; a tool's line when nothing said shows it.
        for (line in hit.lines.reversed() + hit.toolLines.reversed()) {
            val scanner = SessionTranscriptScanner()
            scanner.feed((line + "\n").toByteArray(Charsets.UTF_8))
            val transcript = scanner.finish() ?: partial(scanner) ?: continue
            val match = TranscriptSearch.matches(needle, transcript).lastOrNull() ?: continue
            val text = when (val place = match.place) {
                is TranscriptSearch.Place.Title -> transcript.title.orEmpty()
                is TranscriptSearch.Place.Entry -> TranscriptSearch.text(transcript.entries[place.index])
                else -> continue
            }
            snippet(needle, text)?.let { return it }
        }
        return null
    }

    /** A line on its own that makes no conversation but shows: the session's title, or a compaction's summary. */
    private fun partial(scanner: SessionTranscriptScanner): SessionTranscript? {
        if (scanner.title == null && scanner.entries.isEmpty()) return null
        return SessionTranscript(scanner.agent ?: SessionTranscript.Agent.CLAUDE_CODE, scanner.title, scanner.entries.toList())
    }

    /** The text around the last occurrence of [needle], white space folded. */
    internal fun snippet(needle: String, text: String, before: Int = 40, after: Int = 90): String? {
        val range = TranscriptSearch.ranges(needle, text).lastOrNull() ?: return null
        var start = maxOf(0, range.first - before)
        var end = minOf(text.length, range.last + 1 + after)
        // Whole characters only: a surrogate pair is not cut in two.
        if (start > 0 && Character.isLowSurrogate(text[start])) start--
        if (end < text.length && Character.isLowSurrogate(text[end])) end++
        return text.substring(start, end).split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
    }

    /** Matching ignores case only where it can: `LC_ALL=C` folds ASCII letters. */
    internal fun ignoresCase(query: String): Boolean = query.any { it.code < 0x80 && it.isLetter() }

    /**
     * The text as a log spells it inside a JSON string: agents write other
     * scripts as they are, and escape quotes, backslashes and control characters.
     */
    internal fun jsonEscaped(text: String): String {
        val out = StringBuilder()
        for (char in text) {
            when {
                char == '"' -> out.append("\\\"")
                char == '\\' -> out.append("\\\\")
                char == '\n' -> out.append("\\n")
                char == '\r' -> out.append("\\r")
                char == '\t' -> out.append("\\t")
                char.code < 0x20 -> out.append(String.format("\\u%04x", char.code))
                else -> out.append(char)
            }
        }
        return out.toString()
    }
}
