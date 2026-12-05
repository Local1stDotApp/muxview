package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/ClaudeScreensTests.swift`: Claude Code 2.1.325's
 * screens, as `herdr agent read --source visible` printed them on 2026-11-14.
 */
class ClaudeScreensTest {
    private val rule = "─".repeat(80)
    private val edge = "▔".repeat(80)

    private fun idle(footer: String): String = listOf(
        " ▐▛███▛█   Claude Code v2.1.325",
        "",
        " ".repeat(70) + "◉ xhigh · /effort",
        rule,
        "❯ Try \"fix lint errors\"",
        rule,
        "  Opus 5.5 xhigh │ ~/code/harbor │  main",
        "  ░░░░░░░░░░░░ --% │ \$0.00 │ 0m │ +0 -0",
        "  $footer",
    ).joinToString("\n")

    @Test
    fun theFooterNamesEachMode() {
        assertEquals("auto", ClaudeScreens.permissionMode(idle("⏵⏵ auto mode on (shift+tab to cycle) · ← 1 agent")))
        assertEquals("default", ClaudeScreens.permissionMode(idle("⏸ manual mode on · ← 1 agent")))
        assertEquals("acceptEdits", ClaudeScreens.permissionMode(idle("⏵⏵ accept edits on (shift+tab to cycle)")))
        assertEquals("plan", ClaudeScreens.permissionMode(idle("⏸ plan mode on (shift+tab to cycle)")))
        assertEquals(
            "bypassPermissions",
            ClaudeScreens.permissionMode(idle("⏵⏵ bypass permissions on (shift+tab to cycle) · ← 1 agent")),
        )
        assertNull(ClaudeScreens.permissionMode(idle("? for shortcuts")))
    }

    @Test
    fun theEffortOverTheBox() {
        assertEquals("xhigh", ClaudeScreens.effortIndicator(idle("⏵⏵ auto mode on")))
        val low = idle("⏵⏵ auto mode on").replace("◉ xhigh · /effort", "○ low · /effort")
        assertEquals("low", ClaudeScreens.effortIndicator(low))
        val none = idle("⏵⏵ auto mode on").replace("◉ xhigh · /effort", "")
        assertNull(ClaudeScreens.effortIndicator(none))
    }

    @Test
    fun theFooterIsReadBelowTheBoxOnly() {
        // The words in the conversation above the box are not the footer.
        val screen = "⏺ Turn plan mode on (shift+tab to cycle) when you are ready.\n" + idle("⏸ manual mode on")
        assertEquals("default", ClaudeScreens.permissionMode(screen))
    }

    @Test
    fun aScreenReadWithCarriageReturnsReadsTheSame() {
        val screen = idle("⏸ plan mode on (shift+tab to cycle)").replace("\n", "\r\n")
        assertEquals("plan", ClaudeScreens.permissionMode(screen))
        assertEquals("xhigh", ClaudeScreens.effortIndicator(screen))
    }

    private val modelPicker = listOf(
        "     ▐▛███▛█   Claude Code v2.1.325",
        "",
        "▔".repeat(80),
        "   Select model",
        "   Switch between Claude models. Your pick becomes the default for new sessions. For other/previous model names,",
        "   specify with --model.",
        "",
        "     1.  Default (recommended)  Sonnet 5.5 · Efficient for routine tasks",
        "   ❯ 2.  Opus 5.5 ✔             For complex work and everyday tasks",
        "     3.  Fable 5.2              For your toughest challenges",
        "     4.  Sonnet 5.5             Most efficient for simpler tasks",
        "     5.  Haiku 5.5              Fastest for quick answers",
        "     ▸   More models",
        "",
        "   ◉ xHigh effort ←/→ to adjust",
        "",
        "   Enter to set as default · s to use this session only · Esc to cancel",
    ).joinToString("\n")

    @Test
    fun theModelPickerRows() {
        val picker = ClaudeScreens.modelPicker(modelPicker)!!
        assertEquals(listOf("Default (recommended)", "Opus 5.5", "Fable 5.2", "Sonnet 5.5", "Haiku 5.5"), picker.rows.map { it.label })
        assertEquals(listOf(false, true, false, false, false), picker.rows.map { it.isCurrent })
        assertEquals(1, picker.cursor)
        assertTrue(picker.offersSessionOnly)
        assertEquals("xhigh", picker.effort)
        val medium = ClaudeScreens.modelPicker(
            modelPicker.replace("◉ xHigh effort ←/→ to adjust", "◐ Medium effort (default) ←/→ to adjust"),
        )!!
        assertEquals("medium", medium.effort)
        assertEquals("the named row, not Default, which mentions Sonnet", 3, picker.indexOfModel("sonnet"))
        assertEquals(2, picker.indexOfModel("fable"))
        assertNull(picker.indexOfModel("opusplan"))
        assertEquals(listOf("down", "down"), ClaudeScreens.moves(1, 3, back = "up", forward = "down"))
        assertEquals(listOf("up", "up"), ClaudeScreens.moves(3, 1, back = "up", forward = "down"))
        assertEquals(emptyList<String>(), ClaudeScreens.moves(2, 2, back = "up", forward = "down"))
    }

    @Test
    fun noPickerOnAnIdleScreen() {
        assertNull(ClaudeScreens.modelPicker(idle("⏵⏵ auto mode on")))
        assertNull(ClaudeScreens.effortSlider(idle("⏵⏵ auto mode on")))
        assertNull(ClaudeScreens.question(idle("⏵⏵ auto mode on")))
    }

    private fun slider(markAt: Int?): String {
        val track = markAt?.let { " ".repeat(29) + "─".repeat(it - 29) + "▲" + "─".repeat(70 - it) }
            ?: (" ".repeat(29) + "─".repeat(42))
        return listOf(
            "▔".repeat(60) + " ○ low · /effort ▔",
            "   Effort",
            "",
            " ".repeat(29) + "Faster                             Smarter",
            "$track      Ultracode  off",
            " ".repeat(29) + "low     medium     high     xhigh      max      Tab to toggle",
            "",
            " ".repeat(36) + "~0.9x the estimated cost of medium (the default)",
            "",
            "",
            "   ←/→ to adjust · Enter to confirm · s for this session only · Esc to cancel",
        ).joinToString("\n")
    }

    @Test
    fun theEffortSliderReadsTheMark() {
        val low = ClaudeScreens.effortSlider(slider(30))!!
        assertEquals(listOf("low", "medium", "high", "xhigh", "max"), low.levels)
        assertEquals(0, low.selected)
        assertTrue(low.offersSessionOnly)
        assertEquals(2, ClaudeScreens.effortSlider(slider(49))?.selected)
        assertEquals(4, ClaudeScreens.effortSlider(slider(69))?.selected)
        val automatic = ClaudeScreens.effortSlider(slider(null))
        assertNotNull(automatic)
        assertNull("automatic effort has no mark", automatic?.selected)
    }

    @Test
    fun theSwitchQuestion() {
        val screen = listOf(
            "✻ Cogitated for 1s · done 6:16 PM",
            "",
            edge,
            "   Switch model?",
            "   Your next response will be slower and use more tokens",
            "",
            "   This conversation is cached for the current model. Switching to Opus 5.5 means the full history gets re-read.",
            "",
            "   ❯ 1. Yes, switch to Opus 5.5",
            "     2. No, go back",
        ).joinToString("\n")
        val question = ClaudeScreens.question(screen)!!
        assertEquals("Switch model?", question.title)
        assertTrue(question.message.startsWith("Your next response will be slower"))
        assertTrue(question.message.endsWith("gets re-read."))
        assertTrue("one blank line between the paragraphs", question.message.contains("tokens\n\nThis conversation"))
        assertEquals(listOf("1", "2"), question.choices.map { it.key })
        assertEquals(listOf("Yes, switch to Opus 5.5", "No, go back"), question.choices.map { it.label })
        assertNull("the picker asks nothing", ClaudeScreens.question(modelPicker))
    }

    @Test
    fun backgroundWorkUnderTheFooter() {
        val screen = listOf(
            "✻ Crunched for 11s · done 8:10 PM · 2 shells still running",
            "",
            rule,
            "❯ is the sleep 150 finished yet",
            rule,
            "  Sonnet 5.5 low │ /private/tmp/claude-501/xf9proj",
            "  ░░░░░░░░░░░░ 6% │ 7d 7% ↻6d0h │ \$0.79 │ 91m │ +0 -0",
            "  ⏵⏵ bypass permissions on · 2 shells · ← 1 agent",
            "",
            "  ⏺ main",
            "  ◯ general-purpose  Run sleep 120" + " ".repeat(64) + "6s · ↓ 31.2k tokens",
        ).joinToString("\n")
        val work = ClaudeScreens.background(screen)!!
        assertEquals(2, work.shells)
        assertEquals(listOf(ClaudeScreens.Background.Agent("general-purpose", "Run sleep 120", "6s")), work.agents)
        assertEquals(3, work.count)
        assertEquals(ClaudeScreens.Background.NONE, ClaudeScreens.background(idle("⏵⏵ auto mode on (shift+tab to cycle) · ← 1 agent")))
        assertEquals(1, ClaudeScreens.background(idle("⏸ plan mode on · 1 active shell"))?.shells)
        assertNull("no input box: a menu is up", ClaudeScreens.background(modelPicker))
        // An agent row with only its stats, and one with only its activity.
        val short = screen.replace("Run sleep 120" + " ".repeat(64), " ".repeat(10)) + "\n  ◯ Explore  Read the docs"
        assertEquals(
            listOf(
                ClaudeScreens.Background.Agent("general-purpose", "", "6s"),
                ClaudeScreens.Background.Agent("Explore", "Read the docs", null),
            ),
            ClaudeScreens.background(short)?.agents,
        )
        val bottoms = HerdrReply.screenBottoms(
            "banner\nxf-screen default/w1:p1\n$screen\nxf-screen default/w1:p2\n{\"error\":{\"code\":\"agent_not_found\"}}\nxf-done\n",
        )
        assertEquals("a failed read is left out", listOf("default/w1:p1"), bottoms.keys.sorted())
        assertEquals(screen, bottoms["default/w1:p1"])
    }

    @Test
    fun oneCommandReadsTheBottomOfEveryScreen() {
        val command = HerdrCLI.screenBottoms(
            listOf(
                HerdrAgent(paneId = "w1:p1", name = "xf-63c7b81c19ce", session = "default"),
                HerdrAgent(paneId = "w2:p1", session = "work"),
            ),
        )
        // The script runs inside the login shell's own quotes.
        fun inScript(text: String) = text.replace("'", "'\\''")
        assertTrue(command.contains(inScript("echo 'xf-screen default/w1:p1'; 'herdr' 'agent' 'read' 'xf-63c7b81c19ce' '--source' 'visible' '--lines' '24' </dev/null 2>&1")))
        assertTrue(command.contains(inScript("echo 'xf-screen work/w2:p1'; 'herdr' '--session' 'work' 'agent' 'read' 'w2:p1'")))
        assertTrue(command.endsWith("; echo xf-done'"))
    }

    @Test
    fun theCycleHasEveryModeTheMenuOffers() {
        assertEquals(AgentStartOptions.MODES.toSet(), ClaudeScreens.MODE_CYCLE.toSet())
    }

    /** The working line is on the screen only (2.1.327, read off a live pane). */
    @Test
    fun theWorkingLineOverTheBoxIsReadAsTheTerminalShowsIt() {
        val rule = "─".repeat(60)
        val screen = listOf(
            "● Reading the log.",
            "",
            "✽ Processing… (25m 7s · ↓ 105.6k tokens · thinking with xhigh effort)",
            "  ⎿  Tip: Use /rewind to go back to an earlier point",
            "                                   Update available · run mise upgrade claude",
            rule,
            "❯ ",
            rule,
            "  ⏵⏵ bypass permissions on · 1 shell · esc to interrupt · ↓ to manage",
        ).joinToString("\n")
        val activity = ClaudeScreens.activity(screen)
        assertNotNull(activity)
        activity!!
        assertEquals("✽ Processing…", activity.verb)
        assertEquals(25 * 60 + 7, activity.elapsed)
        assertEquals(listOf("↓ 105.6k tokens", "thinking with xhigh effort"), activity.details)
        assertEquals(listOf("⎿  Tip: Use /rewind to go back to an earlier point", "Update available · run mise upgrade claude"), activity.notes)
        assertEquals("✽ Processing… (25m 7s · ↓ 105.6k tokens · thinking with xhigh effort)", activity.line())
        // It ticks on between reads, as the terminal's does.
        assertEquals("✽ Processing… (26m 2s · ↓ 105.6k tokens · thinking with xhigh effort)", activity.line(55))

        // A turn's end line is not a working line, nor is an answer further up.
        val idle = listOf("✻ Worked for 5s · done 6:06 PM", rule, "❯ ", rule).joinToString("\n")
        assertNull(ClaudeScreens.activity(idle))
        assertEquals(3725, ClaudeScreens.seconds("1h 2m 5s"))
        assertNull(ClaudeScreens.seconds("↓ 9.2k tokens"))

        // What the terminal draws under the call in progress shows with it;
        // what is around the box shows when the title is tapped.
        val running = listOf(
            "● Agent(Check the docs)",
            "  ⎿  Bash(ls docs)",
            "     Read(docs/api.md)",
            "     +12 more tool uses (ctrl+o to expand)",
            "",
            "✻ Cooking… (1m 2s · ↓ 3.1k tokens)",
            "                                   Update available · run mise upgrade claude",
            rule,
            "❯ ",
            rule,
            "  Opus 5.5 xhigh │ ~/Work/app │  main",
            "  ⏵⏵ bypass permissions on · 1 shell · ↓ to manage",
            "",
            "  ◯ general-purpose  Reading the docs      16m 41s · ↓ 229.7k tokens",
        ).joinToString("\n")
        val inFlight = ClaudeScreens.activity(running)
        assertNotNull(inFlight)
        assertEquals(listOf("⎿  Bash(ls docs)", "Read(docs/api.md)", "+12 more tool uses (ctrl+o to expand)"), inFlight!!.progress)
        assertEquals("an answer over the working line is not a call in progress", emptyList<String>(), activity.progress)
        assertEquals(
            listOf(
                "Update available · run mise upgrade claude",
                "  Opus 5.5 xhigh │ ~/Work/app │  main",
                "  ⏵⏵ bypass permissions on · 1 shell · ↓ to manage",
                "  ◯ general-purpose  Reading the docs      16m 41s · ↓ 229.7k tokens",
            ),
            ClaudeScreens.statusLines(running),
        )
        assertNull(ClaudeScreens.statusLines("Do you want to proceed?\n ❯ 1. Yes"))

        // Codex's status line, with what it thinks about in place of "Working".
        val codex = listOf("• Reading the change log (1m 05s • esc to interrupt) · 2 background terminals", "", "› Ask Codex", "  gpt-5.6 high · 80% context left").joinToString("\n")
        val working = CodexScreens.activity(codex)
        assertNotNull(working)
        working!!
        assertEquals("• Reading the change log", working.verb)
        assertEquals("• Reading the change log (1m 05s • esc to interrupt) · 2 background terminals", working.line())
        assertEquals("• Reading the change log (1h 01m 05s • esc to interrupt) · 2 background terminals", working.line(3600))
        assertNull(CodexScreens.activity("› Ask Codex\n  gpt-5.6 high · 80% context left"))
        assertEquals(
            listOf("gpt-5.6 high · 80% context left · ~/app", "Pursuing goal (12m)"),
            CodexScreens.statusLines("• Done.\n\n› Ask Codex\n\n  gpt-5.6 high · 80% context left · ~/app\n  Pursuing goal (12m)"),
        )
    }
}
