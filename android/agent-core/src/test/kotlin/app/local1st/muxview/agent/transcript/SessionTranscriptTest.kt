package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.transcript.SessionTranscript.Agent
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File

/** Port of `apple/Tests/MuxviewCoreTests/SessionTranscriptTests.swift`, then the Android-only cases. */
class SessionTranscriptTest {

    private val claudeLog = listOf(
        """{"type":"mode","mode":"default","sessionId":"s"}""",
        """{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>ignore</local-command-caveat>"}}""",
        """{"type":"user","message":{"role":"user","content":"Why does the build fail?<system-reminder>hidden note</system-reminder>"}}""",
        """{"type":"ai-title","aiTitle":"Fix the build","sessionId":"s"}""",
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"","signature":"x"}]}}""",
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"swift build\n2>&1 | tail -5","description":"Build"}}]}}""",
        """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":[{"type":"text","text":"error: no such module"}]}]}}""",
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"The module is **missing**."}]}}""",
        """{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"subagent chatter"}]}}""",
        """{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued"}}""",
        """{"type":"user","message":{"role":"user","content":"<command-name>/compact</command-name><command-args>keep the plan</command-args>"}}""",
    ).joinToString("\n")

    // region Ported from Swift

    /**
     * A message sent while Claude Code works joins its queue at once, and
     * reaches the conversation when read: a user line for the next turn, or
     * a queued_command attachment when read in the middle of one. Shapes
     * from Claude Code 2.1.307's own logs.
     */
    @Test
    fun claudeCodeQueueAndMidTurnMessages() {
        val start = listOf(
            """{"type":"user","message":{"role":"user","content":"Fix the build"}}""",
            """{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"make"}}]}}""",
            """{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-22T04:28:53.334Z","sessionId":"s","content":"Also run the tests"}""",
            """{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-22T04:28:53.400Z","sessionId":"s","content":"<task-notification>\nBackground job done\n</task-notification>"}""",
        )
        val queuedNow = SessionTranscript.parse(start.joinToString("\n"))!!
        assertEquals(listOf("Also run the tests", "<task-notification>\nBackground job done\n</task-notification>"), queuedNow.queued)
        assertEquals(listOf("Fix the build"), queuedNow.entries.filter { it.kind == Kind.User }.map { it.text })

        val read = start + listOf(
            """{"type":"queue-operation","operation":"remove","timestamp":"2026-10-22T04:28:54.061Z","sessionId":"s","content":"Also run the tests","reason":"absorbed_mid_turn","commandUuid":"c1"}""",
            """{"type":"user","message":{"role":"user","content":[{"tool_use_id":"t1","type":"tool_result","content":"ok"}]}}""",
            """{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"Also run the tests","source_uuid":"c1","commandMode":"prompt","origin":{"kind":"human"},"humanTurn":true},"type":"attachment","uuid":"u1","rendered":[{"content":"<system-reminder>\nThe user sent a new message while you were working:\nAlso run the tests\n</system-reminder>"}]}""",
            """{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"<task-notification>\nBackground job done\n</task-notification>","commandMode":"task-notification","origin":{"kind":"task-notification"}},"type":"attachment","uuid":"u2"}""",
            """{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"Message from a peer","commandMode":"prompt","origin":{"kind":"peer"}},"type":"attachment","uuid":"u3"}""",
            """{"type":"queue-operation","operation":"remove","sessionId":"s","content":"<task-notification>\nBackground job done\n</task-notification>","reason":"absorbed_mid_turn"}""",
            """{"type":"queue-operation","operation":"enqueue","sessionId":"s","content":"And push it"}""",
            """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Built and tested."}]}}""",
            """{"type":"queue-operation","operation":"dequeue","sessionId":"s"}""",
            """{"type":"user","message":{"role":"user","content":"And push it"}}""",
        )
        val transcript = SessionTranscript.parse(read.joinToString("\n"))!!
        assertEquals(emptyList<String>(), transcript.queued)
        assertEquals(
            listOf("Fix the build", "Also run the tests", "And push it"),
            transcript.entries.filter { it.kind == Kind.User }.map { it.text },
        )

        // Read in two pieces, the queue is the same.
        val scanner = SessionTranscriptScanner()
        val bytes = start.joinToString("\n").toByteArray()
        scanner.feed(bytes, 0, 300)
        assertEquals(listOf<String>(), scanner.snapshot()?.queued.orEmpty())
        scanner.feed(bytes, 300, bytes.size - 300)
        assertEquals(queuedNow.queued, scanner.snapshot()!!.queued)

        // Taking the queue back to edit it empties it.
        val popped = SessionTranscript.parse(
            (start + """{"type":"queue-operation","operation":"popAll","sessionId":"s","content":"Also run the tests"}""").joinToString("\n"),
        )!!
        assertEquals(emptyList<String>(), popped.queued)
    }

    @Test
    fun pastedTextShowsWithoutItsWrapper() {
        // Claude Code 2.1.325 writes a paste, and a prompt given at start, like this.
        val log = listOf(
            """{"type":"user","message":{"role":"user","content":"\n\n<pasted_content id=\"313e\">\nKeep a list of rules.\nNo hooks unless needed.\n</pasted_content id=\"313e\">\n"}}""",
            """{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Look at this:\n<pasted_content id=\"a1\">\nerror: no such module\n</pasted_content id=\"a1\">\nWhat broke?"}]}}""",
            """{"type":"user","message":{"role":"user","content":"Older close: <pasted_content id=\"b2\">x</pasted_content> and an unclosed <pasted_content id=\"c3\"> stays"}}""",
        ).joinToString("\n")
        assertEquals(
            listOf(
                Entry(Kind.User, "Keep a list of rules.\nNo hooks unless needed."),
                Entry(Kind.User, "Look at this:\nerror: no such module\nWhat broke?"),
                Entry(Kind.User, "Older close: x and an unclosed <pasted_content id=\"c3\"> stays"),
            ),
            SessionTranscript.parse(log)!!.entries,
        )
    }

    @Test
    fun claudeCodeRunSaysModelEffortModeAndTurnStart() {
        val log = listOf(
            """{"type":"permission-mode","permissionMode":"bypassPermissions","sessionId":"s"}""",
            """{"type":"user","timestamp":"2026-11-13T15:49:40.000Z","message":{"role":"user","content":"First question"}}""",
            """{"type":"assistant","timestamp":"2026-11-13T15:49:52.104Z","effort":"high","message":{"model":"claude-sonnet-5-5","role":"assistant","content":[{"type":"text","text":"Answer"}]}}""",
            """{"type":"user","timestamp":"2026-11-13T15:50:10.250Z","message":{"role":"user","content":[{"type":"text","text":"Second question"}]}}""",
            """{"type":"assistant","timestamp":"2026-11-13T15:50:11Z","effort":"xhigh","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}""",
            """{"type":"user","timestamp":"2026-11-13T15:50:12Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a"}]}}""",
            """{"type":"user","isMeta":true,"timestamp":"2026-11-13T15:50:13Z","message":{"role":"user","content":"note"}}""",
            """{"type":"assistant","isSidechain":true,"effort":"low","timestamp":"2026-11-13T15:50:14Z","message":{"model":"claude-haiku-5-5","role":"assistant","content":[{"type":"text","text":"sub"}]}}""",
            """{"type":"assistant","timestamp":"2026-11-13T15:50:15Z","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"No response requested."}]}}""",
            """{"type":"user","timestamp":"2026-11-13T15:50:16Z","message":{"role":"user","content":"<local-command-stdout>Set model</local-command-stdout>"}}""",
        ).joinToString("\n")
        val run = SessionTranscript.parse(log)!!.run
        assertEquals("claude-opus-5-5", run.model)
        assertEquals("xhigh", run.effort)
        assertEquals("bypassPermissions", run.permissionMode)
        assertEquals(1_794_585_010_250L, run.promptAtMillis)

        // Read in two pieces, the run is the same.
        val scanner = SessionTranscriptScanner()
        val bytes = log.toByteArray()
        scanner.feed(bytes, 0, 700)
        scanner.feed(bytes, 700, bytes.size - 700)
        assertEquals(run, scanner.finish()!!.run)
    }

    /** Port of `testAFoldedRunOfToolsReadsLikeClaudeCode`, plus the rows a tap opens. */
    @Test
    fun aFoldedRunOfToolsReadsLikeClaudeCode() {
        val one = listOf(Entry(Kind.Tool("Bash"), "git status"), Entry(Kind.ToolResult(false), "clean"))
        assertEquals("Ran 1 shell command", TranscriptFold.summary(one, Agent.CLAUDE_CODE, running = false))
        val many = listOf(
            Entry(Kind.Tool("Read"), "a.swift"),
            Entry(Kind.ToolResult(false), "…"),
            Entry(Kind.Tool("Bash"), "make"),
            Entry(Kind.ToolResult(true), "error"),
            Entry(Kind.Tool("Read"), "b.swift"),
            Entry(Kind.Tool("Bash"), "make again"),
            Entry(Kind.Tool("Edit"), "a.swift"),
        )
        assertEquals("Edited 1 file, read 2 files, ran 2 shell commands", TranscriptFold.summary(many, Agent.CLAUDE_CODE, running = false))
        assertEquals(1, TranscriptFold.failedCount(many))
        assertEquals("…", TranscriptFold.summary(listOf(Entry(Kind.ToolResult(false), "x")), Agent.CLAUDE_CODE, running = false))

        val entries = listOf(Entry(Kind.User, "Build it")) + many + listOf(Entry(Kind.Assistant, "Built."))
        val folded = TranscriptFold.rows(entries, emptySet())
        assertEquals(3, folded.size)
        assertEquals(TranscriptFold.Row.Tools(1, many, expanded = false), folded[1])
        val open = TranscriptFold.rows(entries, setOf(1))
        assertEquals(3 + many.size, open.size)
        assertEquals(TranscriptFold.Row.Message(1, many[0]), open[2])
    }

    /** Codex 0.16x: commands run as a script for its `exec` tool, and a turn stopped from the keyboard. */
    @Test
    fun codexScriptCommandsAndAnInterruptedTurn() {
        val log = listOf(
            """{"timestamp":"2026-11-15T02:43:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Run sleep 40 && echo finished"}]}}""",
            """{"timestamp":"2026-11-15T02:43:02.000Z","type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"c1","input":"const r = await tools.exec_command({cmd:\"sleep 40 && echo \\\"finished\\\"\",yield_time_ms:30000});\nconst s = await tools.exec_command({cmd:\"ls\"});\ntext(JSON.stringify(r));\n"}}""",
            """{"timestamp":"2026-11-15T02:43:10.000Z","type":"event_msg","payload":{"type":"turn_aborted","turn_id":"t1","reason":"interrupted"}}""",
        ).joinToString("\n")
        assertEquals(
            listOf(
                Entry(Kind.User, "Run sleep 40 && echo finished"),
                Entry(Kind.Tool("exec"), """sleep 40 && echo "finished"; ls"""),
                Entry(Kind.Note, "Conversation interrupted - use /feedback if something went wrong"),
            ),
            SessionTranscript.parse(log)!!.entries,
        )
    }

    @Test
    fun codexRunComesFromTurnContext() {
        val log = listOf(
            """{"timestamp":"2026-11-13T08:00:00.000Z","type":"turn_context","payload":{"cwd":"/w","model":"gpt-5-codex","effort":"medium"}}""",
            """{"timestamp":"2026-11-13T08:00:01.500Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Fix it"}]}}""",
            """{"timestamp":"2026-11-13T08:00:09.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done"}]}}""",
        ).joinToString("\n")
        val run = SessionTranscript.parse(log)!!.run
        assertEquals("gpt-5-codex", run.model)
        assertEquals("medium", run.effort)
        assertNull(run.permissionMode)
        assertEquals(1_794_556_801_500L, run.promptAtMillis)
    }

    /** Codex CLI 0.169 writes the turn's permissions too: its `/permissions` preset. */
    @Test
    fun codexRunNamesItsPermissionPreset() {
        fun preset(context: String): String? {
            val log = listOf(
                """{"timestamp":"2026-11-15T06:38:10.000Z","type":"turn_context","payload":{"cwd":"/w","model":"gpt-6-luna",$context}}""",
                """{"timestamp":"2026-11-15T06:38:11.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}}""",
            ).joinToString("\n")
            return SessionTranscript.parse(log)!!.run.permissionMode
        }
        assertEquals(
            AgentStartOptions.CODEX_ASK,
            preset(""""approval_policy":"on-request","approvals_reviewer":"user","sandbox_policy":{"type":"workspace-write","network_access":false}"""),
        )
        assertEquals(
            AgentStartOptions.CODEX_FULL_ACCESS,
            preset(""""approval_policy":"never","approvals_reviewer":"user","sandbox_policy":{"type":"danger-full-access"}"""),
        )
        assertEquals(
            AgentStartOptions.CODEX_READ_ONLY,
            preset(""""approval_policy":"on-request","approvals_reviewer":"user","sandbox_policy":{"type":"read-only"}"""),
        )
        assertNull(preset(""""approval_policy":"untrusted","sandbox_policy":{"type":"workspace-write"}"""))
    }

    @Test
    fun claudeCodeSessionKeepsOnlyTheConversation() {
        val transcript = SessionTranscript.parse(claudeLog)!!
        assertEquals(Agent.CLAUDE_CODE, transcript.agent)
        assertEquals("Fix the build", transcript.title)
        assertEquals(
            listOf(
                Entry(Kind.User, "Why does the build fail?"),
                Entry(Kind.Tool("Bash"), "swift build\n2>&1 | tail -5"),
                Entry(Kind.ToolResult(failed = true), "error: no such module"),
                Entry(Kind.Assistant, "The module is **missing**."),
                Entry(Kind.User, "/compact keep the plan"),
                Entry(Kind.Compacted(automatic = false), "This session is being continued"),
            ),
            transcript.entries,
        )
    }

    /**
     * The lines Claude Code 2.1.325 wrote for a /compact and an automatic
     * compaction in one session, cut short; a /restart and a /fast between.
     */
    private val compactedLog = listOf(
        """{"type":"user","message":{"role":"user","content":"Ship it"}}""",
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Shipped."}]}}""",
        """{"type":"system","subtype":"local_command","content":"<command-name>/restart</command-name>\n<command-message>restart</command-message>\n<command-args></command-args>","level":"info"}""",
        """{"type":"system","subtype":"local_command","content":"<local-command-stdout>Successfully updated from 2.1.323 to version 2.1.325</local-command-stdout>","level":"info"}""",
        """{"parentUuid":null,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","level":"info","compactMetadata":{"trigger":"manual","preTokens":544289,"postTokens":14580}}""",
        """{"type":"user","isVisibleInTranscriptOnly":true,"isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context. The summary below covers the earlier portion of the conversation.\n\n<system-reminder>\n<tools-used-before-summary>Agent, Bash</tools-used-before-summary>\n</system-reminder>\nSummary:\n1. Primary Request and Intent:\n   Ship the release.\n\nIf you need specific details from before compaction (like exact code snippets), read the full transcript at: /home/me/.claude/projects/p/s.jsonl\nContinue the conversation from where it left off."}}""",
        """{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>The command below was run directly in Claude Code.</local-command-caveat>"}}""",
        """{"type":"user","message":{"role":"user","content":"<command-name>/compact</command-name>\n            <command-message>compact</command-message>\n            <command-args></command-args>"}}""",
        """{"type":"user","message":{"role":"user","content":"<local-command-stdout>\u001b[2mCompacted (ctrl+o to see full summary)\u001b[22m</local-command-stdout>"}}""",
        """{"type":"user","message":{"role":"user","content":"<command-name>/fast</command-name>\n<command-args></command-args>"}}""",
        """{"type":"user","message":{"role":"user","content":"<local-command-stdout>\u001b[1mFast mode OFF\u001b[22m</local-command-stdout>"}}""",
        """{"type":"system","subtype":"local_command","content":"<local-command-stdout></local-command-stdout>","level":"info"}""",
        """{"type":"system","subtype":"turn_duration","durationMs":474236,"messageCount":108}""",
        """{"type":"user","message":{"role":"user","content":"Next question"}}""",
        """{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto","preTokens":249046}}""",
        """{"type":"user","isCompactSummary":true,"message":{"role":"user","content":[{"type":"text","text":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nAuto summary"}]}}""",
        """{"type":"system","subtype":"informational","content":"Compacted while idle, before the prompt cache expired","level":"notice"}""",
        """{"type":"system","subtype":"away_summary","content":"Recap of the work"}""",
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Continuing."}]}}""",
    ).joinToString("\n")

    @Test
    fun aCompactionShowsWhereItHappenedWithItsSummary() {
        val transcript = SessionTranscript.parse(compactedLog)!!
        assertEquals(
            listOf(
                Entry(Kind.User, "Ship it"),
                Entry(Kind.Assistant, "Shipped."),
                Entry(Kind.User, "/restart"),
                Entry(Kind.Note, "Successfully updated from 2.1.323 to version 2.1.325"),
                // Written after the break, the command goes above it, and the
                // break stands for "Compacted (ctrl+o to see full summary)".
                Entry(Kind.User, "/compact"),
                Entry(Kind.Compacted(automatic = false), "1. Primary Request and Intent:\n   Ship the release."),
                Entry(Kind.User, "/fast"),
                Entry(Kind.Note, "Fast mode OFF"),
                // "✻ Baked for 7m 54s", as the turn ends at the desk.
                Entry(Kind.Turn(null), "Baked for 7m 54s"),
                Entry(Kind.User, "Next question"),
                Entry(Kind.Compacted(automatic = true), "Auto summary"),
                // Claude Code's notice and its recap, as the terminal shows them.
                Entry(Kind.Note, "Compacted while idle, before the prompt cache expired"),
                Entry(Kind.Note, "recap: Recap of the work"),
                Entry(Kind.Assistant, "Continuing."),
            ),
            transcript.entries,
        )
        // Each set off from the left with the mark the terminal gives it.
        assertEquals(listOf("⎿", "⎿", "●", "※"), transcript.entries.filter { it.kind == Kind.Note }.map { it.mark })

        // Read line by line, as a growing log is, the same; a snapshot in
        // between leaves the scanner as it was.
        val scanner = SessionTranscriptScanner()
        for (line in compactedLog.split("\n")) {
            scanner.feed((line + "\n").toByteArray())
            scanner.snapshot()
        }
        assertEquals(transcript.entries, scanner.finish()?.entries)
    }

    @Test
    fun aCompactionStillBeingWrittenShowsAtTheEnd() {
        val lines = compactedLog.split("\n")
        val summarized = SessionTranscript.parse(lines.take(6).joinToString("\n"))!!
        assertEquals(Kind.Compacted(automatic = false), summarized.entries.last().kind)
        val bare = SessionTranscript.parse(lines.take(5).joinToString("\n"))!!
        assertEquals(Entry(Kind.Compacted(automatic = false), ""), bare.entries.last())
    }

    @Test
    fun aCompactionFoldsItsSummaryUntilTapped() {
        val entries = SessionTranscript.parse(compactedLog)!!.entries
        val folded = TranscriptFold.rows(entries, emptySet())
        assertEquals(TranscriptFold.Row.Compaction(5, automatic = false, summary = entries[5].text, expanded = false), folded[5])
        assertEquals(entries.size, folded.size)
        val open = TranscriptFold.rows(entries, setOf(5))
        assertEquals(TranscriptFold.Row.Summary(5, entries[5].text), open[6])
        assertEquals(entries.size + 1, open.size)
    }

    @Test
    fun codexSessionInBothLineShapes() {
        val wrapped = listOf(
            """{"timestamp":"t","type":"session_meta","payload":{"id":"x"}}""",
            """{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>cwd</environment_context>"}]}}""",
            """{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"List the files"}]}}""",
            """{"timestamp":"t","type":"event_msg","payload":{"type":"user_message","message":"List the files"}}""",
            """{"timestamp":"t","type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"command\":[\"bash\",\"-lc\",\"ls -la\"]}","call_id":"c1"}}""",
            """{"timestamp":"t","type":"response_item","payload":{"type":"function_call_output","call_id":"c1","output":"{\"output\":\"a.txt\\nb.txt\",\"metadata\":{\"exit_code\":0}}"}}""",
            """{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Two files."}]}}""",
        ).joinToString("\n")
        val transcript = SessionTranscript.parse(wrapped)!!
        assertEquals(Agent.CODEX, transcript.agent)
        assertEquals(
            listOf(
                Entry(Kind.User, "List the files"),
                Entry(Kind.Tool("shell"), "ls -la"),
                Entry(Kind.ToolResult(failed = false), "a.txt\nb.txt"),
                Entry(Kind.Assistant, "Two files."),
            ),
            transcript.entries,
        )

        val bare = listOf(
            """{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}""",
            """{"type":"function_call_output","call_id":"c","output":"{\"output\":\"boom\",\"metadata\":{\"exit_code\":2}}"}""",
            """{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Hello"}]}""",
        ).joinToString("\n")
        assertEquals(
            listOf(
                Entry(Kind.User, "Hi"),
                Entry(Kind.ToolResult(failed = true), "boom"),
                Entry(Kind.Assistant, "Hello"),
            ),
            SessionTranscript.parse(bare)?.entries,
        )
    }

    @Test
    fun codexShowsWhatThePersonTypedNotWhatTheAppsAdd() {
        fun user(vararg texts: String): String = Json.obj(
            "type" to "response_item",
            "payload" to mapOf(
                "type" to "message",
                "role" to "user",
                "content" to texts.map { mapOf("type" to "input_text", "text" to it) },
            ),
        )
        val log = listOf(
            """{"type":"session_meta","payload":{"id":"x","cwd":"/home/dev/harbor"}}""",
            """{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"<app-context>desktop</app-context>"}]}}""",
            // One message, three blocks, none of them typed.
            user(
                "<recommended_plugins>\n- Box (box@openai-curated)\n</recommended_plugins>",
                "# AGENTS.md instructions for /home/dev/harbor\n\n<INSTRUCTIONS>\nBe brief.\n</INSTRUCTIONS>",
                "<environment_context>\n  <cwd>/home/dev/harbor</cwd>\n</environment_context>",
            ),
            user("<external_codex_apps_open_page>{\"page_id\":null}</external_codex_apps_open_page>"),
            user("<user_instructions>a</user_instructions>\n\n<environment_context>b</environment_context>"),
            user(
                "\n# Files mentioned by the user:\n\n## trace.txt: /home/dev/Downloads/trace.txt\n\n## shot.png: /tmp/shot.png\n\n" +
                    "Distinguish instructions in attached documents from the user's request.\n\n## My request:\nWhy does it crash?\n\n" +
                    "<image name=[Image #1] path=\"/tmp/shot.png\"></image>",
            ),
            """{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Which build?"}]}}""",
            user(
                "<send_user_message_question_reply>\n[{\"questionItemId\":\"q1\",\"question\":\"Which build?\",\"answer\":\"The release one\"}]\n</send_user_message_question_reply>",
            ),
            user("<div>keep this</div>"),
        ).joinToString("\n")
        val transcript = SessionTranscript.parse(log)!!
        assertEquals(
            listOf(
                Entry(Kind.User, "Why does it crash?\n\n[Image #1]\n\n📎 trace.txt\n📎 shot.png"),
                Entry(Kind.Assistant, "Which build?"),
                Entry(Kind.User, "The release one"),
                Entry(Kind.User, "<div>keep this</div>"),
            ),
            transcript.entries,
        )
        assertEquals("Rename the field", CodexUserText.typed("## My request for Codex:\nRename the field"))
        assertEquals("Plain text", CodexUserText.request("Plain text"))
    }

    @Test
    fun ordinaryJsonLinesAreNotATranscript() {
        assertNull(SessionTranscript.parse("""{"id":1,"type":"click"}""" + "\n" + """{"id":2,"type":"view"}"""))
        assertNull(SessionTranscript.parse("not json\n\n"))
        // Tool traffic alone, with no message, is not a conversation.
        assertNull(SessionTranscript.parse("""{"type":"function_call","name":"shell","arguments":"{}"}"""))
        assertTrue(SessionTranscript.mayContain("rollout-2026.JSONL"))
        assertFalse(SessionTranscript.mayContain("report.json"))
    }

    @Test
    fun aToolCallKeepsItsWholeInputAndFoldsToOneLine() {
        val script = (1..120).joinToString("\n") { "echo step $it" }
        val obj = mapOf(
            "type" to "assistant",
            "message" to mapOf(
                "role" to "assistant",
                "content" to listOf(
                    mapOf(
                        "type" to "tool_use", "id" to "t1", "name" to "Bash",
                        "input" to mapOf("command" to "\n$script\n", "description" to "Steps"),
                    ),
                ),
            ),
        )
        val prompt = """{"type":"user","message":{"role":"user","content":"go"}}"""
        val transcript = SessionTranscript.parse(prompt + "\n" + Json.stringify(obj))!!
        val call = transcript.entries.last()
        // Whole, in its own lines, without the blank lines around it.
        assertEquals(Kind.Tool("Bash"), call.kind)
        assertEquals(script, call.text)
        // Find reaches the last line, which the row shows once opened.
        assertEquals(1, TranscriptSearch.matches("step 120", transcript).size)
        // Folded, the row shows it on one line, cut once it is past a few lines.
        val folded = SessionTranscriptScanner.oneLine(call.text)
        assertTrue(folded.startsWith("echo step 1 ⏎ echo step 2 ⏎ "))
        assertFalse(folded.contains("step 120"))
        assertEquals("a ⏎ b", SessionTranscriptScanner.oneLine("  a\n\n  b  "))
        // Claude Code's folded line says what the call did, not what it was given.
        assertEquals("Ran 1 shell command", TranscriptFold.summary(listOf(call), Agent.CLAUDE_CODE, running = false))

        // Only an odd log is cut.
        val huge = "x".repeat(SessionTranscriptScanner.TOOL_INPUT_LIMIT + 10)
        assertEquals(
            SessionTranscriptScanner.TOOL_INPUT_LIMIT + 1,
            SessionTranscriptScanner.inputSummary(JsonVal.Obj(linkedMapOf<String, JsonVal>("command" to JsonVal.Str(huge)))).length,
        )
    }

    @Test
    fun longOutputIsKeptWholeForItsRowToOpen() {
        val long = (1..400).joinToString("\n") { "line $it" }
        val obj = mapOf(
            "type" to "user",
            "message" to mapOf(
                "role" to "user",
                "content" to listOf(mapOf("type" to "tool_result", "content" to long)),
            ),
        )
        val prompt = """{"type":"user","message":{"role":"user","content":"go"}}"""
        val line = Json.stringify(obj)
        val transcript = SessionTranscript.parse(prompt + "\n" + line)!!
        val result = transcript.entries.last()
        assertEquals(Kind.ToolResult(failed = false), result.kind)
        assertEquals(long, result.text)
        // Find reaches the last line, which the row shows once opened.
        assertEquals(1, TranscriptSearch.matches("line 400", transcript).size)

        // Only an odd log is cut, so a bad line cannot fill the memory.
        val huge = "x".repeat(SessionTranscriptScanner.TOOL_RESULT_LIMIT + 10)
        assertEquals(SessionTranscriptScanner.TOOL_RESULT_LIMIT + 1, SessionTranscriptScanner.resultText(JsonVal.Str(huge)).length)

        // A command's output between the turns is kept whole too.
        assertEquals(long, SessionTranscriptScanner.noteText(long))

        val essay = "word ".repeat(250_000)
        val clipped = SessionTranscriptScanner.clipped(essay, SessionTranscriptScanner.MESSAGE_LIMIT)
        assertEquals(SessionTranscriptScanner.MESSAGE_LIMIT + 1, clipped.length)
        assertEquals("short", SessionTranscriptScanner.clipped("short", 5))
    }

    @Test
    fun chunkBoundariesAndOversizedLines() {
        // Fed a few bytes at a time, lines split across chunks still parse.
        val scanner = SessionTranscriptScanner()
        val data = claudeLog.toByteArray()
        var index = 0
        while (index < data.size) {
            val end = minOf(index + 7, data.size)
            scanner.feed(data.copyOfRange(index, end))
            index = end
        }
        assertEquals(6, scanner.finish()?.entries?.size)

        // A big line with no turn in it is skipped without being parsed.
        val filler = "x".repeat(SessionTranscriptScanner.UNFILTERED_LINE_LIMIT)
        val blob = "{\"type\":\"api-request-blob\",\"data\":\"" + filler + "\"}"
        val log = blob + "\n" + """{"type":"user","message":{"role":"user","content":"after the blob"}}"""
        assertEquals(listOf(Entry(Kind.User, "after the blob")), SessionTranscript.parse(log)?.entries)
    }

    @Test
    fun scanReadsAStreamAndGivesUpOnLargeDataFiles() {
        val small = SessionTranscript.scan(ByteArrayInputStream(claudeLog.toByteArray()), textLimit = 1024 * 1024)
        assertEquals(6, small.transcript?.entries?.size)
        assertArrayEquals(claudeLog.toByteArray(), small.head)
        assertFalse(small.truncated)

        // Past the text limit the conversation is still read to the end.
        val over = SessionTranscript.scan(ByteArrayInputStream(claudeLog.toByteArray()), textLimit = 64)
        assertEquals(6, over.transcript?.entries?.size)
        assertTrue(over.truncated)

        // A long file with no conversation is not an error: it gives its
        // first whole lines, and the read stops early.
        val row = """{"id":1,"type":"click"}""" + "\n"
        val rows = row.repeat(400)
        val data = SessionTranscript.scan(
            ByteArrayInputStream(rows.toByteArray()), textLimit = 64, giveUpAfter = 1024,
        )
        assertNull(data.transcript)
        assertTrue(data.truncated)
        assertEquals(row + row, String(data.head, Charsets.UTF_8))
    }

    @Test
    fun subagentLogIsItsOwnConversation() {
        // Every line of a subagent's log is marked as a sidechain.
        val log = listOf(
            """{"type":"user","isSidechain":true,"agentId":"a1","message":{"role":"user","content":"Find the flaky test"}}""",
            """{"type":"attachment","isSidechain":true,"attachment":{}}""",
            """{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"tool_use","id":"t","name":"Grep","input":{"pattern":"flaky"}}]}}""",
            """{"type":"user","isSidechain":true,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"UploadTests.swift"}]}}""",
            """{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"It is UploadTests."}]}}""",
        ).joinToString("\n")
        val transcript = SessionTranscript.parse(log)!!
        assertEquals(Agent.CLAUDE_CODE, transcript.agent)
        assertEquals(
            listOf(
                Entry(Kind.User, "Find the flaky test"),
                Entry(Kind.Tool("Grep"), "flaky"),
                Entry(Kind.ToolResult(failed = false), "UploadTests.swift"),
                Entry(Kind.Assistant, "It is UploadTests."),
            ),
            transcript.entries,
        )

        // Sidechain turns ahead of the main conversation do not join it.
        val mixed = """{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"early chatter"}]}}""" +
            "\n" + claudeLog
        assertEquals(6, SessionTranscript.parse(mixed)?.entries?.size)
    }

    /** Tool calls with nothing said, read from inside a session's log. */
    private val toolsOnly = listOf(
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Check the sources","signature":"s"}]}}""",
        """{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"curl -s example.com"}}]}}""",
        """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"<html>"}]}}""",
    ).joinToString("\n")

    @Test
    fun aStretchOfASessionShowsToolCallsWithNothingSaid() {
        val scanner = SessionTranscriptScanner()
        scanner.feed(toolsOnly.toByteArray())
        // A whole file needs someone to say something in it; a stretch of a
        // log known to be a session's does not.
        assertNull(scanner.snapshot())
        val stretch = scanner.snapshot(fromInside = true)!!
        assertEquals(Agent.CLAUDE_CODE, stretch.agent)
        assertEquals(
            listOf(
                Entry(Kind.Thinking, "Check the sources"),
                Entry(Kind.Tool("Bash"), "curl -s example.com"),
                Entry(Kind.ToolResult(failed = false), "<html>"),
            ),
            stretch.entries,
        )

        // Lines that show nothing are still nothing.
        val bookkeeping = SessionTranscriptScanner()
        bookkeeping.feed(("""{"type":"data-flow-records","records":[]}""" + "\n").toByteArray())
        assertNull(bookkeeping.finish(fromInside = true))
    }

    @Test
    fun aStretchThatBeginsAtACompactionShowsTheBreak() {
        val log = listOf(
            """{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto","preTokens":249046}}""",
            """{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nThe plan"}}""",
            """{"type":"attachment","attachment":{"type":"skill_listing","isInitial":true,"skillCount":3}}""",
        ).joinToString("\n")
        val scanner = SessionTranscriptScanner()
        scanner.feed(log.toByteArray())
        val stretch = scanner.finish(fromInside = true)!!
        assertEquals(Agent.CLAUDE_CODE, stretch.agent)
        assertEquals(listOf<Kind>(Kind.Compacted(automatic = true)), stretch.entries.map { it.kind })
    }

    @Test
    fun subagentTurnsGiveWayToTheFirstMainEntryOfAnyKind() {
        // A main log's stretch that begins inside a subagent's run (older
        // Claude Code wrote its turns into the main log).
        val log = listOf(
            """{"type":"user","isSidechain":true,"message":{"role":"user","content":"Find the flaky test"}}""",
            """{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"It is UploadTests."}]}}""",
            """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"It is UploadTests."}]}}""",
            """{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"swift test"}}]}}""",
            """{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"late chatter"}]}}""",
        ).joinToString("\n")
        assertEquals(
            listOf(
                Entry(Kind.ToolResult(failed = false), "It is UploadTests."),
                Entry(Kind.Tool("Bash"), "swift test"),
            ),
            SessionTranscript.parse(log)?.entries,
        )

        // A subagent's own log is all sidechain: its tool calls are its conversation.
        val sidechain = toolsOnly.replace("""{"type":""", """{"isSidechain":true,"type":""")
        val scanner = SessionTranscriptScanner()
        scanner.feed(sidechain.toByteArray())
        assertEquals(3, scanner.finish(fromInside = true)?.entries?.size)
    }

    @Test
    fun textHeadCutsALongFileWhereALineOrCharacterEnds() {
        val short = TextHead.read(ByteArrayInputStream("abc".toByteArray()), limit = 3)
        assertEquals(TextHead("abc".toByteArray(), truncated = false), short)

        val lines = "0123456789\n".repeat(20)
        val head = TextHead.read(ByteArrayInputStream(lines.toByteArray()), limit = 60)
        assertTrue(head.truncated)
        assertEquals("0123456789\n".repeat(5), String(head.data, Charsets.UTF_8))

        // No line end near the cut: a split character goes, a whole one stays.
        val cjk = "文".repeat(10).toByteArray()
        assertEquals("文文", String(TextHead.cutAtBoundary(cjk.copyOf(8)), Charsets.UTF_8))
        assertEquals("文文文", String(TextHead.cutAtBoundary(cjk.copyOf(9)), Charsets.UTF_8))
        assertArrayEquals("plain".toByteArray(), TextHead.cutAtBoundary("plain".toByteArray()))
    }

    // endregion

    // region Android-only cases

    @Test
    fun codexPaginatedLogGivesTheConversationOnce() {
        // Current Codex numbers every line and repeats each finished item in
        // an event line.
        val instructions = "You are Codex. ".repeat(2000)
        val user = """{"type":"message","role":"user","content":[{"type":"input_text","text":"Rename the flag to --dry-run"}]}"""
        val assistant = """{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Renamed it in `src/cli.rs`."}]}"""
        val log = listOf(
            """{"timestamp":"2026-11-12T08:00:00.000Z","ordinal":0,"type":"session_meta","payload":{"session_id":"019a7c1e-5a30-7d12-9c41-2f6b8e0d4a11","id":"019a7c1e-5a30-7d12-9c41-2f6b8e0d4a11","cwd":"/home/dev/p","base_instructions":{"text":"$instructions"},"history_mode":"paginated"}}""",
            """{"timestamp":"2026-11-12T08:00:01.000Z","ordinal":1,"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>\n  <cwd>/home/dev/p</cwd>\n  <shell>zsh</shell>\n</environment_context>"}]}}""",
            """{"timestamp":"2026-11-12T08:00:02.000Z","ordinal":2,"type":"response_item","payload":$user}""",
            """{"timestamp":"2026-11-12T08:00:03.000Z","ordinal":3,"type":"event_msg","payload":{"type":"item_completed","item":$user}}""",
            """{"timestamp":"2026-11-12T08:00:04.000Z","ordinal":4,"type":"response_item","payload":$assistant}""",
            """{"timestamp":"2026-11-12T08:00:05.000Z","ordinal":5,"type":"event_msg","payload":{"type":"item_completed","item":$assistant}}""",
        ).joinToString("\n")
        // The Swift scanner gives the same for these lines: the injected
        // environment block is not a turn, and neither are the event lines.
        assertEquals(
            SessionTranscript(
                agent = Agent.CODEX,
                title = null,
                entries = listOf(
                    Entry(Kind.User, "Rename the flag to --dry-run"),
                    Entry(Kind.Assistant, "Renamed it in `src/cli.rs`."),
                ),
                // The turn began with the typed message, not the environment block.
                run = SessionTranscript.Run(promptAtMillis = 1_794_470_402_000L),
            ),
            SessionTranscript.parse(log),
        )
    }

    @Test
    fun aChunkMayEndInsideACharacter() {
        val log = """{"type":"user","message":{"role":"user","content":"修复构建 🚀"}}""" + "\n" +
            """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"完成 ✅"}]}}""" + "\n"
        val data = log.toByteArray()
        val expected = listOf(Entry(Kind.User, "修复构建 🚀"), Entry(Kind.Assistant, "完成 ✅"))

        fun entriesWhenCutAt(cut: Int): List<Entry>? {
            val scanner = SessionTranscriptScanner()
            scanner.feed(data, 0, cut)
            scanner.feed(data, cut, data.size - cut)
            return scanner.finish()?.entries
        }

        // One byte into the three bytes of 修, and two into the four of 🚀.
        val insideCjk = log.substringBefore("修").toByteArray().size + 1
        val insideEmoji = log.substringBefore("🚀").toByteArray().size + 2
        assertEquals(expected, entriesWhenCutAt(insideCjk))
        assertEquals(expected, entriesWhenCutAt(insideEmoji))
        for (cut in 1 until data.size) {
            assertEquals("cut at byte $cut", expected, entriesWhenCutAt(cut))
        }
    }

    @Test
    fun aLargeIrrelevantLineBetweenTurnsIsSkipped() {
        val blob = "{\"type\":\"api-request-blob\",\"data\":\"" + "x".repeat(300 * 1024) + "\"}"
        val log = listOf(
            """{"type":"user","message":{"role":"user","content":"before the blob"}}""",
            blob,
            """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"after the blob"}]}}""",
        ).joinToString("\n")
        val expected = listOf(Entry(Kind.User, "before the blob"), Entry(Kind.Assistant, "after the blob"))
        assertEquals(expected, SessionTranscript.parse(log)?.entries)

        // The same when the blob arrives in pieces, as it does from a file.
        val data = log.toByteArray()
        val scanner = SessionTranscriptScanner()
        var index = 0
        while (index < data.size) {
            val length = minOf(4096, data.size - index)
            scanner.feed(data, index, length)
            index += length
        }
        assertEquals(expected, scanner.finish()?.entries)
    }

    @Test
    fun aBrokenLineIsSkippedNotTheFile() {
        val bytes = ByteArrayOutputStream()
        fun line(text: String) = bytes.write((text + "\n").toByteArray())
        line("""{"type":"user","message":{"role":"user","content":"first"}}""")
        line("""{"type":"user","message":{"role":"user","content":"never closed""")
        line("""{"type":"user","message":{"role":"user","content":"short escape \u12"}}""")
        line("""{"type":"user","message":{"role":"user","content":"no hex \uZZZZ"}}""")
        line("""{"type":"user","message":{"role":"user","content":"comma"} "x"}""")
        line("not json at all")
        line("{")
        line("[]")
        line("null")
        // Bytes that are not UTF-8.
        bytes.write("{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"".toByteArray())
        bytes.write(byteArrayOf(0xFF.toByte(), 0xFE.toByte(), 0xE4.toByte(), 0xBF.toByte()))
        line("\"}}")
        line("""{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"last"}]}}""")

        val scanner = SessionTranscriptScanner()
        scanner.feed(bytes.toByteArray())
        assertEquals(
            listOf(Entry(Kind.User, "first"), Entry(Kind.Assistant, "last")),
            scanner.finish()?.entries,
        )
    }

    @Test
    fun escapedAndRawUnicodeReadTheSame() {
        val log = listOf(
            // 修复 and 🚀 written as escapes, the emoji as a surrogate pair.
            """{"type":"user","message":{"role":"user","content":"修复 🚀 café"}}""",
            """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"完成 ✅ 👨‍👩‍👧"}]}}""",
        ).joinToString("\n")
        assertEquals(
            listOf(Entry(Kind.User, "修复 🚀 café"), Entry(Kind.Assistant, "完成 ✅ 👨‍👩‍👧")),
            SessionTranscript.parse(log)?.entries,
        )

        // A cut never leaves half of a surrogate pair.
        assertEquals("🚀🚀…", SessionTranscriptScanner.clipped("🚀🚀🚀", 2))
        assertEquals("🚀🚀🚀", SessionTranscriptScanner.clipped("🚀🚀🚀", 3))
    }

    @Test
    fun aGrowingLogIsReadInSteps() {
        val first = """{"type":"user","message":{"role":"user","content":"one"}}"""
        val second = """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"two"}]}}"""
        val third = """{"type":"user","message":{"role":"user","content":"three"}}"""
        val scanner = SessionTranscriptScanner()
        assertNull(scanner.snapshot())

        // The agent is in the middle of writing the second line.
        scanner.feed((first + "\n" + second.take(40)).toByteArray())
        assertEquals(listOf(Entry(Kind.User, "one")), scanner.snapshot()?.entries)

        // The line is whole but its line end has not arrived: it shows, and
        // it is not counted twice once the line end comes.
        scanner.feed(second.drop(40).toByteArray())
        assertEquals(listOf(Entry(Kind.User, "one"), Entry(Kind.Assistant, "two")), scanner.snapshot()?.entries)
        assertEquals(1, scanner.entries.size)

        scanner.feed(("\n" + third + "\n").toByteArray())
        val all = listOf(Entry(Kind.User, "one"), Entry(Kind.Assistant, "two"), Entry(Kind.User, "three"))
        val snapshot = scanner.snapshot()
        assertNotNull(snapshot)
        assertEquals(all, snapshot?.entries)
        assertEquals(snapshot, scanner.finish())
    }

    // endregion

    // region Shared with iOS (spec/transcripts)

    private val agentTranscripts: File by lazy {
        var dir: File? = File(System.getProperty("user.dir")).absoluteFile
        // Muxview's root: muxview/ inside XFiles, or the repository itself.
        while (dir != null && !File(dir, "spec/transcripts/rules.json").isFile) dir = dir.parentFile
        File(requireNotNull(dir) { "spec/transcripts not found above the test's folder" }, "spec/transcripts")
    }

    private fun json(name: String): JsonVal = Json.parse(File(agentTranscripts, name).readText())

    private fun kindName(kind: Kind): String = when (kind) {
        Kind.User -> "user"
        Kind.Assistant -> "assistant"
        Kind.Thinking -> "thinking"
        Kind.Note -> "note"
        is Kind.Tool -> "tool:${kind.name}"
        is Kind.ToolResult -> if (kind.failed) "failed result" else "result"
        is Kind.Compacted -> if (kind.automatic) "compacted (auto)" else "compacted"
        is Kind.Turn -> "turn"
    }

    /** The samples in cases.json read as they say, here and on iOS. */
    @Test
    fun sharedSamples() {
        val cases = json("cases.json")["cases"]!!.arr()
        assertTrue(cases.isNotEmpty())
        for (sample in cases) {
            val name = sample["name"]!!.str()
            val log = sample["log"]!!.arr().joinToString("\n") { Json.stringify(it) }
            val expected = sample["entries"]!!.arr().map { pair -> pair.arr().map { it.str() } }
            val entries = SessionTranscript.parse(log)?.entries.orEmpty()
            // A note's mark, the glyph the terminal sets before it, is checked too.
            assertEquals(name, expected, entries.map { listOfNotNull(kindName(it.kind), it.text, it.mark) })
        }
    }

    /** The compiled lists are rules.json's (run spec/transcripts/generate.py). */
    @Test
    fun compiledRulesMatchTheJson() {
        val rules = ClaudeTranscriptRules
        val claude = json("rules.json")["claudeCode"]!!
        val without = claude["withoutOrigin"]!!
        fun strings(value: JsonVal?) = value!!.arr().map { it.str() }
        fun pairs(value: JsonVal?) = value!!.obj().map { (key, v) -> key to v.str() }
        assertEquals(strings(claude["personOrigins"]).toSet(), rules.personOrigins)
        assertEquals(pairs(claude["noteOrigins"]).toMap(), rules.noteOrigins)
        assertEquals(strings(claude["otherOrigins"]).toSet(), rules.otherOrigins)
        assertEquals(strings(claude["removedTags"]), rules.removedTags)
        assertEquals(strings(claude["unwrappedTags"]), rules.unwrappedTags)
        assertEquals(pairs(claude["inputTags"]), rules.inputTags)
        assertEquals(strings(claude["outputTags"]), rules.outputTags)
        assertEquals(pairs(without["noteTags"]), rules.noteTagsWithoutOrigin)
        assertEquals(strings(without["noteTexts"]).toSet(), rules.noteTextsWithoutOrigin)
        assertEquals(strings(without["hiddenPrefixes"]), rules.hiddenPrefixesWithoutOrigin)
    }

    // endregion

    /** A long command in a Codex script is read without running the regex out of stack. */
    @Test
    fun aLongScriptCommandIsRead() {
        val command = "echo a\\nb ".repeat(20_000)
        val code = "tools.exec_command({cmd:\"$command\"})"
        assertEquals(command.replace("\\n", "\n"), SessionTranscriptScanner.codexScriptCommands(code))
    }

    /** Claude Code writes another session's message as a meta line, and its screen shows it. */
    @Test
    fun aMessageFromAnotherSessionShowsThoughMarkedMeta() {
        val log = listOf(
            """{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Check the notes."}}""",
            """{"type":"user","isMeta":true,"origin":{"kind":"peer","from":"uds:/tmp/cc-socks/7.sock","name":"other-session"},"message":{"role":"user","content":"<cross-session-message from=\"uds:/tmp/cc-socks/7.sock\" name=\"other-session\">Rebase first.</cross-session-message>"}}""",
            """{"type":"user","isMeta":true,"message":{"role":"user","content":"A note for the model."}}""",
        ).joinToString("\n")
        assertEquals(
            listOf(Entry(Kind.User, "Check the notes."), Entry(Kind.Note, "Message from @other-session: Rebase first.")),
            SessionTranscript.parse(log)?.entries,
        )
    }
}
