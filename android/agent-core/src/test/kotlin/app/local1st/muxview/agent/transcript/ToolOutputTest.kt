package app.local1st.muxview.agent.transcript

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Mirrors `ToolOutputTests` on iOS, with the same numbers: the rows must match. */
class ToolOutputTest {
    private fun lines(count: Int, prefix: String = "line") = (1..count).joinToString("\n") { "$prefix $it" }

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

}
