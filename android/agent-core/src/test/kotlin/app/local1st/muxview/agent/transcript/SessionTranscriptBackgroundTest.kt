package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.BackgroundTask
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `SessionTranscriptBackgroundTests` in `apple/Tests/MuxviewCoreTests/ClaudeScreensTests.swift`:
 * lines shaped as Claude Code 2.1.325 writes them.
 */
class SessionTranscriptBackgroundTest {
    private val started = listOf(
        """{"type":"user","uuid":"u1","parentUuid":null,"message":{"role":"user","content":"Run the tests and check the docs"}}""",
        """{"type":"assistant","uuid":"a1","message":{"role":"assistant","model":"claude-opus-5-5","content":[""" +
            """{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"swift test","description":"Run the tests","run_in_background":true}},""" +
            """{"type":"tool_use","id":"toolu_2","name":"Agent","input":{"description":"Check the docs","prompt":"…","run_in_background":true}}]}}""",
        """{"type":"user","uuid":"r1","toolUseResult":{"stdout":"","backgroundTaskId":"bk1"},"message":{"role":"user","content":[""" +
            """{"type":"tool_result","tool_use_id":"toolu_1","content":"Command running in background with ID: bk1."}]}}""",
        """{"type":"user","uuid":"r2","toolUseResult":{"isAsync":true,"status":"async_launched","agentId":"ag1","description":"Check the docs"},""" +
            """"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_2","content":"Async agent launched successfully."}]}}""",
    )

    private fun parse(lines: List<String>): SessionTranscript {
        val whole = SessionTranscript.parse(lines.joinToString("\n"))!!
        // Read line by line, as a growing log is, the same.
        val scanner = SessionTranscriptScanner()
        for (line in lines) {
            val bytes = (line + "\n").toByteArray()
            scanner.feed(bytes, 0, bytes.size)
            scanner.snapshot()
        }
        assertEquals(whole, scanner.finish())
        return whole
    }

    @Test
    fun backgroundWorkOpensAndReportsBack() {
        val opened = parse(started)
        assertEquals(
            listOf(
                BackgroundTask("bk1", BackgroundTask.Kind.SHELL, "Run the tests"),
                BackgroundTask("ag1", BackgroundTask.Kind.AGENT, "Check the docs"),
            ),
            opened.background,
        )

        val notice = "<task-notification>\\n<task-id>bk1</task-id>\\n<tool-use-id>toolu_1</tool-use-id>\\n<status>completed</status>\\n" +
            "<summary>Background command \\\"Run the tests\\\" completed (exit code 0)</summary>\\n</task-notification>"
        val reported = started + listOf(
            """{"type":"user","uuid":"n1","parentUuid":"r2","origin":{"kind":"task-notification"},"message":{"role":"user","content":"$notice"}}""",
            """{"type":"attachment","attachment":{"type":"queued_command","origin":{"kind":"task-notification"},"commandMode":"task-notification",""" +
                """"prompt":"<task-notification>\n<task-id>ag1</task-id>\n<status>completed</status>\n<summary>Agent \"Check the docs\" finished</summary>\n</task-notification>"}}""",
        )
        val done = parse(reported)
        assertEquals(emptyList<BackgroundTask>(), done.background)
        // Claude Code's own words, between the turns; not the person's message.
        assertEquals(listOf(Kind.Note, Kind.Note), done.entries.takeLast(2).map { it.kind })
        assertEquals(
            listOf("Background command \"Run the tests\" completed (exit code 0)", "Agent \"Check the docs\" finished"),
            done.entries.takeLast(2).map { it.text },
        )
        assertFalse(done.entries.any { it.kind == Kind.User && it.text.contains("task-notification") })
        assertEquals(1, done.entries.count { it.kind == Kind.User })
    }

    @Test
    fun aNoticeStartsATurnButIsNotTakenBack() {
        val notice = "<task-notification><task-id>bk1</task-id><status>completed</status></task-notification>"
        val lines = started + listOf(
            """{"type":"user","uuid":"n1","parentUuid":"r2","timestamp":"2026-11-14T12:00:00Z","message":{"role":"user","content":"$notice"}}""",
            // A typed message after the same line the notice followed does not drop the notice's line.
            """{"type":"user","uuid":"u2","parentUuid":"r2","timestamp":"2026-11-14T12:00:05Z","message":{"role":"user","content":"Thanks"}}""",
        )
        // The notice starts a turn: the working line is timed from it.
        assertEquals(java.time.Instant.parse("2026-11-14T12:00:00Z").toEpochMilli(), parse(lines.dropLast(1)).run.promptAtMillis)
        val read = parse(lines)
        assertEquals(java.time.Instant.parse("2026-11-14T12:00:05Z").toEpochMilli(), read.run.promptAtMillis)
        assertEquals(0, read.takenBackMessages)
        // Without a summary nothing is shown (spec/transcripts/cases.json).
        assertFalse(read.entries.any { it.kind == Kind.Note && it.text == "completed" })
        assertEquals(listOf(BackgroundTask("ag1", BackgroundTask.Kind.AGENT, "Check the docs")), read.background)
    }

    @Test
    fun subagentLinesStartNothing() {
        val lines = started.take(2) + listOf(
            """{"type":"user","uuid":"s1","isSidechain":true,"toolUseResult":{"stdout":"","backgroundTaskId":"bk9"},"message":{"role":"user","content":[""" +
                """{"type":"tool_result","tool_use_id":"toolu_1","content":"Command running in background with ID: bk9."}]}}""",
        )
        assertEquals(emptyList<BackgroundTask>(), parse(lines).background)
    }
}
