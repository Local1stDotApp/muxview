package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/ClaudeSideQuestionTests.swift`: Claude Code 2.1.329's
 * `/btw` panel, as `herdr agent read --source visible` printed it on
 * 2026-11-20 (119 columns).
 */
class ClaudeSideQuestionTest {
    private val edge = "▔".repeat(119)
    private val rule = "─".repeat(119)

    /** Asked while a turn runs: the working line stays over the panel. */
    private val duringTurn = listOf(
        "❯ Run the shell command: sleep 25 && echo done. Then say ok.",
        "  Ran 2 shell commands · 1 failed",
        "",
        "⏺ Waiting for background work…",
        "",
        "· Combobulating… (13s · ↓ 307 tokens)",
        "  ⎿  Tip: Use git worktrees to run multiple Claude sessions in parallel.",
        "",
        edge,
        "  /btw which of those is the oldest, in one sentence?",
        "  /btw what does the sleep command do, briefly?",
        "",
        "    sleep pauses for the number of seconds you give it, so sleep 25 && echo done waits 25 seconds and then prints",
        "    \"done\". When I tried to run it earlier, the harness blocked it because it doesn't allow plain foreground sleeps,",
        "    so nothing was printed.",
        "",
        "  ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close",
        "",
    ).joinToString("\n")

    @Test
    fun readsTheQuestionsTheAnswerAndTheKeys() {
        val side = ClaudeScreens.sideQuestion(duringTurn)!!
        assertEquals("what does the sleep command do, briefly?", side.question)
        // The terminal's line breaks are undone; a phone wraps it to its own width.
        assertEquals(
            "sleep pauses for the number of seconds you give it, so sleep 25 && echo done waits 25 seconds and then prints" +
                " \"done\". When I tried to run it earlier, the harness blocked it because it doesn't allow plain foreground sleeps," +
                " so nothing was printed.",
            side.answer,
        )
        assertFalse(side.scrolls)
        assertEquals(listOf("⇧←", "⇧→", "c", "f", "x", "esc"), side.keys.map { it.label })
        assertEquals(listOf("shift+left", "shift+right", ClaudeScreens.SideQuestion.COPY_KEY, "f", "x", "esc"), side.keys.map { it.key })
        assertEquals(listOf("browse", "browse", "copy", "fork", "clear history", "close"), side.keys.map { it.action })
        assertEquals(
            listOf(
                "/btw which of those is the oldest, in one sentence?",
                "/btw what does the sleep command do, briefly?",
                "",
                side.answer,
                "",
                "⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close",
            ).joinToString("\n"),
            side.text,
        )
    }

    @Test
    fun theWorkingLineStaysReadableOverThePanel() {
        val activity = ClaudeScreens.activity(duringTurn)!!
        assertEquals("· Combobulating…", activity.verb)
        assertEquals(13, activity.elapsed)
        assertEquals(listOf("⎿  Tip: Use git worktrees to run multiple Claude sessions in parallel."), activity.notes)
        // An answer that numbers things is not a question waiting on a choice.
        assertNull(ClaudeScreens.question(duringTurn))
    }

    @Test
    fun whileItIsAnswered() {
        val screen = listOf(
            "✻ Baked for 5s · done 9:13 AM",
            edge,
            "  /btw which of those is the oldest, in one sentence?",
            "",
            "    ✳ Answering…",
            "",
            "  ⇧←/→ to browse · x to clear history · Esc to close",
        ).joinToString("\n")
        val side = ClaudeScreens.sideQuestion(screen)!!
        assertEquals("", side.answer)
        assertTrue(side.text.contains("✳ Answering…"))
        assertEquals(listOf("shift+left", "shift+right", "x", "esc"), side.keys.map { it.key })
        // No working line: the turn before it ended.
        assertNull(ClaudeScreens.activity(screen))
    }

    @Test
    fun aLongAnswerScrollsInItsBox() {
        val lines = mutableListOf(
            edge, "  (+1 earlier /btw)", "  /btw what does the sleep command do, briefly?",
            "  /btw list the numbers 1 to 60, one per line, each followed by its square", "",
        )
        for (number in 7..30) {
            var line = "    $number — ${number * number}"
            if (number == 7) line += " ".repeat(116 - line.length) + "↑"
            if (number == 30) line += " ".repeat(116 - line.length) + "↓"
            lines += line
        }
        lines += listOf("", "  ↑/↓ to scroll · ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close")
        val side = ClaudeScreens.sideQuestion(lines.joinToString("\n"))!!
        assertTrue(side.scrolls)
        // Its own lines stay, without the box's scroll marks.
        assertEquals("7 — 49", side.answer.lines().first())
        assertEquals("30 — 900", side.answer.lines().last())
        assertTrue(side.text.startsWith("(+1 earlier /btw)\n/btw what does"))
        // Part of an answer is not copied from here; ↑/↓ read on, as at the desk.
        assertEquals(listOf("↑", "↓", "⇧←", "⇧→", "f", "x", "esc"), side.keys.map { it.label })
    }

    @Test
    fun listsAndWideTextKeepTheirLines() {
        val lines = listOf(
            "    Steps:",
            "    1. Open the panel",
            "    2. Read the answer",
            "    灯塔在挪威南端，最早在一六五五年点亮，是挪威最",
            "    古老的灯塔。",
        )
        // A 47-column box holds 23 wide characters (46 columns); the next one did not fit.
        assertEquals(
            "Steps:\n1. Open the panel\n2. Read the answer\n灯塔在挪威南端，最早在一六五五年点亮，是挪威最古老的灯塔。",
            ClaudeScreens.unwrapped(lines, columns = 52, indent = 4),
        )
        assertEquals(7, ClaudeScreens.displayWidth("灯塔 ok"))
    }

    @Test
    fun noPanelOnAnIdleScreenOrUnderOtherPanels() {
        val idle = listOf("✻ Baked for 5s", rule, "❯ ", rule, "  ⏵⏵ auto mode on").joinToString("\n")
        assertNull(ClaudeScreens.sideQuestion(idle))
        val picker = listOf(edge, "  Select model", "  ❯ 1. Default (recommended)", "    2. Opus 5.5").joinToString("\n")
        assertNull(ClaudeScreens.sideQuestion(picker))
    }

    @Test
    fun tellsASideQuestionFromOtherMessages() {
        assertTrue(ClaudeScreens.isSideQuestion("/btw why?"))
        assertTrue(ClaudeScreens.isSideQuestion("  /btw what next  "))
        assertFalse(ClaudeScreens.isSideQuestion("/btwx"))
        assertFalse(ClaudeScreens.isSideQuestion("by the way /btw"))
    }
}
