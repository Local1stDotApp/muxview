package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscriptScanner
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
 * scrolls up. Calls block (run them on IO); they take turns. Mirrors
 * `AgentLogReader` on iOS.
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
    private val firstBytes = maxOf(1L, firstBytes)
    private val pageBytes = maxOf(1L, pageBytes)
    private var parts: List<String> = emptyList()

    /** Where the read part of the log begins: a file of [parts] and an offset in it. */
    private var startPart = 0
    private var startOffset = 0L

    /** How far the newest file has been read; null before the first read. */
    private var end: Long? = null
    private var size = 0L

    /** The read lines, oldest first. */
    private val chunks = ArrayList<ByteArray>()
    private var scanner = SessionTranscriptScanner()
    private var version = 0L

    /** How far Grok Build's updates file has been read, for the ends of its turns ([GrokTurnEnds]): its chat log keeps none. */
    private var grokReading: GrokTurnEnds.Reading? = null

    /** Whether the log goes back further than what was read. */
    val hasEarlier: Boolean
        get() = synchronized(lock) { end != null && (startPart > 0 || startOffset > 0) }

    /** The bytes of the read part, as the server sent them after filtering. */
    val loadedBytes: Int
        get() = synchronized(lock) { chunks.sumOf { it.size } }

    /**
     * Reads what the agent appended since the last call, through the
     * session's files (oldest first, see [AgentSession.parts]). The first
     * call reads the newest file's end.
     */
    fun readMore(newParts: List<String>, run: Runner): Outcome = synchronized(lock) {
        val newest = newParts.lastOrNull() ?: return Outcome.Missing
        if (newParts != parts) {
            val end = end
            if (end != null && parts.isNotEmpty() && newParts.size > parts.size && newParts.subList(0, parts.size) == parts) {
                // Codex began a new file for the thread: the old one is finished.
                val finished = read(parts.last(), AgentLogRange.Start.Offset(end), null, run)
                if (finished is AgentLogRange.Reply.Read && finished.stretch.start == end) append(finished.stretch.lines)
                parts = newParts
                this.end = 0
                size = 0
            } else {
                reset(newParts)
            }
        }
        val end = end ?: return readFirst(newest, run)
        val reply = read(newest, AgentLogRange.Start.Offset(end), null, run)
        if (reply !is AgentLogRange.Reply.Read) {
            reset(newParts)
            return Outcome.Missing
        }
        val stretch = reply.stretch
        if (stretch.size < end || stretch.start != end) {
            // Rewritten or cut short: read again from its end.
            reset(newParts)
            return readFirst(newest, run)
        }
        size = stretch.size
        // Grok writes a turn's end to its updates file after the turn's last line.
        val ended = readGrokEnds(newest, run)
        if (stretch.end <= end && !ended) return Outcome.Unchanged
        if (stretch.end > end) {
            this.end = stretch.end
            append(stretch.lines)
        }
        Outcome.Read(transcript(), ++version)
    }

    /** Reads the stretch before what was read. Null when the log begins there. */
    fun readEarlier(run: Runner): Earlier? = synchronized(lock) {
        if (end == null || (startPart == 0 && startOffset == 0L)) return null
        readPage(run)
        rescanned()
    }

    /**
     * For Find: reads back to the newest line before what was read that holds
     * [query], in one stretch, with a few lines before it. Null when no earlier
     * line holds it; nothing is read then. In a session kept in several files,
     * the file before is read a stretch at a time until the search reaches it.
     */
    fun readEarlier(run: Runner, matching: String): Earlier? = synchronized(lock) {
        if (end == null || (startPart == 0 && startOffset == 0L)) return null
        if (startOffset > 0) {
            val at = AgentLogRange.parseFind(run.run(AgentLogRange.findScript(parts[startPart], startOffset, matching)))
            if (at != null) {
                prependStretch(maxOf(0L, at - FIND_CONTEXT), run)
                return rescanned()
            }
            if (startPart == 0) return null
            // Not in this file: the rest of it, then on into the one before.
            prependStretch(0, run)
            return rescanned()
        }
        readPage(run)
        rescanned()
    }

    /** One stretch before what was read: [pageBytes], or longer when no line begins in it. */
    private fun readPage(run: Runner) {
        var page = pageBytes
        while (true) {
            if (startOffset > 0) {
                // The read part starts a line, so the stretch before it ends in a break.
                val from = maxOf(0L, startOffset - page)
                val reply = read(parts[startPart], AgentLogRange.Start.Offset(from), startOffset, run)
                val stretch = (reply as? AgentLogRange.Reply.Read)?.stretch ?: throw BadReply()
                if (stretch.start == stretch.end && from > 0) {
                    // No line began in it.
                    page *= 2
                    continue
                }
                if (stretch.end != startOffset) throw BadReply()
                startOffset = stretch.start
                prepend(stretch.lines)
            } else {
                // The file before, read from its end.
                val part = startPart - 1
                val reply = read(parts[part], AgentLogRange.Start.Tail(page), null, run)
                val stretch = (reply as? AgentLogRange.Reply.Read)?.stretch ?: throw BadReply()
                if (stretch.start == stretch.end && stretch.start > 0 && page < stretch.size) {
                    page *= 2
                    continue
                }
                startPart = part
                startOffset = stretch.start
                prepend(stretch.lines)
            }
            break
        }
    }

    /** The part of the log before [startOffset] in the same file, from [offset]. */
    private fun prependStretch(offset: Long, run: Runner) {
        val reply = read(parts[startPart], AgentLogRange.Start.Offset(offset), startOffset, run)
        val stretch = (reply as? AgentLogRange.Reply.Read)?.stretch ?: throw BadReply()
        if (stretch.end != startOffset) throw BadReply()
        startOffset = stretch.start
        prepend(stretch.lines)
    }

    /** Reads the kept lines again from the start, with what came before. */
    private fun rescanned(): Earlier {
        val before = transcript()
        rescan()
        val after = transcript()
        fun users(transcript: SessionTranscript?) = transcript?.entries?.count { it.kind == SessionTranscript.Entry.Kind.User } ?: 0
        return Earlier(
            after,
            entries = maxOf(0, (after?.entries?.size ?: 0) - (before?.entries?.size ?: 0)),
            userMessages = maxOf(0, users(after) - users(before)),
            version = ++version,
        )
    }

    private fun rescan() {
        scanner = SessionTranscriptScanner()
        for (chunk in chunks) scanner.feed(chunk)
    }

    private fun reset(newParts: List<String>) {
        parts = newParts
        startPart = maxOf(0, newParts.size - 1)
        startOffset = 0
        end = null
        size = 0
        chunks.clear()
        scanner = SessionTranscriptScanner()
        grokReading = null
    }

    /**
     * Reads what Grok Build added to the session's updates file since the last time; true when
     * another turn's end came. Only for Grok's chat log; a failed reading is tried again next time
     * and keeps the log's.
     */
    private fun readGrokEnds(logPath: String, run: Runner): Boolean {
        if (!logPath.endsWith("/" + AgentKind.GROK.sessionFileGlob)) return false
        val before = grokReading ?: GrokTurnEnds.Reading()
        val output = try {
            run.run(GrokTurnEnds.command(logPath, before.offset))
        } catch (e: InterruptedException) {
            throw e
        } catch (e: java.io.InterruptedIOException) {
            throw e
        } catch (e: kotlin.coroutines.cancellation.CancellationException) {
            throw e
        } catch (_: Exception) {
            return false
        }
        val after = GrokTurnEnds.read(output, before) ?: return false
        grokReading = after
        return after.ends != before.ends
    }

    private fun readFirst(newest: String, run: Runner): Outcome {
        var bytes = firstBytes
        while (true) {
            val reply = read(newest, AgentLogRange.Start.Tail(bytes), null, run)
            val stretch = (reply as? AgentLogRange.Reply.Read)?.stretch ?: return Outcome.Missing
            // A last line longer than the stretch: look further back.
            if (stretch.start == stretch.end && stretch.start > 0 && bytes < stretch.size) {
                bytes *= 4
                continue
            }
            startPart = parts.size - 1
            startOffset = stretch.start
            end = stretch.end
            size = stretch.size
            append(stretch.lines)
            readGrokEnds(newest, run)
            // An end that shows nothing (bookkeeping, a command's output still
            // being written): the stretches before it, until something shows
            // or the log begins. A failed look is tried again whole.
            try {
                var pages = 0
                while (transcript() == null && (startPart > 0 || startOffset > 0) && pages < LOOK_BACK_PAGES) {
                    readPage(run)
                    rescan()
                    pages++
                }
            } catch (e: Exception) {
                reset(parts)
                throw e
            }
            return Outcome.Read(transcript(), ++version)
        }
    }

    private fun read(path: String, start: AgentLogRange.Start, end: Long?, run: Runner): AgentLogRange.Reply =
        AgentLogRange.parse(run.run(AgentLogRange.script(path, start, end))) ?: throw BadReply()

    private fun prepend(lines: ByteArray) {
        if (lines.isNotEmpty()) chunks.add(0, lines)
    }

    private fun append(lines: ByteArray) {
        if (lines.isEmpty()) return
        chunks.add(lines)
        scanner.feed(lines)
    }

    /** The read part, from inside the log: what shows of it, a run of tool calls with nothing said too. */
    private fun transcript(): SessionTranscript? = scanner.snapshot(grokReading?.ends, fromInside = true)

    companion object {
        /** The first look: enough for the last few turns of a busy session. */
        const val FIRST_BYTES = 1L shl 20

        /**
         * Each earlier stretch; one that holds no line break (an image pasted
         * as one long line) is asked for again, twice as long.
         */
        const val PAGE_BYTES = 4L shl 20

        /**
         * How many earlier stretches the first look reads at most while what it
         * read shows nothing: a log's end can be all bookkeeping, and "nothing
         * recorded yet" is wrong for a session that has a conversation.
         */
        const val LOOK_BACK_PAGES = 8

        /** Bytes read before a line Find reads back to: a few lines of what led to it. */
        const val FIND_CONTEXT = 32L * 1024
    }
}
