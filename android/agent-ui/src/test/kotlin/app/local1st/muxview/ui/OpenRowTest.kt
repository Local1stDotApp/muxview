package app.local1st.muxview.ui

import android.view.KeyEvent
import app.local1st.muxview.agent.HerdrAgentStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class OpenRowTest {
    private val closed = mutableListOf<String>()

    private fun page(name: String, tone: OpenTone = OpenTone.IDLE) =
        OpenPage(OpenMark.Terminal, key = name, title = name) {}.also {
            it.tone = tone
            it.onClosed = { closed += name }
        }

    private fun OpenRow.keys() = pages.map(OpenPage::key)

    @Test
    fun aPageOpensRightAfterTheOneThatOpenedIt() {
        val row = OpenRow()
        val a = page("a")
        val b = page("b")
        listOf(a, b).forEach { row.insert(it) }
        row.insert(page("c"), a)
        assertEquals(listOf("a", "c", "b"), row.keys())
        // Never twice, wherever it is asked for from.
        row.insert(a, b)
        assertEquals(listOf("a", "c", "b"), row.keys())
        row.insert(page("d"), page("gone"))
        assertEquals(listOf("a", "c", "b", "d"), row.keys())
    }

    @Test
    fun aClosedPageLeavesItsPlaceToItsNeighbour() {
        val row = OpenRow()
        val settled = mutableListOf<String>()
        row.onSettled = { settled += it.key }
        val (a, b, c) = listOf("a", "b", "c").map(::page).onEach { row.insert(it) }
        row.select(b)
        assertTrue(row.shown)
        row.close(b)
        assertSame(c, row.current)
        row.close(c)
        assertSame(a, row.current)
        // One that isn't in view goes without a change on screen.
        val d = page("d")
        row.insert(d)
        row.close(d)
        assertSame(a, row.current)
        row.close(a)
        assertNull(row.current)
        assertFalse(row.shown)
        assertEquals(listOf("b", "c", "a"), settled)
        assertEquals(listOf("b", "c", "d", "a"), closed)
    }

    @Test
    fun thePagesStayOpenWhileTheRowIsAway() {
        val row = OpenRow()
        val a = page("a")
        var left = 0
        a.onLeft = { left++ }
        row.insert(a)
        row.select(a)
        row.showOverview()
        assertTrue(row.overview)
        row.hide()
        row.hide()
        assertFalse(row.shown)
        assertFalse(row.overview)
        assertEquals(1, left)
        assertEquals(listOf("a"), row.keys())
        row.showOverview()
        assertFalse(row.overview)
        row.select(a)
        assertTrue(row.shown)
    }

    @Test
    fun keysMoveAlongTheRowAndAroundItsEnds() {
        val row = OpenRow()
        val (a, b, c) = listOf("a", "b", "c").map(::page).onEach { row.insert(it) }
        assertFalse(row.press(OpenKey.Action.NEXT))
        row.select(a)
        row.press(OpenKey.Action.PREVIOUS)
        assertSame(c, row.current)
        row.press(OpenKey.Action.NEXT)
        assertSame(a, row.current)
        row.press(OpenKey.Pick(2))
        assertSame(b, row.current)
        row.press(OpenKey.Pick(9))
        assertSame(c, row.current)
        // There is no fifth: the key does nothing, and nothing else gets it.
        assertTrue(row.press(OpenKey.Pick(5)))
        assertSame(c, row.current)
        a.tone = OpenTone.WAITING
        row.press(OpenKey.Action.WAITING)
        assertSame(a, row.current)
        assertFalse(row.press(OpenKey.Action.CLOSE))
    }

    @Test
    fun theNextOneWaitingIsFoundAroundTheEnd() {
        val (a, b, c) = listOf(page("a", OpenTone.WAITING), page("b"), page("c", OpenTone.WORKING))
        val all = listOf(a, b, c)
        assertSame(a, OpenKeys.nextWaiting(all, b))
        assertNull(OpenKeys.nextWaiting(all, a))
        assertSame(a, OpenKeys.nextWaiting(all, null))
        assertNull(OpenKeys.nextWaiting(emptyList(), null))
    }

    @Test
    fun theShellKeepsItsOwnControlKeys() {
        fun key(code: Int, shift: Boolean = false, inTerminal: Boolean = false, ctrl: Boolean = true, alt: Boolean = false) =
            OpenKeys.of(code, ctrl, shift, alt, meta = false, inTerminal)
        assertEquals(OpenKey.Action.CLOSE, key(KeyEvent.KEYCODE_W))
        assertNull(key(KeyEvent.KEYCODE_W, inTerminal = true))
        assertEquals(OpenKey.Action.CLOSE, key(KeyEvent.KEYCODE_W, shift = true, inTerminal = true))
        assertEquals(OpenKey.Action.NEXT, key(KeyEvent.KEYCODE_TAB, inTerminal = true))
        assertEquals(OpenKey.Action.PREVIOUS, key(KeyEvent.KEYCODE_TAB, shift = true))
        assertEquals(OpenKey.Pick(3), key(KeyEvent.KEYCODE_3, inTerminal = true))
        assertNull(key(KeyEvent.KEYCODE_3, shift = true))
        assertNull(key(KeyEvent.KEYCODE_TAB, ctrl = false))
        assertNull(key(KeyEvent.KEYCODE_T, alt = true))
        assertNull(key(KeyEvent.KEYCODE_A))
    }

    @Test
    fun aDragMovesOnPastAThirdOrOnAFlick() {
        assertTrue(OpenSlideRules.arrives(along = 130f, width = 360f, speed = 0f))
        assertFalse(OpenSlideRules.arrives(along = 110f, width = 360f, speed = 0f))
        assertTrue(OpenSlideRules.arrives(along = 20f, width = 360f, speed = 500f))
        // Thrown back, however far it was.
        assertFalse(OpenSlideRules.arrives(along = 200f, width = 360f, speed = -400f))
        assertTrue(OpenSlideRules.isSideways(13f, 10f))
        assertFalse(OpenSlideRules.isSideways(11f, 10f))
    }

    @Test
    fun theDotsShowTheOnesAroundTheCurrent() {
        assertEquals(0, firstDot(count = 4, current = 3))
        assertEquals(0, firstDot(count = 20, current = 2))
        assertEquals(6, firstDot(count = 20, current = 10))
        assertEquals(11, firstDot(count = 20, current = 19))
    }

    @Test
    fun aPagesMarkSaysWhatItsAgentDoes() {
        val page = page("a")
        fun tone(status: HerdrAgentStatus?): OpenTone {
            page.tell(status, status?.name)
            assertEquals(status, page.agentStatus)
            assertEquals(status?.name, page.status)
            return page.tone
        }
        assertEquals(OpenTone.WAITING, tone(HerdrAgentStatus.BLOCKED))
        assertEquals(OpenTone.WORKING, tone(HerdrAgentStatus.WORKING))
        assertEquals(OpenTone.IDLE, tone(HerdrAgentStatus.DONE))
        // No agent runs it any more.
        assertEquals(OpenTone.IDLE, tone(null))
        // A terminal has no conversation.
        assertNull(page.conversation)
    }
}
