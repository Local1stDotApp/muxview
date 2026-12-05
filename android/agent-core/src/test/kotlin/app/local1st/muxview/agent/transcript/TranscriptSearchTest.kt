package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.agent.transcript.TranscriptSearch.Place
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Port of `TranscriptSearchTests` in `apple/Tests/MuxviewCoreTests/ClaudeScreensTests.swift`. */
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

    @Test
    fun findsEveryPlaceInReadingOrder() {
        val matches = TranscriptSearch.matches("crash", transcript, outgoing = listOf("Any other crash?"))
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
        assertEquals(3, TranscriptSearch.count("CAFE", "café, Café, ｃａｆｅ"))
        assertEquals("an accented query finds the plain word", 2, TranscriptSearch.count("Café", "cafe CAFÉ"))
        assertEquals("a decomposed accent", 1, TranscriptSearch.count("cafe", "café"))
        assertEquals("the query is trimmed", 1, TranscriptSearch.count("  bash ", "Bash  ls"))
        assertTrue(TranscriptSearch.matches("   ", transcript).isEmpty())
    }

    @Test
    fun toolCallsAreSearchedByNameAndArgument() {
        assertEquals(listOf(Place.Entry(1)), TranscriptSearch.matches("bash", transcript).map { it.place })
        assertEquals("Read", TranscriptSearch.text(Entry(Kind.Tool("Read"), "")))
    }

    @Test
    fun startsNearWhatIsOnScreenAndWraps() {
        val matches = TranscriptSearch.matches("crash", transcript)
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
}
