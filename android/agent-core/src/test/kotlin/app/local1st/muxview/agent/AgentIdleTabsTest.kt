package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/AgentIdleTabsTests.swift`: closing the Herdr tabs XFiles
 * opened once their agents sit idle past the prompt cache, and following Claude
 * Code's own `/new` in the same tab.
 */
class AgentIdleTabsTest {
    private val esc = "\u001B"
    private val rule = "$esc[0m$esc[38;2;136;136;136m" + "─".repeat(80) + "$esc[0m\r"
    private val footer = "  $esc[0m$esc[38;2;255;193;7m⏵⏵ auto mode on$esc[0m$esc[38;2;153;153;153m (shift+tab to cycle)$esc[0m"

    private fun screen(box: String = "❯ \r", footer: List<String> = listOf(this.footer)): String =
        (listOf("⏺ Done.\r", "\r", rule, box, rule) + footer).joinToString("\n")

    private val home = AgentHome(AgentKind.CLAUDE, "/home/me/.claude", true)
    private val now = 1_800_000_000L

    private fun agent(
        pane: String,
        name: String? = null,
        kind: String = "claude",
        status: HerdrAgentStatus = HerdrAgentStatus.IDLE,
        session: String? = null,
        focused: Boolean = false,
    ): HerdrAgent {
        val digits = pane.filter(Char::isDigit)
        return HerdrAgent(
            paneId = pane, name = name ?: "xf-$digits", agent = kind, status = status,
            sessionId = session ?: ("aaaaaaaa-0000-0000-0000-00000000000" + digits.takeLast(1)),
            session = "default", tabId = "w1:t$digits", focused = focused,
        )
    }

    @Test
    fun onlyXFilesOwnRestingClaudeAgentsAreLookedAt() {
        val mine = agent("w1:p1")
        val done = agent("w1:p2", status = HerdrAgentStatus.DONE)
        val agents = listOf(
            mine, done,
            agent("w1:p3", name = "desk"),
            HerdrAgent("w1:p4", agent = "claude", status = HerdrAgentStatus.IDLE, sessionId = "x", session = "default"),
            agent("w1:p5", kind = "codex"),
            agent("w1:p6", status = HerdrAgentStatus.WORKING),
            agent("w1:p7", status = HerdrAgentStatus.BLOCKED),
            agent("w1:p8", focused = true),
            HerdrAgent("w1:p9", name = "xf-9", agent = "claude", status = HerdrAgentStatus.IDLE, session = "default"),
        )
        assertEquals(listOf(mine, done), AgentIdleTabs.candidates(agents))
        assertEquals(listOf(done), AgentIdleTabs.candidates(agents, setOf(mine.id)))
        assertEquals(listOf(mine), AgentIdleTabs.candidates(agents, setOf(done.sessionId!!)))
    }

    @Test
    fun logsReadTheLastAnswersContext() {
        val output = """
            banner
            xf-log 11111111-2222-3333-4444-555555555555 1799990000 1799996000
            "input_tokens":2
            "cache_creation_input_tokens":361
            "cache_read_input_tokens":219483
            "input_tokens":2
            xf-sib 22222222-2222-3333-4444-555555555555 1799996001 1799999000
            "input_tokens":5
            xf-log 66666666-7777-8888-9999-000000000000 W 1799990000
            xf-done
        """.trimIndent()
        val logs = AgentIdleTabs.parseLogs(output)!!
        val big = logs["11111111-2222-3333-4444-555555555555"]!!
        assertEquals(1_799_996_000L, big.file.modified)
        assertEquals(1_799_990_000L, big.file.born)
        assertEquals(219_846, big.file.contextTokens)
        assertEquals(listOf("22222222-2222-3333-4444-555555555555"), big.cleared.map { it.id })
        assertEquals(5, big.cleared.first().contextTokens)
        val fresh = logs["66666666-7777-8888-9999-000000000000"]!!
        assertNull("no answer yet", fresh.file.contextTokens)
        assertNull("BusyBox prints W for an unknown birth", fresh.file.born)
        assertNull("cut off", AgentIdleTabs.parseLogs("xf-log 1111 0 1799996000\n"))
    }

    /** A /clear Herdr was not told about. */
    @Test
    fun aClearHerdrWasNotToldAboutIsFollowed() {
        val stopped = now - 2 * 3_600
        val old = AgentIdleTabs.LogFile("5a1b2c3d", stopped - 9_000, stopped, 50_000)
        val next = AgentIdleTabs.LogFile("7e5f6071", stopped, now - 120, 60_000)
        val elsewhere = AgentIdleTabs.LogFile("c0ffee01", stopped + 1, now, 10)
        val log = AgentIdleTabs.Log(old, listOf(elsewhere, next))
        assertEquals("7e5f6071", AgentIdleTabs.current(log, setOf("c0ffee01")).id)
        assertFalse(AgentIdleTabs.isIdle(log, setOf("c0ffee01"), now))
        assertTrue(AgentIdleTabs.isIdle(AgentIdleTabs.Log(old), emptySet(), now))
        val unrelated = AgentIdleTabs.LogFile("9", stopped + 600, now, 1)
        assertEquals("5a1b2c3d", AgentIdleTabs.current(AgentIdleTabs.Log(old, listOf(unrelated)), emptySet()).id)
        val third = AgentIdleTabs.LogFile("third", next.modified, now, 1)
        assertEquals("third", AgentIdleTabs.current(AgentIdleTabs.Log(old, listOf(third, next)), emptySet()).id)
        val unknown = AgentIdleTabs.LogFile("u", null, now, 1)
        assertEquals("u", AgentIdleTabs.current(AgentIdleTabs.Log(old, listOf(unknown)), emptySet()).id)
    }

    @Test
    fun aPaneThatMovedOnIsReported() {
        val stale = agent("w1:p3", session = "5a1b2c3d", focused = true)
        val stopped = now - 600
        val logs = mapOf(
            "5a1b2c3d" to AgentIdleTabs.Log(
                AgentIdleTabs.LogFile("5a1b2c3d", null, stopped, 1),
                listOf(AgentIdleTabs.LogFile("7e5f6071", stopped, now, 1)),
            ),
        )
        val moved = AgentIdleTabs.moved(listOf(stale), logs, setOf("5a1b2c3d"))
        assertEquals(listOf("7e5f6071"), moved.map { it.second })
        assertEquals(listOf(stale), moved.map { it.first })
        assertTrue(AgentIdleTabs.moved(listOf(stale), logs, setOf("5a1b2c3d", "7e5f6071")).isEmpty())
    }

    /**
     * A tab started at the desk: two `/clear`s typed there
     * without Herdr's hook left Herdr naming the session before both, and the
     * one the tab ran looked as if nothing ran it (2026-12-05).
     */
    @Test
    fun aDeskPaneThatMovedOnIsReportedToo() {
        val desk = HerdrAgent("w6:pM", agent = "claude", status = HerdrAgentStatus.IDLE, sessionId = "3abc0001", session = "default")
        val codex = HerdrAgent("w6:pX", agent = "codex", status = HerdrAgentStatus.IDLE, sessionId = "019a0000", session = "default")
        val bare = HerdrAgent("w6:pY", agent = "claude", status = HerdrAgentStatus.IDLE, session = "default")
        assertEquals("every Claude Code pane with a session", listOf(desk), AgentIdleTabs.followed(listOf(desk, codex, bare)))
        assertTrue("still never closed: not XFiles' tab", AgentIdleTabs.candidates(listOf(desk)).isEmpty())

        val first = now - 15_000
        val second = now - 1_600
        val logs = mapOf(
            "3abc0001" to AgentIdleTabs.Log(
                AgentIdleTabs.LogFile("3abc0001", first - 3_600, first, 1),
                listOf(
                    AgentIdleTabs.LogFile("2abc0003", second, now, null, parent = "cabc0002"),
                    AgentIdleTabs.LogFile("cabc0002", first, second, null, parent = "3abc0001"),
                ),
            ),
        )
        val moved = AgentIdleTabs.moved(listOf(desk), logs, setOf("3abc0001"))
        assertEquals(listOf(desk), moved.map { it.first })
        assertEquals("both steps are followed", listOf("2abc0003"), moved.map { it.second })
    }

    @Test
    fun aLogThatNamesWhereItWasClearedFromFollowsOnlyThatOne() {
        val old = AgentIdleTabs.LogFile("old", null, now - 600, 1)
        // Another pane's /clear landed the same second: its log says where it came from.
        val other = AgentIdleTabs.LogFile("other", old.modified, now, 1, parent = "elsewhere")
        val mine = AgentIdleTabs.LogFile("mine", old.modified + 1, now, 1, parent = "old")
        assertEquals("mine", AgentIdleTabs.current(AgentIdleTabs.Log(old, listOf(other, mine)), emptySet(), sure = true).id)
        assertEquals("old", AgentIdleTabs.current(AgentIdleTabs.Log(old, listOf(other)), emptySet(), sure = true).id)
        // Named, it is followed even where the clocks disagree.
        val late = AgentIdleTabs.LogFile("late", old.modified + 90, now, 1, parent = "old")
        assertEquals("late", AgentIdleTabs.current(AgentIdleTabs.Log(old, listOf(late)), emptySet(), sure = true).id)
    }

    @Test
    fun aSureFollowTakesNoGuessFromTheChangeTime() {
        val old = AgentIdleTabs.LogFile("old", null, now - 600, 1)
        val unknown = AgentIdleTabs.LogFile("u", null, now, 1)
        val log = AgentIdleTabs.Log(old, listOf(unknown))
        assertEquals("it only keeps a tab open", "u", AgentIdleTabs.current(log, emptySet()).id)
        assertEquals("Herdr is not told a guess", "old", AgentIdleTabs.current(log, emptySet(), sure = true).id)
        assertTrue(AgentIdleTabs.moved(listOf(agent("w1:p1", session = "old")), mapOf("old" to log), setOf("old")).isEmpty())
    }

    @Test
    fun theLogCommandSaysWhereEachClearedLogCameFrom() {
        val command = AgentIdleTabs.logCommand(home, listOf("3abc0001-ab12-4cde-8f01-23456789abcd"), tokens = false)
        assertFalse("following reads no token counts", command.contains("tail -c 1000000"))
        assertTrue(command.contains("\"type\":\"derived-from\""))
        assertTrue(AgentIdleTabs.logCommand(home, listOf("a")).contains("tail -c 1000000"))

        val output = """
            xf-log 3abc0001-ab12-4cde-8f01-23456789abcd 1799990000 1799996000
            xf-sib cabc0002-cd34-4ef0-9a12-3456789abcde 1799996000 1799999000 3ABC0001-AB12-4CDE-8F01-23456789ABCD
            xf-sib 7a7a7a7a-0000-0000-0000-000000000000 1799996000 1799999500
            xf-done
        """.trimIndent()
        val log = AgentIdleTabs.parseLogs(output)?.get("3abc0001-ab12-4cde-8f01-23456789abcd")
        assertNotNull(log)
        assertEquals(listOf("3abc0001-ab12-4cde-8f01-23456789abcd", null), log!!.cleared.map { it.parent })
        assertEquals(
            listOf("cabc0002-cd34-4ef0-9a12-3456789abcde", "7a7a7a7a-0000-0000-0000-000000000000"),
            log.cleared.map { it.id },
        )
    }

    @Test
    fun aBigConversationWaitsLonger() {
        fun file(tokens: Int?) = AgentIdleTabs.LogFile("a", null, now, tokens)
        assertEquals(AgentIdleTabs.IDLE_AFTER_SECONDS, AgentIdleTabs.idleLimit(file(40_000)))
        assertEquals(AgentIdleTabs.IDLE_AFTER_SECONDS, AgentIdleTabs.idleLimit(file(null)))
        assertEquals(AgentIdleTabs.BIG_IDLE_AFTER_SECONDS, AgentIdleTabs.idleLimit(file(120_000)))
    }

    // region Left logs and /resume

    /**
     * A `/clear` typed at the desk, then a `/resume` seven seconds later,
     * without Herdr's hook, and a process record that no longer changes. The
     * `/clear` was followed to its new log, which Claude Code left at once, and
     * the pane went on in the session it resumed: the app showed that running
     * session as a lone `/clear`.
     */
    @Test
    fun aClearThenAResumeFindsTheSessionByItsTitle() {
        val cleared = now - 3_600
        val old = AgentIdleTabs.LogFile("5a1b2c3d", cleared - 9_000, cleared, null, left = true)
        val brief = AgentIdleTabs.LogFile("7e5f6071", cleared, cleared + 7, null, parent = "5a1b2c3d", left = true)
        val pane = HerdrAgent(
            paneId = "w2:p5", agent = "claude", status = HerdrAgentStatus.IDLE, title = "Garden plan", sessionId = "5a1b2c3d", session = "default",
        )
        val logs = mapOf("5a1b2c3d" to AgentIdleTabs.Log(old, listOf(brief)))
        assertTrue("a log Claude Code left is no pane's", AgentIdleTabs.moved(listOf(pane), logs, setOf("5a1b2c3d")).isEmpty())
        val stranded = AgentIdleTabs.stranded(listOf(pane), logs, setOf("5a1b2c3d"))
        assertEquals(listOf(pane), stranded.map { it.first })
        assertEquals("the /clear is still followed as far as it goes", listOf("7e5f6071"), stranded.map { it.second.id })

        fun candidate(id: String, title: String?, left: Boolean = false) =
            AgentIdleTabs.Resumable(AgentIdleTabs.LogFile(id, null, now, null, left = left), title)
        val resumed = candidate("c0ffee01", "Garden plan")
        val other = candidate("d00d0002", "Kitchen list")
        assertEquals(mapOf(pane.id to "c0ffee01"), AgentIdleTabs.resumed(stranded, mapOf("7e5f6071" to listOf(other, resumed)), emptySet()))
        assertTrue("another pane runs it", AgentIdleTabs.resumed(stranded, mapOf("7e5f6071" to listOf(resumed)), setOf("c0ffee01")).isEmpty())
        assertTrue(
            "two logs with the title: a guess",
            AgentIdleTabs.resumed(stranded, mapOf("7e5f6071" to listOf(resumed, candidate("e0e0e003", "Garden plan"))), emptySet()).isEmpty(),
        )
        assertTrue(
            "left too",
            AgentIdleTabs.resumed(stranded, mapOf("7e5f6071" to listOf(candidate("c0ffee01", "Garden plan", left = true))), emptySet()).isEmpty(),
        )
        val bare = pane.copy(title = "Claude Code")
        assertTrue(
            "the title says nothing yet",
            AgentIdleTabs.resumed(listOf(bare to brief), mapOf("7e5f6071" to listOf(resumed)), emptySet()).isEmpty(),
        )
        // Two panes with one title would take the same log: neither does.
        val twin = pane.copy(paneId = "w2:p6", sessionId = "9a9a9a9a")
        val twinEnd = AgentIdleTabs.LogFile("9a9a9a9a", null, cleared, null, left = true)
        assertTrue(
            AgentIdleTabs.resumed(
                stranded + (twin to twinEnd), mapOf("7e5f6071" to listOf(resumed), "9a9a9a9a" to listOf(resumed)), emptySet(),
            ).isEmpty(),
        )

        // Herdr was told the brief log once: it is left, and nothing follows it.
        val told = pane.copy(sessionId = "7e5f6071")
        val tellsBrief = mapOf("7e5f6071" to AgentIdleTabs.Log(brief))
        assertTrue(AgentIdleTabs.moved(listOf(told), tellsBrief, setOf("7e5f6071")).isEmpty())
        assertEquals(listOf("7e5f6071"), AgentIdleTabs.stranded(listOf(told), tellsBrief, setOf("7e5f6071")).map { it.second.id })
        // A log the pane writes is not stranded.
        val live = AgentIdleTabs.LogFile("c0ffee01", null, now, null)
        val running = pane.copy(title = null, sessionId = "c0ffee01")
        assertTrue(AgentIdleTabs.stranded(listOf(running), mapOf("c0ffee01" to AgentIdleTabs.Log(live)), setOf("c0ffee01")).isEmpty())
    }

    @Test
    fun theLogCommandSaysWhichLogsClaudeCodeLeft() {
        val command = AgentIdleTabs.logCommand(home, listOf("5a1b2c3d-0000-4000-8000-000000000000"), tokens = false)
        assertTrue(command, command.contains("""'^{"type":"cost-state"'"""))
        assertTrue("only the end of a log is read", command.contains("tail -c 65536"))
        val output = """
            xf-log 5a1b2c3d-0000-4000-8000-000000000000 1799990000 1799996000
            xf-left
            xf-sib 7e5f6071-0000-4000-8000-000000000000 1799996000 1799996007 5a1b2c3d-0000-4000-8000-000000000000
            xf-left
            xf-sib 9b9b9b9b-0000-4000-8000-000000000000 1799996100 1799999000
            xf-done
        """.trimIndent()
        val log = AgentIdleTabs.parseLogs(output)!!["5a1b2c3d-0000-4000-8000-000000000000"]!!
        assertTrue(log.file.left)
        assertEquals(listOf(true, false), log.cleared.map { it.left })
        assertEquals("5a1b2c3d-0000-4000-8000-000000000000", log.cleared.first().parent)
    }

    @Test
    fun resumedLogsComeWithTheTitleClaudeCodeShows() {
        val command = AgentIdleTabs.resumeCommand(home, listOf("7E5F6071-0000-4000-8000-000000000000", "../../etc"))
        assertTrue(command, command.contains("projects/*/7e5f6071-0000-4000-8000-000000000000.jsonl"))
        assertTrue(command.contains(""" -newer "${'$'}f""""))
        assertTrue(command.contains("tail -c ${AgentIdleTabs.TITLE_BYTES}"))
        assertFalse("only hex digits and dashes reach the shell", command.contains("etc"))

        val output = """
            xf-res 7e5f6071-0000-4000-8000-000000000000 c0ffee01-0000-4000-8000-000000000000 0 1799999000
            "aiTitle":"Garden \"plan\" 花园"
            xf-res 7e5f6071-0000-4000-8000-000000000000 d00d0002-0000-4000-8000-000000000000 W 1799999100
            "customTitle":"Named by hand"
            "aiTitle":"Garden \"plan\" 花园"
            xf-res 7e5f6071-0000-4000-8000-000000000000 e0e0e003-0000-4000-8000-000000000000 1799990000 1799999200
            xf-done
        """.trimIndent()
        val found = AgentIdleTabs.parseResumable(output)!!["7e5f6071-0000-4000-8000-000000000000"]!!
        assertEquals(listOf("c0ffee01", "d00d0002", "e0e0e003"), found.map { it.file.id.take(8) })
        assertEquals("a name given with /rename comes first", listOf("Garden \"plan\" 花园", "Named by hand", null), found.map { it.title })
        assertEquals("BusyBox's stat keeps no birth time", listOf(true, true, false), found.map { it.file.born == null })
        assertNull("cut off", AgentIdleTabs.parseResumable("xf-res a b 0 1\n"))
    }

    @Test
    fun aLogClaudeCodeLeftNeverLooksIdle() {
        val left = AgentIdleTabs.LogFile("a", null, now - 7 * 3_600, 1, left = true)
        assertFalse("the pane runs something else now", AgentIdleTabs.isIdle(AgentIdleTabs.Log(left), emptySet(), now))
        val stale = AgentIdleTabs.LogFile("a", null, now - 7 * 3_600, 1)
        assertTrue(AgentIdleTabs.isIdle(AgentIdleTabs.Log(stale), emptySet(), now))
    }

    // endregion

    @Test
    fun anIdleTabWithAnEmptyBoxCloses() {
        val a = agent("w1:p1")
        val id = a.sessionId!!
        fun log(ago: Long, tokens: Int) = AgentIdleTabs.Log(AgentIdleTabs.LogFile(id, null, now - ago, tokens))
        fun closes(log: AgentIdleTabs.Log?, screen: String?): Boolean = AgentIdleTabs.closable(
            listOf(a),
            log?.let { mapOf(id to it) } ?: emptyMap(),
            screen?.let { mapOf(a.id to it) } ?: emptyMap(),
            nowSeconds = now,
        ).isNotEmpty()
        val hourAgo = log(3_700, 30_000)
        assertTrue(closes(hourAgo, screen()))
        assertTrue("a dim suggestion is no draft", closes(hourAgo, screen("❯ $esc[0m$esc[2mTry \"fix lint errors\"$esc[0m\r")))
        assertFalse("a draft keeps it", closes(hourAgo, screen("❯ half a message\r")))
        assertFalse("background shells keep it", closes(hourAgo, screen(footer = listOf("$footer · 2 shells"))))
        assertFalse("a menu keeps it", closes(hourAgo, "Select model\n❯ 1. Opus 5.5 ✔"))
        assertFalse(closes(hourAgo, null))
        assertFalse(closes(null, screen()))
        assertFalse("written half an hour ago", closes(log(1_800, 30_000), screen()))
        assertFalse("may hold an idle-compaction summary", closes(log(3_700, 150_000), screen()))
        assertTrue(closes(log(7 * 3_600, 150_000), screen()))
    }

    /** The same bytes as iOS: the commands are shared. */
    @Test
    fun commandsMatchIOS() {
        val log = AgentIdleTabs.logCommand(home, listOf("ABCDEF12-3456-7890-abcd-ef1234567890", "../../etc"))
        assertTrue(log.contains("projects/*/abcdef12-3456-7890-abcd-ef1234567890.jsonl"))
        assertTrue(log.contains("tail -c 1000000"))
        assertFalse(log.contains("etc"))
        val close = HerdrCLI.closePanes(listOf(agent("w1:p1")))
        assertTrue(close.contains("xf-closed"))
        val report = HerdrCLI().reportSession("w1:p1", AgentKind.CLAUDE, "9d126a5c", startSource = "clear")
        assertTrue(report, report.contains("'\\''--session-start-source'\\'' '\\''clear'\\''"))
        assertTrue(report, report.contains($$"""--seq "$(date +%s)999999999""""))
        assertTrue(HerdrCLI.screenBottoms(listOf(agent("w1:p1")), ansi = true).contains("2>&1; echo; echo"))
        assertFalse(HerdrCLI.screenBottoms(listOf(agent("w1:p1"))).contains("2>&1; echo; echo"))
        val output = "xf-screen ${agent("w1:p1").id}\n${screen()}\nxf-done\n"
        assertNotNull(HerdrReply.screenBottoms(output)[agent("w1:p1").id])
    }

    @Test
    fun herdrReportsTabAndFocus() {
        val output = """{"id":"cli:agent:list","result":{"agents":[{"agent":"claude","agent_status":"idle","focused":true,"name":"xf-1","pane_id":"w6:p2","tab_id":"w6:t2","workspace_id":"w6"}]}}"""
        val a = HerdrReply.agents(output).first()
        assertEquals("w6:t2", a.tabId)
        assertTrue(a.focused)
        assertEquals("new", a.running("new").sessionId)
    }

    @Test
    fun newClearAndResetStartANewConversation() {
        for (text in listOf("/new", "/clear", "/reset", "  /new  ", "/new refactor auth", "/clear\n")) {
            assertTrue(text, ClaudeNewSession.starts(text))
        }
        for (text in listOf("/newer", "new", "please /new", "/compact", "/New", "")) {
            assertFalse(text, ClaudeNewSession.starts(text))
        }
    }

    @Test
    fun theNewLogIsTheOneBegunAfterTheCommand() {
        val old = "7f836650-9909-4dee-a65b-1b774343e714"
        val fresh = "897a2c32-779b-4327-988a-72353b198ac6"
        val earlier = "11111111-2222-3333-4444-555555555555"
        val output = """
            xf-now 1800000100
            xf-new 1800000098 1800000099 $fresh.jsonl
            xf-new 1799999000 1800000050 $earlier.jsonl
            xf-new 1799990000 1800000090 $old.jsonl
            xf-done
        """.trimIndent()
        assertEquals(fresh, ClaudeNewSession.parse(output, setOf(old), 3.0))
        assertNull(ClaudeNewSession.parse(output, setOf(old, fresh), 3.0))
        assertNull(ClaudeNewSession.parse("xf-now 1800000100\nxf-new 1800000098 1800000099 $fresh.jsonl\n", emptySet(), 3.0))
        assertEquals(fresh, ClaudeNewSession.parse("xf-now 1800000100\nxf-new W 1800000099 $fresh.jsonl\nxf-done\n", emptySet(), 3.0))
        val find = ClaudeNewSession.findCommand("/home/me/.claude/projects/-home-me-app/7f83.jsonl", 2)
        assertTrue(find.contains("-home-me-app"))
        assertTrue(find.contains("-mmin -2"))
        assertTrue(find.contains("<command-name>/clear</command-name>"))
    }
}
