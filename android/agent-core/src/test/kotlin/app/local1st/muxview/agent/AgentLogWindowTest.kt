package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.zip.GZIPOutputStream

/**
 * Port of `apple/Tests/MuxviewCoreTests/AgentLogWindowTests.swift`. The server's side is
 * [AgentLogRange.script], checked by hand on BSD, GNU and BusyBox tools;
 * [FakeServer] does what it does, without the filtering.
 */
class AgentLogWindowTest {
    /** Files by path, as the server has them. */
    private class FakeServer : AgentLogReader.Runner {
        val files = HashMap<String, ByteArray>()
        val calls = ArrayList<Triple<String, String, String>>()
        var finds = 0

        /** The read (counted from 1) that fails, as a dropped connection would. */
        var failing: Int? = null

        override fun run(lines: List<String>): ByteArray {
            if ("XFQ=" in lines[0]) return find(lines)
            // The first line names the file and the stretch: f='…'; s=…; e=…
            val fields = lines[0].split("; ")
            val path = fields[0].removePrefix("f='").removeSuffix("'")
            val startText = fields[1].removePrefix("s=")
            val endText = fields[2].removePrefix("e=")
            calls += Triple(path, startText, endText)
            if (calls.size == failing) throw IOException("Connection lost")
            val bytes = files[path] ?: return "xf-missing\n".toByteArray()
            val size = bytes.size.toLong()
            var e = if (endText == "end") size else minOf(endText.toLong(), size)
            e = maxOf(0, e)
            var s = startText.toLong()
            if (s < 0) s = maxOf(0, e + s)
            if (s > e) s = e
            val s0 = if (s > 0) s - 1 else 0
            val n = e - s0
            val raw = bytes.copyOfRange(s0.toInt(), e.toInt())
            var skip = 0L
            if (s > 0 && n > 0) {
                val at = raw.indexOf(0x0A.toByte())
                skip = if (at >= 0) at + 1L else n
            }
            var drop = 0L
            if (n > 0 && raw.last() != 0x0A.toByte()) {
                val at = raw.lastIndexOf(0x0A.toByte())
                drop = if (at >= 0) n - at - 1 else n
            }
            val keep = maxOf(0, n - skip - drop)
            val out = ByteArrayOutputStream()
            out.write("xf-range ${s0 + skip} ${s0 + skip + keep} $size\n".toByteArray())
            if (keep > 0) out.write(raw, skip.toInt(), keep.toInt())
            return out.toByteArray()
        }

        /** [AgentLogRange.findScript]: the newest line before the end that holds the text, as awk counts it. */
        fun find(lines: List<String>): ByteArray {
            finds++
            val first = lines[0].split("; ")
            val path = first[0].removePrefix("f='").removeSuffix("'")
            val query = first[1].removePrefix("XFQ='").removeSuffix("'")
            val fold = "-v fold=1" in lines[1]
            val end = lines[1].split("head -c ")[1].split(" ")[0].toInt()
            val data = files[path] ?: return "xf-none\n".toByteArray()
            val text = String(data.copyOfRange(0, minOf(end, data.size)), Charsets.UTF_8)
            var position = 0
            var at: Int? = null
            for (line in text.split("\n")) {
                val haystack = if (fold) line.lowercase() else line
                if (haystack.contains(if (fold) query.lowercase() else query) && !line.startsWith("""{"type":"api-request""")) at = position
                position += line.toByteArray().size + 1
            }
            return (at?.let { "xf-at $it" } ?: "xf-none").toByteArray()
        }

        fun append(path: String, text: String) {
            files[path] = files.getValue(path) + text.toByteArray()
        }
    }

    private fun user(text: String) = """{"type":"user","message":{"role":"user","content":"$text"}}"""

    private fun assistant(text: String) =
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"$text"}]}}"""

    private fun log(turns: IntRange): String = turns.joinToString("") { user("question $it") + "\n" + assistant("answer $it") + "\n" }

    /** A run of tool calls with nothing said, as a research run writes it: a thought, a call and its output, [count] times. */
    private fun toolRun(count: Int, output: Int = 400): String = (0 until count).joinToString("") { i ->
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Step $i: read the next source","signature":"s"}]}}""" +
            "\n" + """{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t$i","name":"Bash","input":{"command":"fetch source $i"}}]}}""" +
            "\n" + """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t$i","content":"${"x".repeat(output)}"}]}}""" +
            "\n"
    }

    /** Lines Claude Code writes for itself, which show nothing. */
    private fun bookkeeping(count: Int): String =
        (0 until count).joinToString("") { """{"type":"data-flow-records","records":[$it],"pad":"${"p".repeat(80)}"}""" + "\n" }

    private fun texts(transcript: SessionTranscript?) = transcript?.entries?.map { it.text }.orEmpty()

    private fun transcript(outcome: AgentLogReader.Outcome): SessionTranscript {
        val read = outcome as? AgentLogReader.Outcome.Read ?: run { fail("nothing read: $outcome"); throw AssertionError() }
        return read.transcript ?: run { fail("no conversation"); throw AssertionError() }
    }

    @Test
    fun theFirstReadTakesOnlyTheEndAndEarlierStretchesJoinUpExactly() {
        val server = FakeServer()
        val full = log(0..199)
        server.files["/l.jsonl"] = full.toByteArray()
        val reader = AgentLogReader(firstBytes = 1000, pageBytes = 3000)
        val first = transcript(reader.readMore(listOf("/l.jsonl"), server))
        assertEquals("-1000", server.calls.first().second)
        assertTrue(first.entries.size < 20)
        assertEquals("answer 199", texts(first).last())
        assertTrue(reader.hasEarlier)

        var last = first
        var pages = 0
        while (true) {
            val earlier = reader.readEarlier(server) ?: break
            val before = last.entries.size
            last = earlier.transcript!!
            assertEquals(last.entries.size - before, earlier.entries)
            assertTrue(earlier.userMessages <= earlier.entries)
            pages++
            assertTrue(pages < 100)
        }
        assertFalse(reader.hasEarlier)
        assertEquals(SessionTranscript.parse(full), last)
        assertEquals("question 0", texts(last).first())
    }

    /**
     * A research session: compacted, then ten minutes
     * of tool calls with nothing said. Its last megabyte held no message, and
     * the screen said nothing was recorded yet.
     */
    @Test
    fun aLongRunOfToolCallsAtTheEndShowsAsItIs() {
        val server = FakeServer()
        val full = log(0..2) + user("research the harness") + "\n" + toolRun(40)
        server.files["/l.jsonl"] = full.toByteArray()
        val reader = AgentLogReader(firstBytes = 4000, pageBytes = 8000)
        val first = transcript(reader.readMore(listOf("/l.jsonl"), server))
        assertEquals("what the end shows, at once", 1, server.calls.size)
        assertFalse(first.entries.any { it.kind == Kind.User || it.kind == Kind.Assistant })
        assertEquals(SessionTranscript.Entry(Kind.ToolResult(failed = false), "x".repeat(400)), first.entries.last())
        assertTrue(SessionTranscript.Entry(Kind.Tool("Bash"), "fetch source 39") in first.entries)
        assertTrue(SessionTranscript.Entry(Kind.Thinking, "Step 39: read the next source") in first.entries)
        assertTrue(reader.hasEarlier)

        var last = first
        while (true) last = reader.readEarlier(server)?.transcript ?: break
        assertEquals(SessionTranscript.parse(full), last)
    }

    @Test
    fun anEndThatShowsNothingReadsBackUntilSomethingDoes() {
        val server = FakeServer()
        server.files["/l.jsonl"] = (log(0..49) + bookkeeping(200)).toByteArray()
        val reader = AgentLogReader(firstBytes = 1000, pageBytes = 4000)
        val first = transcript(reader.readMore(listOf("/l.jsonl"), server))
        assertEquals("answer 49", texts(first).last())
        assertTrue(server.calls.size > 2)
        assertTrue(server.calls.size <= 1 + AgentLogReader.LOOK_BACK_PAGES)
        assertTrue(reader.hasEarlier)
        // What comes next is read from the end, as before.
        server.append("/l.jsonl", log(50..50))
        val next = transcript(reader.readMore(listOf("/l.jsonl"), server))
        assertEquals(listOf("answer 49", "question 50", "answer 50"), texts(next).takeLast(3))
    }

    @Test
    fun aLogWithNothingToShowStaysEmptyAndTheLookBackStops() {
        val server = FakeServer()
        server.files["/l.jsonl"] = bookkeeping(2000).toByteArray()
        val reader = AgentLogReader(firstBytes = 1000, pageBytes = 1000)
        assertEquals(AgentLogReader.Outcome.Read(null, 1), reader.readMore(listOf("/l.jsonl"), server))
        assertEquals(1 + AgentLogReader.LOOK_BACK_PAGES, server.calls.size)

        // A short one is read to its start.
        val short = FakeServer()
        short.files["/s.jsonl"] = bookkeeping(30).toByteArray()
        val whole = AgentLogReader(firstBytes = 1000, pageBytes = 1000)
        assertEquals(AgentLogReader.Outcome.Read(null, 1), whole.readMore(listOf("/s.jsonl"), short))
        assertFalse(whole.hasEarlier)
    }

    @Test
    fun aFailedLookBackIsTriedAgainWhole() {
        val server = FakeServer()
        server.files["/l.jsonl"] = (log(0..4) + bookkeeping(100)).toByteArray()
        server.failing = 2
        val reader = AgentLogReader(firstBytes = 1000, pageBytes = 4000)
        try {
            reader.readMore(listOf("/l.jsonl"), server)
            fail("the dropped connection was not reported")
        } catch (_: IOException) {
        }
        assertFalse(reader.hasEarlier)
        val again = transcript(reader.readMore(listOf("/l.jsonl"), server))
        assertEquals("the first look starts over at the end", "-1000", server.calls[2].second)
        assertEquals("answer 4", texts(again).last())
    }

    @Test
    fun whatTheAgentAppendsIsReadAsItComesAndAHalfLineWaits() {
        val server = FakeServer()
        server.files["/l.jsonl"] = log(0..2).toByteArray()
        val reader = AgentLogReader()
        reader.readMore(listOf("/l.jsonl"), server)
        assertEquals(AgentLogReader.Outcome.Unchanged, reader.readMore(listOf("/l.jsonl"), server))

        val next = user("question 3") + "\n"
        val half = assistant("answer 3")
        server.append("/l.jsonl", next + half.take(30))
        val partial = transcript(reader.readMore(listOf("/l.jsonl"), server))
        assertEquals(listOf("answer 2", "question 3"), texts(partial).takeLast(2))
        // The offset asked for next is the start of the half line.
        assertEquals(log(0..2).toByteArray().size.toString(), server.calls.last().second)

        server.append("/l.jsonl", half.drop(30) + "\n")
        val whole = transcript(reader.readMore(listOf("/l.jsonl"), server))
        assertEquals(listOf("question 3", "answer 3"), texts(whole).takeLast(2))
        assertEquals(SessionTranscript.parse(log(0..3)), whole)
    }

    @Test
    fun aLineLongerThanAStretchMakesTheReadLookFurther() {
        val server = FakeServer()
        val image = """{"type":"user","message":{"role":"user","content":[{"type":"text","text":"see image"},""" +
            """{"type":"image","source":{"type":"base64","data":"${"A".repeat(9000)}"}}]}}"""
        val text = log(0..4) + image + "\n" + log(5..5)
        server.files["/l.jsonl"] = text.toByteArray()
        val reader = AgentLogReader(firstBytes = 100, pageBytes = 500)
        val first = transcript(reader.readMore(listOf("/l.jsonl"), server))
        assertEquals("answer 5", texts(first).last())
        var last = first
        while (true) last = (reader.readEarlier(server) ?: break).transcript!!
        assertEquals(SessionTranscript.parse(text), last)
        assertTrue("see image" in texts(last))
    }

    @Test
    fun codexFilesAreReadNewestFirstAndANewFileFinishesTheOldOne() {
        val server = FakeServer()
        server.files["/a.jsonl"] = log(0..3).toByteArray()
        server.files["/b.jsonl"] = log(4..5).toByteArray()
        val reader = AgentLogReader(firstBytes = 10_000, pageBytes = 10_000)
        val first = transcript(reader.readMore(listOf("/a.jsonl", "/b.jsonl"), server))
        assertEquals("question 4", texts(first).first())
        assertTrue(reader.hasEarlier)
        val both = reader.readEarlier(server)!!.transcript
        assertEquals("question 0", texts(both).first())
        assertNull(reader.readEarlier(server))

        // The thread was opened again: b gets its last turn, c begins.
        server.append("/b.jsonl", log(6..6))
        server.files["/c.jsonl"] = log(7..7).toByteArray()
        val later = transcript(reader.readMore(listOf("/a.jsonl", "/b.jsonl", "/c.jsonl"), server))
        assertEquals(SessionTranscript.parse(log(0..7)), later)
    }

    @Test
    fun aRewrittenLogIsReadAgainFromItsEnd() {
        val server = FakeServer()
        server.files["/l.jsonl"] = log(0..9).toByteArray()
        val reader = AgentLogReader()
        reader.readMore(listOf("/l.jsonl"), server)
        server.files["/l.jsonl"] = log(20..20).toByteArray()
        assertEquals(listOf("question 20", "answer 20"), texts(transcript(reader.readMore(listOf("/l.jsonl"), server))))
    }

    @Test
    fun aMissingLogSaysSo() {
        val server = FakeServer()
        val reader = AgentLogReader()
        assertEquals(AgentLogReader.Outcome.Missing, reader.readMore(listOf("/nowhere.jsonl"), server))
        assertFalse(reader.hasEarlier)
        server.files["/nowhere.jsonl"] = log(0..0).toByteArray()
        assertEquals(listOf("question 0", "answer 0"), texts(transcript(reader.readMore(listOf("/nowhere.jsonl"), server))))
    }

    @Test
    fun findReadsBackToTheNewestEarlierMatchInOneStretch() {
        val server = FakeServer()
        var text = log(0..2)
        text += user("where is the Lighthouse Keeper") + "\n"
        // A request dump repeats the conversation; it does not count.
        text += """{"type":"api-request-blob","message":{"content":"lighthouse keeper again"}}""" + "\n"
        text += log(3..299)
        server.files["/l.jsonl"] = text.toByteArray()
        val reader = AgentLogReader(firstBytes = 2000, pageBytes = 2000)
        reader.readMore(listOf("/l.jsonl"), server)
        val calls = server.calls.size
        val found = reader.readEarlier(server, matching = "lighthouse keeper")!!
        // One look for the line, one read from just before it to what was read.
        assertEquals(1, server.finds)
        assertEquals(calls + 1, server.calls.size)
        val texts = texts(found.transcript)
        assertTrue("where is the Lighthouse Keeper" in texts)
        assertEquals("answer 299", texts.last())
        assertTrue(found.entries > 500)

        // Nothing before holds it: nothing is read.
        val before = server.calls.size
        assertNull(reader.readEarlier(server, matching = "zebra crossing"))
        assertEquals(before, server.calls.size)
    }

    @Test
    fun findGoesOnIntoAnEarlierFileOnceThisOneHasNoMatch() {
        val server = FakeServer()
        server.files["/a.jsonl"] = (log(0..1) + user("the old plan") + "\n").toByteArray()
        server.files["/b.jsonl"] = log(2..199).toByteArray()
        val reader = AgentLogReader(firstBytes = 1500, pageBytes = 1500)
        reader.readMore(listOf("/a.jsonl", "/b.jsonl"), server)
        var last: SessionTranscript? = null
        for (i in 0 until 5) {
            val step = reader.readEarlier(server, matching = "old plan") ?: break
            last = step.transcript
            if ("the old plan" in texts(last)) break
        }
        assertTrue("the old plan" in texts(last))
        // Every line between it and the end is there, in order.
        assertEquals(texts(SessionTranscript.parse(log(2..199))).takeLast(396), texts(last).takeLast(396))
    }

    @Test
    fun theFindScriptIsTheSameAsOnIos() {
        val script = AgentLogRange.findScript("/h/x.jsonl", 4096, " It's ")
        assertEquals("f='/h/x.jsonl'; XFQ='It'\\''s'; export XFQ", script[0])
        assertEquals(
            """LC_ALL=C head -c 4096 "${'$'}f" 2>/dev/null | LC_ALL=C awk -v fold=1 'BEGIN { pos = 0; q = ENVIRON["XFQ"]; if (fold) q = tolower(q) } { line = fold ? tolower(${'$'}0) : ${'$'}0 } index(line, "\"signature\":\"") || index(line, "\"encrypted_content\":\"") { gsub(/"(signature|encrypted_content)":"[^"]*"/, "", line) } index(line, q) && !(/^\{"type":"(api-request|file-history-|last-prompt|session-owner|frame-link|atis-latch|cost-state|mode")/ || (/"isMeta":true/ && !/"origin":\{"kind":"peer"/) || /"isSidechain":true|"type":"(queue-operation|session_meta|turn_context)"/ || (/"type":"attachment"/ && !/"type":"(queued_command|file|already_read_file|directory|compact_file_reference|pdf_reference|nested_memory|invoked_skills|skill_listing|agent_listing_delta|plan_file_reference|mcp_resource|task_status|goal_status|hook_blocking_error|hook_non_blocking_error|hook_error_during_execution|hook_stopped_continuation|hook_cancelled|hook_system_message|hook_permission_decision)"/) || (/"origin":\{"kind":"/ && !/"origin":\{"kind":"(human|peer|task-notification)"/)) { at = pos } { pos += length(${'$'}0) + 1 } END { if (at != "") print "xf-at " at; else print "xf-none" }'""",
            script[1],
        )
        assertTrue("-v fold=0" in AgentLogRange.findScript("/x", 1, "分页加载")[1])
        assertEquals(12L, AgentLogRange.parseFind("xf-at 12\n".toByteArray()))
        assertNull(AgentLogRange.parseFind("xf-none\n".toByteArray()))
        assertTrue(runCatching { AgentLogRange.parseFind("oops".toByteArray()) }.isFailure)
    }

    @Test
    fun theReplyIsReadOnlyWithItsHeaderAndWholeLines() {
        assertNull(AgentLogRange.parse("oops\n{}\n".toByteArray()))
        assertNull(AgentLogRange.parse("xf-range 5 2 9\n".toByteArray()))
        assertEquals(AgentLogRange.Reply.Missing, AgentLogRange.parse("xf-missing\n".toByteArray()))
        assertEquals(
            AgentLogRange.Reply.Read(AgentLogRange.Stretch(0, 10, 20, "{\"a\":1}\n".toByteArray())),
            AgentLogRange.parse("xf-range 0 10 20\n{\"a\":1}\n{\"b\"".toByteArray()),
        )
    }

    @Test
    fun theScriptQuotesThePathAndDropsOnlyLinesTheTranscriptSkips() {
        val script = AgentLogRange.script("/home/o'brien/.claude/x.jsonl", AgentLogRange.Start.Tail(1024), null)
        assertEquals("f='/home/o'\\''brien/.claude/x.jsonl'; s=-1024; e=end", script[0])
        assertEquals("f='/x'; s=7; e=99", AgentLogRange.script("/x", AgentLogRange.Start.Offset(7), 99)[0])
        // The scanner reads these line types; none may be dropped.
        val read = listOf(
            "user", "assistant", "system", "attachment", "queue-operation", "ai-title", "summary",
            "permission-mode", "turn_context", "response_item", "event_msg", "message",
        )
        for (type in read) {
            val line = """{"type":"$type""""
            assertFalse(type, AgentLogRange.droppedLineTypes.any { line.startsWith("""{"type":"$it""") })
        }
        // Byte for byte as on iOS.
        assertTrue(
            script[2].endsWith(
                """| LC_ALL=C grep -v -E '^\{"type":"(api-request|file-history-|last-prompt|session-owner|frame-link|atis-latch|cost-state|mode")' """ +
                    """| LC_ALL=C sed -E -e 's/"(data|signature|base64|encrypted_content)":"[A-Za-z0-9+\/=_-]{64,}"/"\1":""/g' """ +
                    """-e 's/"image_url":"data:[^"]*"/"image_url":""/g'; fi""",
            ),
        )
    }

    /**
     * The script itself, run by this machine's shell on a log (BSD tools on a Mac, GNU ones on
     * Linux): each stretch holds whole lines, starts where the stretch before it ended, and leaves
     * out what the transcript never shows.
     */
    @Test
    fun theScriptRunByTheShellReadsWholeLines() {
        val dir = kotlin.io.path.createTempDirectory("xf log's range").toFile()
        try {
            val file = java.io.File(dir, "a log.jsonl")
            val base64 = "QUJD".repeat(20)
            val lines = (0 until 48).map { i ->
                when (i % 6) {
                    2 -> """{"type":"api-request","n":$i}"""
                    4 -> """{"type":"user","n":$i,"data":"$base64"}"""
                    5 -> """{"type":"assistant","n":$i,"text":"${"long words ".repeat(i * 30)}"}"""
                    else -> """{"type":"user","n":$i,"text":"line $i"}"""
                }
            }
            val whole = lines.sumOf { it.length + 1 }.toLong()
            // A last line the agent is still writing.
            file.writeText(lines.joinToString("") { it + "\n" } + """{"type":"assistant","n":48,"te""")
            val size = file.length()
            // Where each line starts, and the end of the last whole one.
            val starts = lines.runningFold(0L) { at, line -> at + line.length + 1 }

            // What the server sends of the lines between two line starts.
            fun shown(from: Long, to: Long): String = lines.zip(starts)
                .filter { (line, at) -> at in from until to && !line.startsWith("""{"type":"api-request"""") }
                .joinToString("") { (line, _) -> line.replace(base64, "") + "\n" }

            fun run(start: AgentLogRange.Start, end: Long?): AgentLogRange.Stretch {
                val script = AgentLogRange.script(file.path, start, end).joinToString("\n")
                val process = ProcessBuilder("/bin/sh", "-c", script).start()
                val out = process.inputStream.readBytes()
                process.waitFor()
                val reply = AgentLogRange.parse(out)
                return (reply as? AgentLogRange.Reply.Read)?.stretch ?: throw AssertionError("$start $end: $reply")
            }

            // The first line start at or after an offset.
            fun lineAt(offset: Long): Long = starts.firstOrNull { it >= offset } ?: whole

            val all = run(AgentLogRange.Start.Tail(1L shl 20), null)
            assertEquals("the line still being written waits", Triple(0L, whole, size), Triple(all.start, all.end, all.size))
            assertEquals(shown(0, whole), String(all.lines))

            val offsets = listOf(0L, 1, 2, size / 3, size / 2, whole - 1, whole, whole + 3, size) +
                starts.filterIndexed { index, _ -> index % 5 == 0 } +
                starts.drop(1).filterIndexed { index, _ -> index % 7 == 0 }.map { it - 1 }
            for (from in offsets) {
                for (end in listOf(null, 0L, lineAt(from), lineAt(from + 900), from + 333, size + 9)) {
                    val stretch = run(AgentLogRange.Start.Offset(from), end)
                    val last = if (end == null) size else minOf(end, size)
                    // From the first line that starts in the stretch to the start of the last one,
                    // which may not be whole; an empty stretch at its end when no line starts in it.
                    val begin = starts.firstOrNull { it >= from && it <= last } ?: last
                    val stop = maxOf(starts.lastOrNull { it <= last } ?: 0L, begin)
                    assertEquals("$from $end", Triple(begin, stop, size), Triple(stretch.start, stretch.end, stretch.size))
                    assertEquals("$from $end", shown(begin, stop), String(stretch.lines))
                }
            }

            // Page by page from the end, as a reader scrolling up asks, twice as long when no line
            // starts in one: the pages join, and together they are the whole log.
            val first = run(AgentLogRange.Start.Tail(2000), null)
            assertEquals(whole, first.end)
            var at = first.start
            val pages = mutableListOf(String(first.lines))
            var bytes = 3000L
            while (at > 0) {
                val page = run(AgentLogRange.Start.Offset(maxOf(0L, at - bytes)), at)
                assertEquals(at, page.end)
                if (page.start == at) {
                    bytes *= 2
                    continue
                }
                at = page.start
                pages += String(page.lines)
            }
            assertEquals(shown(0, whole), pages.reversed().joinToString(""))
        } finally {
            dir.deleteRecursively()
        }
    }

    // ---- gzip ----

    @Test
    fun packedOutputUnpacks() {
        val text = (0 until 40_000).joinToString("") { "line $it of the log, with some text\n" }.toByteArray()
        val packed = ByteArrayOutputStream().also { out -> GZIPOutputStream(out).use { it.write(text) } }.toByteArray()
        assertTrue(text.contentEquals(AgentPacked.unpack("xf-gz\n".toByteArray() + packed)))
        assertTrue("as is".toByteArray().contentEquals(AgentPacked.unpack("xf-plain\nas is".toByteArray())))
        assertTrue(AgentPacked.unpack("xf-gz\n".toByteArray()).isEmpty())
        assertTrue(runCatching { AgentPacked.unpack("plain".toByteArray()) }.isFailure)
        assertTrue(AgentPacked.command(listOf("echo a", "echo b")).startsWith("exec /bin/sh -c 'if command -v gzip"))
    }
}
