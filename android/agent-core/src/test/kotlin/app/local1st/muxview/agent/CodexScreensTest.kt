package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/CodexScreensTests.swift`: Codex CLI 0.169's screens,
 * as `herdr agent read --source visible` printed them on 2026-11-15 (a lab
 * session, not anyone's own).
 */
class CodexScreensTest {
    private val idle = """
        › Ask Codex to do anything

          GPT-6-Luna default · ~ · Check example.com status
          ← for agents · ? for shortcuts
    """.trimIndent()

    private val plan = """
        › Ask Codex to do anything

          GPT-6-Luna medium · ~ · Check example.com status
          ← for agents · ? for shortcuts                                                             Plan mode (⇧tab to cycle)
    """.trimIndent()

    private val modelList = """
          Select Model and Effort


        › 1. GPT-6-Luna (current)  Fast and affordable model for easier tasks.
          2. GPT-5.6-Terra         Older balanced model for straightforward work.
          3. GPT-5.6-Luna          Older fast and efficient model.

          enter select · esc back
    """.trimIndent()

    private val reasoning = """
          Select Reasoning Level for GPT-6-Luna


          1. Low                   Fast responses with lighter reasoning
          2. Medium (default)      Balances speed and reasoning depth for everyday tasks
          3. High                  Greater reasoning depth for complex problems
        › 4. Extra high (current)  Extra high reasoning depth for complex problems
          5. More reasoning…       Max consumes usage limits faster

          enter default · s session · esc back
    """.trimIndent()

    private val reasoningOnMore = """
          Select Reasoning Level for GPT-6-Luna


          1. Low                   Fast responses with lighter reasoning
          2. Medium (default)      Balances speed and reasoning depth for everyday tasks
          3. High                  Greater reasoning depth for complex problems
          4. Extra high (current)  Extra high reasoning depth for complex problems
        › 5. More reasoning…       Max consumes usage limits faster

          enter select · esc back
    """.trimIndent()

    private val advanced = """
          Advanced Reasoning
          ⚠ Consumes usage limits faster


        › 1. Max  For difficult problems when quality matters more than speed · higher usage

          enter default · s session · esc back
    """.trimIndent()

    private val permissions = """
          Update Model Permissions


        › 1. Ask for approval (current)  Read and edit workspace files and run commands, with approval required for internet
                                         access or edits outside the workspace
          2. Approve for me              Only ask for actions detected as potentially unsafe
          3. Full Access                 Use with caution: Codex can edit files outside this workspace and access the internet
                                         without approval
          4. Read Only                   Read workspace files, with approval required for edits or internet access

          enter select · esc back
    """.trimIndent()

    private val fullAccessQuestion = """
          Worked for 4s • 6:38   Exercise caution when enabling full access. This significantly
                                 increases the risk of data loss, leaks, or unexpected behavior.
        • Model changed to gpt-

        • Model changed to gpt-› 1. Yes, continue anyway  Apply full access for this session
                                 2. Cancel                Go back without enabling full access
        • Model changed to gpt-
                                 enter select · esc back











        › Ask Codex to do anything

          GPT-6-Luna xhigh · ~ · Check example.com status
    """.trimIndent()

    private val otherModel = """
          Select Reasoning Level for GPT-5.6-Terra


          1. Low               Fast responses with lighter reasoning
        › 2. Medium (default)  Balances speed and reasoning depth for everyday tasks
          3. High              Greater reasoning depth for complex problems
          4. Extra high        Extra high reasoning depth for complex problems
          5. More reasoning…   Max and Ultra consume usage limits faster

          enter default · s session · esc back
    """.trimIndent()

    @Test
    fun footerNamesModelEffortAndPlan() {
        assertEquals(
            "\"default\" is Codex's own effort",
            CodexScreens.Footer(model = "GPT-6-Luna", effort = null, plan = false),
            CodexScreens.footer(idle),
        )
        assertEquals(CodexScreens.Footer(model = "GPT-6-Luna", effort = "medium", plan = true), CodexScreens.footer(plan))
        val high = idle.replace("GPT-6-Luna default", "GPT-6-Luna xhigh")
        assertEquals("xhigh", CodexScreens.footer(high)?.effort)
        // No box while a picker is up.
        assertNull(CodexScreens.footer(modelList))
        assertNull(CodexScreens.footer(permissions))
    }

    /*
     * Codex 0.173, as `herdr agent read` printed it on 2026-12-03 (a lab
     * session): a long thread name wraps onto a line under the footer, and
     * Plan mode sits at the end of the shortcuts line.
     */
    private val wrapped = """
        › Ask Codex to do anything

          GPT-6-Luna max · ~/code/probe · Request curl
          status line
          ← for agents · ? for shortcuts
    """.trimIndent()

    private val wrappedPlan = """
        › Ask Codex to do anything

          GPT-6-Luna medium · ~/code/probe · Request curl
          status line
          ← for agents         Plan mode (⇧tab to cycle)
    """.trimIndent()

    /** For about 2.5 s after a switch Codex 0.173 shows the new effort big where the footer was. */
    private val effortBanner = "\n" + """
        › Ask Codex to do anything

                               M A X
          ← for agents · ? for shortcuts
    """.trimIndent()

    @Test
    fun footerOverAWrappedThreadName() {
        assertEquals(CodexScreens.Footer(model = "GPT-6-Luna", effort = "max", plan = false), CodexScreens.footer(wrapped))
        assertEquals(CodexScreens.Footer(model = "GPT-6-Luna", effort = "medium", plan = true), CodexScreens.footer(wrappedPlan))
        // The shortcuts line is never the footer: no footer while the banner stands.
        assertNull(CodexScreens.footer(effortBanner))
        // A wrapped line with a dot of its own is not the footer either.
        val dotted = wrapped.replace("  status line", "  status · line")
        assertEquals("max", CodexScreens.footer(dotted)?.effort)
        // A thread name that says "Plan mode" is not Plan mode.
        val named = wrapped.replace("  status line", "  Plan mode copy")
        assertEquals(false, CodexScreens.footer(named)?.plan)
    }

    @Test
    fun aMessageInTheConversationIsNotTheBox() {
        // Codex shows the person's messages with the same mark as its box.
        val screen = "› What does this project do?\n\n• A shipments API.\n" + idle
        assertEquals("GPT-6-Luna", CodexScreens.footer(screen)?.model)
        // Only the bottom of the screen holds the box: a message higher up
        // with a dotted line under it is not it (a picker is up below).
        assertNull(CodexScreens.footer("› What does this project do?\n\n  Lists · books · ships\n\n" + modelList))
    }

    @Test
    fun emptyBoxShowsItsHintInDimText() {
        val footer = "\u001B[0m\u001B[48;2;30;30;30m \u001B[0m\r\n  \u001B[0m\u001B[38;2;246;226;183mGPT-6-Luna xhigh\u001B[0m\u001B[38;2;117;117;117m · \u001B[0m~\u001B[38;2;117;117;117m · \u001B[0mCheck example.com status\u001B[0m\r\n"
        val hint = "\u001B[0m\u001B[1m\u001B[48;2;30;30;30m›\u001B[0m\u001B[48;2;30;30;30m \u001B[0m\u001B[2m\u001B[48;2;30;30;30mAsk Codex to do anything\u001B[0m\u001B[48;2;30;30;30m      \u001B[0m\r\n"
        val typed = "\u001B[0m\u001B[1m\u001B[48;2;30;30;30m›\u001B[0m\u001B[48;2;30;30;30m hi      \u001B[0m\r\n"
        assertEquals(true, CodexScreens.inputIsEmpty(hint + footer))
        assertEquals(false, CodexScreens.inputIsEmpty(typed + footer))
        assertNull(CodexScreens.inputIsEmpty(modelList))
    }

    @Test
    fun modelListThenReasoningLevels() {
        val models = unwrap(CodexScreens.picker(modelList))
        assertTrue(models.isModelList)
        assertEquals(listOf("GPT-6-Luna", "GPT-5.6-Terra", "GPT-5.6-Luna"), models.rows.map { it.label })
        assertEquals(0, models.current)
        assertEquals(0, models.cursor)
        assertFalse(models.offersSessionOnly)
        assertFalse("Enter goes on to the levels", models.enterSavesDefault)

        val levels = unwrap(CodexScreens.picker(reasoning))
        assertTrue(levels.isReasoning)
        assertEquals("GPT-6-Luna", levels.reasoningModel)
        assertEquals(listOf("Low", "Medium", "High", "Extra high", "More reasoning…"), levels.rows.map { it.label })
        assertEquals(3, levels.current)
        assertEquals(3, levels.cursor)
        assertTrue(levels.rows[1].isDefault)
        assertEquals("Greater reasoning depth for complex problems", levels.rows[2].detail)
        assertEquals(mapOf(0 to "low", 1 to "medium", 2 to "high", 3 to "xhigh"), levels.levels)
        assertEquals(4, levels.moreRow)
        assertTrue(levels.offersSessionOnly)
        assertTrue("Enter would save it in config.toml", levels.enterSavesDefault)

        // On "More reasoning…" Enter opens the next step and saves nothing.
        val onMore = unwrap(CodexScreens.picker(reasoningOnMore))
        assertEquals(4, onMore.cursor)
        assertFalse(onMore.enterSavesDefault)

        val more = unwrap(CodexScreens.picker(advanced))
        assertTrue(more.isReasoning)
        assertEquals(listOf("Max"), more.rows.map { it.label })
        assertEquals(mapOf(0 to "max"), more.levels)
        assertTrue(more.offersSessionOnly)

        val other = unwrap(CodexScreens.picker(otherModel))
        assertEquals("GPT-5.6-Terra", other.reasoningModel)
        assertNull(other.current)
        assertEquals("the cursor starts on the default", 1, other.cursor)
    }

    @Test
    fun permissionPresetsWithWrappedDetails() {
        val picker = unwrap(CodexScreens.picker(permissions))
        assertTrue(picker.isPermissions)
        assertEquals(listOf("Ask for approval", "Approve for me", "Full Access", "Read Only"), picker.rows.map { it.label })
        assertEquals(0, picker.current)
        assertEquals(
            "Use with caution: Codex can edit files outside this workspace and access the internet without approval",
            picker.rows[2].detail,
        )
        assertFalse(picker.offersSessionOnly)
        assertFalse(picker.enterSavesDefault)
        // The presets XFiles knows are the rows Codex lists, by name.
        AgentStartOptions.CODEX_MODES.forEach { preset ->
            assertNotNull(preset, picker.indexOf(AgentStartOptions.codexPresetLabel(preset)!!))
        }
    }

    @Test
    fun fullAccessQuestionDrawnOverTheConversation() {
        val question = unwrap(CodexScreens.picker(fullAccessQuestion))
        assertEquals(listOf("Yes, continue anyway", "Cancel"), question.rows.map { it.label })
        assertEquals("Apply full access for this session", question.rows[0].detail)
        assertEquals(0, question.cursor)
        assertTrue(question.title, question.title.startsWith("Exercise caution when enabling full access."))
        assertTrue(question.title, question.title.endsWith("unexpected behavior."))
        assertFalse(question.isPermissions)
        assertNull("the box under it is not free", CodexScreens.footer(fullAccessQuestion))
    }

    @Test
    fun footerShowsWhatWasPicked() {
        val max = CodexScreens.Footer(model = "GPT-6-Luna", effort = "max", plan = false)
        assertTrue(CodexLiveSwitch.footerShows(max, "max", "GPT-6-Luna", isDefault = false))
        assertTrue("More reasoning names no model", CodexLiveSwitch.footerShows(max, "max", null, isDefault = false))
        assertFalse("the footer has not caught up", CodexLiveSwitch.footerShows(max, "high", null, isDefault = false))
        assertFalse(CodexLiveSwitch.footerShows(max, "max", "GPT-5.6-Terra", isDefault = false))
        val plain = CodexScreens.Footer(model = "GPT-6-Luna", effort = null, plan = false)
        assertTrue("the default reads as default", CodexLiveSwitch.footerShows(plain, "medium", null, isDefault = true))
        assertFalse(CodexLiveSwitch.footerShows(plain, "low", null, isDefault = false))
    }

    @Test
    fun movesBetweenRows() {
        assertEquals(listOf("up", "up"), CodexScreens.moves(3, 1))
        assertEquals(listOf("down", "down"), CodexScreens.moves(0, 2))
        assertEquals(emptyList<String>(), CodexScreens.moves(2, 2))
    }

    private fun <T : Any> unwrap(value: T?): T {
        assertNotNull(value)
        return value!!
    }
}
