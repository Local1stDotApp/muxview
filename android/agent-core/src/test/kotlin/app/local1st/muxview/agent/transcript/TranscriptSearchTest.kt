package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.agent.transcript.TranscriptSearch.Place
import app.local1st.muxview.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * Port of `TranscriptSearchTests` in `apple/Tests/MuxviewCoreTests/ClaudeScreensTests.swift`, with the samples in
 * spec/find/cases.json, which the Rust core, iOS and the web page run too.
 */
class TranscriptSearchTest {
    private val transcript = SessionTranscript(
        agent = SessionTranscript.Agent.CLAUDE_CODE,
        title = "Fix the Crash",
        entries = listOf(
            Entry(Kind.User, "Why does the app crash on launch?"),
            Entry(Kind.Tool("Bash"), "grep -rn crash Sources"),
            Entry(Kind.ToolResult(failed = false), "Sources/App.swift:12: // crash here, CRASH there"),
            Entry(Kind.Assistant, "The **crash** comes from a force unwrap."),
            Entry(Kind.Compacted(automatic = true), "Summary: we fixed the crash."),
            Entry(Kind.User, "Thanks"),
        ),
    )

    /** How many times [needle] is in [text]. */
    private fun count(needle: String, text: String): Int = TranscriptSearch.matches(needle, text, emptyList()).size

    @Test
    fun findsEveryPlaceInReadingOrder() {
        val matches = TranscriptSearch.matches("crash", transcript.title, transcript.entries, outgoing = listOf("Any other crash?"))
        assertEquals(
            listOf(
                Place.Title, Place.Entry(0), Place.Entry(1), Place.Entry(2), Place.Entry(2), Place.Entry(3), Place.Entry(4),
                Place.Outgoing(0),
            ),
            matches.map { it.place },
        )
        assertEquals(listOf(0, 1), matches.filter { it.place == Place.Entry(2) }.map { it.occurrence })
    }

    @Test
    fun ignoresCaseAccentsAndWidth() {
        assertEquals(3, count("CAFE", "café, Café, ｃａｆｅ"))
        assertEquals("an accented query finds the plain word", 2, count("Café", "cafe CAFÉ"))
        assertEquals("a decomposed accent", 1, count("cafe", "café"))
        assertEquals("the query is trimmed", 1, count("  bash ", "Bash  ls"))
        assertTrue(TranscriptSearch.matches("   ", transcript.title, transcript.entries).isEmpty())
    }

    @Test
    fun toolCallsAreSearchedByNameAndArgument() {
        assertEquals(listOf(Place.Entry(1)), TranscriptSearch.matches("bash", transcript.title, transcript.entries).map { it.place })
        assertEquals("Read", TranscriptSearch.text(Entry(Kind.Tool("Read"), "")))
    }

    @Test
    fun startsNearWhatIsOnScreenAndWraps() {
        val matches = TranscriptSearch.matches("crash", transcript.title, transcript.entries)
        assertEquals("at the end: the newest", matches.size - 1, TranscriptSearch.startIndex(matches, near = null))
        assertEquals("the last match at or before the place", 4, TranscriptSearch.startIndex(matches, near = Place.Entry(2)))
        assertEquals(0, TranscriptSearch.startIndex(matches, near = Place.Title))
        assertNull(TranscriptSearch.startIndex(emptyList(), near = null))
        assertEquals(4, TranscriptSearch.step(0, -1, 5))
        assertEquals(0, TranscriptSearch.step(4, 1, 5))
    }

    @Test
    fun rangesForHighlighting() {
        val ranges = TranscriptSearch.ranges("ab", "abab xAB")
        assertEquals(listOf(0, 2, 6), ranges.map { it.first })
        assertEquals(listOf(1, 3, 7), ranges.map { it.last })
        // A full-width match covers the original characters.
        assertEquals(listOf(0 until 4), TranscriptSearch.ranges("cafe", "ｃａｆｅ!"))
        // A character outside the basic plane keeps its place.
        assertEquals(listOf(3 until 6), TranscriptSearch.ranges("cat", "😀 cat"))
    }

    @Test
    fun sharedSamples() {
        var dir: File? = File(System.getProperty("user.dir")).absoluteFile
        // Muxview's root: muxview/ inside XFiles, or the repository itself.
        while (dir != null && !File(dir, "spec/find/cases.json").isFile) dir = dir.parentFile
        val spec = File(requireNotNull(dir) { "spec/find not found above the test's folder" }, "spec/find/cases.json")
        for (sample in Json.parse(spec.readText())["cases"]!!.arr()) {
            val name = sample["name"]!!.str()
            val needle = sample["needle"]!!.str()
            val text = sample["text"]!!.str()
            val ranges = sample["ranges"]!!.arr().map { pair -> pair.arr()[0].long().toInt() until pair.arr()[1].long().toInt() }
            assertEquals(name, ranges, TranscriptSearch.ranges(needle, text))
            assertEquals(name, ranges.size, TranscriptSearch.matches(needle, text, emptyList()).size)
        }
    }
}
