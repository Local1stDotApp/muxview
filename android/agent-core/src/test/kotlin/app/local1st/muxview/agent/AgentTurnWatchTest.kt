package app.local1st.muxview.agent

import app.local1st.muxview.agent.AgentTurnWatch.Ending
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Port of `apple/Tests/MuxviewCoreTests/AgentTurnWatchTests.swift`. */
class AgentTurnWatchTest {

    private fun log(entries: List<Entry>, agent: SessionTranscript.Agent = SessionTranscript.Agent.CLAUDE_CODE) =
        SessionTranscript(agent, null, entries)

    private val earlier = listOf(Entry(Kind.User, "Hello"), Entry(Kind.Assistant, "Hi."))

    private val idle = HerdrAgentStatus.IDLE
    private val working = HerdrAgentStatus.WORKING

    @Test
    fun aTurnThatEndsWithItsAnswerCountsOnce() {
        var watch = AgentTurnWatch().sent("Run  the\ntests", outboxId = 1)
        watch = watch.looked(working, log(earlier))
        assertEquals(0, watch.finished)
        val answered = log(
            earlier + listOf(
                Entry(Kind.User, "Run the tests"),
                Entry(Kind.Thinking, "Which runner?"),
                Entry(Kind.Tool("Bash"), "make test"),
                Entry(Kind.ToolResult(false), "ok"),
                Entry(Kind.Assistant, "All 42 pass."),
                Entry(Kind.Turn(null), "Cooked for 9s"),
            ),
        )
        watch = watch.looked(idle, answered)
        assertEquals(1, watch.finished)
        assertNull(watch.awaiting)
        // Later looks at the same answer add nothing.
        assertEquals(1, watch.looked(idle, answered).finished)
    }

    @Test
    fun aTurnFasterThanALookCountsOnceTheLogHasTheMessage() {
        val answered = log(earlier + listOf(Entry(Kind.User, "Say hi"), Entry(Kind.Assistant, "Hi!")))
        val watch = AgentTurnWatch().sent("Say hi", outboxId = 7).looked(idle, answered, landed = setOf(7))
        assertEquals(1, watch.finished)
    }

    @Test
    fun aMessageAlreadyInTheLogWhenTheSendReturnedHasBegun() {
        val answered = log(earlier + listOf(Entry(Kind.User, "Say hi"), Entry(Kind.Assistant, "Hi!")))
        val watch = AgentTurnWatch().sent("Say hi", outboxId = 7, inLog = true).looked(HerdrAgentStatus.DONE, answered)
        assertEquals(1, watch.finished)
    }

    /** "go on" after "go on": the answer to the first is not the second's. */
    @Test
    fun theSameWordsAsTheTurnBeforeWaitForTheNewTurn() {
        val before = listOf(Entry(Kind.User, "go on"), Entry(Kind.Assistant, "Step one done."))
        var watch = AgentTurnWatch().sent("go on", outboxId = 2)
        watch = watch.looked(idle, log(before)).looked(idle, log(before))
        assertEquals(0, watch.finished)
        val after = log(before + listOf(Entry(Kind.User, "go on"), Entry(Kind.Assistant, "Step two done.")))
        assertEquals(1, watch.looked(idle, after, landed = setOf(2)).finished)
    }

    @Test
    fun stopFromTheAppDoesNotCount() {
        var watch = AgentTurnWatch().sent("Refactor the cache", outboxId = 3).looked(working, log(earlier))
        watch = watch.cancelled()
        val answered = log(earlier + listOf(Entry(Kind.User, "Refactor the cache"), Entry(Kind.Assistant, "Partly done.")))
        assertEquals(0, watch.looked(idle, answered).finished)
    }

    @Test
    fun aQuestionKeepsTheTurnGoing() {
        var watch = AgentTurnWatch().sent("Create hello.txt", outboxId = 4)
        repeat(AgentTurnWatch.RESTING_LIMIT + 2) {
            watch = watch.looked(HerdrAgentStatus.BLOCKED, log(earlier + listOf(Entry(Kind.User, "Create hello.txt"))))
        }
        assertNotNull(watch.awaiting)
        val answered = log(
            earlier + listOf(
                Entry(Kind.User, "Create hello.txt"),
                Entry(Kind.Tool("Write"), "hello.txt"),
                Entry(Kind.ToolResult(false), "1 line"),
                Entry(Kind.Assistant, "Created hello.txt."),
            ),
        )
        assertEquals(1, watch.looked(idle, answered).finished)
    }

    /**
     * Esc at the desk, or "No" to a permission prompt: Claude Code writes "[Request
     * interrupted by user for tool use]" under the refused call.
     */
    @Test
    fun aTurnStoppedAtTheDeskDoesNotCount() {
        val lines = listOf(
            """{"type":"user","message":{"role":"user","content":"Fix the crash"},"uuid":"u1"}""",
            """{"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"Looking at the log."}]},"uuid":"a1"}""",
            """{"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"rm -rf build"}}]},"uuid":"a2"}""",
            """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"The user doesn't want to proceed with this tool use."}]},"uuid":"u2"}""",
            """{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]},"uuid":"u3"}""",
        )
        val stopped = SessionTranscript.parse(lines.joinToString("\n"))!!
        assertEquals(Ending.STOPPED, AgentTurnWatch.ending(stopped, "Fix the crash"))
        val watch = AgentTurnWatch().sent("Fix the crash", outboxId = 5, inLog = true).looked(idle, stopped)
        assertNull(watch.awaiting)
        assertEquals(0, watch.finished)
    }

    /** Claude Code writes an API error as an answer of its own. */
    @Test
    fun aTurnThatEndsInAnErrorDoesNotCount() {
        val lines = listOf(
            """{"type":"user","message":{"role":"user","content":"Fix it"},"uuid":"u1"}""",
            """{"type":"assistant","isApiErrorMessage":true,"message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"API Error: 529 Overloaded"}]},"uuid":"a1"}""",
        )
        val failed = SessionTranscript.parse(lines.joinToString("\n"))!!
        assertEquals(Ending.STOPPED, AgentTurnWatch.ending(failed, "Fix it"))
        assertEquals(
            Ending.STOPPED,
            AgentTurnWatch.ending(log(listOf(Entry(Kind.User, "Fix it"), Entry(Kind.Assistant, "API Error: Request timed out"))), "Fix it"),
        )
    }

    @Test
    fun codexInterruptedOrFailedTurnsDoNotCount() {
        val lines = listOf(
            """{"timestamp":"2026-11-15T02:43:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Run the build"}]}}""",
            """{"timestamp":"2026-11-15T02:43:01.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Starting the build."}]}}""",
            """{"timestamp":"2026-11-15T02:43:10.000Z","type":"event_msg","payload":{"type":"turn_aborted","turn_id":"t1","reason":"interrupted"}}""",
        )
        val aborted = SessionTranscript.parse(lines.joinToString("\n"))!!
        assertEquals(Ending.STOPPED, AgentTurnWatch.ending(aborted, "Run the build"))
        val codex = SessionTranscript.Agent.CODEX
        val limit = log(listOf(Entry(Kind.User, "Run the build"), Entry(Kind.Note, "You've hit your usage limit.", mark = "■")), codex)
        assertEquals(Ending.STOPPED, AgentTurnWatch.ending(limit, "Run the build"))
        val answered = log(
            listOf(Entry(Kind.User, "Run the build"), Entry(Kind.Assistant, "The build passes."), Entry(Kind.Turn(null), "Worked for 1m 50s")),
            codex,
        )
        assertEquals(Ending.ANSWERED, AgentTurnWatch.ending(answered, "Run the build"))
    }

    @Test
    fun aTurnEndingInACallOrWithoutAnAnswerIsStillOpen() {
        assertEquals(Ending.OPEN, AgentTurnWatch.ending(log(listOf(Entry(Kind.User, "Go"))), "Go"))
        assertEquals(Ending.OPEN, AgentTurnWatch.ending(log(listOf(Entry(Kind.User, "Go"), Entry(Kind.Tool("Bash"), "ls"))), "Go"))
        // Another message is the log's latest: not this turn's answer.
        assertEquals(Ending.OPEN, AgentTurnWatch.ending(log(listOf(Entry(Kind.User, "Go"), Entry(Kind.Assistant, "Gone."))), "Stop"))
        assertEquals(Ending.OPEN, AgentTurnWatch.ending(null, "Go"))
        // The log keeps the start of a long message, cut with an ellipsis.
        assertEquals(
            Ending.ANSWERED,
            AgentTurnWatch.ending(
                log(listOf(Entry(Kind.User, "Explain the cache…"), Entry(Kind.Assistant, "Sure."))),
                "Explain the cache eviction order in detail",
            ),
        )
    }

    /** A command the log never shows (`/model`): after a few resting looks the watch lets it go. */
    @Test
    fun aMessageTheLogNeverShowsIsLetGo() {
        var watch = AgentTurnWatch().sent("/model", outboxId = 6)
        repeat(AgentTurnWatch.RESTING_LIMIT - 1) {
            watch = watch.looked(idle, log(earlier))
            assertNotNull(watch.awaiting)
        }
        assertNull(watch.looked(idle, log(earlier)).awaiting)
    }

    @Test
    fun theAgentGoingAwayEndsTheTurnUncounted() {
        val gone = AgentTurnWatch().sent("Run it", outboxId = 8).looked(working, log(earlier)).looked(null, log(earlier))
        assertNull(gone.awaiting)
        // An unknown state waits.
        assertNotNull(AgentTurnWatch().sent("Run it", outboxId = 9).looked(HerdrAgentStatus.UNKNOWN, log(earlier)).awaiting)
    }

    @Test
    fun outboxReportsTheMessagesItFoundInTheLog() {
        val before = log(earlier)
        val (outbox, id) = AgentOutbox().add("Say hi", AgentOutbox.State.SENT, before)
        val (still, none) = outbox.reconciling(before, agentIdle = false)
        assertTrue(none.isEmpty())
        val (empty, landed) = still.reconciling(log(earlier + listOf(Entry(Kind.User, "Say hi"))), agentIdle = false)
        assertEquals(setOf(id), landed)
        assertTrue(empty.isEmpty)
    }
}
