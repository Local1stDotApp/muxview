package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Mirrors `ToolOutputTests` on iOS, with the same numbers: the rows must match. */
class ToolOutputTest {
    private fun lines(count: Int, prefix: String = "line") = (1..count).joinToString("\n") { "$prefix $it" }

    @Test
    fun aShortOutputShowsWholeAndALongOneFolds() {
        assertFalse(ToolOutput.folds("", failed = false))
        assertFalse(ToolOutput.folds(lines(4), failed = false))
        assertTrue(ToolOutput.folds(lines(5), failed = false))
        // A failure shows a little more before it folds.
        assertFalse(ToolOutput.folds(lines(6), failed = true))
        assertTrue(ToolOutput.folds(lines(7), failed = true))
        // A few long lines would wrap past the preview.
        assertTrue(ToolOutput.folds("word ".repeat(60), failed = false))
        assertEquals(0, ToolOutput.lineCount(""))
        assertEquals(1, ToolOutput.lineCount("one"))
        assertEquals(2050, ToolOutput.lineCount(lines(2050)))
    }

    @Test
    fun thePreviewIsTheFirstLinesWherePlacesInTheWholeOutputHold() {
        val text = lines(100)
        val preview = ToolOutput.preview(text, failed = false)
        assertEquals(0, preview.start)
        assertEquals("line 1\nline 2\nline 3\nline 4", text.substring(preview.start, preview.end))
        assertEquals(6, ToolOutput.preview(text, failed = true).let { text.substring(it.start, it.end) }.split("\n").size)
        // One line of a megabyte previews only as much as a row holds.
        assertEquals(ToolOutput.PART_LENGTH, ToolOutput.preview("x".repeat(100_000), failed = false).length)
    }

    @Test
    fun anOpenOutputIsCutIntoRowsAtLineEndsThatTogetherHoldAllOfIt() {
        val text = lines(2050)
        val parts = ToolOutput.parts(text)
        assertEquals((2050 + ToolOutput.PART_LINES - 1) / ToolOutput.PART_LINES, parts.size)
        fun at(i: Int) = text.substring(parts[i].start, parts[i].end).split("\n")
        assertEquals("line 1", at(0).first())
        assertEquals(ToolOutput.PART_LINES, at(0).size)
        assertEquals("line 41", at(1).first())
        assertEquals("line 2050", at(parts.lastIndex).last())
        // End to end, with only the line break between two rows left out.
        parts.zipWithNext { before, after -> assertEquals(before.end + 1, after.start) }
        assertEquals(text, parts.joinToString("\n") { text.substring(it.start, it.end) })
        parts.forEach { assertTrue(it.length <= ToolOutput.PART_LENGTH) }
    }

    @Test
    fun aLineLongerThanARowIsCutBetweenCharacters() {
        // Emoji are two UTF-16 units; a row never ends between them.
        val text = "head\n" + "😀".repeat(3_000) + "\ntail"
        val parts = ToolOutput.parts(text)
        assertTrue(parts.size > 3)
        val rebuilt = StringBuilder()
        var at = 0
        for (part in parts) {
            assertTrue(part.length <= ToolOutput.PART_LENGTH)
            // Rows follow each other, a line break between two left out.
            assertTrue(part.start == at || (part.start == at + 1 && text[at] == '\n'))
            if (part.start > at) rebuilt.append('\n')
            assertFalse("a row ends inside a character", Character.isHighSurrogate(text[part.end - 1]))
            rebuilt.append(text, part.start, part.end)
            at = part.end
        }
        assertEquals(text, rebuilt.toString())
        assertEquals("head", text.substring(parts[0].start, parts[0].end))
        assertEquals(listOf(ToolOutput.Span(0, 0)), ToolOutput.parts(""))
        assertEquals(listOf(ToolOutput.Span(0, 8)), ToolOutput.parts("one line"))
        // The same rows as on iOS for the same text.
        assertEquals(listOf(ToolOutput.Span(0, 4), ToolOutput.Span(5, 2405), ToolOutput.Span(2405, 4805), ToolOutput.Span(4805, 6010)), parts)
    }

    @Test
    fun findsMatchShownIsNumberedInTheStretchThatHoldsIt() {
        val part = ToolOutput.Span(100, 200)
        val starts = listOf(10, 120, 150, 250)
        assertNull(ToolOutput.occurrenceIn(part, starts, 0))
        assertEquals(0, ToolOutput.occurrenceIn(part, starts, 1))
        assertEquals(1, ToolOutput.occurrenceIn(part, starts, 2))
        assertNull(ToolOutput.occurrenceIn(part, starts, 3))
        assertNull(ToolOutput.occurrenceIn(part, starts, 9))
    }

    @Test
    fun aLongOutputFoldsUnderItsHeadAndOpensIntoRows() {
        val output = Entry(Kind.ToolResult(failed = false), lines(121))
        val entries = listOf(
            Entry(Kind.User, "Read the notes."),
            Entry(Kind.Tool("Read"), "notes.txt"),
            output,
            Entry(Kind.Tool("Bash"), "ls"),
            Entry(Kind.ToolResult(failed = false), "a\nb"),
        )
        val folded = TranscriptFold.rows(entries, setOf(1))
        assertEquals(TranscriptFold.Row.OutputHead(2, 121, failed = false, open = false), folded[3])
        val preview = folded[4] as TranscriptFold.Row.Output
        assertTrue(preview.folded && preview.last)
        assertEquals("line 1\nline 2\nline 3\nline 4", preview.text)
        // A short output stays one row.
        assertEquals(TranscriptFold.Row.Message(4, entries[4]), folded.last())

        val open = TranscriptFold.rows(entries, setOf(1), openOutputs = setOf(2))
        assertEquals(TranscriptFold.Row.OutputHead(2, 121, failed = false, open = true), open[3])
        val parts = open.filterIsInstance<TranscriptFold.Row.Output>()
        assertEquals(4, parts.size)
        assertEquals(listOf(false, false, false, true), parts.map { it.last })
        assertEquals(output.text, parts.joinToString("\n") { it.text })
        // A closed run hides its outputs, open or not.
        assertEquals(2, TranscriptFold.rows(entries, emptySet(), openOutputs = setOf(2)).size)
    }
}
