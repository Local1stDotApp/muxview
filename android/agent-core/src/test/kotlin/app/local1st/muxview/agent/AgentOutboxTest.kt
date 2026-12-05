package app.local1st.muxview.agent

import app.local1st.muxview.agent.AgentOutbox.State
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.agent.transcript.SessionTranscriptScanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Port of `apple/Tests/MuxviewCoreTests/AgentOutboxTests.swift`. */
class AgentOutboxTest {

    private fun log(users: List<String>, queued: List<String> = emptyList()): SessionTranscript {
        val entries = users.flatMap { listOf(Entry(Kind.User, it), Entry(Kind.Assistant, "Answer to $it")) }
        return SessionTranscript(SessionTranscript.Agent.CLAUDE_CODE, null, entries, queued = queued)
    }

    @Test
    fun sentMessageLeavesWhenTheLogHasIt() {
        val before = log(listOf("Hello"))
        var (outbox, id) = AgentOutbox().add("Run  the\ntests", State.SENDING, before)
        // On its way: nothing in the log yet.
        outbox = outbox.reconciled(before, agentIdle = true)
        assertEquals(State.SENDING, outbox.state(id))
        outbox = outbox.withState(State.SENT, id).reconciled(before, agentIdle = false)
        assertEquals(State.SENT, outbox.state(id))
        // The log keeps it with its own spacing.
        outbox = outbox.reconciled(log(listOf("Hello", "Run the tests")), agentIdle = false)
        assertTrue(outbox.isEmpty)
    }

    @Test
    fun anEarlierIdenticalMessageIsNotThisOne() {
        val before = log(listOf("yes"))
        var (outbox, id) = AgentOutbox().add("yes", State.SENT, before)
        outbox = outbox.reconciled(before, agentIdle = false)
        assertEquals(State.SENT, outbox.state(id))
        outbox = outbox.reconciled(log(listOf("yes", "yes")), agentIdle = false)
        assertTrue(outbox.isEmpty)
    }

    @Test
    fun twoIdenticalMessagesEachNeedTheirOwnLine() {
        val before = log(emptyList())
        val (one, first) = AgentOutbox().add("go on", State.SENT, before)
        val (two, second) = one.add("go on", State.SENT, before)
        val outbox = two.reconciled(log(listOf("go on")), agentIdle = false)
        assertNull(outbox.state(first))
        assertEquals(State.SENT, outbox.state(second))
    }

    @Test
    fun busyAgentQueuesItThenReadsIt() {
        val before = log(listOf("Fix the build"))
        var (outbox, id) = AgentOutbox().add("Also run the tests", State.SENT, before)
        outbox = outbox.reconciled(log(listOf("Fix the build"), queued = listOf("Also run the tests")), agentIdle = false)
        assertEquals(State.QUEUED, outbox.state(id))
        // Off the queue, its line not read yet.
        outbox = outbox.reconciled(log(listOf("Fix the build")), agentIdle = false)
        assertEquals(State.SENT, outbox.state(id))
        outbox = outbox.reconciled(log(listOf("Fix the build", "Also run the tests")), agentIdle = false)
        assertTrue(outbox.isEmpty)
    }

    @Test
    fun messageStillSendingIsNotMarkedQueued() {
        var (outbox, id) = AgentOutbox().add("Later", State.SENDING, null)
        outbox = outbox.reconciled(log(emptyList(), queued = listOf("Later")), agentIdle = false)
        assertEquals(State.SENDING, outbox.state(id))
    }

    @Test
    fun idleAgentWithoutTheMessageLetsItGo() {
        val before = log(listOf("Hello"))
        var (outbox, id) = AgentOutbox().add("/clear", State.SENT, before)
        repeat(AgentOutbox.MISS_LIMIT - 1) {
            outbox = outbox.reconciled(before, agentIdle = true)
            assertEquals(State.SENT, outbox.state(id))
        }
        // A busy read in between starts the count again.
        outbox = outbox.reconciled(before, agentIdle = false)
        repeat(AgentOutbox.MISS_LIMIT - 1) { outbox = outbox.reconciled(before, agentIdle = true) }
        assertEquals(State.SENT, outbox.state(id))
        outbox = outbox.reconciled(before, agentIdle = true)
        assertTrue(outbox.isEmpty)
    }

    @Test
    fun waitingMessageStaysUntilSent() {
        var (outbox, id) = AgentOutbox().add("Start here", State.WAITING, null)
        repeat(5) { outbox = outbox.reconciled(null, agentIdle = true) }
        assertEquals(State.WAITING, outbox.state(id))
        outbox = outbox.withState(State.SENT, id).reconciled(log(listOf("Start here")), agentIdle = false)
        assertTrue(outbox.isEmpty)
    }

    @Test
    fun pasteTagsAroundTheLoggedMessageStillMatch() {
        val wrapped = "<pasted_content id=\"313e\">\nAlso run the tests\n</pasted_content id=\"313e\">"
        var (outbox, id) = AgentOutbox().add("Also run the tests", State.SENT, null)
        outbox = outbox.reconciled(log(emptyList(), queued = listOf(wrapped)), agentIdle = false)
        assertEquals(State.QUEUED, outbox.state(id))
        outbox = outbox.reconciled(log(listOf(wrapped)), agentIdle = false)
        assertTrue(outbox.isEmpty)
    }

    @Test
    fun clippedLongMessageStillMatches() {
        val long = "word ".repeat(5000)
        val (outbox, _) = AgentOutbox().add(long, State.SENT, null)
        val clipped = SessionTranscriptScanner.clipped(long.trim(), SessionTranscriptScanner.MESSAGE_LIMIT)
        assertTrue(outbox.reconciled(log(listOf(clipped)), agentIdle = false).isEmpty)
    }

    // Stopped before its answer, Claude Code takes a message back; the one
    // sent after it follows the same line and takes its place in the log, so
    // the log has no more of the person's messages than before.
    @Test
    fun aMessageSentAfterStopTakesTheStoppedOnesPlace() {
        val start = listOf(
            """{"parentUuid":null,"type":"user","message":{"role":"user","content":"Ship it"},"uuid":"u1"}""",
            """{"parentUuid":"u1","type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Shipped."}]},"uuid":"a1"}""",
            """{"parentUuid":"a1","type":"user","message":{"role":"user","content":"Fix the typo in teh title"},"uuid":"u2"}""",
        )
        val stopped = SessionTranscript.parse(start.joinToString("\n"))!!
        var (outbox, id) = AgentOutbox().add("Fix the typo in the title", State.SENT, stopped)
        outbox = outbox.reconciled(stopped, agentIdle = false)
        assertEquals(State.SENT, outbox.state(id))
        val resent = SessionTranscript.parse(
            (start + """{"parentUuid":"a1","type":"user","message":{"role":"user","content":"Fix the typo in the title"},"uuid":"u3"}""")
                .joinToString("\n"),
        )!!
        assertEquals(1, resent.takenBackMessages)
        assertEquals(2, resent.entries.count { it.kind == Kind.User })
        assertTrue(outbox.reconciled(resent, agentIdle = false).isEmpty)
    }

    @Test
    fun theStoppedLineIsNotTheMessageSentAgainUnchanged() {
        val first = """{"parentUuid":null,"type":"user","message":{"role":"user","content":"Go on"},"uuid":"u1"}"""
        val stopped = SessionTranscript.parse(first)!!
        var (outbox, id) = AgentOutbox().add("Go on", State.SENT, stopped)
        // The stopped line still in the log reads the same, but came first.
        outbox = outbox.reconciled(stopped, agentIdle = false)
        assertEquals(State.SENT, outbox.state(id))
        val again = """{"parentUuid":null,"type":"user","message":{"role":"user","content":"Go on"},"uuid":"u2"}"""
        val resent = SessionTranscript.parse(first + "\n" + again)!!
        assertTrue(outbox.reconciled(resent, agentIdle = false).isEmpty)
    }
}
