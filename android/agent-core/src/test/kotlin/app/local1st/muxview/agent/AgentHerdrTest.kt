package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/AgentHerdrTests.swift`.
 * Replies captured from Herdr 0.9.5 running Claude Code 2.1.322 (2026-11-12).
 */
class AgentHerdrTest {
    private val listWithHook =
        """{"id":"cli:agent:list","result":{"agents":[{"agent":"claude","agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"},"agent_status":"blocked","cwd":"/home/dev/code/xfiles","focused":true,"foreground_cwd":"/home/dev/code/xfiles","interactive_ready":true,"name":"cc2","pane_id":"w1:p1","revision":8,"state_change_seq":8,"tab_id":"w1:t1","terminal_id":"term_660109987c5811","terminal_title":"✳ Hello.txt file creation","terminal_title_stripped":"Hello.txt file creation","workspace_id":"w1"},{"agent":"claude","agent_status":"working","cwd":"/home/dev/notes","focused":false,"pane_id":"w1:p2","revision":2,"tab_id":"w1:t2","terminal_id":"term_2","terminal_title_stripped":"Claude Code","workspace_id":"w1"}],"type":"agent_list"}}"""

    private val notRunning =
        """{"id":"cli:agent:list","error":{"code":"server_not_running","message":"no herdr server is running at /home/dev/.config/herdr/sessions/xfiles/herdr.sock; run `herdr session attach xfiles` to start or attach it"}}"""

    @Test
    fun agentListReadsStatusNameAndSession() {
        val agents = HerdrReply.agents("Welcome to studio\n$listWithHook")
        assertEquals(2, agents.size)
        assertEquals("w1:p1", agents[0].paneId)
        assertEquals("cc2", agents[0].name)
        assertEquals("cc2", agents[0].target)
        assertEquals(AgentKind.CLAUDE, agents[0].kind)
        assertEquals(HerdrAgentStatus.BLOCKED, agents[0].status)
        assertEquals("/home/dev/code/xfiles", agents[0].cwd)
        assertEquals("Hello.txt file creation", agents[0].title)
        assertEquals("f52dbfce-0ad1-4d3e-8917-3f2ca95a152c", agents[0].sessionId)
        // No integration hook: Herdr still reports the state, but no session.
        assertNull(agents[1].sessionId)
        assertNull(agents[1].name)
        assertEquals("w1:p2", agents[1].target)
        assertEquals(HerdrAgentStatus.WORKING, agents[1].status)
    }

    /**
     * `HerdrCLI.liveAcrossSessions` as it ran on macOS (zsh) and BusyBox sh on
     * 2026-11-13: the location's session first, even when it is not running.
     */
    @Test
    fun agentsOfEverySessionAreCollectedAndTagged() {
        val output = "xf-session xfiles\n$notRunning\n\nxf-session default\n$listWithHook\n\nxf-session side\n" +
            """{"id":"cli:agent:list","result":{"agents":[],"type":"agent_list"}}""" + "\n\nxf-done\n"
        val state = HerdrReply.liveAcrossSessions(output) as AgentLiveState.Running
        assertEquals(listOf("w1:p1", "w1:p2"), state.agents.map { it.paneId })
        assertEquals(listOf("default", "default"), state.agents.map { it.session })
        assertEquals("Pane ids repeat across sessions", "default/w1:p1", state.agents[0].id)
        assertEquals("xfiles", state.agents[0].inSession("xfiles").session)
    }

    @Test
    fun noSessionRunningAndNoHerdr() {
        assertEquals(AgentLiveState.NotRunning, HerdrReply.liveAcrossSessions("xf-session xfiles\n$notRunning\n\nxf-done\n"))
        assertEquals(AgentLiveState.NotInstalled, HerdrReply.liveAcrossSessions("xf-no-herdr\n"))
        val cut = assertThrows(HerdrError::class.java) { HerdrReply.liveAcrossSessions("xf-session xfiles\n") }
        assertEquals(HerdrError.NO_REPLY, cut.code)
        val broken = "xf-session xfiles\n" + """{"id":"cli:agent:list","error":{"code":"protocol_mismatch","message":"x"}}""" + "\nxf-done\n"
        assertEquals("protocol_mismatch", assertThrows(HerdrError::class.java) { HerdrReply.liveAcrossSessions(broken) }.code)
    }

    /** Byte for byte the command `HerdrCLI.liveAcrossSessions` builds on iOS. */
    @Test
    fun theLiveCommandAsksTheLocationsSessionFirst() {
        val body = LIVE_BODY.replace("'", "'\\''")
        assertEquals("$LOGIN$body'", HerdrCLI.liveAcrossSessions())
        // A host that keeps no Herdr asks Rex alone, and one that turns Rex off asks no Rex.
        val rexOnly = HerdrCLI.liveAcrossSessions(herdr = false, rex = true)
        assertFalse(rexOnly, rexOnly.contains("herdr agent list") || rexOnly.contains("herdr-core"))
        assertTrue(rexOnly, rexOnly.contains("echo xf-no-herdr; echo xf-no-hc; "))
        val noRex = HerdrCLI.liveAcrossSessions(rex = false)
        assertFalse("no Rex asked: $noRex", noRex.contains("\$rx"))
        assertTrue(noRex, noRex.contains("echo xf-no-rex; echo xf-done"))
    }

    @Test
    fun errorReplyThrowsItsCode() {
        val notRunningError = assertThrows(HerdrError::class.java) { HerdrReply.agents(notRunning) }
        assertEquals(HerdrError.SERVER_NOT_RUNNING, notRunningError.code)
        val blocked =
            """{"error":{"code":"agent_blocked","message":"agent cc2 is blocked and requires interactive input"},"id":"cli:agent:prompt"}"""
        val blockedError = assertThrows(HerdrError::class.java) { HerdrReply.check(blocked) }
        assertEquals(HerdrError.AGENT_BLOCKED, blockedError.code)
        assertEquals("agent cc2 is blocked and requires interactive input", blockedError.message)
    }

    @Test
    fun missingHerdrAndEmptyOutputAreNoReply() {
        for (output in listOf("xf-no-herdr\n", "", "zsh: command not found: herdr")) {
            val error = assertThrows(HerdrError::class.java) { HerdrReply.agents(output) }
            assertEquals(HerdrError.NO_REPLY, error.code)
        }
    }

    @Test
    fun createPaneAndWorkspaceReplies() {
        val created =
            """{"id":"cli:workspace:create","result":{"root_pane":{"agent_status":"unknown","cwd":"/home/dev","focused":true,"pane_id":"w1:p1","revision":0,"tab_id":"w1:t1","terminal_id":"term_1","workspace_id":"w1"},"tab":{"agent_status":"unknown","focused":true,"label":"1","number":1,"pane_count":1,"tab_id":"w1:t1","workspace_id":"w1"},"type":"workspace_created","workspace":{"active_tab_id":"w1:t1","agent_status":"unknown","focused":true,"label":"verify","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}}}"""
        assertEquals("w1:p1", HerdrReply.rootPaneId(created))
        val list =
            """{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[{"active_tab_id":"w1:t1","agent_status":"idle","focused":true,"label":"verify","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}]}}"""
        assertEquals(listOf("w1"), HerdrReply.workspaceIds(list))
    }

    @Test
    fun startReplyCarriesTheAgent() {
        val started =
            """{"id":"cli:agent:start","result":{"agent":{"agent":"claude","agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"},"agent_status":"idle","cwd":"/home/dev","focused":true,"interactive_ready":true,"name":"cc3","pane_id":"w1:p2","revision":8,"tab_id":"w1:t2","terminal_id":"t","workspace_id":"w1"},"argv":["claude","--resume","f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"],"type":"agent_started"}}"""
        val agent = HerdrReply.agent(started)
        assertEquals("cc3", agent.name)
        assertEquals(HerdrAgentStatus.IDLE, agent.status)
        assertTrue(agent.status.acceptsPrompt)
    }

    @Test
    fun integrationStatusLines() {
        val output = listOf(
            "pi: not installed (/home/dev/.pi/agent/extensions/herdr-agent-state.ts)",
            "claude: current (v11) (/home/dev/.claude/hooks/herdr-agent-state.sh)",
            "codex: not installed (/home/dev/.codex/herdr-agent-state.sh)",
            "grok: outdated (v1 < v3) (/home/dev/.grok/hooks/herdr-agent-state.sh)",
        ).joinToString("\n")
        assertEquals(HerdrIntegrationState.CURRENT, HerdrReply.integrationState(output, AgentKind.CLAUDE))
        assertEquals(HerdrIntegrationState.NOT_INSTALLED, HerdrReply.integrationState(output, AgentKind.CODEX))
        assertNull(HerdrReply.integrationState("xf-no-herdr", AgentKind.CLAUDE))
    }

    // Commands

    @Test
    fun commandsQuoteWhatThePersonTyped() {
        val cli = HerdrCLI(session = "xfiles")
        val prompt = cli.prompt(target = "cc2", text = "Don't touch `main`; echo \$HOME \"ok\"")
        // The whole script is one argument of the login shell.
        assertTrue(prompt.startsWith($$"exec ${SHELL:-/bin/sh} -lc '"))
        assertTrue(prompt.endsWith("'"))
        assertTrue(prompt.contains("herdr"))
        assertTrue(prompt.contains($$"echo $HOME"))
        // A message that starts with a dash must not be read as an option.
        assertTrue(cli.prompt(target = "cc2", text = "--wait for me").contains(" --wait for me"))
    }

    /**
     * The Swift test prints these (`XFCMD`) for a check against real servers;
     * here they are held to the exact text the Swift produces.
     */
    @Test
    fun commandsAreTheSameTextAsOnIos() {
        val cli = HerdrCLI(session = "xfiles")
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''prompt'\'' '\''cc2'\'' '\'' --wait for me'\'' 2>&1'""",
            cli.prompt(target = "cc2", text = "--wait for me"),
        )
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''prompt'\'' '\''cc2'\'' '\''Don'\''\'\'''\''t touch `main`; echo $HOME "ok"'\'' 2>&1'""",
            cli.prompt(target = "cc2", text = "Don't touch `main`; echo \$HOME \"ok\""),
        )
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''list'\'' 2>&1'""",
            cli.agentList(),
        )
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""herdr --session xfiles agent list >/dev/null 2>&1 || { (trap "" HUP; exec herdr --session xfiles server </dev/null >/dev/null 2>&1) & }; """ +
                $$"""i=0; while [ $i -lt 20 ]; do herdr --session xfiles agent list >/dev/null 2>&1 && break; i=$((i+1)); sleep 0.25; done; """ +
                $$"""herdr --session xfiles agent list 2>&1'""",
            cli.startServer(),
        )
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''read'\'' '\''cc2'\'' '\''--source'\'' '\''recent-unwrapped'\'' '\''--lines'\'' '\''200'\'' 2>&1'""",
            cli.read(target = "cc2", source = HerdrReadSource.RECENT_UNWRAPPED, lines = 200),
        )
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""'\''herdr'\'' '\''--session'\'' '\''xfiles'\'' '\''agent'\'' '\''start'\'' '\''cc3'\'' '\''--kind'\'' '\''codex'\'' '\''--pane'\'' '\''w1:p2'\'' '\''--timeout'\'' '\''45000'\'' '\''--'\'' '\''--resume'\'' '\''f52dbfce-0ad1-4d3e-8917-3f2ca95a152c'\'' 2>&1'""",
            cli.startAgent(
                name = "cc3",
                kind = AgentKind.CODEX,
                paneId = "w1:p2",
                arguments = listOf("--resume", "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"),
            ),
        )
        assertEquals(
            LOGIN + NEEDS_HERDR + "herdr integration install claude 2>&1 && echo xf-ok'",
            HerdrCLI.integrationInstall(AgentKind.CLAUDE),
        )
    }

    @Test
    fun startOptionsAreClaudeCodesOwnFlags() {
        assertEquals(emptyList<String>(), AgentStartOptions().arguments(AgentKind.CLAUDE))
        assertEquals(
            "what the desk types",
            listOf("--dangerously-skip-permissions", "--effort", "max"),
            AgentStartOptions(mode = "bypassPermissions", effort = "max").arguments(AgentKind.CLAUDE),
        )
        assertEquals(
            listOf("--permission-mode", "plan", "--effort", "low"),
            AgentStartOptions(mode = "plan", effort = "low").arguments(AgentKind.CLAUDE),
        )
        // Manual is "default" on the command line; older Claude Code knows no "manual".
        assertEquals(listOf("--permission-mode", "default"), AgentStartOptions(mode = "default").arguments(AgentKind.CLAUDE))
        assertEquals(listOf("--effort", "xhigh"), AgentStartOptions(effort = "xhigh").arguments(AgentKind.CLAUDE))
        // Claude Code's modes mean nothing to Codex.
        assertEquals(emptyList<String>(), AgentStartOptions(mode = "bypassPermissions").arguments(AgentKind.CODEX))
        // A value a newer version stored is left out, not passed on.
        val newer = AgentStartOptions(mode = "dontAsk", effort = "ludicrous")
        assertEquals(emptyList<String>(), newer.arguments(AgentKind.CLAUDE))
        assertTrue(newer.isEmpty(AgentKind.CLAUDE))
        assertFalse(AgentStartOptions(effort = "max").isEmpty(AgentKind.CLAUDE))
    }

    /**
     * Codex CLI 0.169's own flags for its `/permissions` presets and `/model`
     * reasoning levels. The same bytes as
     * `AgentHerdrTests.testCodexStartOptionsAreCodexsOwnFlags` on iOS, which
     * prints the command (`XFCMD codex-start-options:`).
     */
    @Test
    fun codexStartOptionsAreCodexsOwnFlags() {
        assertEquals(emptyList<String>(), AgentStartOptions().arguments(AgentKind.CODEX))
        assertEquals(
            listOf("--sandbox", "workspace-write", "--ask-for-approval", "on-request"),
            AgentStartOptions(mode = AgentStartOptions.CODEX_ASK).arguments(AgentKind.CODEX),
        )
        assertEquals(listOf("--approve-for-me"), AgentStartOptions(mode = AgentStartOptions.CODEX_APPROVE_FOR_ME).arguments(AgentKind.CODEX))
        assertEquals(
            "what the desk types",
            listOf("--sandbox", "danger-full-access", "--ask-for-approval", "never", "-c", "model_reasoning_effort=\"xhigh\""),
            AgentStartOptions(mode = AgentStartOptions.CODEX_FULL_ACCESS, effort = "xhigh").arguments(AgentKind.CODEX),
        )
        assertEquals(
            listOf("--sandbox", "read-only", "--ask-for-approval", "on-request"),
            AgentStartOptions(mode = AgentStartOptions.CODEX_READ_ONLY).arguments(AgentKind.CODEX),
        )
        // Codex's presets mean nothing to Claude Code.
        assertEquals(emptyList<String>(), AgentStartOptions(mode = AgentStartOptions.CODEX_APPROVE_FOR_ME).arguments(AgentKind.CLAUDE))
        val sid = "01a1dc33-ad59-7902-acc6-0c75e0e56f09"
        assertEquals(
            listOf("resume", sid, "--approve-for-me"),
            HerdrCLI.agentArguments(AgentKind.CODEX, sid, AgentStartOptions(mode = AgentStartOptions.CODEX_APPROVE_FOR_ME)),
        )
        // The iOS test's `XFCMD codex-start-options:` line, byte for byte.
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""'\''herdr'\'' '\''agent'\'' '\''start'\'' '\''xf-01a1dc33ad59'\'' '\''--kind'\'' '\''codex'\'' '\''--pane'\'' '\''w1:p2'\'' '\''--timeout'\'' '\''45000'\'' '\''--'\'' '\''-c'\'' '\''model_reasoning_effort="high"'\'' 2>&1'""",
            HerdrCLI().startAgent(
                name = "xf-01a1dc33ad59",
                kind = AgentKind.CODEX,
                paneId = "w1:p2",
                arguments = HerdrCLI.agentArguments(AgentKind.CODEX, null, AgentStartOptions(effort = "high")),
            ),
        )
    }

    /** The preset a Codex turn ran under, as its log's turn_context says. */
    @Test
    fun codexPresetFromTurnContext() {
        assertEquals(AgentStartOptions.CODEX_ASK, AgentStartOptions.codexPreset("on-request", "user", "workspace-write"))
        assertEquals(AgentStartOptions.CODEX_APPROVE_FOR_ME, AgentStartOptions.codexPreset("on-request", "auto_review", "workspace-write"))
        assertEquals(AgentStartOptions.CODEX_FULL_ACCESS, AgentStartOptions.codexPreset("never", "user", "danger-full-access"))
        assertEquals(AgentStartOptions.CODEX_READ_ONLY, AgentStartOptions.codexPreset("on-request", null, "read-only"))
        assertNull(AgentStartOptions.codexPreset("untrusted", "user", "workspace-write"))
        assertNull(AgentStartOptions.codexPreset(null, null, null))
    }

    /** The same bytes as `AgentHerdrTests.testOptionsGoAheadOfResumeAndPrompt` on iOS. */
    @Test
    fun optionsGoAheadOfResumeAndPrompt() {
        val options = AgentStartOptions(mode = "bypassPermissions", effort = "max")
        val sid = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"
        assertEquals(
            listOf("--dangerously-skip-permissions", "--effort", "max", "--resume", sid),
            HerdrCLI.agentArguments(AgentKind.CLAUDE, sid, options),
        )
        assertEquals(listOf("--dangerously-skip-permissions", "--effort", "max"), HerdrCLI.agentArguments(AgentKind.CLAUDE, null, options))
        assertEquals(listOf("--resume", sid), HerdrCLI.agentArguments(AgentKind.CLAUDE, sid, AgentStartOptions()))
        assertEquals(
            "Claude Code's mode left out, the effort is Codex's too",
            listOf("resume", sid, "-c", "model_reasoning_effort=\"max\""),
            HerdrCLI.agentArguments(AgentKind.CODEX, sid, options),
        )
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""'\''herdr'\'' '\''agent'\'' '\''start'\'' '\''xf-f52dbfce0ad1'\'' '\''--kind'\'' '\''claude'\'' '\''--pane'\'' '\''w1:p2'\'' '\''--timeout'\'' '\''45000'\'' '\''--'\'' '\''--dangerously-skip-permissions'\'' '\''--effort'\'' '\''max'\'' '\''--resume'\'' '\''f52dbfce-0ad1-4d3e-8917-3f2ca95a152c'\'' 2>&1'""",
            HerdrCLI().startAgent(
                name = "xf-f52dbfce0ad1",
                kind = AgentKind.CLAUDE,
                paneId = "w1:p2",
                arguments = HerdrCLI.agentArguments(AgentKind.CLAUDE, sid, options),
            ),
        )
    }

    /** The same bytes as `AgentHerdrTests.testModelIsAStartOptionForThatSessionOnly` on iOS. */
    @Test
    fun modelIsAStartOptionForThatSessionOnly() {
        assertEquals(listOf("--model", "sonnet"), AgentStartOptions(model = "sonnet").arguments(AgentKind.CLAUDE))
        assertEquals(
            listOf("--dangerously-skip-permissions", "--model", "opus", "--effort", "max"),
            AgentStartOptions(mode = "bypassPermissions", effort = "max", model = "opus").arguments(AgentKind.CLAUDE),
        )
        assertFalse(AgentStartOptions(model = "haiku").isEmpty(AgentKind.CLAUDE))
        assertEquals(emptyList<String>(), AgentStartOptions(model = "gpt-9").arguments(AgentKind.CLAUDE))
        // Codex's models come from its list: one it lacks is left out; without the list nothing can be checked.
        val codex = CodexModelCatalog(listOf(CodexModel(slug = "gpt-6-luna", displayName = "GPT-6-Luna")))
        assertEquals(emptyList<String>(), AgentStartOptions(model = "opus").arguments(AgentKind.CODEX, codex))
        assertEquals(listOf("--model", "gpt-6-luna"), AgentStartOptions(model = "gpt-6-luna").arguments(AgentKind.CODEX, codex))
        assertEquals(listOf("--model", "gpt-6-luna"), AgentStartOptions(model = "gpt-6-luna").arguments(AgentKind.CODEX))
    }

    /** The same bytes as `AgentHerdrTests.testANewClaudeSessionGetsItsIdFromXFiles` on iOS. */
    @Test
    fun aNewClaudeSessionGetsItsIdFromXFiles() {
        val sid = "0e32faf7-19d9-428f-9d14-75288539a16e"
        val options = AgentStartOptions(effort = "max")
        assertEquals(
            listOf("--effort", "max", "--session-id", sid),
            HerdrCLI.agentArguments(AgentKind.CLAUDE, null, options, newSessionId = sid),
        )
        assertEquals(listOf("--resume", "abc"), HerdrCLI.agentArguments(AgentKind.CLAUDE, "abc", AgentStartOptions(), newSessionId = sid))
        assertEquals(
            listOf("-c", "model_reasoning_effort=\"max\""),
            HerdrCLI.agentArguments(AgentKind.CODEX, null, options, newSessionId = sid),
        )
        assertEquals(
            LOGIN + NEEDS_HERDR +
                $$"""'\''herdr'\'' '\''pane'\'' '\''report-agent-session'\'' '\''w1:p2'\'' '\''--source'\'' '\''herdr:claude'\'' '\''--agent'\'' '\''claude'\'' '\''--agent-session-id'\'' '\''0e32faf7-19d9-428f-9d14-75288539a16e'\'' --seq "$(date +%s)999999999" 2>&1'""",
            HerdrCLI().reportSession("w1:p2", AgentKind.CLAUDE, sid),
        )
    }

    @Test
    fun modelIdsReadAsPeopleSayThem() {
        assertEquals("Opus 5.5", AgentModelName.display("claude-opus-5-5"))
        assertEquals("Sonnet 4.5", AgentModelName.display("claude-sonnet-4-5-20250929"))
        assertEquals("Sonnet 3.5", AgentModelName.display("claude-3-5-sonnet-20241022"))
        assertEquals("Opus 4", AgentModelName.display("claude-opus-4"))
        assertEquals("Fable 5.2 (1M)", AgentModelName.display("claude-fable-5-2[1m]"))
        assertEquals("claude-mythos-preview", AgentModelName.display("claude-mythos-preview"))
        assertEquals("gpt-5-codex", AgentModelName.display("gpt-5-codex"))
    }

    /** Port of `testAQuestionWithARuleInsideItsChoicesKeepsThemAll`, from a real Claude Code 2.1.323 screen. */
    @Test
    fun aQuestionWithARuleInsideItsChoicesKeepsThemAll() {
        val rule = "─".repeat(73)
        val screen = listOf(
            "⏺ Neither logo is shown in the app today, so I'm checking the other sources",
            "  for Claude Code's logo next. · summary",
            rule,
            " ☐ Logo source",
            "",
            "│ There's no logo in ~/.claude or ~/.codex. Where should the Claude Code",
            "│ and Codex rows get their logos? (Every option keeps today's generic",
            "│ icons as the fallback.)",
            "",
            "❯ 1. Server first, then web (Recommended)",
            "     Read from the server (Codex from ChatGPT.app, Claude from",
            "     Claude.app); if missing, download and cache claude.ai's icon for",
            "     Claude. Nothing bundled. Claude Code shows its logo on any server;",
            "     Codex only on Macs with the ChatGPT app.",
            "  2. Only from the server",
            "     Use a logo only if that server has one, never go online. On this Mac",
            "     only Codex would change (via ChatGPT.app); Claude Code stays",
            "     generic, and CLI-only Linux servers likely show neither.",
            "  3. Bundle both logos",
            "     Always correct and works offline, but puts their trademarked artwork",
            "     in the app (on Android, in GPL :app-common), which you wanted to",
            "     avoid.",
            "  4. Keep generic icons",
            "     Don't change anything.",
            "  5. Type something.",
            rule,
            "  6. Chat about this",
            "",
            "Enter to select · ↑/↓ to navigate · Esc to cancel",
        ).joinToString("\n")
        val dialog = AgentScreenText.dialog(fromScreen = screen)
        assertTrue(dialog, dialog.startsWith(" ☐ Logo source"))
        assertTrue(dialog.contains("Where should the Claude Code"))
        assertTrue(dialog.contains("❯ 1. Server first, then web (Recommended)"))
        assertTrue(dialog.contains("  6. Chat about this"))
        assertFalse("the rule inside the list is left out", dialog.contains("─"))
        assertFalse(dialog.contains("checking the other sources"))
        assertEquals(listOf("1", "2", "3", "4", "5", "6"), AgentScreenText.choiceKeys(dialog))

        val cut = screen.split("\n").drop(4).joinToString("\n")
        val partial = AgentScreenText.dialog(cut)
        assertTrue(partial, partial.contains("❯ 1. Server first"))
        assertTrue(partial.endsWith("Esc to cancel"))
    }

    @Test
    fun sessionNameIsSanitized() {
        assertEquals(false, HerdrCLI(session = "x; rm -rf ~").session.contains(";"))
        assertEquals("default", HerdrCLI(session = "").session)
        assertEquals("default", HerdrCLI().session)
        // What the Swift gives for the same names.
        assertEquals("xrm-rf", HerdrCLI(session = "x; rm -rf ~").session)
        assertEquals("my-session", HerdrCLI(session = "My--Session__").session)
        assertEquals("a".repeat(31) + "-", HerdrCLI(session = "a".repeat(31) + "--b").session)
        assertEquals("日本語セッション", HerdrCLI(session = "日本語 セッション").session)
        assertEquals(HerdrCLI(session = "XFiles"), HerdrCLI(session = "xfiles"))
    }

    @Test
    fun aFailedStartSaysWhyAndClosesOnlyAnIdlePane() {
        val idle = """{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":15784,"foreground_processes":[{"argv":["-zsh"],"name":"zsh","pid":15784}],"pane_id":"w1:p4","shell_pid":15784},"type":"pane_process_info"}}"""
        val busy = """{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":12843,"foreground_processes":[{"argv":["codex"],"name":"codex","pid":12843}],"pane_id":"w1:p3","shell_pid":12826},"type":"pane_process_info"}}"""
        assertEquals(true, HerdrReply.shellIdle(idle))
        assertEquals(false, HerdrReply.shellIdle(busy))
        assertNull(HerdrReply.shellIdle("zsh: command not found: herdr"))
        val screen = "sam@mac ~ % codex\nError loading configuration: approval_policy = \"untrusted\" is no longer supported; remove this setting\nsam@mac ~ %\n\n"
        assertEquals(
            "sam@mac ~ % codex\nError loading configuration: approval_policy = \"untrusted\" is no longer supported; remove this setting",
            AgentScreenText.failureLines(screen),
        )
    }

    @Test
    fun aNewCodexSessionIsTheNewestLogInItsFolder() {
        val output = listOf(
            "==> sessions/2026/11/15/rollout-2026-11-15T02-01-00-01a1db20-0000-7000-8000-00000000abcd.jsonl <==",
            "\"cwd\":\"/Users/sam/code/harbor\"",
            "==> sessions/2026/11/15/rollout-2026-11-15T02-09-07-01a1db3f-b2dd-7401-aca2-38434c37170d.jsonl <==",
            "\"cwd\":\"/Users/sam\"",
            "==> sessions/2026/11/15/rollout-2026-11-15T02-09-30-01a1db40-0000-7401-aca2-38434c37170d.jsonl <==",
            "\"cwd\":\"/Users/sam\"",
            "\"source\":{\"subagent\"",
            "==> sessions/2026/11/15/rollout-2026-11-15T02-08-00-01a1db3e-0000-7401-aca2-38434c37170d.jsonl <==",
            "\"cwd\":\"/Users/sam/\"",
            "xf-done",
        ).joinToString("\n")
        val index = AgentSessionScan.parseCodexIndex(output)!!
        assertEquals("01a1db3f-b2dd-7401-aca2-38434c37170d", AgentSessionScan.newCodexSession(index, "/Users/sam", emptySet()))
        assertEquals(
            "01a1db3e-0000-7401-aca2-38434c37170d",
            AgentSessionScan.newCodexSession(index, "/Users/sam", setOf("01a1db3f-b2dd-7401-aca2-38434c37170d")),
        )
        assertNull(AgentSessionScan.newCodexSession(index, "/Users/sam/notes", emptySet()))
    }

    /** Codex 0.169's approval: no rule above it, and › marks the choice. */
    @Test
    fun codexApprovalShowsFromItsLastLineWithItsKeys() {
        val screen = listOf(
            "  >_ OpenAI Codex (v0.169.0)",
            "     ~",
            "",
            "  To get started, describe a task or try one of these commands:",
            "",
            "  /init - create an AGENTS.md file with instructions for Codex",
            "",
            "› Run curl -sI https://example.com and tell me only the HTTP status line.",
            "",
            "• I’ll run the requested HEAD request and return only its status line.",
            "",
            "• Running curl -sI https://example.com",
            "",
            "  Would you like to run the following command?",
            "",
            "  Environment: local",
            "",
            "  Reason: May I run the requested curl HEAD request outside the sandbox to access example.com?",
            "",
            "  \$ curl -sI https://example.com",
            "",
            "› 1. Yes, proceed (y)",
            "  2. Yes, and don't ask again for commands that start with `curl -sI https://example.com` (p)",
            "  3. No, and tell Codex what to do differently (esc)",
            "",
            "  Press enter to confirm or esc to cancel",
        ).joinToString("\n")
        val dialog = AgentScreenText.dialog(fromScreen = screen)
        assertTrue(dialog, dialog.startsWith("• Running curl -sI https://example.com"))
        assertFalse(dialog, dialog.contains("OpenAI Codex"))
        assertEquals(listOf("1", "2", "3"), AgentScreenText.choiceKeys(dialog))
    }

    @Test
    fun aLongDialogOpensAtItsQuestion() {
        // Claude Code's overwrite question under its diff; the dashed
        // separator above the question became a blank line.
        val edit = (listOf("Overwrite file", "src/theme/tokens.ts") + (29..50).map { "$it +  line $it" } + listOf(
            "", "Do you want to overwrite tokens.ts?", "❯ 1. Yes",
            "  2. Yes, and switch to accept edits for this session (shift+tab)", "  3. No", "",
            "Esc to cancel · Tab to amend",
        )).joinToString("\n")
        assertEquals(25, AgentScreenText.questionLine(edit))
        // AskUserQuestion: a question over two lines, a header above it.
        val ask = listOf(
            "☐ Logo source", "", "│ Where should the rows get their logos? (Every option keeps",
            "│ today's generic icons as the fallback.)", "", "❯ 1. Server first, then web (Recommended)",
            "  2. Only from the server",
        ).joinToString("\n")
        assertEquals(2, AgentScreenText.questionLine(ask))
        // No blank line above the question: at most four lines of it.
        val tight = listOf(
            "Edit file", "Sources/Map/TileCache.swift", "12 -  let capacity = 200 * MB",
            "12 +  let capacity = 500 * MB", "Do you want to make this edit to TileCache.swift?", "❯ 1. Yes",
        ).joinToString("\n")
        assertEquals(1, AgentScreenText.questionLine(tight))
        assertNull(AgentScreenText.questionLine("Esc to interrupt"))
    }

    @Test
    fun agentNameMatchesHerdrRule() {
        val name = HerdrCLI.agentName(sessionId = "F52DBFCE-0ad1-4d3e-8917-3f2ca95a152c")
        assertEquals("xf-f52dbfce0ad1e89173f2ca95a152c", name)
        assertTrue(Regex("^[a-z][a-z0-9_-]{0,31}$").containsMatchIn(name))
        // Ids that differ only at the end (the demo fixture's) name different agents.
        assertNotEquals(
            HerdrCLI.agentName(sessionId = "7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01"),
            HerdrCLI.agentName(sessionId = "7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c04"),
        )
        assertEquals("xf-abc", HerdrCLI.agentName(sessionId = "abc"))
    }

    // Screen

    /** `herdr agent read --source visible` while Claude Code asked to write a file. */
    private val writeDialog = listOf(
        " ▐▛███▛█   Claude Code v2.1.322",
        "▝▜██████▀  Haiku 5.5 · Claude Ultra",
        "",
        "❯ Create a file named hello.txt containing the word hi. Use the Write tool.",
        "",
        "⏺ Write(hello.txt)",
        "",
        "─".repeat(71),
        " Create file",
        " hello.txt",
        "╌".repeat(71),
        "  1 hi",
        "╌".repeat(71),
        " Do you want to create hello.txt?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)",
        "   3. No",
        "",
        " Esc to cancel · Tab to amend",
        "",
        "",
    ).joinToString("\n")

    @Test
    fun dialogIsWhatFollowsTheLastRule() {
        val dialog = AgentScreenText.dialog(fromScreen = writeDialog)
        assertTrue(dialog.startsWith(" Create file"))
        assertTrue(dialog.contains("Do you want to create hello.txt?"))
        assertTrue(dialog.endsWith("Esc to cancel · Tab to amend"))
        assertFalse(dialog.contains("Claude Code v2.1.322"))
        assertEquals(listOf("1", "2", "3"), AgentScreenText.choiceKeys(dialog))
    }

    @Test
    fun dialogWithoutNumbersOffersNoDigitKeys() {
        val trust = listOf(
            "─".repeat(71),
            " Accessing workspace:",
            "",
            " /home/dev/code/xfiles",
            "",
            " ❯ No, exit",
            "   Yes, I trust this folder",
            "",
            " Enter to confirm · Esc to cancel",
        ).joinToString("\n")
        val dialog = AgentScreenText.dialog(fromScreen = trust)
        assertTrue(dialog.contains("Yes, I trust this folder"))
        assertEquals(emptyList<String>(), AgentScreenText.choiceKeys(dialog))
    }

    @Test
    fun longDialogKeepsItsEnd() {
        val lines = (1..60).joinToString("\n") { "line $it" }
        val dialog = AgentScreenText.dialog(fromScreen = lines, maxLines = 10)
        assertEquals(10, dialog.split("\n").size)
        assertTrue(dialog.endsWith("line 60"))
    }

    @Test
    fun aPaneTitleThatIsOnlyTheCommandIsNotASessionTitle() {
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "claude", title = "claude").sessionTitle)
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "claude", title = "Claude Code").sessionTitle)
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "codex", title = " Codex ").sessionTitle)
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "claude", title = "").sessionTitle)
        assertNull(HerdrAgent(paneId = "w1:p1", agent = "claude").sessionTitle)
        assertEquals(
            "Hello.txt file creation",
            HerdrAgent(paneId = "w1:p1", agent = "claude", title = "Hello.txt file creation").sessionTitle,
        )
    }

    /** The file-creation question as Claude Code 2.1 draws it: a dashed box around the new file's text. */
    @Test
    fun dashedSeparatorsInsideADialogAreLeftOut() {
        val dashes = "╌".repeat(119)
        val screen = listOf(
            "❯ Create a file named hello.txt",
            "─".repeat(119),
            " Create file",
            " hello.txt",
            dashes,
            "  1 hi",
            dashes,
            " Do you want to create hello.txt?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend",
        ).joinToString("\n")
        val dialog = AgentScreenText.dialog(fromScreen = screen)
        assertFalse(dialog.contains("╌"))
        assertTrue(dialog.contains("  1 hi"))
        assertTrue(dialog, dialog.startsWith(" Create file\n hello.txt\n\n  1 hi\n\n Do you want to create hello.txt?"))
        assertEquals(listOf("1", "2", "3"), AgentScreenText.choiceKeys(dialog))
    }

    // Kotlin only: text handling Swift gets from Foundation

    @Test
    fun aScreenWithWindowsLineEndsAndNoBreakSpacesReadsTheSame() {
        // CRLF is one line break, and a terminal's no-break space is trailing space too.
        assertEquals("a\nb\n\nc", AgentScreenText.dialog(fromScreen = "a\r\nb\r\n\r\n\r\nc   \t\r\n"))
        // A rule shorter than 20 marks is text, not the start of a dialog.
        assertEquals("─".repeat(19) + "\nshort rule above", AgentScreenText.dialog(fromScreen = "─".repeat(19) + "\nshort rule above"))
    }

    private companion object {
        const val LOGIN =
            $$"""exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; """
        const val NEEDS_HERDR = "command -v herdr >/dev/null 2>&1 || { echo xf-no-herdr; exit 0; }; "

        /**
         * The script after the PATH, before quoting: Herdr's sessions, then herdr-core's terminals
         * (the Herdr app's), each where it is installed. The same literals pin the Swift test.
         */
        const val LIVE_HERDR =
            $$"""if command -v herdr >/dev/null 2>&1; then { echo default; herdr session list --json 2>/dev/null | tr '{' '\n' | grep -E '"running": ?true' | sed -n 's/.*"name": \{0,1\}"\([A-Za-z0-9_-]*\)".*/\1/p'; } | awk '!seen[$0]++' | while IFS= read -r n; do echo "xf-session $n"; if [ "$n" = default ]; then herdr agent list </dev/null 2>&1; else herdr --session "$n" agent list </dev/null 2>&1; fi; echo; done; else echo xf-no-herdr; fi"""

        const val LIVE_CORE =
            $$"""hc=$(command -v herdr-core 2>/dev/null); hs=${HC_SOCKET:-}; if [ -z "$hs" ]; then hf="${XDG_CONFIG_HOME:-$HOME/.config}/herdr-core/config.toml"; if [ -r "$hf" ]; then hs=$(awk '/^[ \t]*\[/ { exit } /^[ \t]*socket[ \t]*=/ { sub(/^[^=]*=[ \t]*/, ""); q = substr($0, 1, 1); if (q == "\"" || q == "\047") { s = substr($0, 2); i = index(s, q); if (i > 1) print substr(s, 1, i - 1) } exit }' "$hf" 2>/dev/null); fi; fi; if [ -z "$hs" ]; then hn=${HC_SESSION:-default}; hr=${XDG_RUNTIME_DIR:-}; if [ -z "$hr" ] && [ -d "/run/user/$(id -u)" ]; then hr="/run/user/$(id -u)"; fi; if [ -n "$hr" ]; then hs="$hr/herdr-core/$hn.sock"; else hs="${XDG_STATE_HOME:-$HOME/.local/state}/herdr-core/$hn/$hn.sock"; fi; fi; if [ -z "$hc" ]; then echo xf-no-hc; elif [ -S "$hs" ]; then echo xf-core; l=$("$hc" ls --json </dev/null 2>&1); printf '%s\n' "$l"; printf '%s\n' "$l" | tr ',' '\n' | sed -n 's/.*"address":"\([A-Za-z0-9]*\)".*/\1/p' | while IFS= read -r a; do "$hc" get --json "$a" </dev/null 2>&1; done; echo; else echo xf-core-stopped; fi"""

        /** Then Rex's terminals; [RexTest.LIST_LINES] pins those lines. */
        val LIVE_BODY = "$LIVE_HERDR; $LIVE_CORE; " + RexTest.LIST_LINES.joinToString("; ") + "; echo xf-done"
    }
}
