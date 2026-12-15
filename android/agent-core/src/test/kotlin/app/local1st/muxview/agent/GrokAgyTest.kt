package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * Grok Build (1.0.92) and the Antigravity CLI (1.5.22) as agent apps: where their sessions are,
 * how their logs read, what their screens show (read through Herdr 0.9.5 on 2026-12-02, with the
 * paths replaced), how XFiles starts them, and how a running one is tied to its log. Mirrors iOS
 * `GrokAgyTests`; the screens are the same files.
 */
class GrokAgyTest {
    // region Logs

    @Test
    fun grokLogKeepsTheConversation() {
        val transcript = SessionTranscript.parse(GROK_LOG)!!
        assertEquals(SessionTranscript.Agent.GROK, transcript.agent)
        assertEquals(
            listOf(
                Entry(Kind.User, "Run ls -la here."),
                Entry(Kind.Assistant, "I'll list the files."),
                Entry(Kind.Tool("Ran"), "ls -la"),
                Entry(Kind.ToolResult(false), "total 0"),
                Entry(Kind.ToolResult(true), "ls: missing: No such file or directory"),
                Entry(Kind.Thinking, "The directory is empty."),
                Entry(Kind.Assistant, "This directory is empty."),
                Entry(Kind.Note, "Background command finished: npm test", mark = "•"),
            ),
            transcript.entries,
        )
        assertEquals("•", transcript.entries.last().mark)
    }

    // endregion

    // region Following /new and switching a running one

    @Test
    fun whichSwitchesTheAgentSaves() {
        val grokFile = "~/.grok/config.toml"
        assertEquals(grokFile, AgentKind.GROK.liveSwitchSaves(AgentLiveSwitch.MODEL))
        assertEquals("~/.gemini/antigravity-cli/settings.json", AgentKind.AGY.liveSwitchSaves(AgentLiveSwitch.MODEL))
        assertNull("its modes stay with the session", AgentKind.AGY.liveSwitchSaves(AgentLiveSwitch.MODE))
        assertNull(AgentKind.CLAUDE.liveSwitchSaves(AgentLiveSwitch.MODEL))
        // Grok Build saves every mode Shift+Tab stops at, but Plan.
        assertNull(AgentKind.GROK.liveModeSaves("default", "plan"))
        assertEquals("passes Normal", grokFile, AgentKind.GROK.liveModeSaves(AgentStartOptions.BYPASS_MODE, "plan"))
        assertEquals(grokFile, AgentKind.GROK.liveModeSaves("plan", "auto"))
        assertNull(AgentKind.GROK.liveModeSaves("plan", "plan"))
        assertEquals("not known: named to be safe", grokFile, AgentKind.GROK.liveModeSaves(null, "plan"))
        assertNull(AgentKind.AGY.liveModeSaves("auto", "plan"))
        assertEquals(listOf(AgentStartOptions.BYPASS_MODE, "default", "plan", "auto"), AgentKind.GROK.liveModes)
        assertEquals(listOf("auto", "plan", "default", "acceptEdits"), AgentKind.AGY.liveModes)
    }

    // endregion

    companion object {
        /** Lines of a Grok Build session, as its `chat_history.jsonl` keeps them. */
        val GROK_LOG = listOf(
            """{"type":"system","content":"You are Grok 4.7 released by xAI."}""",
            """{"type":"user","content":[{"type":"text","text":"<user_info>\nWorkspace Path: /home/dev/project\n</user_info>"}]}""",
            """{"type":"user","content":[{"type":"text","text":"<system-reminder>\nThe following skills are available\n</system-reminder>"}],"synthetic_reason":"system_reminder"}""",
            """{"type":"user","content":[{"type":"text","text":"<user_query>\nRun ls -la here.\n</user_query>"}],"prompt_index":0}""",
            """{"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"x","status":"completed"}""",
            """{"type":"assistant","content":"I'll list the files.","tool_calls":[{"id":"c1","name":"run_terminal_command","arguments":"{\"command\":\"ls -la\",\"description\":\"List files\"}"}],"model_id":"grok-4.7-build","reasoning_effort":"high"}""",
            """{"type":"tool_result","tool_call_id":"c1","content":"exit: 0\ntotal 0\n"}""",
            """{"type":"tool_result","tool_call_id":"c2","content":"exit: 1\nls: missing: No such file or directory\n"}""",
            """{"type":"reasoning","id":"rs_2","summary":[{"type":"summary_text","text":"The directory is empty."}],"status":"completed"}""",
            """{"type":"assistant","content":"This directory is empty.","model_id":"grok-4.7-build","reasoning_effort":"high"}""",
            """{"type":"user","content":[{"type":"text","text":"<system-reminder>\nBackground command finished: npm test\n</system-reminder>"}],"synthetic_reason":"task_completed"}""",
        ).joinToString("\n")

        /** Steps of an Antigravity CLI conversation, as `transcript_full.jsonl` keeps them. */
        val AGY_LOG = listOf(
            """{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-02T15:05:27Z","content":"<USER_REQUEST>\nRun ls -la here.\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: 2026-12-02T23:05:27+08:00.\n</ADDITIONAL_METADATA>"}""",
            """{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T15:05:27Z","model":"gemini-4-neon-high","tool_calls":[{"name":"run_command","args":{"CommandLine":"ls -la","WaitMsBeforeAsync":5000,"toolSummary":"List directory contents"}}]}""",
            """{"step_index":2,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-02T15:05:31Z","content":"Created At: 2026-12-02T23:05:31+08:00\nCompleted At: 2026-12-02T23:05:32+08:00\nCommand exited with code 0.\n\nCommand output:\ntotal 0\r\n"}""",
            """{"step_index":3,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-02T15:08:50Z","content":"Command exited with code 6.\n\nCommand output:\ncurl: (6) Could not resolve host"}""",
            """{"step_index":4,"source":"SYSTEM","type":"SYSTEM_MESSAGE","status":"DONE","content":"A note for the model"}""",
            """{"step_index":5,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T15:05:32Z","model":"gemini-4-neon-high","content":"The directory is empty."}""",
        ).joinToString("\n")
    }
}
