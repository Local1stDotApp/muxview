package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Port of `apple/Tests/MuxviewCoreTests/AgentSessionIndexTests.swift`. */
class AgentSessionIndexTest {
    private val home = AgentHome(kind = AgentKind.CLAUDE, path = "/home/dev/.claude", binaryInstalled = true)
    private val codexHome = AgentHome(kind = AgentKind.CODEX, path = "/home/dev/.codex", binaryInstalled = true)

    @Test
    fun probeFindsFoldersAndCommands() {
        val output = """
            Last login: Thu Nov 12
            xf-agent claude /home/dev/.claude
            xf-bin claude
            xf-agent codex /home/dev/.codex
            xf-agent grok /home/dev/.grok
            xf-bin grok
            xf-agent agy /home/dev/.gemini/antigravity-cli
            xf-done
        """.trimIndent()
        assertEquals(
            listOf(
                AgentHome(kind = AgentKind.CLAUDE, path = "/home/dev/.claude", binaryInstalled = true),
                AgentHome(kind = AgentKind.CODEX, path = "/home/dev/.codex", binaryInstalled = false),
                AgentHome(kind = AgentKind.GROK, path = "/home/dev/.grok", binaryInstalled = true),
                AgentHome(kind = AgentKind.AGY, path = "/home/dev/.gemini/antigravity-cli", binaryInstalled = false),
            ),
            AgentProbe.parse(output),
        )
        assertEquals(emptyList<AgentHome>(), AgentProbe.parse("xf-done"))
        assertNull("An exec that died is not an answer", AgentProbe.parse("xf-agent claude /home/dev/.claude"))
        // The Swift test prints this command (`XFCMD probe`); here it is held to the same text.
        assertEquals(
            LOGIN +
                $$"""has() { command -v "$1" >/dev/null 2>&1 && return 0; ${SHELL:-/bin/sh} -ic "command -v $1" >/dev/null 2>&1 </dev/null & p=$!; """ +
                $$"""(sleep 5; kill $p 2>/dev/null) >/dev/null 2>&1 & k=$!; wait $p; r=$?; kill $k 2>/dev/null; return $r; }; """ +
                $$"""for p in claude:.claude codex:.codex grok:.grok agy:.gemini/antigravity-cli; do a=${p%%:*}; d=${p#*:}; [ -d "$HOME/$d" ] && echo "xf-agent $a $HOME/$d" && has $a && echo "xf-bin $a"; done; """ +
                // Rex, where it is installed; [RexTest.LIST_LINES] pins the lines that find it.
                RexTest.RESOLVE + "; " + $$"""[ -n "$rx" ] && echo xf-rex; """ +
                "echo xf-done'",
            AgentProbe.command(),
        )
    }

    @Test
    fun listSortsNewestFirstAndSkipsSubagentLogs() {
        val output = """
            xf-s 1794470000 217552 projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl
            xf-s 1794473600 9000 projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl
            xf-s 1794473700 100 projects/-home-dev-notes/agent-a1b2c3d.jsonl
            stat: cannot statx 'projects/empty/*.jsonl': No such file or directory
            xf-done
        """.trimIndent()
        val sessions = AgentSessionScan.parseList(output, home)
        assertNotNull(sessions)
        checkNotNull(sessions)
        assertEquals(
            listOf(
                "956f13c0-6812-4ca1-92d3-7f6c2bbeb235",
                "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c",
            ),
            sessions.map { it.id },
        )
        assertEquals(
            "/home/dev/.claude/projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl",
            sessions[1].path,
        )
        assertEquals(217_552L, sessions[1].size)
        assertEquals(1_794_470_000.0, sessions[1].mtime, 0.0)
        assertNull(AgentSessionScan.parseList("xf-s 1 2 projects/a/b.jsonl", home))
        // `XFCMD list` in the Swift test, for each kind of agent.
        assertEquals(LIST_CLAUDE, AgentSessionScan.listCommand(home))
        assertEquals(LIST_CODEX, AgentSessionScan.listCommand(codexHome))
    }

    /**
     * The list itself, run by this machine's shell: every log, from a folder for each session
     * (Grok) or many logs in one folder (Claude Code), with names the shell must keep whole, and
     * nothing from empty folders.
     */
    @Test
    fun theListRunByTheShellFindsEveryLog() {
        val dir = kotlin.io.path.createTempDirectory("xf it's a list").toFile()
        try {
            fun run(home: AgentHome): List<AgentSession> {
                val process = ProcessBuilder("/bin/sh", "-c", AgentSessionScan.listCommand(home)).start()
                val out = process.inputStream.readBytes()
                process.waitFor()
                return requireNotNull(AgentSessionScan.parseList(String(out), home)) { "a finished list" }
            }
            fun id(i: Int) = "01a0%04x-0000-7000-8000-0000000%05x".format(i, i)

            val grok = java.io.File(dir, "grok home")
            for (i in 0 until 40) {
                val folder = java.io.File(grok, "sessions/%2Fhome%2Fdev%2Fmy app/${id(i)}")
                folder.mkdirs()
                java.io.File(folder, "chat_history.jsonl").writeBytes(ByteArray(i + 1) { 'x'.code.toByte() })
                java.io.File(folder, "updates.jsonl").writeText("{}\n")
            }
            // A session folder Grok has not written to yet.
            java.io.File(grok, "sessions/%2Fhome%2Fdev%2Fmy app/${id(99)}").mkdirs()
            val grokHome = AgentHome(kind = AgentKind.GROK, path = grok.path, binaryInstalled = true)
            val sessions = run(grokHome)
            assertEquals((0 until 40).map { id(it) to it + 1L }, sessions.map { it.id to it.size }.sortedBy { it.first })
            assertTrue(sessions.all { it.cwd == "/home/dev/my app" })

            val claude = java.io.File(dir, "claude home")
            for ((name, first, count) in listOf(Triple("-home-dev-it's", 103, 3), Triple("-home-dev-a b", 110, 2), Triple("empty", 120, 0))) {
                val folder = java.io.File(claude, "projects/$name")
                folder.mkdirs()
                for (i in first until first + count) java.io.File(folder, "${id(i)}.jsonl").writeText("{}\n")
                java.io.File(folder, "notes.txt").writeText("not a log")
            }
            val claudeHome = AgentHome(kind = AgentKind.CLAUDE, path = claude.path, binaryInstalled = true)
            val projects = java.io.File(claude, "projects").path
            assertEquals(
                listOf("-home-dev-a b/${id(110)}", "-home-dev-a b/${id(111)}", "-home-dev-it's/${id(103)}", "-home-dev-it's/${id(104)}", "-home-dev-it's/${id(105)}")
                    .map { "$projects/$it.jsonl" },
                run(claudeHome).map { it.path }.sorted(),
            )

            // A home without sessions, or without the folder, lists none and still finishes.
            java.io.File(dir, "codex home/sessions").mkdirs()
            for (name in listOf("codex home", "nothing here")) {
                val empty = AgentHome(kind = AgentKind.CODEX, path = java.io.File(dir, name).path, binaryInstalled = true)
                assertTrue(name, run(empty).isEmpty())
            }
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun listKeepsOneEntryPerSession() {
        val output = """
            xf-s 1794470000 217552 projects/-home-dev-code-lighthouse/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl
            xf-s 1794473600 0 projects/-home-dev/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl
            xf-s 1794470100 9000 projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl
            xf-s 1794473000 9100 projects/-home-dev-moved/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl
            xf-done
        """.trimIndent()
        val sessions = checkNotNull(AgentSessionScan.parseList(output, home))
        // The newest log that holds anything: an empty one left in another folder is not the session.
        assertEquals(
            listOf(
                "/home/dev/.claude/projects/-home-dev-moved/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
                "/home/dev/.claude/projects/-home-dev-code-lighthouse/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl",
            ),
            sessions.map { it.path },
        )
    }

    @Test
    fun codexRolloutNamesCarryTheSessionId() {
        assertEquals(
            "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b",
            AgentSessionScan.sessionId(fileName = "rollout-2026-11-12T09-05-52-0199A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B.jsonl"),
        )
        assertNull(AgentSessionScan.sessionId(fileName = "history.jsonl"))
    }

    @Test
    fun detailsDecodeJsonStringsAndCutOnes() {
        val path = "projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl"
        val output = listOf(
            "xf-f $path",
            """"aiTitle":"An earlier title"""",
            """"aiTitle":"Fix the \"deep folder\" guide"""",
            """"lastPrompt":"Bump the version\nand draft notes \u2014 tha""",
            """"cwd": "/home/dev/code/xfiles"""",
            """"cwd":"/somewhere/else"""",
            "xf-f projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
            "xf-done",
        ).joinToString("\n")
        val details = AgentSessionScan.parseDetails(output)
        assertEquals("""Fix the "deep folder" guide""", details[path]?.title)
        assertEquals("Bump the version\nand draft notes — tha…", details[path]?.lastPrompt)
        assertEquals("/home/dev/code/xfiles", details[path]?.cwd)
        assertEquals(
            AgentSessionScan.Detail(),
            details["projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl"],
        )
        // A byte-wise `cut` split the last character.
        assertEquals("渲染…", AgentSessionScan.jsonValue("\"aiTitle\":\"渲染\uFFFD", key = "aiTitle"))
        // `XFCMD detail` in the Swift test.
        assertEquals(
            LOGIN +
                $$"""for f in '\''projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl'\'' '\''it'\''\'\'''\''s here.jsonl'\''; do echo "xf-f $f"; """ +
                $$"""tail -c 262144 "$f" 2>/dev/null | LC_ALL=C grep -E -o '\''"aiTitle": ?"(\\.|[^"\\])*"'\'' | tail -n 1 | cut -c1-600; """ +
                $$"""tail -c 262144 "$f" 2>/dev/null | LC_ALL=C grep -E -o '\''"lastPrompt": ?"(\\.|[^"\\])*"'\'' | tail -n 1 | cut -c1-600; """ +
                $$"""LC_ALL=C grep -E -o -m 1 '\''"cwd": ?"(\\.|[^"\\])*"'\'' "$f" 2>/dev/null | cut -c1-1200; done; """ +
                "echo xf-done'",
            AgentSessionScan.detailCommand(paths = listOf(path, "it's here.jsonl")),
        )
    }

    @Test
    fun displayTitlePrefersTitleThenFirstPromptLine() {
        var session = AgentSession(
            id = "a", agent = AgentKind.CLAUDE, path = "/h/.claude/projects/p/a.jsonl",
            mtime = AgentSession.DISTANT_PAST, size = 1,
        )
        assertNull(session.displayTitle)
        session = session.copy(lastPrompt = "\n  Bump the version\nand more")
        assertEquals("Bump the version", session.displayTitle)
        session = session.copy(title = "Release 1.9")
        assertEquals("Release 1.9", session.displayTitle)
    }

    @Test
    fun projectsGroupByFolderAndTakeTheNameFromTheWorkingFolder() {
        fun make(id: String, folder: String, time: Double, cwd: String? = null) = AgentSession(
            id = id, agent = AgentKind.CLAUDE, path = "/home/dev/.claude/projects/$folder/$id.jsonl",
            mtime = time, size = 1, cwd = cwd,
        )
        val sessions = listOf(
            make("c", "-home-dev-code-xfiles", 300.0, cwd = "/home/dev/code/xfiles"),
            make("b", "-home-dev-notes", 200.0),
            make("a", "-home-dev-code-xfiles", 100.0),
        )
        val projects = AgentSessionScan.projects(sessions)
        assertEquals(listOf("xfiles", "home-dev-notes"), projects.map { it.name })
        assertEquals(listOf("c", "a"), projects[0].sessions.map { it.id })
        assertEquals("/home/dev/code/xfiles", projects[0].cwd)
        assertNull(projects[1].cwd)
    }

    @Test
    fun detailCandidatesCoverEveryProject() {
        val sessions = (0 until 100).map { index ->
            AgentSession(
                id = "s$index", agent = AgentKind.CLAUDE,
                path = "/h/.claude/projects/${if (index < 70) "busy" else "p$index"}/s$index.jsonl",
                mtime = (1000 - index).toDouble(), size = 1,
            )
        }
        val picked = AgentSessionScan.detailCandidates(sessions, newest = 60, limit = 80)
        assertEquals(80, picked.size)
        assertEquals(sessions.take(60).map { it.id }, picked.take(60).map { it.id })
        // Past the newest 60: one per project not seen yet, not more of "busy".
        assertFalse(picked.drop(60).any { it.folder.endsWith("/busy") })
    }

    // Live

    @Test
    fun liveMatchByIdThenByFolderAndTitle() {
        val sessions = listOf(
            AgentSession(
                id = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c", agent = AgentKind.CLAUDE,
                path = "/h/p/x/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl",
                mtime = AgentSession.DISTANT_PAST, size = 1, title = "Hello", cwd = "/home/dev/a",
            ),
            AgentSession(
                id = "956f13c0-6812-4ca1-92d3-7f6c2bbeb235", agent = AgentKind.CLAUDE,
                path = "/h/p/y/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
                mtime = AgentSession.DISTANT_PAST, size = 1, title = "Release notes", cwd = "/home/dev/b",
            ),
        )
        val agents = listOf(
            HerdrAgent(paneId = "w1:p1", agent = "claude", status = HerdrAgentStatus.WORKING, sessionId = "F52DBFCE-0ad1-4d3e-8917-3f2ca95a152c"),
            HerdrAgent(paneId = "w1:p2", agent = "claude", status = HerdrAgentStatus.BLOCKED, cwd = "/home/dev/b", title = "Release notes"),
            HerdrAgent(paneId = "w1:p3", agent = "claude", status = HerdrAgentStatus.IDLE, cwd = "/home/dev/b", title = "Claude Code"),
            HerdrAgent(paneId = "w1:p4", agent = "codex", status = HerdrAgentStatus.WORKING, sessionId = "zzz"),
        )
        val result = AgentLiveMatch.match(sessions = sessions, agents = agents, kind = AgentKind.CLAUDE)
        assertEquals("w1:p1", result.bySession["f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"]?.paneId)
        assertEquals("w1:p2", result.bySession["956f13c0-6812-4ca1-92d3-7f6c2bbeb235"]?.paneId)
        assertEquals(
            "A bare folder match is a guess, so it stays unmatched",
            listOf("w1:p3"),
            result.unmatched.map { it.paneId },
        )
    }

    // Codex

    @Test
    fun codexSessionsTakeTheirTitleFromTheFirstPrompt() {
        val path = "/home/dev/.codex/sessions/2026/11/12/rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl"
        val output = listOf(
            "xf-f $path",
            """"firstPrompt":"## My request for Codex:\nFix the \"login\" test\nand keep it short"""",
            """"cwd":"/home/dev/harbor api"""",
            "xf-done",
        ).joinToString("\n")
        val details = AgentSessionScan.parseDetails(output)
        assertEquals("## My request for Codex:\nFix the \"login\" test\nand keep it short", details[path]?.firstPrompt)
        assertEquals("/home/dev/harbor api", details[path]?.cwd)

        val listed = AgentSession(
            id = "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f", agent = AgentKind.CODEX, path = path,
            mtime = AgentSession.DISTANT_PAST, size = 1,
        )
        val session = AgentSessionScan.apply(details, to = listOf(listed))[0]
        assertEquals("The IDE's heading is not the title", "Fix the \"login\" test", session.displayTitle)
        assertEquals("/home/dev/harbor api", session.projectKey)

        val command = AgentSessionScan.detailCommand(paths = listOf(path), kind = AgentKind.CODEX)
        assertTrue("Codex's first prompt is near the top, not in the tail", command.contains("head -n 210"))
        assertFalse(command.contains("aiTitle"))
        assertTrue(AgentSessionScan.detailCommand(paths = listOf(path)).contains("aiTitle"))
        // `XFCMD codex detail` in the Swift test.
        assertEquals(DETAIL_CODEX, command)
    }

    @Test
    fun codexFileNamesGiveTheSessionId() {
        assertEquals(
            "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f",
            AgentSessionScan.sessionId(fileName = "rollout-2026-11-12T16-15-30-019A7C1E-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl"),
        )
        // After a revert the file carries the session's id, then the rollout's.
        assertEquals(
            "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f",
            AgentSessionScan.sessionId(
                fileName = "rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f_019a7c20-0000-7000-8000-000000000001.jsonl",
            ),
        )
        assertNull(AgentSessionScan.sessionId(fileName = "rollout-2026-11-12T16-15-30-notes.jsonl"))
    }

    @Test
    fun codexIndexGivesEverySessionItsFolderAndName() {
        val output = listOf(
            "==> /dev/null <==",
            "==> sessions/2026/09/17/rollout-2026-09-17T10-18-11-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl <==",
            """"cwd":"/home/dev/harbor"""",
            "==> sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl <==",
            """"cwd":"/home/dev/harbor"""",
            """"source":{"subagent"""",
            "==> sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl <==",
            """"cwd": "/home/dev/Documents/Codex/2026-09-24/notes"""",
            """"cwd":"/somewhere/else"""",
            "xf-names",
            """{"id":"01a0ad28-417e-7c71-a09e-5f3b2596cab6","thread_name":"Why does the login test fail","updated_at":"2026-09-17T02:18:20Z"}""",
            """{"id":"01a0ad28-417e-7c71-a09e-5f3b2596cab6","thread_name":"Fix the login test","updated_at":"2026-09-17T02:18:26Z"}""",
            """{"id":"01A0D181-0059-79b2-8831-7a9bc40ee9bb","thread_name":"Plan the trip","updated_at":"2026-09-24T03:41:30Z"}""",
            """{"id":"01a0d181-0059-79b2-8831-7a9bc40ee9bb","thread_name":"","updated_at":"2026-09-24T03:50:00Z"}""",
            """{"id":"cut short","thread_na""",
            "xf-done",
        ).joinToString("\n")
        val index = checkNotNull(AgentSessionScan.parseCodexIndex(output))
        assertEquals(3, index.cwd.size)
        assertEquals(
            "The session's own folder comes first in its record",
            "/home/dev/Documents/Codex/2026-09-24/notes",
            index.cwd["sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl"],
        )
        assertEquals(setOf("sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl"), index.subagents)
        assertEquals(
            "The last name wins; an empty one clears it",
            mapOf("01a0ad28-417e-7c71-a09e-5f3b2596cab6" to "Fix the login test"),
            index.names,
        )
        assertNull("An exec that died is not an answer", AgentSessionScan.parseCodexIndex("xf-names\n"))

        fun listed(relative: String) = AgentSession(
            id = AgentSessionScan.sessionId(AgentPath.lastComponent(relative))!!,
            agent = AgentKind.CODEX, path = "/home/dev/.codex/$relative", mtime = AgentSession.DISTANT_PAST, size = 1,
        )
        val sessions = AgentSessionScan.apply(
            index,
            listOf(
                listed("sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl"),
                listed("sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl"),
                listed("sessions/2026/09/17/rollout-2026-09-17T10-18-11-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl"),
            ),
            codexHome,
        )
        assertEquals(
            "A subagent's log is not a session of its own",
            listOf("01a0d181-0059-79b2-8831-7a9bc40ee9bb", "01a0ad28-417e-7c71-a09e-5f3b2596cab6"),
            sessions.map { it.id },
        )
        assertEquals("Fix the login test", sessions[1].displayTitle)
        assertFalse("Named, with its folder: nothing to read", sessions[1].needsDetails)
        assertTrue("No name yet: the first prompt stands in", sessions[0].needsDetails)
        assertEquals(listOf("notes", "harbor"), AgentSessionScan.projects(sessions).map { it.name })

        // `XFCMD codex index` and `XFCMD codex name` in the Swift test.
        assertEquals(CODEX_INDEX, AgentSessionScan.codexIndexCommand(codexHome))
        assertEquals(CODEX_NAME, AgentSessionScan.codexNameCommand(codexHome, "01a0ad28-417e-7c71-a09e-5f3b2596cab6"))
    }

    @Test
    fun codexThreadInSeveralFilesIsOneSession() {
        val output = """
            xf-s 1790234826 183353 sessions/2026/09/24/rollout-2026-09-24T15-27-06-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0d24f-976f-72b0-b214-9d77ebc79edd.jsonl
            xf-s 1790150000 69454827 sessions/2026/09/18/rollout-2026-09-18T15-00-07-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl
            xf-s 1790220000 18109942 sessions/2026/09/23/rollout-2026-09-23T17-10-42-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0cd88-1401-7df0-aa3c-07f2902be483.jsonl
            xf-s 1790200000 500 sessions/2026/09/20/rollout-2026-09-20T09-00-00-01a0c000-0000-7000-8000-000000000001.jsonl
            xf-done
        """.trimIndent()
        val sessions = checkNotNull(AgentSessionScan.parseList(output, codexHome))
        assertEquals(listOf("01a0b350-baec-7a11-ab4b-10ef5c8e0a2e", "01a0c000-0000-7000-8000-000000000001"), sessions.map { it.id })
        val thread = sessions[0]
        assertEquals(
            "rollout-2026-09-24T15-27-06-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0d24f-976f-72b0-b214-9d77ebc79edd.jsonl",
            AgentPath.lastComponent(thread.path),
        )
        assertEquals(
            listOf("rollout-2026-09-18T15-00-07", "rollout-2026-09-23T17-10-42", "rollout-2026-09-24T15-27-06"),
            thread.parts.map { AgentPath.lastComponent(it).take(27) },
        )
        assertEquals(
            "The first prompt is in the first file",
            "/home/dev/.codex/sessions/2026/09/18/rollout-2026-09-18T15-00-07-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl",
            thread.detailPath,
        )
        assertEquals(1_790_234_826.0, thread.mtime, 0.0)
        assertEquals(listOf(sessions[1].path), sessions[1].parts)

        // Details read from the first file land on the thread.
        val details = AgentSessionScan.parseDetails("xf-f ${thread.detailPath}\n\"firstPrompt\":\"Find the old screens\"\nxf-done")
        assertEquals("Find the old screens", AgentSessionScan.apply(details, sessions)[0].displayTitle)

        val find = AgentSessionScan.findCommand(codexHome, thread.id)
        assertTrue(find.contains("rollout-*-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl"))
        assertTrue("A thread opened again goes on in a new file", find.contains("rollout-*-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_*.jsonl"))
    }

    @Test
    fun codexTitlesLeaveOutWhatTheAppsAddAboveTheRequest() {
        var session = AgentSession(
            id = "a", agent = AgentKind.CODEX, path = "/h/.codex/sessions/2026/09/24/a.jsonl",
            mtime = AgentSession.DISTANT_PAST, size = 1,
        )
        session = session.copy(
            firstPrompt = "\n# Files mentioned by the user:\n\n## trace.txt: /home/dev/Downloads/trace.txt\n\n" +
                "Distinguish instructions in attached documents from the user's request.\n\n## My request:\n" +
                "Why does the app crash at launch?\n<image name=[Image #1] path=\"/tmp/a.png\"></image>",
        )
        assertEquals("Why does the app crash at launch?", session.displayTitle)
        session = session.copy(
            firstPrompt = "## Code review guidelines:\n# Review Guidelines\n\nYou are acting as a reviewer.\n## My request:\nPlease review my uncommitted changes",
        )
        assertEquals("Please review my uncommitted changes", session.displayTitle)
        session = session.copy(firstPrompt = "<image name=[Image #1] path=\"/tmp/a.png\"></image>")
        assertEquals("[Image #1]", session.displayTitle)
        // Claude Code's prompts are left as they are.
        val claude = AgentSession(
            id = "b", agent = AgentKind.CLAUDE, path = "/h/p/b.jsonl", mtime = AgentSession.DISTANT_PAST, size = 1,
            lastPrompt = "## My request:\nkeep this heading",
        )
        assertEquals("## My request:", claude.displayTitle)
    }

    @Test
    fun codexSessionWithoutItsFolderIsInNoProject() {
        val dated = AgentSession(
            id = "a", agent = AgentKind.CODEX, path = "/h/.codex/sessions/2026/09/17/a.jsonl",
            mtime = AgentSession.DISTANT_PAST, size = 1,
        )
        val placed = dated.copy(cwd = "/home/dev/harbor")
        assertFalse(dated.hasProject)
        assertEquals("Not a project named after the day", listOf("harbor"), AgentSessionScan.projects(listOf(dated, placed)).map { it.name })
    }

    @Test
    fun listReadAgainKeepsDetailsOfLogsThatDidNotChange() {
        val path = "/h/.claude/projects/p/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl"
        val read = AgentSession(
            id = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c", agent = AgentKind.CLAUDE, path = path,
            mtime = 100.0, size = 10, title = "Release notes", cwd = "/home/dev/p", detailsLoaded = true,
        )
        val same = AgentSession(id = read.id, agent = AgentKind.CLAUDE, path = path, mtime = read.mtime, size = 10)
        val grown = AgentSession(id = read.id, agent = AgentKind.CLAUDE, path = path, mtime = 200.0, size = 20)
        val carried = AgentSessionScan.carry(mapOf(path to read), listOf(same))[0]
        assertEquals("Release notes", carried.title)
        assertFalse(carried.needsDetails)
        assertTrue("A log that changed is read again", AgentSessionScan.carry(mapOf(path to read), listOf(grown))[0].needsDetails)

        // Codex's names come from its index each time, not from an old read.
        val codexPath = "/h/.codex/sessions/2026/09/17/rollout-x-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl"
        val codexRead = AgentSession(
            id = "01a0ad28-417e-7c71-a09e-5f3b2596cab6", agent = AgentKind.CODEX, path = codexPath, mtime = read.mtime, size = 1,
            title = "Old name", firstPrompt = "Fix it", cwd = "/home/dev/p", detailsLoaded = true,
        )
        val codexAgain = AgentSession(id = codexRead.id, agent = AgentKind.CODEX, path = codexPath, mtime = read.mtime, size = 1)
        val codexCarried = AgentSessionScan.carry(mapOf(codexPath to codexRead), listOf(codexAgain))[0]
        assertNull(codexCarried.title)
        assertEquals("Fix it", codexCarried.displayTitle)
    }

    @Test
    fun detailsCutOffBeforeTheEndLeaveTheLastLogForLater() {
        val output = listOf(
            "xf-f /h/a.jsonl",
            """"aiTitle":"First"""",
            "xf-f /h/b.jsonl",
            """"aiTitle":"Sec""",
        ).joinToString("\n")
        val details = AgentSessionScan.parseDetails(output)
        assertEquals("First", details["/h/a.jsonl"]?.title)
        assertNull("Its lines may be missing", details["/h/b.jsonl"])
    }

    @Test
    fun listOnlyReadsFilesWithPlainSh() {
        // zsh ends a script at a glob that matches nothing, as in a Codex
        // folder with no sessions yet; `sh` passes the pattern on.
        assertTrue(AgentSessionScan.listCommand(codexHome).startsWith("exec /bin/sh -c "))
        assertTrue(AgentSessionScan.findCommand(codexHome, "x").startsWith("exec /bin/sh -c "))
    }

    // Kotlin only: what Swift gets from Foundation is spelled out in the port.
    // Every expected value below is what the Swift original returns for the same input.

    @Test
    fun findCommandTakesOnlyTheSafePartOfAnId() {
        assertEquals(FIND_CODEX, AgentSessionScan.findCommand(codexHome, sessionId = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"))
        val unsafe = AgentSessionScan.findCommand(home, sessionId = "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f; rm -rf ~")
        assertEquals(FIND_UNSAFE, unsafe)
        assertTrue(unsafe, unsafe.contains(" projects/*/019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6frm-rf.jsonl 2>/dev/null; else "))
    }

    @Test
    fun listLinesFromAnyServerParseAsOnIos() {
        val first = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"
        val second = "956f13c0-6812-4ca1-92d3-7f6c2bbeb235"
        // CRLF line ends, a fractional time, runs of spaces, and a folder with a space in its name.
        val windows = AgentSessionScan.parseList(
            "xf-s 1794470000.5 10 projects/a/$first.jsonl\r\nxf-s  1794470000  11   projects/a b/$second.jsonl \r\nxf-done\r\n",
            home,
        )!!
        assertEquals(listOf(first, second), windows.map { it.id })
        assertEquals(1_794_470_000.5, windows[0].mtime, 0.0)
        assertEquals("/home/dev/.claude/  projects/a b/$second.jsonl", windows[1].path)
        // Paths are joined without doubled slashes, whatever the home or the listing holds.
        val slashes = AgentSessionScan.parseList(
            "xf-s 6 1 ./p//q/$first.jsonl\nxf-done",
            home.copy(path = "/home/dev/.claude/"),
        )!!
        assertEquals("/home/dev/.claude/./p/q/$first.jsonl", slashes[0].path)
        assertEquals("/home/dev/.claude/./p/q", slashes[0].folder)
        // Not numbers: the line is skipped, not read as zero.
        assertEquals(
            emptyList<AgentSession>(),
            AgentSessionScan.parseList("xf-s abc 5 p/$first.jsonl\nxf-s 5d 1 p/$first.jsonl\nxf-s 7 1.0 p/$first.jsonl\nxf-s 5 5\nxf-done", home),
        )
        // The same second: the id decides, so the order does not jump between refreshes.
        val tie = AgentSessionScan.parseList("xf-s 5 5 a/$second.jsonl\nxf-s 5 6 b/$first.jsonl\nxf-done", home)!!
        assertEquals(listOf(first, second), tie.map { it.id })
    }

    @Test
    fun onlyAUuidWithTheRightShapeIsASessionId() {
        val id = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"
        assertEquals(id, AgentSessionScan.sessionId(fileName = "$id.jsonl"))
        assertEquals(id, AgentSessionScan.sessionId(fileName = id))
        assertEquals(id, AgentSessionScan.sessionId(fileName = "${id.uppercase()}.jsonl"))
        assertNull(AgentSessionScan.sessionId(fileName = "agent-$id.jsonl"))
        assertNull(AgentSessionScan.sessionId(fileName = "$id."))
        assertNull(AgentSessionScan.sessionId(fileName = "${id.replace("-", "")}.jsonl"))
        assertNull(AgentSessionScan.sessionId(fileName = "g${id.drop(1)}.jsonl"))
        assertNull(AgentSessionScan.sessionId(fileName = "rollout-x-$id.j s"))
    }

    @Test
    fun aValueCutAnywhereStillDecodesOrIsDropped() {
        fun value(text: String) = AgentSessionScan.jsonValue("\"aiTitle\":\"$text", key = "aiTitle")
        // Cut inside an escape: the broken escape goes, the text before it stays.
        assertEquals("a…", value("""a\"""))
        assertEquals("a…", value("""a\u"""))
        assertEquals("a…", value("""a\u20"""))
        assertEquals("a…", value("""a\u201"""))
        assertEquals("a—…", value("""a\u2014"""))
        // Half of an escaped pair is not a character.
        assertEquals("a…", value("""a\ud83d"""))
        assertEquals("a\uD83D\uDE00…", value("""a\ud83d\ude00"""))
        // The Swift gives up here too: eight steps back do not clear a pair cut in its second half.
        assertNull(value("""a\ud83d\ude"""))
        // An emoji `cut` split leaves replacement characters behind.
        assertEquals("emoji 👩‍💻…", value("emoji 👩‍💻\uFFFD\uFFFD"))
        assertEquals("", AgentSessionScan.jsonValue("\"aiTitle\":\"\"", key = "aiTitle"))
        assertNull(AgentSessionScan.jsonValue("\"aiTitle\":\"", key = "aiTitle"))
        assertNull(AgentSessionScan.jsonValue("\"aiTitle\":abc", key = "aiTitle"))
        assertNull(AgentSessionScan.jsonValue("\"aiTitle\":\"abc\"", key = "lastPrompt"))
        assertEquals("abc", AgentSessionScan.jsonValue("\"aiTitle\": \t\"abc\"  ", key = "aiTitle"))
    }

    @Test
    fun aLongTitleIsCutBetweenCharactersNotInsideOne() {
        fun title(text: String) = AgentSession(
            id = "a", agent = AgentKind.CLAUDE, path = "/p/a.jsonl", mtime = AgentSession.DISTANT_PAST, size = 1, title = text,
        ).displayTitle
        assertEquals("a".repeat(119) + "😀", title("a".repeat(119) + "😀b"))
        assertEquals("a".repeat(118) + "e\u0301🇯🇵", title("a".repeat(118) + "e\u0301🇯🇵z"))
        assertEquals("x".repeat(120), title("x".repeat(300)))
    }

    @Test
    fun projectNamesAndFoldersFollowThePath() {
        assertEquals("xfiles", AgentSessionScan.projectName(cwd = "/home/dev/code/xfiles", key = "k"))
        assertEquals("b", AgentSessionScan.projectName(cwd = "/a/b/", key = "k"))
        assertEquals("/", AgentSessionScan.projectName(cwd = "/", key = "k"))
        assertEquals("a-b", AgentSessionScan.projectName(cwd = "", key = "/x/-a-b/"))
        assertEquals("", AgentSessionScan.projectName(cwd = null, key = "-"))
        fun codex(path: String, cwd: String? = null) = AgentSession(
            id = "a", agent = AgentKind.CODEX, path = path, mtime = AgentSession.DISTANT_PAST, size = 1, cwd = cwd,
        )
        assertEquals("/a/b", codex("/a//b//r.jsonl").folder)
        assertEquals("/", codex("/r.jsonl").folder)
        assertEquals("", codex("r.jsonl").folder)
        assertEquals("/w", codex("/h/r.jsonl", cwd = "/w").projectKey)
        assertEquals(AgentSession.DISTANT_PAST, AgentProject(key = "k", cwd = null, name = "k", sessions = emptyList()).latest, 0.0)
    }

    private companion object {
        // Printed by the Swift tests (`XFCMD …`); both platforms send the same bytes.
        const val LIST_CLAUDE =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.claude'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then printf '\''%s\0'\'' projects/*/*.jsonl | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '\''%s\0'\'' projects/*/*.jsonl | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi; echo xf-done'"""
        const val LIST_CODEX =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then printf '\''%s\0'\'' sessions/*/*/*/*.jsonl | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '\''%s\0'\'' sessions/*/*/*/*.jsonl | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi; echo xf-done'"""
        const val DETAIL_CODEX =
            $$"""exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; for f in '\''/home/dev/.codex/sessions/2026/11/12/rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl'\''; do echo "xf-f $f"; head -n 210 "$f" 2>/dev/null | LC_ALL=C grep -E -o -m 1 '\''"type":"(user_message",("client_id":"[^"]*",)?"message"|UserMessage",("[A-Za-z_]+":"[^"]*",)*"content":\[\{"type":"text","text"): ?"(\\.|[^"\\])*"'\'' | sed -E -e '\''s/^.*"(message|text)": ?"/"firstPrompt":"/'\'' -e '\''s/^"firstPrompt":".*## My request( for Codex)?:( |\\n)*/"firstPrompt":"/'\'' | cut -c1-600; LC_ALL=C grep -E -o -m 1 '\''"cwd": ?"(\\.|[^"\\])*"'\'' "$f" 2>/dev/null | cut -c1-1200; done; echo xf-done'"""
        const val FIND_CODEX =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c_*.jsonl 2>/dev/null; else stat -f "xf-s %m %z %N" sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c_*.jsonl 2>/dev/null; fi; echo xf-done'"""
        const val FIND_UNSAFE =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.claude'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" projects/*/019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6frm-rf.jsonl 2>/dev/null; else stat -f "xf-s %m %z %N" projects/*/019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6frm-rf.jsonl 2>/dev/null; fi; echo xf-done'"""
        const val CODEX_INDEX =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; find sessions -type f -name '\''rollout-*.jsonl'\'' -exec head -n 1 /dev/null {} + 2>/dev/null | LC_ALL=C grep -E -o '\''^==> .* <==$|"cwd": ?"(\\.|[^"\\])*"|"source": ?\{"subagent"'\'' | cut -c1-1200; echo xf-names; tail -n 4000 session_index.jsonl 2>/dev/null | cut -c1-1000; echo xf-done'"""
        const val CODEX_NAME =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; echo xf-names; grep -F '\''"01a0ad28-417e-7c71-a09e-5f3b2596cab6"'\'' session_index.jsonl 2>/dev/null | tail -n 1 | cut -c1-1000; echo xf-done'"""

        const val LOGIN =
            $$"""exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; """
    }
}
