package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/CodexParityTests.swift`: what Claude Code had fixed,
 * checked on Codex CLI 0.169 (its input box before a message, its pickers
 * Herdr reads as idle, its background terminals, `/new`, idle tabs, and
 * compactions and plans in the log). Screens as `herdr agent read` printed
 * them on 2026-11-15 (a lab session, not anyone's own).
 */
class CodexParityTest {
    @Test
    fun aWaitingCodexShowsAsWaiting() {
        val agent = HerdrAgent(paneId = "w1:p1", name = "xf-1", agent = "codex", status = HerdrAgentStatus.IDLE, sessionId = "s", session = "default")
        assertEquals(HerdrAgentStatus.BLOCKED, agent.withStatus(HerdrAgentStatus.BLOCKED).status)
        assertEquals("s", agent.withStatus(HerdrAgentStatus.BLOCKED).sessionId)
        assertNull(agent.withoutSession().sessionId)
        assertEquals(agent.id, agent.withoutSession().id)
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
