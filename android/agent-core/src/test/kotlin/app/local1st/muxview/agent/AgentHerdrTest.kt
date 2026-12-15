package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/AgentHerdrTests.swift`.
 * Replies captured from Herdr 0.9.5 running Claude Code 2.1.322 (2026-11-12).
 */
class AgentHerdrTest {
    // Commands

    @Test
    fun modelIdsReadAsPeopleSayThem() {
        assertEquals("Opus 5.5", AgentModelName.display("claude-opus-5-5"))
        assertEquals("Sonnet 4.5", AgentModelName.display("claude-sonnet-4-5-20250929"))
        assertEquals("Sonnet 3.5", AgentModelName.display("claude-3-5-sonnet-20241022"))
        assertEquals("Opus 4", AgentModelName.display("claude-opus-4"))
        assertEquals("Fable 5.2 (1M)", AgentModelName.display("claude-fable-5-2[1m]"))
        assertEquals("claude-mythos-preview", AgentModelName.display("claude-mythos-preview"))
        assertEquals("gpt-5-codex", AgentModelName.display("gpt-5-codex"))
    }

    @Test
    fun sessionNameIsSanitized() {
        assertEquals(false, HerdrCLI(session = "x; rm -rf ~").session.contains(";"))
        assertEquals("default", HerdrCLI(session = "").session)
        assertEquals("default", HerdrCLI().session)
        // What the Swift gives for the same names.
        assertEquals("xrm-rf", HerdrCLI(session = "x; rm -rf ~").session)
        assertEquals("my-session", HerdrCLI(session = "My--Session__").session)
        assertEquals("a".repeat(31) + "-", HerdrCLI(session = "a".repeat(31) + "--b").session)
        assertEquals("日本語セッション", HerdrCLI(session = "日本語 セッション").session)
        assertEquals(HerdrCLI(session = "XFiles"), HerdrCLI(session = "xfiles"))
    }

    @Test
    fun aLongDialogOpensAtItsQuestion() {
        // Claude Code's overwrite question under its diff; the dashed
        // separator above the question became a blank line.
        val edit = (listOf("Overwrite file", "src/theme/tokens.ts") + (29..50).map { "$it +  line $it" } + listOf(
            "", "Do you want to overwrite tokens.ts?", "❯ 1. Yes",
            "  2. Yes, and switch to accept edits for this session (shift+tab)", "  3. No", "",
            "Esc to cancel · Tab to amend",
        )).joinToString("\n")
        assertEquals(25, AgentScreenText.questionLine(edit))
        // AskUserQuestion: a question over two lines, a header above it.
        val ask = listOf(
            "☐ Logo source", "", "│ Where should the rows get their logos? (Every option keeps",
            "│ today's generic icons as the fallback.)", "", "❯ 1. Server first, then web (Recommended)",
            "  2. Only from the server",
        ).joinToString("\n")
        assertEquals(2, AgentScreenText.questionLine(ask))
        // No blank line above the question: at most four lines of it.
        val tight = listOf(
            "Edit file", "Sources/Map/TileCache.swift", "12 -  let capacity = 200 * MB",
            "12 +  let capacity = 500 * MB", "Do you want to make this edit to TileCache.swift?", "❯ 1. Yes",
        ).joinToString("\n")
        assertEquals(1, AgentScreenText.questionLine(tight))
        assertNull(AgentScreenText.questionLine("Esc to interrupt"))
    }

    // Screen

    @Test
    fun aPaneTitleThatIsOnlyTheCommandIsNotASessionTitle() {
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "claude", title = "claude").sessionTitle)
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "claude", title = "Claude Code").sessionTitle)
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "codex", title = " Codex ").sessionTitle)
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "claude", title = "").sessionTitle)
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "claude").sessionTitle)
        assertEquals(
            "Hello.txt file creation",
            HerdrAgent(paneId = "w1:p1", agent = "claude", title = "Hello.txt file creation").sessionTitle,
        )
    }

    // Kotlin only: text handling Swift gets from Foundation
}
