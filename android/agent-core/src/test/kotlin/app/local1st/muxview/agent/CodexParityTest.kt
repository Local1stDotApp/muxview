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
    fun emptyBoxShowsItsHint() {
        assertTrue(CodexScreens.inputBox(screen(listOf(hint)))!!.isEmpty)
        assertEquals(true, CodexScreens.inputIsEmpty(screen(listOf(hint))))
    }

    /** Codex 0.173 wraps a long thread name onto a line under the footer; the footer is no part of the box above it. */
    @Test
    fun aWrappedThreadNameStaysOutOfTheBox() {
        val rest = "\n  $esc[0m$esc[38;2;235;160;172mstatus line$esc[0m\r"
        val empty = screen(listOf(hint)).replace(footer, footer + rest)
        assertEquals(true, CodexScreens.inputIsEmpty(empty))
        val typed = screen(listOf("words typed at the desk")).replace(footer, footer + rest)
        assertEquals("words typed at the desk", CodexScreens.inputBox(typed)!!.text)
    }

    @Test
    fun textLeftInTheBoxOverSeveralLines() {
        val screen = screen(listOf("leftover words here", "second line", "third line that wraps", "around the edge"))
        val box = CodexScreens.inputBox(screen)!!
        assertEquals("leftover words here\nsecond line\nthird line that wraps\naround the edge", box.text)
        assertEquals(4, box.lines)
        assertEquals(listOf("ctrl+e") + List(4) { listOf("ctrl+u", "backspace") }.flatten() + "ctrl+u", box.clearingKeys)
        assertEquals(false, CodexScreens.inputIsEmpty(screen))
        assertEquals("GPT-6-Luna", CodexScreens.footer(ClaudeInputBox.plainText(screen))?.model)
    }

    @Test
    fun aPasteShowsAsAStandIn() {
        val box = CodexScreens.inputBox(screen(listOf("Fix this: [Pasted Content 1520 chars]")))!!
        assertTrue(box.hasStandIns)
        assertTrue(box.shows("Fix this: " + "x".repeat(1520)))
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
    fun theWorktreeQuestionAfterNewTakesDigits() {
        val dialog = CodexScreens.dialog(newWorktree)!!
        assertTrue(dialog, dialog.startsWith("  Where should the new conversation run?"))
        assertFalse("the conversation stays out of the card", dialog.contains("switched"))
        assertEquals(listOf("1", "2"), AgentScreenText.choiceKeys(dialog))
        assertFalse(CodexScreens.picksWithArrows(dialog))
        assertEquals(listOf("1"), AgentScreens.keysPressed("1", AgentKind.CODEX, dialog))
        assertNull("no box while it asks", CodexScreens.footer(newWorktree))
    }

    @Test
    fun theFolderTrustQuestionIsAnsweredWithTheArrows() {
        val dialog = AgentScreens.dialog(AgentKind.CODEX, trustFolder)
        assertTrue(dialog, dialog.contains("Trust this folder?"))
        assertEquals(listOf("1", "2", "esc", "enter"), AgentScreens.dialogKeys(AgentKind.CODEX, dialog).map { it.second })
        // A digit does nothing there: the arrows move to the choice, Enter picks it.
        assertTrue(CodexScreens.picksWithArrows(dialog))
        assertEquals(listOf("enter"), AgentScreens.keysPressed("1", AgentKind.CODEX, dialog))
        assertEquals(listOf("down", "enter"), AgentScreens.keysPressed("2", AgentKind.CODEX, dialog))
        val moved = dialog.replace("› 1. Trust", "  1. Trust").replace("  2. Back", "› 2. Back")
        assertEquals(2, AgentScreenText.markedChoice(moved))
        assertEquals(listOf("up", "enter"), AgentScreens.keysPressed("1", AgentKind.CODEX, moved))
        assertEquals(listOf("esc"), AgentScreens.keysPressed("esc", AgentKind.CODEX, dialog))
        assertEquals(listOf("1"), AgentScreens.keysPressed("1", AgentKind.CLAUDE, dialog))
        // The plan picker, approvals and questions take their digits as before.
        val plan = CodexScreens.dialog(planPicker)!!
        assertFalse(CodexScreens.picksWithArrows(plan))
        assertEquals(listOf("2"), AgentScreens.keysPressed("2", AgentKind.CODEX, plan))
        assertEquals(listOf("1"), AgentScreens.keysPressed("1", AgentKind.CODEX, CodexScreens.dialog(question)!!))
    }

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

    @Test
    fun theNewLogIsAThreadBegunSinceTheNew() {
        val output = """
            xf-now 1794711600
            ==> sessions/2026/11/15/rollout-2026-11-15T10-44-15-01a1dd17-52ad-7150-b511-81d6287dc57f.jsonl <==
            "cwd":"/Users/Shared/codexlab"
            ==> sessions/2026/11/15/rollout-2026-11-15T10-59-06-01a1dd24-e91e-7f12-ae40-37f91de268ee.jsonl <==
            "cwd":"/Users/Shared/codexlab"
            ==> sessions/2026/11/15/rollout-2026-11-15T09-34-16-01a1dcd7-3e33-7e01-885c-0d685d605302.jsonl <==
            "cwd":"/Users/Shared/codexlab"
            xf-done
        """.trimIndent()
        val index = AgentSessionScan.parseCodexIndex(output)!!
        assertEquals(1_794_711_600.0, AgentSessionScan.serverNow(output)!!, 0.0)
        val new = "01a1dd24-e91e-7f12-ae40-37f91de268ee"
        val old = "01a1dd17-52ad-7150-b511-81d6287dc57f"
        assertEquals(new, AgentSessionScan.newCodexSession(index, "/Users/Shared/codexlab", setOf(old), 1_794_711_540.0))
        assertNull("the 09:34 thread began before the /new", AgentSessionScan.newCodexSession(index, "/Users/Shared/codexlab", setOf(old, new), 1_794_711_540.0))
        assertEquals("01a1dcd7-3e33-7e01-885c-0d685d605302", AgentSessionScan.newCodexSession(index, "/Users/Shared/codexlab", setOf(old, new)))
        assertTrue(AgentSessionScan.codexRecentCommand(AgentHome(AgentKind.CODEX, "/h/.codex", true), 3).contains("xf-now"))
    }

    @Test
    fun aMessageIsLookedForInTheOtherLogs() {
        assertEquals("Reply with only the word phone.", CodexNewSession.needle("Reply with only the word phone.\nsecond line"))
        assertNull("cut at a quote, too short", CodexNewSession.needle("Rename \"a\" to b and more words"))
        assertEquals("Fix the build in apps/web", CodexNewSession.needle("Fix the build in apps/web \"now\""))
        assertNull("too short to tell apart", CodexNewSession.needle("ok"))
        val command = CodexNewSession.holdingCommand(AgentHome(AgentKind.CODEX, "/h/.codex", true), "it's here", 10)
        assertTrue(command, command.contains("grep -F -- ") && command.contains("s here"))
        assertTrue(command.contains("-mmin -10"))
        assertTrue(command.contains("xf-now"))
    }

    @Test
    fun theLogThatTookTheMessageNow() {
        val output = """
            xf-now 1794715740
            ==> sessions/2026/11/15/rollout-2026-11-15T11-52-16-01a1dd55-960c-7792-aec6-391cb99f3bc3.jsonl <==
            "timestamp":"2026-11-15T04:03:31.000Z"
            "cwd":"/Users/Shared/codexlab"
            ==> sessions/2026/11/15/rollout-2026-11-15T12-08-17-01a1dd64-42d8-78b0-81bb-aeaf69d5c667.jsonl <==
            "timestamp":"2026-11-15T04:08:47.000Z"
            "cwd":"/Users/Shared/codexlab"
            ==> sessions/2026/11/15/rollout-2026-11-15T12-08-30-01a1dd64-5555-7555-8555-555555555555.jsonl <==
            "timestamp":"2026-11-15T04:08:50.000Z"
            "cwd":"/Users/Shared/elsewhere"
            xf-done
        """.trimIndent()
        assertEquals("01a1dd64-42d8-78b0-81bb-aeaf69d5c667", CodexNewSession.parseHolding(output, "/Users/Shared/codexlab", emptySet(), 15.0))
        assertNull(
            "the 04:03 match is older than the message",
            CodexNewSession.parseHolding(output, "/Users/Shared/codexlab", setOf("01a1dd64-42d8-78b0-81bb-aeaf69d5c667"), 15.0),
        )
        assertNull("no server time", CodexNewSession.parseHolding("xf-done\n", "/x", emptySet(), 5.0))
    }

    private val codexHome = AgentHome(AgentKind.CODEX, "/home/me/.codex", true)
    private val now = 1_800_000_000L

    @Test
    fun codexTabsAreLookedAtFromTheCodexHome() {
        val codex = HerdrAgent(paneId = "w1:p1", name = "xf-1", agent = "codex", status = HerdrAgentStatus.IDLE, sessionId = "c", session = "default")
        val claude = HerdrAgent(paneId = "w1:p2", name = "xf-2", agent = "claude", status = HerdrAgentStatus.IDLE, sessionId = "d", session = "default")
        assertEquals(listOf(codex), AgentIdleTabs.candidates(listOf(codex, claude), kind = AgentKind.CODEX))
        assertEquals(listOf(claude), AgentIdleTabs.candidates(listOf(codex, claude)))
        assertTrue(AgentIdleTabs.moved(listOf(codex), emptyMap(), emptySet()).isEmpty())
    }

    @Test
    fun codexLogsAndTheConversationsAfterThem() {
        val command = AgentIdleTabs.logCommand(codexHome, listOf("01A1DD17-52ad-7150-b511-81d6287dc57f", "../x"))
        assertTrue(command.contains("sessions/*/*/*/rollout-*-01a1dd17-52ad-7150-b511-81d6287dc57f.jsonl"))
        assertFalse(command.contains("../x"))
        assertFalse("no token counts for Codex", command.contains("input_tokens"))

        val output = """
            xf-log 01a1dd17-52ad-7150-b511-81d6287dc57f 1794710655 1794711502
            xf-sib rollout-2026-11-15T10-59-06-01a1dd24-e91e-7f12-ae40-37f91de268ee.jsonl 1794711557 1794711654
            xf-done
        """.trimIndent()
        val logs = AgentIdleTabs.parseLogs(output, AgentKind.CODEX)!!
        val log = logs["01a1dd17-52ad-7150-b511-81d6287dc57f"]!!
        assertEquals(AgentKind.CODEX, log.kind)
        assertEquals(listOf("01a1dd24-e91e-7f12-ae40-37f91de268ee"), log.cleared.map { it.id })
        // A /new at the desk: the pane goes on in the new log, which keeps the tab.
        assertEquals("01a1dd24-e91e-7f12-ae40-37f91de268ee", AgentIdleTabs.current(log, emptySet()).id)
        assertFalse(AgentIdleTabs.isIdle(log, emptySet(), 1_794_711_654 + 1_800))
        assertTrue(AgentIdleTabs.isIdle(log, emptySet(), 1_794_711_654 + 3_700))
        assertEquals(
            "another agent runs it",
            "01a1dd17-52ad-7150-b511-81d6287dc57f",
            AgentIdleTabs.current(log, setOf("01a1dd24-e91e-7f12-ae40-37f91de268ee")).id,
        )
        val before = AgentIdleTabs.Log(
            log.file,
            listOf(AgentIdleTabs.LogFile("e", log.file.modified - 600, now, null)),
            AgentKind.CODEX,
        )
        assertEquals(log.file.id, AgentIdleTabs.current(before, emptySet()).id)
    }

    @Test
    fun anIdleCodexTabClosesOnlyWithAnEmptyBoxAndNothingRunning() {
        val agent = HerdrAgent(paneId = "w1:p1", name = "xf-1", agent = "codex", status = HerdrAgentStatus.IDLE, sessionId = "c", session = "default")
        val hourAgo = AgentIdleTabs.Log(AgentIdleTabs.LogFile("c", modified = now - 3_700, contextTokens = null), kind = AgentKind.CODEX)
        fun closes(screen: String, log: AgentIdleTabs.Log = hourAgo) =
            AgentIdleTabs.closable(listOf(agent), mapOf("c" to log), mapOf(agent.id to screen), nowSeconds = now).isNotEmpty()
        assertTrue(closes(screen(listOf(hint))))
        assertFalse("a draft keeps it", closes(screen(listOf("half a message"))))
        assertFalse(closes(screen(listOf(hint), above = listOf("  1 background terminal running · /ps to view · /stop to close\r"))))
        assertFalse("a picker keeps it", closes(planPicker))
        assertFalse(closes(screen(listOf(hint)), AgentIdleTabs.Log(AgentIdleTabs.LogFile("c", modified = now - 1_800, contextTokens = null), kind = AgentKind.CODEX)))
    }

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
