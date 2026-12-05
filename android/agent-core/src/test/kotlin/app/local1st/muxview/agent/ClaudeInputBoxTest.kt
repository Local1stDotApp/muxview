package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/ClaudeInputBoxTests.swift`: screens as `herdr agent
 * read --source visible --format ansi` printed them for Claude Code 2.1.325 on
 * 2026-11-14, cut to the box and its footer.
 */
class ClaudeInputBoxTest {
    private val esc = "\u001B"
    private val rule = "$esc[0m$esc[38;2;136;136;136m" + "─".repeat(80) + "$esc[0m\r"
    private val footer = listOf(
        "  $esc[0m$esc[38;5;6mOpus 5.5$esc[0m$esc[38;2;153;153;153m $esc[0m$esc[2m$esc[38;2;153;153;153mxhigh │ $esc[0m$esc[38;5;4m~/code/app$esc[0m\r",
        "  $esc[0m$esc[38;2;255;193;7m⏵⏵ auto mode on$esc[0m$esc[38;2;153;153;153m (shift+tab to cycle)$esc[0m",
    )

    private fun screen(box: List<String>, above: List<String> = listOf("⏺ Done.\r", "\r")): String =
        (above + rule + box + rule + footer).joinToString("\n")

    @Test
    fun anEmptyBoxIsEmpty() {
        val box = ClaudeInputBox.parse(screen(listOf("❯ \r")))!!
        assertTrue(box.isEmpty)
        assertEquals(1, box.lines)
    }

    @Test
    fun theSuggestionAFreshSessionShowsIsNotText() {
        val fresh = screen(listOf("❯ $esc[0m$esc[2mTry \"how does <filepath> work?\"$esc[0m\r"))
        assertEquals(true, ClaudeInputBox.parse(fresh)?.isEmpty)
        // With a client attached, the cursor sits on its first letter in reverse video.
        val focused = screen(listOf("❯ $esc[7mT$esc[0m$esc[2mry \"fix lint errors\"$esc[0m\r"))
        assertEquals(true, ClaudeInputBox.parse(focused)?.isEmpty)
    }

    @Test
    fun aStoppedMessageIsBackInTheBox() {
        val box = ClaudeInputBox.parse(
            screen(listOf("❯ Tell me a 400 word story\r", "    indented second line ❯ with a chevron\r")),
        )!!
        assertEquals("Tell me a 400 word story\n  indented second line ❯ with a chevron", box.text)
        assertEquals(2, box.lines)
        assertTrue(box.shows("Tell me a 400 word story\n  indented second line ❯ with a chevron"))
        assertFalse(box.shows("Tell me a 400 word story"))
    }

    @Test
    fun aWrappedLineStillShowsWhatWasTyped() {
        val box = ClaudeInputBox.parse(
            screen(
                listOf(
                    "❯ This first line is long enough that the box wraps it, This first line\r",
                    "  is long enough that the box wraps it,\r",
                    "  Second short line\r",
                    "  页面已经加载完了。为什么\r",
                    "  列表滚动还是这么卡顿\r",
                ),
            ),
        )!!
        assertEquals(5, box.lines)
        assertTrue(
            box.shows(
                "This first line is long enough that the box wraps it, This first line is long enough that the box wraps it, \nSecond short line\n页面已经加载完了。为什么列表滚动还是这么卡顿",
            ),
        )
    }

    @Test
    fun aLongPasteShowsAsAStandIn() {
        val box = ClaudeInputBox.parse(screen(listOf("❯ [Pasted text #2 +40 lines]\r")))!!
        assertFalse(box.isEmpty)
        assertTrue(box.hasStandIns)
        val typed = (1..40).joinToString("\n") { "Line $it of a long note" } + "\nNow write a story."
        assertTrue(box.shows(typed))
        assertEquals(listOf("ctrl+e", "ctrl+u", "backspace", "ctrl+u"), box.clearingKeys)

        val mixed = ClaudeInputBox.parse(screen(listOf("❯ Look at this: [Pasted text #1 +12 lines] and fix it\r")))!!
        assertTrue(mixed.shows("Look at this: a\nb\nc and fix it"))
        assertFalse(mixed.shows("Something else entirely"))
    }

    @Test
    fun whileWorkingTheBoxIsStillThere() {
        val working = screen(
            listOf("$esc[0m$esc[38;2;153;153;153m❯ $esc[0m\r"),
            above = listOf("$esc[0m$esc[38;2;215;119;87m✢ $esc[0m$esc[38;2;235;159;127mNuc$esc[0m$esc[38;2;215;119;87mleating… $esc[0m\r"),
        )
        assertEquals(true, ClaudeInputBox.parse(working)?.isEmpty)
    }

    @Test
    fun clearingKeysCoverEveryLine() {
        assertEquals(
            listOf("ctrl+e", "ctrl+u", "backspace", "ctrl+u", "backspace", "ctrl+u", "backspace", "ctrl+u"),
            ClaudeInputBox("a\nb\nc", 3).clearingKeys,
        )
    }

    @Test
    fun noBoxOnADialogOrAnotherScreen() {
        val dialog = listOf(
            rule, " Do you want to create hello.txt?\r", " ❯ 1. Yes\r", "   2. No\r", "\r", " Enter to confirm · Esc to cancel",
        ).joinToString("\n")
        assertNull(ClaudeInputBox.parse(dialog))
        // A question with a rule between its choices: the lines between the rules are not a box.
        val question = listOf(
            rule, " ☐ Logo source\r", "❯ 1. Server first\r", "  5. Type something.\r", rule, "  6. Chat about this",
        ).joinToString("\n")
        assertNull(ClaudeInputBox.parse(question))
        assertNull(ClaudeInputBox.parse("user@host:~$ \r\n"))
        assertNull(ClaudeInputBox.parse(""))
    }

    /**
     * Claude Code 2.1.325 kept "… @/tmp/xfiles-….png" in its box after
     * Herdr's Enter (the completion took it); with a space after it the message went.
     */
    @Test
    fun aMessageEndingOnAMentionGetsASpace() {
        val image = "Which color fills this image? @/tmp/xfiles-f2a7-IMG_1.png"
        assertEquals("$image ", ClaudeInputBox.submittable(image))
        assertEquals("@/tmp/a.png ", ClaudeInputBox.submittable("@/tmp/a.png"))
        assertEquals("Look at\n@/tmp/a.png ", ClaudeInputBox.submittable("Look at\n@/tmp/a.png"))
        // A mention with words after it, a mail address inside a word, or plain text: as typed.
        assertEquals("@/tmp/a.png what color is it?", ClaudeInputBox.submittable("@/tmp/a.png what color is it?"))
        assertEquals("write to me@example.com", ClaudeInputBox.submittable("write to me@example.com"))
        assertEquals("Reply with exactly: pong 7351", ClaudeInputBox.submittable("Reply with exactly: pong 7351"))
        assertEquals("@/tmp/a.png ", ClaudeInputBox.submittable("@/tmp/a.png "))
        assertEquals("", ClaudeInputBox.submittable(""))
    }
}
