package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/SessionTranscriptTakeBackTests.swift`. Claude Code takes
 * a message back when it is stopped before it answers (the message goes back
 * into its input box) and on a rewind; the log keeps the old line, and the
 * next message follows the same line it did. Shapes from Claude Code 2.1.325
 * logs, 2026-11-14.
 */
class SessionTranscriptTakeBackTest {

    private fun user(uuid: String, parent: String?, text: String): String {
        val parentJson = parent?.let { "\"$it\"" } ?: "null"
        return """{"parentUuid":$parentJson,"isSidechain":false,"type":"user","message":{"role":"user","content":"$text"},"uuid":"$uuid"}"""
    }

    private fun assistant(uuid: String, parent: String, text: String): String =
        """{"parentUuid":"$parent","isSidechain":false,"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"$text"}]},"uuid":"$uuid"}"""

    private fun parse(lines: List<String>): List<Entry> {
        val whole = SessionTranscript.parse(lines.joinToString("\n"))!!.entries
        // Read line by line, as a growing log is, the same.
        val scanner = SessionTranscriptScanner()
        for (line in lines) {
            val bytes = (line + "\n").toByteArray()
            scanner.feed(bytes, 0, bytes.size)
        }
        assertEquals(whole, scanner.finish()?.entries)
        return whole
    }

    @Test
    fun aMessageStoppedBeforeItsAnswerLeavesForTheOneSentAgain() {
        val entries = parse(listOf(
            user("u1", null, "Ship it"),
            assistant("a1", "u1", "Shipped."),
            """{"parentUuid":"a1","type":"system","subtype":"turn_duration","durationMs":4000,"uuid":"s1"}""",
            user("u2", "s1", "Why is the input box so fragile"),
            """{"type":"last-prompt","lastPrompt":"Why is the input box so fragile","sessionId":"s"}""",
            user("u3", "s1", "Is the input box fixed? Why was it so fragile"),
            assistant("a3", "u3", "Fixed."),
        ))
        assertEquals(
            listOf(
                Entry(Kind.User, "Ship it"),
                Entry(Kind.Assistant, "Shipped."),
                Entry(Kind.Turn(null), "Sautéed for 4s"),
                Entry(Kind.User, "Is the input box fixed? Why was it so fragile"),
                Entry(Kind.Assistant, "Fixed."),
            ),
            entries,
        )
    }

    @Test
    fun stoppedFirstMessagesAllFollowTheStart() {
        val entries = parse(listOf(
            user("u1", null, "Write a story"),
            user("u2", null, "Write a short story"),
            user("u3", null, "Reply with OK"),
            assistant("a3", "u3", "OK"),
        ))
        assertEquals(listOf(Entry(Kind.User, "Reply with OK"), Entry(Kind.Assistant, "OK")), entries)
    }

    @Test
    fun aRewindDropsTheTurnsAfterThePointItWentBackTo() {
        val entries = parse(listOf(
            user("u1", null, "Plan the release"),
            assistant("a1", "u1", "Here is a plan."),
            user("u2", "a1", "Do step one"),
            assistant("a2", "u2", "Done with step one."),
            user("u3", "a2", "Do step two"),
            assistant("a3", "u3", "Done with step two."),
            user("u4", "a1", "Do step three first"),
            assistant("a4", "u4", "Done with step three."),
        ))
        assertEquals(
            listOf(
                Entry(Kind.User, "Plan the release"),
                Entry(Kind.Assistant, "Here is a plan."),
                Entry(Kind.User, "Do step three first"),
                Entry(Kind.Assistant, "Done with step three."),
            ),
            entries,
        )
    }

    @Test
    fun theSameLineWrittenTwiceIsNotATakeBack() {
        val entries = parse(listOf(
            user("u1", null, "Hello"),
            assistant("a1", "u1", "Hi."),
            user("u1", null, "Hello"),
        ))
        assertEquals(Entry(Kind.User, "Hello"), entries.first())
        assertEquals(3, entries.size)
    }

    @Test
    fun toolResultsAndLogsWithoutParentsAreLeftAlone() {
        val entries = parse(listOf(
            """{"type":"user","message":{"role":"user","content":"One"}}""",
            """{"type":"user","message":{"role":"user","content":"Two"}}""",
            user("u1", null, "Three"),
            """{"parentUuid":"u1","type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]},"uuid":"a1"}""",
            """{"parentUuid":"a1","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a.txt"}]},"uuid":"r1"}""",
            """{"parentUuid":"a1","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","content":"b.txt"}]},"uuid":"r2"}""",
        ))
        assertEquals(
            listOf(
                Entry(Kind.User, "One"),
                Entry(Kind.User, "Two"),
                Entry(Kind.User, "Three"),
                Entry(Kind.Tool("Bash"), "ls"),
                Entry(Kind.ToolResult(false), "a.txt"),
                Entry(Kind.ToolResult(false), "b.txt"),
            ),
            entries,
        )
    }

    @Test
    fun aCompactionBreakInFrontOfAStoppedMessageStays() {
        val entries = parse(listOf(
            user("u1", null, "Ship it"),
            assistant("a1", "u1", "Shipped."),
            """{"parentUuid":null,"logicalParentUuid":"a1","type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto"},"uuid":"b1"}""",
            """{"parentUuid":"b1","type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nShipped the release."},"uuid":"c1"}""",
            user("u2", "c1", "Next thnig"),
            user("u3", "c1", "Next thing"),
            assistant("a3", "u3", "On it."),
        ))
        assertEquals(
            listOf(
                Entry(Kind.User, "Ship it"),
                Entry(Kind.Assistant, "Shipped."),
                Entry(Kind.Compacted(true), "Shipped the release."),
                Entry(Kind.User, "Next thing"),
                Entry(Kind.Assistant, "On it."),
            ),
            entries,
        )
    }
}
