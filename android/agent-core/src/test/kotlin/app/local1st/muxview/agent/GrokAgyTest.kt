package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.agent.transcript.SessionTranscriptScanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Grok Build (1.0.92) and the Antigravity CLI (1.5.22) as agent apps: where their sessions are,
 * how their logs read, what their screens show (read through Herdr 0.9.5 on 2026-12-02, with the
 * paths replaced), how XFiles starts them, and how a running one is tied to its log. Mirrors iOS
 * `GrokAgyTests`; the screens are the same files.
 */
class GrokAgyTest {
    private fun fixture(name: String): String =
        requireNotNull(javaClass.classLoader!!.getResourceAsStream(name)) { name }.use { it.readBytes().toString(Charsets.UTF_8) }

    private val grok = AgentHome(kind = AgentKind.GROK, path = "/home/dev/.grok", binaryInstalled = true)
    private val agy = AgentHome(kind = AgentKind.AGY, path = "/home/dev/.gemini/antigravity-cli", binaryInstalled = true)
    private val agyId = "8abc0004-ef56-4a01-ab23-456789abcdef"

    // region Folders

    @Test
    fun probeFindsBothFolders() {
        val output = listOf(
            "xf-agent grok /home/dev/.grok",
            "xf-bin grok",
            "xf-agent agy /home/dev/.gemini/antigravity-cli",
            "xf-done",
        ).joinToString("\n")
        assertEquals(
            listOf(
                AgentHome(kind = AgentKind.GROK, path = "/home/dev/.grok", binaryInstalled = true),
                AgentHome(kind = AgentKind.AGY, path = "/home/dev/.gemini/antigravity-cli", binaryInstalled = false),
            ),
            AgentProbe.parse(output),
        )
        assertTrue(AgentProbe.command().contains("agy:.gemini/antigravity-cli"))
        assertEquals(AgentKind.GROK, AgentKind.kind(forFolderName = ".grok"))
        assertEquals(AgentKind.AGY, AgentKind.kind(forFolderName = "antigravity-cli"))
        assertNull(AgentKind.kind(forFolderName = ".gemini"))
    }

    @Test
    fun instructionsAndSettingsFiles() {
        assertEquals("/home/dev/.grok/AGENTS.md", AgentKind.GROK.instructionsPath(grok.path))
        // The Antigravity CLI reads ~/.gemini/GEMINI.md, beside its folder.
        assertEquals("/home/dev/.gemini/GEMINI.md", AgentKind.AGY.instructionsPath(agy.path))
        assertEquals("config.toml", AgentKind.GROK.settingsFileName)
        assertEquals("settings.json", AgentKind.AGY.settingsFileName)
        assertTrue(AgentDocumentKind.SUBAGENT.available(AgentKind.GROK))
        assertTrue(AgentDocumentKind.RULE.available(AgentKind.GROK))
        assertFalse(AgentDocumentKind.MEMORY.available(AgentKind.GROK))
        assertFalse(AgentDocumentKind.SUBAGENT.available(AgentKind.AGY))
    }

    // endregion

    // region Sessions

    @Test
    fun grokSessionsAreFoldersNamedByTheirId() {
        val output = listOf(
            "xf-s 1796223927 5120 sessions/%2Fhome%2Fdev%2Fmy%20project/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl",
            "xf-s 1796224000 900 sessions/%2Fhome%2Fdev%2F.grok%2Fworktrees%2Fproject%2Fsubagent-3f2a/01a2aaab-bbbb-7ccc-8ddd-eeeeffff0002/chat_history.jsonl",
            "xf-done",
        ).joinToString("\n")
        val sessions = AgentSessionScan.parseList(output, grok)!!
        // A subagent's worktree session is the subagent's, not one to open.
        assertEquals(listOf("01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001"), sessions.map { it.id })
        assertEquals("/home/dev/my project", sessions[0].cwd)
        assertEquals(
            "/home/dev/.grok/sessions/%2Fhome%2Fdev%2Fmy%20project/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl",
            sessions[0].path,
        )
        assertTrue(AgentSessionScan.listScript(grok).joinToString("").contains("sessions/*/*/"))
        assertEquals("/home/dev", AgentSessionScan.grokFolder("%2Fhome%2Fdev"))
        assertNull(AgentSessionScan.grokFolder("relative"))
    }

    @Test
    fun grokDetailsComeFromItsSummary() {
        val path = "/home/dev/.grok/sessions/%2Fhome%2Fdev/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl"
        val output = listOf(
            "xf-f $path",
            """"aiTitle":"Run ls -la directory listing command"""",
            """"cwd": "/home/dev/project"""",
            """"firstPrompt":"Run the shell command 'ls -la' here.\n</user_query>"""",
            "xf-done",
        ).joinToString("\n")
        val detail = AgentSessionScan.parseDetails(output)[path]
        assertEquals("Run ls -la directory listing command", detail?.title)
        assertEquals("/home/dev/project", detail?.cwd)
        assertEquals("Run the shell command 'ls -la' here.", detail?.firstPrompt)
    }

    @Test
    fun agySessionsAndTheirFolderFromTheConversationRecord() {
        val output = listOf(
            "xf-s 1796223927 4096 brain/$agyId/.system_generated/logs/transcript_full.jsonl",
            "xf-done",
        ).joinToString("\n")
        val sessions = AgentSessionScan.parseList(output, agy)!!
        assertEquals(listOf(agyId), sessions.map { it.id })
        assertNull("The folder is in the conversation's record, read with the details", sessions[0].cwd)

        // `<id>:` then the URI's length, as the record keeps it.
        val uri = "file:///home/dev/my%20project/".toByteArray()
        val bytes = "$agyId:".toByteArray().toMutableList()
        bytes += uri.size.toByte()
        bytes += uri.toList()
        bytes += listOf(0x12.toByte(), 0x04.toByte())
        val hex = bytes.joinToString("") { "%02x".format(it.toInt() and 0xFF) }
        val path = sessions[0].path
        val details = AgentSessionScan.parseDetails(
            listOf(
                "xf-f $path",
                "xf-title \"List the folder\\'s files \\\"now\\\"\"",
                """"firstPrompt":"Run ls -la here.\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is"""",
                "xf-ws $hex",
                "xf-done",
            ).joinToString("\n"),
        )
        assertEquals("List the folder's files \"now\"", details[path]?.title)
        assertEquals("Run ls -la here.", details[path]?.firstPrompt)
        assertEquals("/home/dev/my project", details[path]?.cwd)
    }

    @Test
    fun agyTitlesAreTextFormatStrings() {
        assertEquals("a\nb\t\"c\" \\ é", AgyRecords.textFormatString(""""a\nb\t\"c\" \\ \303\251""""))
        assertEquals("cut sh…", AgyRecords.textFormatString("\"cut sh"))
        assertNull(AgyRecords.textFormatString("no quote"))
        // A record of another conversation is not this one's.
        assertNull(AgyRecords.workspace("00", "/x/brain/$agyId/.system_generated/logs/transcript_full.jsonl"))
    }

    // endregion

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

    /** Grok, like Codex and the Antigravity CLI, heads each tool call on a line of its own; Claude Code folds a run into one line. */
    @Test
    fun stepAgentsHeadEachCall() {
        assertFalse(SessionTranscript.Agent.CLAUDE_CODE.headsEachStep)
        assertTrue(SessionTranscript.Agent.CODEX.headsEachStep)
        assertTrue(SessionTranscript.Agent.GROK.headsEachStep)
        assertTrue(SessionTranscript.Agent.ANTIGRAVITY.headsEachStep)
        val run = listOf(
            Entry(Kind.Tool("Ran"), "ls -la"),
            Entry(Kind.ToolResult(false), "total 0"),
            Entry(Kind.Tool("Read"), "notes/todo.md"),
        )
        assertEquals(listOf("Ran  ls -la", "Read  notes/todo.md"), SessionTranscript.stepHeadings(run))
    }

    // endregion

    // region Grok's screens

    @Test
    fun grokBoxEmptyAndTyped() {
        assertEquals(true, GrokScreens.inputBox(fixture("grok/grok-ready.ansi"))?.isEmpty)
        assertEquals("first line draft", GrokScreens.inputBox(fixture("grok/grok-typed.ansi"))?.text)
        assertEquals("first line draft", AgentScreens.inputBox(AgentKind.GROK, fixture("grok/grok-typed.ansi"))?.text)
    }

    @Test
    fun grokStatusLinesAreTheBoxEdgeAndTheKeys() {
        // Just started, Grok shows no keys under its box.
        assertEquals(listOf("Grok 4.7 (high) · always-approve"), GrokScreens.statusLines(fixture("grok/grok-ready.ansi")))
        assertEquals(
            listOf("Grok 4.7 (high) · always-approve", "Shift+Tab:mode  │  Ctrl+c:cancel  │  Ctrl+x:shortcuts"),
            GrokScreens.statusLines(fixture("grok/grok-working.txt")),
        )
    }

    @Test
    fun grokWorkingLine() {
        val activity = GrokScreens.activity(fixture("grok/grok-working.txt"))!!
        assertEquals("Waiting for response… 2.5s", activity.verb)
        assertEquals("2.5s ⇣1.33k", activity.trailing)
        assertNull(GrokScreens.activity(fixture("grok/grok-ready.ansi")))
    }

    @Test
    fun grokTrustQuestionIsADialogThoughHerdrSaysIdle() {
        val screen = fixture("grok/grok-trust.txt")
        val dialog = AgentScreens.idleDialog(AgentKind.GROK, screen)!!
        assertTrue(dialog, dialog.startsWith(GrokScreens.TRUST_QUESTION))
        assertTrue(dialog, dialog.endsWith("No, quit                     n"))
        assertEquals(listOf("y", "n"), AgentScreens.choiceKeys(AgentKind.GROK, dialog))
        // No box: a message typed now would answer the question.
        assertNull(GrokScreens.inputBox(screen))
        assertNull(AgentScreens.idleDialog(AgentKind.GROK, fixture("grok/grok-ready.ansi")))
    }

    @Test
    fun grokPermissionChoicesInTheirGutter() {
        val screen = fixture("grok/grok-permission.txt")
        val dialog = AgentScreens.dialog(AgentKind.GROK, screen)
        assertTrue(dialog, dialog.startsWith("›  Create hello.txt containing the word hi"))
        assertTrue(dialog, dialog.contains("2 (●) Yes, proceed"))
        assertTrue(dialog, dialog.contains("  (○) Yes, and don't ask again"))
        assertTrue(dialog, dialog.endsWith("Esc:scrollback"))
        assertEquals(listOf("2", "3", "4"), AgentScreens.choiceKeys(AgentKind.GROK, dialog))
        assertNull(GrokScreens.inputBox(screen))
        val asking = GrokScreens.activity(screen)!!
        assertEquals("Create hello.txt containing the word hi… 1.2s", asking.verb)
    }

    // endregion

    // region The Antigravity CLI's screens

    @Test
    fun agyBoxEmptyWithItsGreyHintAndTyped() {
        val ready = fixture("agy/agy-ready.ansi")
        assertEquals("The grey hint is not typed text", true, AgyScreens.inputBox(ready)?.isEmpty)
        assertEquals("first line draft", AgyScreens.inputBox(fixture("agy/agy-typed.ansi"))?.text)
        assertEquals(1, AgyScreens.statusLines(ready)?.size)
        assertTrue(AgyScreens.statusLines(ready)?.first()?.endsWith("auto · Gemini 4 Neon · high") == true)
    }

    @Test
    fun agyWorkingLineAndItsTip() {
        val activity = AgyScreens.activity(fixture("agy/agy-working.txt"))!!
        assertEquals("Running command...", activity.verb)
        assertEquals(listOf("Tip: When rejecting an edit, press tab to amend with feedback explaining why."), activity.notes)
        assertNull(AgyScreens.activity(fixture("agy/agy-ready.ansi")))
    }

    @Test
    fun agyPermissionIsNumberedAsClaudeCodes() {
        val screen = fixture("agy/agy-permission.txt")
        val dialog = AgentScreens.dialog(AgentKind.AGY, screen)
        assertTrue(dialog, dialog.contains("Run this command?"))
        assertEquals(listOf("1", "2", "3", "4"), AgentScreens.choiceKeys(AgentKind.AGY, dialog))
        assertNull(AgyScreens.inputBox(screen))
    }

    @Test
    fun agyTrustDialogHasNoNumbers() {
        val dialog = AgentScreens.dialog(AgentKind.AGY, fixture("agy/agy-trust.txt"))
        assertTrue(dialog, dialog.contains("Yes, I trust this folder"))
        // The screen picks it with ↑ ↓ and Enter.
        assertEquals(emptyList<String>(), AgentScreens.choiceKeys(AgentKind.AGY, dialog))
    }

    // endregion

    // region Idle tabs

    // endregion

    // region How Grok's turns ended

    /**
     * Grok Build 1.0.92's words for each kind of end, as its screen showed them for a made-up
     * session resumed in a scratch terminal (2026-12-03). Mirrors iOS `testGrokTurnEndsInItsWords`.
     */
    @Test
    fun grokTurnEndsInItsWords() {
        fun words(stop: String?, ms: Double?, category: String? = null, trigger: String? = null, result: String? = null): String =
            GrokTurnEnds.words(stop, ms, category, trigger, result).first
        val finished = listOf(
            7340.0 to "7.3s", 9940.0 to "9.9s", 9960.0 to "10.0s", 40.0 to "0.0s", 12600.0 to "12s", 59999.0 to "59s",
            60000.0 to "1m0s", 65000.0 to "1m5s", 707_000.0 to "11m47s", 3_659_000.0 to "1h0m", 90_061_000.0 to "25h1m",
        )
        for ((ms, shown) in finished) assertEquals("$ms", "Worked for $shown", words("end_turn", ms))
        assertEquals("Turn completed.", words("end_turn", null))
        assertEquals("a stop Grok does not name reads as finished", "Worked for 1.5s", words("max_tokens", 1500.0))

        assertEquals("Turn cancelled by user in 3.2s.", words("cancelled", 3200.0, "MidTurnAbort", "ctrl_c"))
        assertEquals("Turn cancelled by user in 1.5s.", words("cancelled", 1500.0, null, "ctrl_c"))
        assertEquals("Turn cancelled in 4.1s.", words("cancelled", 4100.0, "MidTurnAbort"))
        assertEquals("Turn cancelled because a permission prompt was dismissed in 5.8s.", words("cancelled", 5757.0, "PermissionCancelled"))
        assertEquals("Turn cancelled because a permission prompt was dismissed.", words("cancelled", null, "PermissionCancelled"))
        assertEquals("Turn cancelled because a permission was denied in 6.2s.", words("cancelled", 6200.0, "PermissionRejected"))
        assertEquals("the kind before the gesture", "Turn cancelled by a hook in 1.5s.", words("cancelled", 1500.0, "HookStopped", "session_close"))
        assertEquals("Turn blocked by a hook in 8.1s.", words("cancelled", 8100.0, "HookDenied"))
        assertEquals("Turn cancelled after reaching the turn limit in 9.1s.", words("cancelled", 9100.0, "max_turns_reached"))
        assertEquals("Turn cancelled by user in 1.5s.", words("cancelled", 1500.0, "action_stationarity", "ctrl_c"))
        assertEquals("Turn cancelled because the session closed in 1.5s.", words("cancelled", 1500.0, "MidTurnAbort", "session_delete"))
        assertEquals("Turn cancelled because the session shut down in 1.5s.", words("cancelled", 1500.0, "MidTurnAbort", "shutdown"))
        assertEquals("Turn cancelled in 1.5s.", words("cancelled", 1500.0, "MidTurnAbort", "daemon"))
        assertEquals("Turn cancelled in 1.5s.", words("cancelled", 1500.0, null, "Esc"))

        val failed = GrokTurnEnds.words("error", 90000.0, null, null, "reqwest error stream: error sending request")
        assertEquals("Turn failed in 1m30s: reqwest error stream: error sending request. Try sending again.", failed.first)
        assertTrue(failed.second)
        assertEquals("Turn failed in 1.5s: Stream ended. Try sending again.", words("error", 1500.0, result = "Stream ended."))
        assertEquals("Turn failed in 1.5s: Something went wrong. Try sending again.", words("error", 1500.0, result = "Request failed."))
        assertEquals("Turn failed in 1.5s: Something went wrong. Try sending again.", words("error", 1500.0, result = "   "))
        assertEquals("Turn failed: Stream ended. Try sending again.", words("error", null, result = "Stream ended"))
        assertEquals("Turn failed in 1.5s: Grok stopped.", words("interrupted", 1500.0, result = "Grok stopped."))
        assertEquals(
            "Turn failed: Grok stopped before this turn finished (the agent process exited or was restarted). Committed tool results were kept.",
            words("interrupted", null),
        )
        assertFalse(GrokTurnEnds.words("cancelled", 1.0, null, null, null).second)
    }

    private fun turnCompleted(stop: String, ms: Int?, at: Long, meta: String = ""): String {
        val elapsed = ms?.let { ",\"elapsed_ms\":$it" }.orEmpty()
        return "{\"timestamp\":${at / 1000},\"method\":\"_x.ai/session/update\",\"params\":{\"sessionId\":\"s\",\"update\":{\"sessionUpdate\":\"turn_completed\",\"prompt_id\":\"p\",\"stop_reason\":\"$stop\",\"usage\":{\"modelUsage\":{\"grok-4.7-build\":{\"inputTokens\":1}}}$elapsed},\"_meta\":{\"eventId\":\"e\",\"agentTimestampMs\":$at$meta}}}"
    }

    /** The updates file is read as it grows: what the command printed is carried on from where the last reading stopped. */
    @Test
    fun grokTurnEndsReadFromItsUpdates() {
        val first = listOf(
            "xf-ends 0 5000",
            "u 0",
            turnCompleted("end_turn", 7340, 1_796_278_723_085),
            "u 1",
            "u 1",
            turnCompleted("cancelled", 3200, 1_796_278_800_000, ",\"cancelTrigger\":\"ctrl_c\",\"cancellationCategory\":\"MidTurnAbort\""),
            "xf-upto 4800",
        ).joinToString("\n")
        val read = requireNotNull(GrokTurnEnds.read(first.toByteArray(), GrokTurnEnds.Reading()))
        assertEquals("up to the last whole line", 4800L, read.offset)
        assertEquals(1, read.prompt)
        assertEquals(listOf(GrokTurnEnds.End("Worked for 7.3s", 1_796_278_723_085, false)), read.ends.byPrompt[0])
        assertEquals(listOf("Turn cancelled by user in 3.2s."), read.ends.byPrompt[1]?.map { it.text })

        // A reply to a finished background task is a turn of its own, under the same prompt.
        val more = "xf-ends 4800 5200\n" + turnCompleted("end_turn", 2000, 1_796_278_900_000) + "\nxf-upto 400\n"
        val later = requireNotNull(GrokTurnEnds.read(more.toByteArray(), read))
        assertEquals(5200L, later.offset)
        assertEquals(listOf("Turn cancelled by user in 3.2s.", "Worked for 2.0s"), later.ends.byPrompt[1]?.map { it.text })

        assertNull("cut short on the way: asked again", GrokTurnEnds.read("xf-ends 4800 5200\nu 2\n".toByteArray(), read))
        assertNull("not where the reading stood", GrokTurnEnds.read("xf-ends 100 5200\nxf-upto 0".toByteArray(), read))
        val anew = requireNotNull(GrokTurnEnds.read("xf-ends 0 90\nxf-upto 90".toByteArray(), later))
        assertEquals("a file written anew is read anew", GrokTurnEnds(), anew.ends)
        assertEquals(GrokTurnEnds.Reading(), GrokTurnEnds.read("xf-no-ends\n".toByteArray(), later))
        assertNull(GrokTurnEnds.read("grok: not found".toByteArray(), later))

        val command = GrokTurnEnds.command("/home/dev/.grok/sessions/%2Fhome%2Fdev/0199/chat_history.jsonl", 4800).joinToString("\n")
        assertTrue(command, command.contains("'/home/dev/.grok/sessions/%2Fhome%2Fdev/0199/updates.jsonl'"))
        assertTrue(command, command.contains("o=4800"))
    }

    /**
     * The command itself, run by this machine's shell on an updates file as Grok writes it: a
     * last line still being written waits for the next reading, and a message that only quotes
     * Grok's words is not a turn's end.
     */
    @Test
    fun grokTurnEndsCommandReadsTheFileAsItGrows() {
        val dir = kotlin.io.path.createTempDirectory("xf grok's ends").toFile()
        try {
            val updates = java.io.File(dir, "updates.jsonl")
            fun user(index: Int, text: String) =
                "{\"timestamp\":1,\"method\":\"_x.ai/session/update\",\"params\":{\"sessionId\":\"s\",\"update\":{\"sessionUpdate\":\"user_message_chunk\",\"content\":{\"type\":\"text\",\"text\":\"$text\"}},\"_meta\":{\"promptIndex\":$index}}}"
            val quoting = "{\"timestamp\":1,\"method\":\"_x.ai/session/update\",\"params\":{\"sessionId\":\"s\",\"update\":{\"sessionUpdate\":\"agent_message_chunk\",\"content\":{\"type\":\"text\",\"text\":\"It wrote \\\"sessionUpdate\\\":\\\"turn_completed\\\" and \\\"promptIndex\\\":7.\"}}}}"
            fun run(offset: Long): ByteArray {
                val script = GrokTurnEnds.command(java.io.File(dir, "chat_history.jsonl").path, offset).joinToString("\n")
                val process = ProcessBuilder("/bin/sh", "-c", script).start()
                val out = process.inputStream.readBytes()
                process.waitFor()
                return out
            }
            val first = user(0, "Hello") + "\n" + quoting + "\n" + turnCompleted("end_turn", 3600, 1_796_278_723_085) + "\n"
            val half = user(1, "Build it")
            updates.writeText(first + half.substring(0, 40))
            val read = requireNotNull(GrokTurnEnds.read(run(0), GrokTurnEnds.Reading()))
            assertEquals("whole lines only", first.toByteArray().size.toLong(), read.offset)
            assertEquals(mapOf(0 to listOf(GrokTurnEnds.End("Worked for 3.6s", 1_796_278_723_085, false))), read.ends.byPrompt)

            updates.appendText(half.substring(40) + "\n" + turnCompleted("cancelled", 1500, 1_796_278_800_000, ",\"cancelTrigger\":\"esc\"") + "\n")
            val later = requireNotNull(GrokTurnEnds.read(run(read.offset), read))
            assertEquals(updates.length(), later.offset)
            assertEquals(1, later.prompt)
            assertEquals(listOf("Turn cancelled by user in 1.5s."), later.ends.byPrompt[1]?.map { it.text })
            assertEquals("nothing new", later, GrokTurnEnds.read(run(later.offset), later))

            updates.writeText(user(0, "Again") + "\n")
            val anew = requireNotNull(GrokTurnEnds.read(run(later.offset), later))
            assertEquals("written anew: read from its start", GrokTurnEnds(), anew.ends)
            assertEquals(updates.length(), anew.offset)

            updates.delete()
            assertEquals(GrokTurnEnds.Reading(), GrokTurnEnds.read(run(anew.offset), anew))
        } finally {
            dir.deleteRecursively()
        }
    }

    // endregion

    // region Starting them

    /**
     * Grok Build's own model list (`~/.grok/models_cache.json`, its shape in 1.0.92): New Session
     * offers its models in its order with the efforts each takes, and puts the pick on the command
     * line. Mirrors iOS `testGrokModelListGivesTheStartOptions`.
     */
    @Test
    fun grokModelListGivesTheStartOptions() {
        val file = """
            {"fetched_at":"2026-12-03T06:10:13Z","grok_version":"1.0.92","models":{
             "grok-4.7":{"info":{"id":"grok-4.7","name":"Grok 4.7","description":"The latest model","hidden":false,
              "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":[
               {"id":"xhigh","value":"xhigh","label":"Extra High","default":false},{"id":"high","value":"high","label":"High","default":true},
               {"id":"medium","value":"medium","label":"Medium","default":false},{"id":"low","value":"low","label":"Low","default":false}]}},
             "grok-4.7-build-fast":{"info":{"id":"grok-4.7-build-fast","name":"Grok 4.7 Fast","description":"Fast variant.","hidden":false,
              "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":[
               {"id":"high","value":"high","default":true},{"id":"low","value":"low","default":false}]}},
             "grok-4.5":{"info":{"id":"grok-4.5","name":"Grok 4.5","description":null,"hidden":false,
              "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":[
               {"id":"high","value":"high","default":true},{"id":"medium","value":"medium","default":false},{"id":"low","value":"low","default":false}]}},
             "grok-internal":{"info":{"id":"grok-internal","name":"Internal","hidden":true,"reasoning_efforts":[]}}
            }}
        """.trimIndent()
        val catalog = requireNotNull(CodexModelCatalog.parse(file))
        assertEquals("in the file's order, the hidden one left out", listOf("grok-4.7", "grok-4.7-build-fast", "grok-4.5"), catalog.listed.map { it.slug })
        assertEquals(listOf("low", "medium", "high", "xhigh"), catalog.model("grok-4.7")?.efforts)
        assertEquals("high", catalog.model("grok-4.7")?.defaultEffort)
        assertEquals("The latest model", catalog.model("grok-4.7")?.summary)
        assertNull(catalog.model("grok-4.5")?.summary)
        assertEquals("Grok 4.7 Fast", CodexModelCatalog.displayName("grok-4.7-build-fast", catalog))

        assertEquals(listOf("grok-4.7", "grok-4.7-build-fast", "grok-4.5"), AgentStartOptions.models(AgentKind.GROK, catalog))
        assertEquals("no list read: its settings decide", emptyList<String>(), AgentStartOptions.models(AgentKind.GROK, null))
        assertEquals(listOf("low", "medium", "high"), AgentStartOptions.efforts(AgentKind.GROK, "grok-4.5", catalog))
        assertEquals(listOf("low", "medium", "high", "xhigh"), AgentStartOptions.efforts(AgentKind.GROK, null, catalog))
        assertEquals(AgentStartOptions.GROK_EFFORTS, AgentStartOptions.efforts(AgentKind.GROK, null, null))

        val picked = AgentStartOptions(mode = "default", effort = "high", model = "grok-4.7-build-fast")
        assertEquals(
            listOf("--permission-mode", "default", "--model", "grok-4.7-build-fast", "--reasoning-effort", "high"),
            picked.arguments(AgentKind.GROK, catalog),
        )
        // An effort the model does not take, and a model the list lacks, are dropped.
        assertEquals(AgentStartOptions(model = "grok-4.5"), AgentStartOptions(effort = "xhigh", model = "grok-4.5").known(AgentKind.GROK, catalog))
        assertNull(AgentStartOptions(model = "grok-9").known(AgentKind.GROK, catalog).model)
        // Before the list is read, a model picked from it stays.
        assertEquals("grok-4.5", AgentStartOptions(model = "grok-4.5").known(AgentKind.GROK).model)
    }

    // endregion

    // region The session a process runs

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

    // region Following /new and switching a running one

    @Test
    fun grokPermissionKeysMoveWithTabAndCancelWithCtrlC() {
        val dialog = AgentScreens.dialog(AgentKind.GROK, fixture("grok/grok-permission.txt"))
        val keys = AgentScreens.dialogKeys(AgentKind.GROK, dialog)
        // The always-approve row has no number: Tab reaches it, Enter picks it.
        assertEquals(listOf("2", "3", "4", "tab", "enter", "ctrl+c"), keys.map { it.second })
        assertFalse("Esc only moves the focus to the scrollback", keys.any { it.second == "esc" })
        // With the focus on the scrollback, Tab brings it back.
        val away = AgentScreens.dialog(AgentKind.GROK, fixture("grok/grok-permission-scrollback.txt"))
        val awayKeys = AgentScreens.dialogKeys(AgentKind.GROK, away).map { it.second }
        assertTrue("$awayKeys", "tab" in awayKeys)
        assertTrue("$awayKeys", "ctrl+c" in awayKeys)
        // The trust question takes its letters and Enter.
        val trust = AgentScreens.idleDialog(AgentKind.GROK, fixture("grok/grok-trust.txt"))!!
        assertEquals(listOf("y", "n", "enter"), AgentScreens.dialogKeys(AgentKind.GROK, trust).map { it.second })
        // The Antigravity CLI's keep Esc.
        val agyDialog = AgentScreens.dialog(AgentKind.AGY, fixture("agy/agy-permission.txt"))
        assertEquals(listOf("esc", "enter"), AgentScreens.dialogKeys(AgentKind.AGY, agyDialog).takeLast(2).map { it.second })
    }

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
}
