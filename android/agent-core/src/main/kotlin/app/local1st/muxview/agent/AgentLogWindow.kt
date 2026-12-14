package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.HostFailure
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.toEntry
import app.local1st.muxview.agent.transcript.toTranscript
import app.local1st.muxview.ffi.FfiLogEarlier
import app.local1st.muxview.ffi.FfiLogOutcome
import app.local1st.muxview.ffi.FfiLogReader
import app.local1st.muxview.ffi.FfiLogRunner
import app.local1st.muxview.ffi.FfiTranscriptChange
import app.local1st.muxview.ffi.logReaderConstants
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.zip.GZIPInputStream

/**
 * Reads a stretch of a session log on the server and sends back only whole
 * lines, without what the transcript never shows.
 *
 * A Claude Code log runs to hundreds of megabytes: pasted screenshots and
 * files Claude read sit in it as base64, and every request is logged in
 * full. Over SFTP a phone had to fetch all of it before the first message
 * showed. Here the server cuts the stretch at line breaks, drops the
 * request dumps, empties the base64 strings and (through
 * [AgentRemote.runPacked]) packs the rest with gzip.
 *
 * Offsets are the log's own bytes, so a stretch read later joins the ones
 * before it exactly. Mirrors `AgentLogRange` in
 * `apple/Sources/MuxviewCore/Agents/AgentLogWindow.swift`; the script is the same
 * byte for byte.
 */
object AgentLogRange {
    /** Where a stretch starts: an offset, or this many bytes before its end. */
    sealed interface Start {
        data class Offset(val offset: Long) : Start
        data class Tail(val bytes: Long) : Start
    }

    /**
     * Lines Claude Code writes for itself that the transcript skips (the
     * scanner reads none of these types): the request dumps are a quarter
     * of a long log. They begin with their type.
     */
    internal val droppedLineTypes = listOf(
        "api-request", "file-history-", "last-prompt", "session-owner", "frame-link", "atis-latch", "cost-state", "mode\"",
    )

    /**
     * Keys whose long base64 values are emptied: pasted and read images, the
     * signatures of thinking blocks and Codex's encrypted reasoning. The
     * transcript names images and never shows the rest.
     */
    internal val base64Keys = listOf("data", "signature", "base64", "encrypted_content")

    /**
     * The script for [AgentRemote.runPacked]: a header line
     * `xf-range <start> <end> <size>`, then the filtered lines between those
     * offsets. [end] null reads to the end of the file. A start inside a line
     * moves to the next line; an end inside a line (the agent is writing it)
     * moves back to the line's start. `xf-missing` when the file is not there.
     */
    fun script(path: String, start: Start, end: Long?): List<String> {
        val startValue = when (start) {
            is Start.Offset -> maxOf(0L, start.offset).toString()
            is Start.Tail -> "-" + maxOf(0L, start.bytes).toString()
        }
        val dropped = droppedLineTypes.joinToString("|")
        val keys = base64Keys.joinToString("|")
        val filter = $$"""LC_ALL=C grep -v -E '^\{"type":"($$dropped)' | LC_ALL=C sed -E -e 's/"($$keys)":"[A-Za-z0-9+\/=_-]{64,}"/"\1":""/g' -e 's/"image_url":"data:[^"]*"/"image_url":""/g'"""
        return listOf(
            "f=${AgentShell.quote(path)}; s=$startValue; e=${end?.let { maxOf(0L, it).toString() } ?: "end"}",
            $$"""size=$(wc -c < "$f" 2>/dev/null | tr -d ' ')""",
            $$"""if [ -z "$size" ]; then echo xf-missing; else""" +
                $$""" { [ "$e" = end ] || [ "$e" -gt "$size" ]; } && e=$size;""" +
                $$""" case $s in -*) s=$((e + s)); [ "$s" -lt 0 ] && s=0;; esac;""" +
                $$""" [ "$s" -gt "$e" ] && s=$e;""" +
                $$""" s0=$s; [ "$s" -gt 0 ] && s0=$((s - 1)); n=$((e - s0));""" +
                // `part <offset> <count>` prints those bytes of the log: dd seeks
                // to the first and reads it, head reads the rest. macOS's
                // `tail -c +N` copies a byte at a time, a second for every 4 MB
                // stretch read through it.
                $$""" part() { { dd bs=1 skip=$1 count=1 2>/dev/null; [ "$2" -gt 1 ] && head -c $(($2 - 1)); } < "$f"; };""" +
                // The byte before the start is read too: a line break there means
                // the start is a line's start, and only that byte is skipped.
                $$""" skip=0; [ "$s" -gt 0 ] && [ "$n" -gt 0 ] && skip=$(part $s0 $n | head -n 1 | wc -c | tr -d ' ');""" +
                $$""" drop=0; [ "$n" -gt 0 ] && [ "$(part $((e - 1)) 1 | od -An -tx1 | tr -d ' \n')" != 0a ] && drop=$(part $s0 $n | tail -n 1 | wc -c | tr -d ' ');""" +
                $$""" keep=$((n - skip - drop)); [ "$keep" -lt 0 ] && keep=0;""" +
                $$""" echo "xf-range $((s0 + skip)) $((s0 + skip + keep)) $size";""" +
                $$""" [ "$keep" -gt 0 ] && part $((s0 + skip)) $keep | $$filter;""" +
                " fi",
        )
    }

    /**
     * Where the newest line before [before] that holds [query] begins, for
     * Find: `xf-at <offset>`, or `xf-none`. Request dumps do not count; they
     * repeat the whole conversation. The text is looked for as the log spells
     * it, without regard to the case of ASCII letters when it has some
     * ([AgentSessionSearch]). awk counts the bytes: BusyBox grep has no `-b`.
     */
    fun findScript(path: String, before: Long, query: String): List<String> {
        val trimmed = query.trim()
        val literal = AgentSessionSearch.jsonEscaped(trimmed)
        val fold = if (AgentSessionSearch.ignoresCase(trimmed)) "1" else "0"
        // A thought's signature and Codex's encrypted reasoning are base64,
        // which holds short words by chance; the match must be in the words.
        val program = $$"""BEGIN { pos = 0; q = ENVIRON["XFQ"]; if (fold) q = tolower(q) } { line = fold ? tolower($0) : $0 } """ +
            $$"""index(line, "\"signature\":\"") || index(line, "\"encrypted_content\":\"") { gsub(/"(signature|encrypted_content)":"[^"]*"/, "", line) } """ +
            $$"""index(line, q) && $${AgentSessionSearch.shownLines} { at = pos } { pos += length($0) + 1 } """ +
            $$"""END { if (at != "") print "xf-at " at; else print "xf-none" }"""
        return listOf(
            "f=${AgentShell.quote(path)}; XFQ=${AgentShell.quote(literal)}; export XFQ",
            $$"""LC_ALL=C head -c $${maxOf(0L, before)} "$f" 2>/dev/null | LC_ALL=C awk -v fold=$$fold $${AgentShell.quote(program)}""",
        )
    }

    /** The offset [findScript] printed; null for none. Throws on another reply. */
    internal fun parseFind(output: ByteArray): Long? {
        val text = String(output, Charsets.UTF_8).trim()
        if (text == "xf-none") return null
        if (!text.startsWith("xf-at ")) throw AgentLogReader.BadReply()
        return text.removePrefix("xf-at ").toLongOrNull() ?: throw AgentLogReader.BadReply()
    }

    class Stretch(
        val start: Long,
        val end: Long,
        /** The file's size when it was read. */
        val size: Long,
        /** Whole lines, each ending in a line break. */
        val lines: ByteArray,
    ) {
        override fun equals(other: Any?): Boolean =
            other is Stretch && start == other.start && end == other.end && size == other.size && lines.contentEquals(other.lines)

        override fun hashCode(): Int = ((start * 31 + end) * 31 + size).hashCode() * 31 + lines.contentHashCode()

        override fun toString(): String = "Stretch($start, $end, $size, ${lines.size} bytes)"
    }

    sealed interface Reply {
        data object Missing : Reply
        data class Read(val stretch: Stretch) : Reply
    }

    fun parse(output: ByteArray): Reply? {
        val newline = output.indexOf(0x0A.toByte())
        if (newline < 0) {
            return if (String(output, Charsets.UTF_8).trim() == "xf-missing") Reply.Missing else null
        }
        val header = String(output, 0, newline, Charsets.UTF_8)
        if (header == "xf-missing") return Reply.Missing
        val fields = header.split(" ")
        if (fields.size != 4 || fields[0] != "xf-range") return null
        val start = fields[1].toLongOrNull() ?: return null
        val end = fields[2].toLongOrNull() ?: return null
        val size = fields[3].toLongOrNull() ?: return null
        if (start > end) return null
        // Every line the server kept ended in a break; one cut short in transit is not kept.
        val body = output.copyOfRange(newline + 1, output.size)
        val last = body.lastIndexOf(0x0A.toByte())
        val lines = if (last >= 0) body.copyOfRange(0, last + 1) else ByteArray(0)
        return Reply.Read(Stretch(start, end, size, lines))
    }
}

/**
 * Output packed for the trip: a weak network carries a session log's text
 * four to six times faster gzipped. A server without `gzip` sends it as is.
 */
object AgentPacked {
    fun command(lines: List<String>): String {
        val script = lines.joinToString("; ")
        return AgentShell.posix(
            listOf("if command -v gzip >/dev/null 2>&1; then echo xf-gz; { $script; } | gzip -1; else echo xf-plain; { $script; }; fi"),
        )
    }

    fun unpack(output: ByteArray): ByteArray {
        val newline = output.indexOf(0x0A.toByte())
        if (newline < 0) throw IOException("The server's reply had no header")
        val header = String(output, 0, newline, Charsets.UTF_8).trim('\r', ' ')
        val rest = output.copyOfRange(newline + 1, output.size)
        return when (header) {
            "xf-gz" -> if (rest.isEmpty()) ByteArray(0) else GZIPInputStream(rest.inputStream()).use { input ->
                val out = ByteArrayOutputStream(rest.size * 4)
                input.copyTo(out)
                out.toByteArray()
            }
            "xf-plain" -> rest
            else -> throw IOException("The server's reply had no header")
        }
    }
}

/**
 * A session's conversation, read from its end: the newest stretch first,
 * what the agent appends as it comes, and earlier stretches when the person
 * scrolls up. Calls block (run them on IO); they take turns. The reading is
 * Muxview's Rust core (`AgentLogReader`); a reading crosses as a change to
 * the entries this already holds, so a long session's text crosses once.
 */
class AgentLogReader(
    firstBytes: Long = FIRST_BYTES,
    pageBytes: Long = PAGE_BYTES,
) {
    /** Runs a script on the server and returns what it printed, unpacked. */
    fun interface Runner {
        fun run(lines: List<String>): ByteArray
    }

    sealed interface Outcome {
        /** The log is not there (yet). */
        data object Missing : Outcome
        data object Unchanged : Outcome

        /**
         * Something new was read; null while the log holds no conversation.
         * [version] counts the reader's readings, so an older one that
         * arrives late does not replace a newer one.
         */
        data class Read(val transcript: SessionTranscript?, val version: Long = 0) : Outcome
    }

    class BadReply : IOException("The server's reply could not be read")

    /** A reading that reaches further back than the one before it. */
    data class Earlier(
        val transcript: SessionTranscript?,
        /** Entries, and messages of the person's, in front of the ones read before. */
        val entries: Int,
        val userMessages: Int,
        /** See [Outcome.Read.version]. */
        val version: Long = 0,
    )

    private val lock = Any()
    private val native = FfiLogReader(maxOf(1L, firstBytes), maxOf(1L, pageBytes))

    /** The entries of the last reading, and its version: what the core sends changes to. */
    private var held: List<SessionTranscript.Entry> = emptyList()
    private var heldVersion: Long? = null

    /** Whether the log goes back further than what was read. */
    val hasEarlier: Boolean get() = native.hasEarlier()

    /** The bytes of the read part, as the server sent them after filtering. */
    val loadedBytes: Int get() = native.loadedBytes()

    /**
     * Reads what the agent appended since the last call, through the
     * session's files (oldest first, see [AgentSession.parts]). The first
     * call reads the newest file's end.
     */
    fun readMore(newParts: List<String>, run: Runner): Outcome = synchronized(lock) {
        val host = Host(run)
        when (val outcome = host.failure.calling { native.readMore(newParts, host, heldVersion) }) {
            FfiLogOutcome.Missing -> Outcome.Missing
            FfiLogOutcome.Unchanged -> Outcome.Unchanged
            is FfiLogOutcome.Read -> Outcome.Read(apply(outcome.change, outcome.version), outcome.version)
        }
    }

    /** Reads the stretch before what was read. Null when the log begins there. */
    fun readEarlier(run: Runner): Earlier? = synchronized(lock) {
        val host = Host(run)
        host.failure.calling { native.readEarlier(host, heldVersion) }?.let(::earlier)
    }

    /**
     * For Find: reads back to the newest line before what was read that holds
     * [matching], in one stretch, with a few lines before it. Null when no earlier
     * line holds it; nothing is read then. In a session kept in several files,
     * the file before is read a stretch at a time until the search reaches it.
     */
    fun readEarlier(run: Runner, matching: String): Earlier? = synchronized(lock) {
        val host = Host(run)
        host.failure.calling { native.readEarlierMatching(host, matching, heldVersion) }?.let(::earlier)
    }

    private fun earlier(earlier: FfiLogEarlier): Earlier =
        Earlier(apply(earlier.change, earlier.version), earlier.entries, earlier.userMessages, earlier.version)

    /** The conversation a change makes of what is held, held from now on. */
    private fun apply(change: FfiTranscriptChange?, version: Long): SessionTranscript? {
        if (change == null) {
            held = emptyList()
            heldVersion = null
            return null
        }
        val tail = change.transcript.entries.map { it.toEntry() }
        val entries = if (change.keep == 0) tail else held.subList(0, change.keep) + tail
        held = entries
        heldVersion = version
        return change.transcript.toTranscript(entries)
    }

    /** The app's runner as the core calls it. */
    private class Host(private val run: Runner) : FfiLogRunner {
        val failure = HostFailure()

        override fun run(lines: List<String>): ByteArray = failure.hosting { run.run(lines) }
    }

    companion object {
        private val constants by lazy { logReaderConstants() }

        /** The first look: enough for the last few turns of a busy session. */
        val FIRST_BYTES: Long get() = constants.firstBytes

        /**
         * Each earlier stretch; one that holds no line break (an image pasted
         * as one long line) is asked for again, twice as long.
         */
        val PAGE_BYTES: Long get() = constants.pageBytes

        /**
         * How many earlier stretches the first look reads at most while what it
         * read shows nothing: a log's end can be all bookkeeping, and "nothing
         * recorded yet" is wrong for a session that has a conversation.
         */
        val LOOK_BACK_PAGES: Int get() = constants.lookBackPages

        /** Bytes read before a line Find reads back to: a few lines of what led to it. */
        val FIND_CONTEXT: Long get() = constants.findContext
    }
}
