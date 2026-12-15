package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * Port of `apple/Tests/ClaudeStepsTests.swift`: the steps Claude Code draws as
 * under way over its working line, read off a screen with its colours, as the
 * Feishu bridge reads them (feishu-bridge/src/screens/claude_screens.rs,
 * whose cases these are), and told from calls the log already holds with
 * their result.
 */
class ClaudeStepsTest {
    // ---- Beside the log ----

    private fun log(vararg lines: String): SessionTranscript = SessionTranscript.parse(lines.joinToString("\n"))!!

    private val asked = """{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Fetch the guide and the shots."}}"""
    private val fetchCall = """{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"wf1","name":"Agent","input":{"description":"Read the heading guide","subagent_type":"web-fetch","prompt":"Read https://example.com/guide/headings and list the heading rules."}}]}}"""
    private val downloadCall = """{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"curl -sO https://example.com/a.png","description":"Downloading four screenshots"}}]}}"""
    private val fetched = """{"type":"user","toolUseResult":{"status":"completed","agentId":"a1","agentType":"web-fetch","content":[{"type":"text","text":"Headings use sentence case."}],"totalDurationMs":4100,"totalTokens":9100,"totalToolUseCount":1},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"wf1","content":[{"type":"text","text":"Headings use sentence case."}]}]}}"""
    private val downloaded = """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b1","content":""}]}}"""

    /** The log names each call, and holds which have not come back yet. */
    @Test
    fun theLogKeepsWhichCallsHaveNotComeBack() {
        val running = log(asked, fetchCall, downloadCall, fetched)
        assertEquals(listOf("wf1", "b1"), running.entries.mapNotNull { it.call })
        assertEquals(setOf("b1"), running.openCalls)
        // A call whose output was empty has come back too, though nothing shows of it.
        assertEquals(emptySet<String>(), log(asked, fetchCall, downloadCall, fetched, downloaded).openCalls)
    }
}
