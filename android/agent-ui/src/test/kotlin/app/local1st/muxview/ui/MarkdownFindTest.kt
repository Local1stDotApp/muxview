package app.local1st.muxview.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

/** Find's match shown, counted across a Markdown answer's blocks in reading order. */
class MarkdownFindTest {
    private val units = listOf("Plan for hello", "no match here", "hello and hello", "")

    @Test
    fun theMatchShownLandsInItsBlock() {
        val finds = splitFind(RowFind("hello", current = 2), units)
        assertEquals(listOf<Int?>(null, null, 1, null), finds.map { it?.current })
        assertEquals(listOf("hello", "hello", "hello", "hello"), finds.map { it?.query })
    }

    @Test
    fun theFirstMatchIsInTheFirstBlock() {
        assertEquals(listOf<Int?>(0, null, null, null), splitFind(RowFind("hello", current = 0), units).map { it?.current })
    }

    @Test
    fun aMatchOnlyTheMarkersHeldLandsOnTheLast() {
        // Counted in the text as written (`**hello**` twice more), shown in the text as read.
        assertEquals(listOf<Int?>(null, null, 1, null), splitFind(RowFind("hello", current = 5), units).map { it?.current })
    }

    @Test
    fun withNothingToMarkTheFirstBlockStillTakesTheRowIntoView() {
        val find = RowFind("##", current = 0)
        val finds = splitFind(find, units)
        assertSame(find, finds[0])
        assertNull(finds[1]?.current)
    }

    @Test
    fun rowsWithoutTheMatchShownOnlyMark() {
        assertEquals(listOf<Int?>(null, null, null, null), splitFind(RowFind("hello", current = null), units).map { it?.current })
        assertEquals(listOf(null, null, null, null), splitFind(null, units))
    }
}
