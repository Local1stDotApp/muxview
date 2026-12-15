package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/CodexParityTests.swift`: what Claude Code had fixed,
 * checked on Codex CLI 0.169 (its input box before a message, its pickers
 * Herdr reads as idle, its background terminals, `/new`, idle tabs, and
 * compactions and plans in the log). Screens as `herdr agent read` printed
 * them on 2026-11-15 (a lab session, not anyone's own).
 */
class CodexParityTest {
    private val esc = "\u001B"
    private val band = "$esc[0m$esc[48;2;30;30;30m"
    private val footer = "  $esc[0m$esc[38;2;246;226;183mGPT-6-Luna max$esc[0m$esc[38;2;117;117;117m · $esc[0m$esc[38;2;171;223;167m~" +
        "$esc[0m$esc[38;2;117;117;117m · $esc[0m$esc[38;2;235;160;172mStart$esc[0m\r"
    private val shortcuts = "  $esc[0m$esc[1m$esc[38;2;138;138;138m←$esc[0m$esc[38;2;117;117;117m for agents · " +
        "$esc[0m$esc[1m$esc[38;2;138;138;138m?$esc[0m$esc[38;2;117;117;117m for shortcuts$esc[0m"
    private val hint = "$esc[0m$esc[2m$esc[48;2;30;30;30mAsk Codex to do anything"

    /** Codex's screen with [box] as its input box lines, read with `--format ansi`. */
    private fun screen(box: List<String>, above: List<String> = emptyList()): String {
        val prompt = "$esc[0m$esc[1m$esc[38;2;238;172;76m$esc[48;2;30;30;30m›$esc[0m$band "
        val lines = mutableListOf("• resumed\r", "\r", "  Worked for 2s • 10:49 AM\r", "\r")
        lines += above
        lines += band + " ".repeat(40) + "$esc[0m\r"
        lines += prompt + box[0] + "$esc[0m\r"
        lines += box.drop(1).map { "$band  $it$esc[0m\r" }
        lines += listOf(band + " ".repeat(40) + "$esc[0m\r", footer, shortcuts)
        return lines.joinToString("\n")
    }

    @Test
    fun aMessageAboveIsNotTheBox() {
        val screen = screen(listOf(hint), above = listOf("› Reply with only the word started.\r", "\r"))
        assertEquals(true, CodexScreens.inputBox(screen)?.isEmpty)
    }

    @Test
    fun backgroundTerminalsOverTheBox() {
        val screen = ClaudeInputBox.plainText(
            screen(listOf(hint), above = listOf("  1 background terminal running · /ps to view · /stop to close\r", "\r", "\r")),
        )
        assertEquals(1, CodexScreens.backgroundTerminals(screen))
        assertEquals(3, CodexScreens.backgroundTerminals(screen.replace("1 background terminal running", "3 background terminals running")))
        assertEquals(0, CodexScreens.backgroundTerminals(ClaudeInputBox.plainText(screen(listOf(hint)))))
        assertNull("no box under a picker", CodexScreens.backgroundTerminals(planPicker))
    }

    /** After a plan Codex asks this with Herdr calling it idle; a digit answers it. */
    private val planPicker = """
          ## Assumptions

          • Use the filename hello.sh.


          Worked for 26s • 11:02 AM


          Implement this plan?


        › 1. Yes, implement this plan          Switch to Default and start coding
          2. Yes, clear context and implement  Start a fresh thread (current context: 2% used)
          3. No, stay in Plan mode             Continue planning with the model

          enter select · esc back
    """.trimIndent()

    /** Its question tool; Herdr reads this one as blocked. */
    private val question = """
        › I want a tiny plan for a hello-world script. Before planning, ask me exactly one multiple-choice question with your
          question tool: should it be Python or Bash?



          Question 1/1 (1 unanswered)
          Should the hello-world script be Python or Bash?

          › 1. Python             Use a Python script that prints Hello, world!.
            2. Bash               Use a Bash script that prints Hello, world!.
            3. None of the above  Optionally, add details in notes (tab)

          tab to add notes | enter to submit answer | esc to interrupt
    """.trimIndent()

    @Test
    fun aPickerAfterAPlanIsAQuestion() {
        val dialog = CodexScreens.dialog(planPicker)!!
        assertTrue(dialog.startsWith("  Implement this plan?"))
        assertTrue(dialog.endsWith("enter select · esc back"))
        assertFalse("the plan stays in the conversation", dialog.contains("hello.sh"))
        assertEquals(listOf("1", "2", "3"), AgentScreenText.choiceKeys(dialog))
        assertTrue(CodexNewSession.startsFresh(dialog, "2"))
        assertFalse(CodexNewSession.startsFresh(dialog, "1"))
        assertFalse(CodexNewSession.startsFresh(dialog, "3"))
        val look = CodexScreens.look(planPicker)
        assertNotNull(look.dialog)
        assertNull(look.footer)
        assertNull(look.background)
    }

    /** Codex 0.173's folder trust question, as `herdr agent read` printed it. */
    private val trustFolder = "\n" + """
          Folder access
          /home/dev/code/probe

          Trust this folder? Codex can read, edit, and run files here, subject to your permission settings. Folder settings
          can run code automatically, even without a model request. Continue only if you trust these files. Your trust
          decision will be saved.

        › 1. Trust and continue
          2. Back to Agent Command Center

          enter continue · esc back
    """.trimIndent()

    /** Codex 0.173 asks this after `/new` in a Git folder, before the new conversation starts; its digits work. */
    private val newWorktree = """
        › Reply with only the word switched.

        • switched

          Worked for 4s • 4:49 PM


          Where should the new conversation run?


        › 1. Use current Git worktree  Keep using the current working directory
          2. Create new Git worktree   Create a separate checkout of this repository in another directory

          enter select · esc back
    """.trimIndent()

    @Test
    fun theQuestionToolStartsAtItsQuestion() {
        val dialog = CodexScreens.dialog(question)!!
        assertTrue(dialog.startsWith("  Question 1/1 (1 unanswered)\n  Should the hello-world script be Python or Bash?"))
        assertFalse("the person's own message is not part of it", dialog.contains("I want a tiny plan"))
        assertEquals(listOf("1", "2", "3"), AgentScreenText.choiceKeys(dialog))
    }

    @Test
    fun theBoxIsNoQuestion() {
        val screen = ClaudeInputBox.plainText(screen(listOf(hint), above = listOf("› 1. not a picker\r")))
        assertNull(CodexScreens.dialog(screen))
        val look = CodexScreens.look(screen)
        assertNull(look.dialog)
        assertEquals(0, look.background)
        assertEquals("max", look.footer?.effort)
    }

    @Test
    fun aWaitingCodexShowsAsWaiting() {
        val agent = HerdrAgent(paneId = "w1:p1", name = "xf-1", agent = "codex", status = HerdrAgentStatus.IDLE, sessionId = "s", session = "default")
        assertEquals(HerdrAgentStatus.BLOCKED, agent.withStatus(HerdrAgentStatus.BLOCKED).status)
        assertEquals("s", agent.withStatus(HerdrAgentStatus.BLOCKED).sessionId)
        assertNull(agent.withoutSession().sessionId)
        assertEquals(agent.id, agent.withoutSession().id)
    }

    @Test
    fun commandsThatStartANewConversation() {
        assertTrue(CodexNewSession.starts("/new"))
        assertTrue(CodexNewSession.starts("  /clear "))
        assertTrue(CodexNewSession.starts("/fork"))
        assertFalse(CodexNewSession.starts("/newer"))
        assertFalse(CodexNewSession.starts("please /new"))
        assertFalse(CodexNewSession.starts("/compact"))
    }

    @Test
    fun aThreadIdCarriesItsStartTime() {
        // session_meta said 2026-11-15T02:59:06.155Z for this thread.
        assertEquals(1_794_711_546.142, CodexNewSession.startTime("01a1dd24-e91e-7f12-ae40-37f91de268ee")!!, 0.5)
        assertNull("a v4 id has no time", CodexNewSession.startTime("7a1c2e90-3b4d-4c5e-8f90-0123456789ab"))
    }

    private val codexHome = AgentHome(AgentKind.CODEX, "/home/me/.codex", true)
    private val now = 1_800_000_000L

    @Test
    fun compactionsInTheLog() {
        val log = listOf(
            """{"timestamp":"2026-11-15T02:59:52.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t1"}}""",
            """{"timestamp":"2026-11-15T02:59:52.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Start sleep 150"}]}}""",
            """{"timestamp":"2026-11-15T02:59:55.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"started"}]}}""",
            """{"timestamp":"2026-11-15T03:00:48.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t2"}}""",
            """{"timestamp":"2026-11-15T03:00:54.000Z","type":"compacted","payload":{"message":"","replacement_history":[{"type":"message","role":"user","content":[{"type":"input_text","text":"Start sleep 150"}]},{"type":"compaction"}]}}""",
            """{"timestamp":"2026-11-15T03:01:00.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t3"}}""",
            """{"timestamp":"2026-11-15T03:01:00.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Go on"}]}}""",
            """{"timestamp":"2026-11-15T03:05:00.000Z","type":"compacted","payload":{"message":"Summary of the work so far."}}""",
            """{"timestamp":"2026-11-15T03:05:09.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"<proposed_plan>\n# Tiny Bash Hello World Script\n\n## Summary\nCreate `hello.sh`.\n</proposed_plan>"}]}}""",
        ).joinToString("\n")
        val kind = SessionTranscript.Entry.Kind.Compacted(automatic = false)
        assertEquals(
            listOf(
                SessionTranscript.Entry(SessionTranscript.Entry.Kind.User, "Start sleep 150"),
                SessionTranscript.Entry(SessionTranscript.Entry.Kind.Assistant, "started"),
                SessionTranscript.Entry(kind, ""),
                SessionTranscript.Entry(SessionTranscript.Entry.Kind.User, "Go on"),
                SessionTranscript.Entry(SessionTranscript.Entry.Kind.Compacted(automatic = true), "Summary of the work so far."),
                SessionTranscript.Entry(SessionTranscript.Entry.Kind.Assistant, "# Tiny Bash Hello World Script\n\n## Summary\nCreate `hello.sh`."),
            ),
            SessionTranscript.parse(log)!!.entries,
        )
    }
}
