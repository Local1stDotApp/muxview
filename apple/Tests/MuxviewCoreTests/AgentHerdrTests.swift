import XCTest
@testable import MuxviewCore

/// Replies captured from Herdr 0.9.5 running Claude Code 2.1.322 (2026-11-12).
final class AgentHerdrTests: XCTestCase {
    private let listWithHook = #"""
    {"id":"cli:agent:list","result":{"agents":[{"agent":"claude","agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"},"agent_status":"blocked","cwd":"/home/dev/code/xfiles","focused":true,"foreground_cwd":"/home/dev/code/xfiles","interactive_ready":true,"name":"cc2","pane_id":"w1:p1","revision":8,"state_change_seq":8,"tab_id":"w1:t1","terminal_id":"term_660109987c5811","terminal_title":"✳ Hello.txt file creation","terminal_title_stripped":"Hello.txt file creation","workspace_id":"w1"},{"agent":"claude","agent_status":"working","cwd":"/home/dev/notes","focused":false,"pane_id":"w1:p2","revision":2,"tab_id":"w1:t2","terminal_id":"term_2","terminal_title_stripped":"Claude Code","workspace_id":"w1"}],"type":"agent_list"}}
    """#

    private let notRunning = #"""
    {"id":"cli:agent:list","error":{"code":"server_not_running","message":"no herdr server is running at /home/dev/.config/herdr/sessions/xfiles/herdr.sock; run `herdr session attach xfiles` to start or attach it"}}
    """#

    func testAgentListReadsStatusNameAndSession() throws {
        let agents = try HerdrReply.agents("Welcome to studio\n" + listWithHook)
        XCTAssertEqual(agents.count, 2)
        XCTAssertEqual(agents[0].paneId, "w1:p1")
        XCTAssertEqual(agents[0].name, "cc2")
        XCTAssertEqual(agents[0].target, "cc2")
        XCTAssertEqual(agents[0].kind, .claude)
        XCTAssertEqual(agents[0].status, .blocked)
        XCTAssertEqual(agents[0].cwd, "/home/dev/code/xfiles")
        XCTAssertEqual(agents[0].title, "Hello.txt file creation")
        XCTAssertEqual(agents[0].sessionId, "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c")
        // No integration hook: Herdr still reports the state, but no session.
        XCTAssertNil(agents[1].sessionId)
        XCTAssertNil(agents[1].name)
        XCTAssertEqual(agents[1].target, "w1:p2")
        XCTAssertEqual(agents[1].status, .working)
    }

    /// `HerdrCLI.liveAcrossSessions` as it ran on macOS (zsh) and BusyBox sh on
    /// 2026-11-13: the location's session first, even when it is not running.
    func testAgentsOfEverySessionAreCollectedAndTagged() throws {
        let output = "xf-session xfiles\n" + notRunning + "\n\nxf-session default\n" + listWithHook
            + "\n\nxf-session side\n" + #"{"id":"cli:agent:list","result":{"agents":[],"type":"agent_list"}}"# + "\n\nxf-done\n"
        guard case .running(let agents) = try HerdrReply.liveAcrossSessions(output) else { return XCTFail("not running") }
        XCTAssertEqual(agents.map(\.paneId), ["w1:p1", "w1:p2"])
        XCTAssertEqual(agents.map(\.session), ["default", "default"])
        XCTAssertEqual(agents[0].id, "default/w1:p1", "Pane ids repeat across sessions")
        XCTAssertEqual(agents[0].inSession("xfiles").session, "xfiles")
    }

    func testNoSessionRunningAndNoHerdr() throws {
        let stopped = "xf-session xfiles\n" + notRunning + "\n\nxf-done\n"
        XCTAssertEqual(try HerdrReply.liveAcrossSessions(stopped), .notRunning)
        XCTAssertEqual(try HerdrReply.liveAcrossSessions("xf-no-herdr\n"), .notInstalled)
        XCTAssertThrowsError(try HerdrReply.liveAcrossSessions("xf-session xfiles\n"), "Cut off before the end") { error in
            XCTAssertEqual((error as? HerdrError)?.code, HerdrError.noReply)
        }
        let broken = "xf-session xfiles\n" + #"{"id":"cli:agent:list","error":{"code":"protocol_mismatch","message":"x"}}"# + "\nxf-done\n"
        XCTAssertThrowsError(try HerdrReply.liveAcrossSessions(broken)) { error in
            XCTAssertEqual((error as? HerdrError)?.code, "protocol_mismatch")
        }
    }

    func testTheLiveCommandAsksTheLocationsSessionFirst() {
        let command = HerdrCLI.liveAcrossSessions()
        XCTAssertTrue(command.contains("while IFS= read -r n"), "zsh does not split a variable in a for loop")
        XCTAssertTrue(command.contains("</dev/null"), "herdr must not read the names meant for the loop")
        // The same literals pin the Kotlin test (AgentHerdrTest.LIVE_BODY): the commands are byte for byte alike.
        // Herdr's sessions, then herdr-core's terminals (the Herdr app's), each where it is installed.
        let herdr = #"if command -v herdr >/dev/null 2>&1; then { echo default; herdr session list --json 2>/dev/null | tr '{' '\n' | grep -E '"running": ?true' | sed -n 's/.*"name": \{0,1\}"\([A-Za-z0-9_-]*\)".*/\1/p'; } | awk '!seen[$0]++' | while IFS= read -r n; do echo "xf-session $n"; if [ "$n" = default ]; then herdr agent list </dev/null 2>&1; else herdr --session "$n" agent list </dev/null 2>&1; fi; echo; done; else echo xf-no-herdr; fi"#
        let core = #"hc=$(command -v herdr-core 2>/dev/null); hs=${HC_SOCKET:-}; if [ -z "$hs" ]; then hf="${XDG_CONFIG_HOME:-$HOME/.config}/herdr-core/config.toml"; if [ -r "$hf" ]; then hs=$(awk '/^[ \t]*\[/ { exit } /^[ \t]*socket[ \t]*=/ { sub(/^[^=]*=[ \t]*/, ""); q = substr($0, 1, 1); if (q == "\"" || q == "\047") { s = substr($0, 2); i = index(s, q); if (i > 1) print substr(s, 1, i - 1) } exit }' "$hf" 2>/dev/null); fi; fi; if [ -z "$hs" ]; then hn=${HC_SESSION:-default}; hr=${XDG_RUNTIME_DIR:-}; if [ -z "$hr" ] && [ -d "/run/user/$(id -u)" ]; then hr="/run/user/$(id -u)"; fi; if [ -n "$hr" ]; then hs="$hr/herdr-core/$hn.sock"; else hs="${XDG_STATE_HOME:-$HOME/.local/state}/herdr-core/$hn/$hn.sock"; fi; fi; if [ -z "$hc" ]; then echo xf-no-hc; elif [ -S "$hs" ]; then echo xf-core; l=$("$hc" ls --json </dev/null 2>&1); printf '%s\n' "$l"; printf '%s\n' "$l" | tr ',' '\n' | sed -n 's/.*"address":"\([A-Za-z0-9]*\)".*/\1/p' | while IFS= read -r a; do "$hc" get --json "$a" </dev/null 2>&1; done; echo; else echo xf-core-stopped; fi"#
        // Then Rex's terminals; `RexTests` pins those lines.
        let rex = Rex.listLines.joined(separator: "; ")
        let body = herdr + "; " + core + "; " + rex + "; echo xf-done"
        let login = #"exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; "#
        XCTAssertEqual(command, login + body.replacingOccurrences(of: "'", with: #"'\''"#) + "'")
        // A host that keeps no Herdr asks Rex alone, and one that turns Rex off asks no Rex.
        let rexOnly = HerdrCLI.liveAcrossSessions(herdr: false, rex: true)
        XCTAssertFalse(rexOnly.contains("herdr agent list") || rexOnly.contains("herdr-core"), rexOnly)
        XCTAssertTrue(rexOnly.contains("echo xf-no-herdr; echo xf-no-hc; "), rexOnly)
        let noRex = HerdrCLI.liveAcrossSessions(rex: false)
        XCTAssertFalse(noRex.contains("$rx"), "no Rex asked: \(noRex)")
        XCTAssertTrue(noRex.contains("echo xf-no-rex; echo xf-done"), noRex)
    }

    func testErrorReplyThrowsItsCode() {
        XCTAssertThrowsError(try HerdrReply.agents(notRunning)) { error in
            XCTAssertEqual((error as? HerdrError)?.code, HerdrError.serverNotRunning)
        }
        let blocked = #"{"error":{"code":"agent_blocked","message":"agent cc2 is blocked and requires interactive input"},"id":"cli:agent:prompt"}"#
        XCTAssertThrowsError(try HerdrReply.check(blocked)) { error in
            XCTAssertEqual((error as? HerdrError)?.code, HerdrError.agentBlocked)
        }
    }

    func testMissingHerdrAndEmptyOutputAreNoReply() {
        for output in ["xf-no-herdr\n", "", "zsh: command not found: herdr"] {
            XCTAssertThrowsError(try HerdrReply.agents(output)) { error in
                XCTAssertEqual((error as? HerdrError)?.code, HerdrError.noReply)
            }
        }
    }

    func testCreatePaneAndWorkspaceReplies() throws {
        let created = #"{"id":"cli:workspace:create","result":{"root_pane":{"agent_status":"unknown","cwd":"/home/dev","focused":true,"pane_id":"w1:p1","revision":0,"tab_id":"w1:t1","terminal_id":"term_1","workspace_id":"w1"},"tab":{"agent_status":"unknown","focused":true,"label":"1","number":1,"pane_count":1,"tab_id":"w1:t1","workspace_id":"w1"},"type":"workspace_created","workspace":{"active_tab_id":"w1:t1","agent_status":"unknown","focused":true,"label":"verify","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}}}"#
        XCTAssertEqual(try HerdrReply.rootPaneId(created), "w1:p1")
        let list = #"{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[{"active_tab_id":"w1:t1","agent_status":"idle","focused":true,"label":"verify","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}]}}"#
        XCTAssertEqual(try HerdrReply.workspaceIds(list), ["w1"])
    }

    func testStartReplyCarriesTheAgent() throws {
        let started = #"{"id":"cli:agent:start","result":{"agent":{"agent":"claude","agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"},"agent_status":"idle","cwd":"/home/dev","focused":true,"interactive_ready":true,"name":"cc3","pane_id":"w1:p2","revision":8,"tab_id":"w1:t2","terminal_id":"t","workspace_id":"w1"},"argv":["claude","--resume","f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"],"type":"agent_started"}}"#
        let agent = try HerdrReply.agent(started)
        XCTAssertEqual(agent.name, "cc3")
        XCTAssertEqual(agent.status, .idle)
        XCTAssertTrue(agent.status.acceptsPrompt)
    }

    func testIntegrationStatusLines() {
        let output = """
        pi: not installed (/home/dev/.pi/agent/extensions/herdr-agent-state.ts)
        claude: current (v11) (/home/dev/.claude/hooks/herdr-agent-state.sh)
        codex: not installed (/home/dev/.codex/herdr-agent-state.sh)
        grok: outdated (v1 < v3) (/home/dev/.grok/hooks/herdr-agent-state.sh)
        """
        XCTAssertEqual(HerdrReply.integrationState(output, kind: .claude), .current)
        XCTAssertEqual(HerdrReply.integrationState(output, kind: .codex), .notInstalled)
        XCTAssertNil(HerdrReply.integrationState("xf-no-herdr", kind: .claude))
    }

    // MARK: - Commands

    func testCommandsQuoteWhatThePersonTyped() {
        let cli = HerdrCLI(session: "xfiles")
        let prompt = cli.prompt(target: "cc2", text: "Don't touch `main`; echo $HOME \"ok\"")
        // The whole script is one argument of the login shell.
        XCTAssertTrue(prompt.hasPrefix("exec ${SHELL:-/bin/sh} -lc '"))
        XCTAssertTrue(prompt.hasSuffix("'"))
        XCTAssertTrue(prompt.contains("herdr"))
        XCTAssertTrue(prompt.contains("echo $HOME"))
        // A message that starts with a dash must not be read as an option.
        XCTAssertTrue(cli.prompt(target: "cc2", text: "--wait for me").contains(" --wait for me"))
        print("XFCMD prompt: \(prompt)")
        print("XFCMD list: \(cli.agentList())")
    }

    func testStartOptionsAreClaudeCodesOwnFlags() {
        XCTAssertEqual(AgentStartOptions().arguments(for: .claude), [])
        XCTAssertEqual(
            AgentStartOptions(mode: "bypassPermissions", effort: "max").arguments(for: .claude),
            ["--dangerously-skip-permissions", "--effort", "max"],
            "what the desk types"
        )
        XCTAssertEqual(
            AgentStartOptions(mode: "plan", effort: "low").arguments(for: .claude),
            ["--permission-mode", "plan", "--effort", "low"]
        )
        // Manual is "default" on the command line; older Claude Code knows no "manual".
        XCTAssertEqual(AgentStartOptions(mode: "default").arguments(for: .claude), ["--permission-mode", "default"])
        XCTAssertEqual(AgentStartOptions(effort: "xhigh").arguments(for: .claude), ["--effort", "xhigh"])
        // Claude Code's modes mean nothing to Codex.
        XCTAssertEqual(AgentStartOptions(mode: "bypassPermissions").arguments(for: .codex), [])
        // A value a newer version stored is left out, not passed on.
        let newer = AgentStartOptions(mode: "dontAsk", effort: "ludicrous")
        XCTAssertEqual(newer.arguments(for: .claude), [])
        XCTAssertTrue(newer.isEmpty(for: .claude))
        XCTAssertFalse(AgentStartOptions(effort: "max").isEmpty(for: .claude))
    }

    /// Codex CLI 0.169's own flags for its `/permissions` presets and
    /// `/model` reasoning levels.
    func testCodexStartOptionsAreCodexsOwnFlags() {
        XCTAssertEqual(AgentStartOptions().arguments(for: .codex), [])
        XCTAssertEqual(
            AgentStartOptions(mode: AgentStartOptions.codexAsk).arguments(for: .codex),
            ["--sandbox", "workspace-write", "--ask-for-approval", "on-request"]
        )
        XCTAssertEqual(AgentStartOptions(mode: AgentStartOptions.codexApproveForMe).arguments(for: .codex), ["--approve-for-me"])
        XCTAssertEqual(
            AgentStartOptions(mode: AgentStartOptions.codexFullAccess, effort: "xhigh").arguments(for: .codex),
            ["--sandbox", "danger-full-access", "--ask-for-approval", "never", "-c", #"model_reasoning_effort="xhigh""#],
            "what the desk types"
        )
        XCTAssertEqual(
            AgentStartOptions(mode: AgentStartOptions.codexReadOnly).arguments(for: .codex),
            ["--sandbox", "read-only", "--ask-for-approval", "on-request"]
        )
        // Codex's presets mean nothing to Claude Code.
        XCTAssertEqual(AgentStartOptions(mode: AgentStartOptions.codexApproveForMe).arguments(for: .claude), [])
        let sid = "01a1dc33-ad59-7902-acc6-0c75e0e56f09"
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .codex, resume: sid, options: AgentStartOptions(mode: AgentStartOptions.codexApproveForMe)),
            ["resume", sid, "--approve-for-me"]
        )
        let command = HerdrCLI().startAgent(
            name: "xf-01a1dc33ad59",
            kind: .codex,
            paneId: "w1:p2",
            arguments: HerdrCLI.agentArguments(kind: .codex, resume: nil, options: AgentStartOptions(effort: "high"))
        )
        XCTAssertTrue(command.contains(#"'\''--'\'' '\''-c'\'' '\''model_reasoning_effort="high"'\''"#), command)
        // Android builds the same bytes (AgentHerdrTest.codexStartOptionsAreCodexsOwnFlags).
        print("XFCMD codex-start-options: \(command)")
    }

    /// The preset a Codex turn ran under, as its log's turn_context says.
    func testCodexPresetFromTurnContext() {
        XCTAssertEqual(AgentStartOptions.codexPreset(approval: "on-request", reviewer: "user", sandbox: "workspace-write"), AgentStartOptions.codexAsk)
        XCTAssertEqual(AgentStartOptions.codexPreset(approval: "on-request", reviewer: "auto_review", sandbox: "workspace-write"), AgentStartOptions.codexApproveForMe)
        XCTAssertEqual(AgentStartOptions.codexPreset(approval: "never", reviewer: "user", sandbox: "danger-full-access"), AgentStartOptions.codexFullAccess)
        XCTAssertEqual(AgentStartOptions.codexPreset(approval: "on-request", reviewer: nil, sandbox: "read-only"), AgentStartOptions.codexReadOnly)
        XCTAssertNil(AgentStartOptions.codexPreset(approval: "untrusted", reviewer: "user", sandbox: "workspace-write"))
        XCTAssertNil(AgentStartOptions.codexPreset(approval: nil, reviewer: nil, sandbox: nil))
    }

    func testOptionsGoAheadOfResumeAndPrompt() {
        let options = AgentStartOptions(mode: "bypassPermissions", effort: "max")
        let sid = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .claude, resume: sid, options: options),
            ["--dangerously-skip-permissions", "--effort", "max", "--resume", sid]
        )
        XCTAssertEqual(HerdrCLI.agentArguments(kind: .claude, resume: nil, options: options), ["--dangerously-skip-permissions", "--effort", "max"])
        XCTAssertEqual(HerdrCLI.agentArguments(kind: .claude, resume: sid, options: AgentStartOptions()), ["--resume", sid])
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .codex, resume: sid, options: options),
            ["resume", sid, "-c", #"model_reasoning_effort="max""#],
            "Claude Code's mode left out, the effort is Codex's too"
        )
        let command = HerdrCLI().startAgent(
            name: "xf-f52dbfce0ad1",
            kind: .claude,
            paneId: "w1:p2",
            arguments: HerdrCLI.agentArguments(kind: .claude, resume: sid, options: options)
        )
        XCTAssertTrue(command.contains(
            #"'\''--'\'' '\''--dangerously-skip-permissions'\'' '\''--effort'\'' '\''max'\'' '\''--resume'\'' '\''f52dbfce-0ad1-4d3e-8917-3f2ca95a152c'\''"#
        ), command)
        // Android builds the same bytes (AgentHerdrTest.optionsGoAheadOfResumeAndPrompt).
        print("XFCMD start-options: \(command)")
    }

    func testModelIsAStartOptionForThatSessionOnly() {
        XCTAssertEqual(AgentStartOptions(model: "sonnet").arguments(for: .claude), ["--model", "sonnet"])
        XCTAssertEqual(
            AgentStartOptions(mode: "bypassPermissions", effort: "max", model: "opus").arguments(for: .claude),
            ["--dangerously-skip-permissions", "--model", "opus", "--effort", "max"],
            "what the desk types"
        )
        XCTAssertFalse(AgentStartOptions(model: "haiku").isEmpty(for: .claude))
        // An alias this version does not know is left out.
        XCTAssertEqual(AgentStartOptions(model: "gpt-9").arguments(for: .claude), [])
        // Codex's models come from its list: one it lacks is left out; without the list nothing can be checked.
        let codex = CodexModelCatalog(models: [CodexModel(slug: "gpt-6-luna", displayName: "GPT-6-Luna")])
        XCTAssertEqual(AgentStartOptions(model: "opus").arguments(for: .codex, codex: codex), [])
        XCTAssertEqual(AgentStartOptions(model: "gpt-6-luna").arguments(for: .codex, codex: codex), ["--model", "gpt-6-luna"])
        XCTAssertEqual(AgentStartOptions(model: "gpt-6-luna").arguments(for: .codex), ["--model", "gpt-6-luna"])
        // Options stored before Model existed still read.
        let old = Data(#"{"mode":"plan","effort":"low"}"#.utf8)
        XCTAssertEqual(try JSONDecoder().decode(AgentStartOptions.self, from: old), AgentStartOptions(mode: "plan", effort: "low"))
    }

    func testANewClaudeSessionGetsItsIdFromXFiles() {
        let sid = "0e32faf7-19d9-428f-9d14-75288539a16e"
        let options = AgentStartOptions(effort: "max")
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .claude, resume: nil, newSessionId: sid, options: options),
            ["--effort", "max", "--session-id", sid]
        )
        // Resuming keeps the session's own id; Codex takes no id.
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .claude, resume: "abc", newSessionId: sid, options: AgentStartOptions()),
            ["--resume", "abc"]
        )
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .codex, resume: nil, newSessionId: sid, options: options),
            ["-c", #"model_reasoning_effort="max""#]
        )

        // Herdr takes the report only under its hook's own source name.
        let report = HerdrCLI().reportSession(paneId: "w1:p2", kind: .claude, sessionId: sid)
        XCTAssertTrue(report.contains(
            #"'\''pane'\'' '\''report-agent-session'\'' '\''w1:p2'\'' '\''--source'\'' '\''herdr:claude'\'' '\''--agent'\'' '\''claude'\'' '\''--agent-session-id'\'' '\''0e32faf7-19d9-428f-9d14-75288539a16e'\''"#
        ), report)
        // Android builds the same bytes (AgentHerdrTest.aNewClaudeSessionGetsItsIdFromXFiles).
        print("XFCMD report-session: \(report)")
    }

    func testModelIdsReadAsPeopleSayThem() {
        XCTAssertEqual(AgentModelName.display("claude-opus-5-5"), "Opus 5.5")
        XCTAssertEqual(AgentModelName.display("claude-sonnet-4-5-20250929"), "Sonnet 4.5")
        XCTAssertEqual(AgentModelName.display("claude-3-5-sonnet-20241022"), "Sonnet 3.5")
        XCTAssertEqual(AgentModelName.display("claude-opus-4"), "Opus 4")
        XCTAssertEqual(AgentModelName.display("claude-fable-5-2[1m]"), "Fable 5.2 (1M)")
        XCTAssertEqual(AgentModelName.display("claude-mythos-preview"), "claude-mythos-preview")
        XCTAssertEqual(AgentModelName.display("gpt-5-codex"), "gpt-5-codex")
    }

    func testSessionNameIsSanitized() {
        XCTAssertEqual(HerdrCLI(session: "x; rm -rf ~").session.contains(";"), false)
        XCTAssertEqual(HerdrCLI(session: "").session, "default", "Herdr's own default session, the desk's")
    }

    /// Codex 0.169's approval: no rule above it, and › marks the choice.
    func testCodexApprovalShowsFromItsLastLineWithItsKeys() {
        let screen = [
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
            "  $ curl -sI https://example.com",
            "",
            "› 1. Yes, proceed (y)",
            "  2. Yes, and don't ask again for commands that start with `curl -sI https://example.com` (p)",
            "  3. No, and tell Codex what to do differently (esc)",
            "",
            "  Press enter to confirm or esc to cancel"
        ].joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: screen)
        XCTAssertTrue(dialog.hasPrefix("• Running curl -sI https://example.com"), dialog)
        XCTAssertFalse(dialog.contains("OpenAI Codex"), dialog)
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3"])
    }

    func testACodexQuestionThatStartsAtTheScreensFirstLineKeepsEveryLine() {
        // A short pane shows only Codex's last line and its question, so the
        // line the dialog starts at is the screen's first: it used to be read
        // at index -1 and crash.
        let screen = [
            "• Running curl -sI https://example.com",
            "",
            "  Would you like to run the following command?",
            "",
            "  $ curl -sI https://example.com",
            "",
            "› 1. Yes, proceed (y)",
            "  2. No, and tell Codex what to do differently (esc)",
            "",
            "  Press enter to confirm or esc to cancel"
        ].joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: screen)
        XCTAssertTrue(dialog.hasPrefix("• Running curl -sI https://example.com"), dialog)
        XCTAssertTrue(dialog.hasSuffix("Press enter to confirm or esc to cancel"), dialog)
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2"])
        _ = AgentDialogLayout.claude(screen: screen)
    }

    func testAFailedStartSaysWhyAndClosesOnlyAnIdlePane() {
        let idle = #"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":15784,"foreground_processes":[{"argv":["-zsh"],"name":"zsh","pid":15784}],"pane_id":"w1:p4","shell_pid":15784},"type":"pane_process_info"}}"#
        let busy = #"{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":12843,"foreground_processes":[{"argv":["codex"],"name":"codex","pid":12843}],"pane_id":"w1:p3","shell_pid":12826},"type":"pane_process_info"}}"#
        XCTAssertEqual(HerdrReply.shellIdle(idle), true)
        XCTAssertEqual(HerdrReply.shellIdle(busy), false)
        XCTAssertNil(HerdrReply.shellIdle("zsh: command not found: herdr"))
        let screen = """
        sam@mac ~ % codex
        Error loading configuration: approval_policy = "untrusted" is no longer supported; remove this setting
        sam@mac ~ %

        """
        XCTAssertEqual(
            AgentScreenText.failureLines(screen),
            "sam@mac ~ % codex\nError loading configuration: approval_policy = \"untrusted\" is no longer supported; remove this setting"
        )
        XCTAssertEqual(HerdrCLI().paneClose(paneId: "w1:p4").contains("'\\''pane'\\'' '\\''close'\\'' '\\''w1:p4'\\''"), true)
    }

    func testALongDialogOpensAtItsQuestion() {
        // Claude Code's overwrite question under its diff; the dashed
        // separator above the question became a blank line.
        let edit = (["Overwrite file", "src/theme/tokens.ts"] + (29...50).map { "\($0) +  line \($0)" } + [
            "", "Do you want to overwrite tokens.ts?", "❯ 1. Yes",
            "  2. Yes, and switch to accept edits for this session (shift+tab)", "  3. No", "",
            "Esc to cancel · Tab to amend",
        ]).joined(separator: "\n")
        XCTAssertEqual(AgentScreenText.questionLine(in: edit), 25)
        // AskUserQuestion: a question over two lines, a header above it.
        let ask = [
            "☐ Logo source", "", "│ Where should the rows get their logos? (Every option keeps",
            "│ today's generic icons as the fallback.)", "", "❯ 1. Server first, then web (Recommended)",
            "  2. Only from the server",
        ].joined(separator: "\n")
        XCTAssertEqual(AgentScreenText.questionLine(in: ask), 2)
        // No blank line above the question: at most four lines of it.
        let tight = ["Edit file", "Sources/Map/TileCache.swift", "12 -  let capacity = 200 * MB",
                     "12 +  let capacity = 500 * MB", "Do you want to make this edit to TileCache.swift?", "❯ 1. Yes"]
        XCTAssertEqual(AgentScreenText.questionLine(in: tight.joined(separator: "\n")), 1)
        XCTAssertNil(AgentScreenText.questionLine(in: "Esc to interrupt"))
    }

    func testADangerousBashCommandKeepsItsQuestion() {
        // Claude Code's Bash prompt for a command taller than the screen: its
        // rule has scrolled off, each row sits behind a │ gutter, and the
        // dangerous-rm warning comes between the command and the question.
        // On the phone this card showed only the command, cut off with "…".
        let screen = ([
            "   │ out = {}",
            "   │ for name, child in [(\"LAN answers\", \"bin\"), (\"Host answers\", \"bin\"),",
            "   (\"FTP on this subnet\", \"demo\")]:",
        ] + (1...30).map { "   │     time.sleep(1.0)   # step \($0)" } + [
            "   │ python3 $L/final.py $L $D",
            " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            "   Dangerous rm operation on possibly-empty variable path: $D/*.png in",
            "   `rm -f $D/*.png $D/*.mp4` (rewrite it as \"${D:?}\"/*.png or use a",
            "   literal path)",
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
        ]).joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: screen)
        let lines = dialog.components(separatedBy: "\n")
        XCTAssertTrue(dialog.contains("Dangerous rm operation"), dialog)
        XCTAssertEqual(lines.suffix(5), [" Do you want to proceed?", " ❯ 1. Yes", "   2. No", "",
                                         " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …"])
        XCTAssertEqual(AgentScreenText.questionLine(in: dialog).map { lines[$0] }, " Do you want to proceed?")
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2"])
    }

    func testAgentNameMatchesHerdrRule() {
        let name = HerdrCLI.agentName(sessionId: "F52DBFCE-0ad1-4d3e-8917-3f2ca95a152c")
        XCTAssertEqual(name, "xf-f52dbfce0ad1e89173f2ca95a152c")
        XCTAssertNotNil(name.range(of: "^[a-z][a-z0-9_-]{0,31}$", options: .regularExpression))
        // Ids that differ only at the end (the demo fixture's) name different agents.
        XCTAssertNotEqual(
            HerdrCLI.agentName(sessionId: "7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01"),
            HerdrCLI.agentName(sessionId: "7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c04")
        )
        XCTAssertEqual(HerdrCLI.agentName(sessionId: "abc"), "xf-abc")
    }

    // MARK: - Screen

    /// `herdr agent read --source visible` while Claude Code asked to write a file.
    private let writeDialog = """
     ▐▛███▛█   Claude Code v2.1.322
    ▝▜██████▀  Haiku 5.5 · Claude Ultra

    ❯ Create a file named hello.txt containing the word hi. Use the Write tool.

    ⏺ Write(hello.txt)

    ───────────────────────────────────────────────────────────────────────
     Create file
     hello.txt
    ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
      1 hi
    ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
     Do you want to create hello.txt?
     ❯ 1. Yes
       2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)
       3. No

     Esc to cancel · Tab to amend


    """

    func testDialogIsWhatFollowsTheLastRule() {
        let dialog = AgentScreenText.dialog(fromScreen: writeDialog)
        XCTAssertTrue(dialog.hasPrefix(" Create file"))
        XCTAssertTrue(dialog.contains("Do you want to create hello.txt?"))
        XCTAssertTrue(dialog.hasSuffix("Esc to cancel · Tab to amend"))
        XCTAssertFalse(dialog.contains("Claude Code v2.1.322"))
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3"])
    }

    func testDialogWithoutNumbersOffersNoDigitKeys() {
        let trust = """
        ───────────────────────────────────────────────────────────────────────
         Accessing workspace:

         /home/dev/code/xfiles

         ❯ No, exit
           Yes, I trust this folder

         Enter to confirm · Esc to cancel
        """
        let dialog = AgentScreenText.dialog(fromScreen: trust)
        XCTAssertTrue(dialog.contains("Yes, I trust this folder"))
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), [])
    }

    func testLongDialogKeepsItsEnd() {
        let lines = (1...60).map { "line \($0)" }.joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: lines, maxLines: 10)
        XCTAssertEqual(dialog.split(separator: "\n").count, 10)
        XCTAssertTrue(dialog.hasSuffix("line 60"))
    }

    /// Claude Code's question (AskUserQuestion) as 2.1.323 draws it, read
    /// from a real screen: a rule sits between the fifth choice and the
    /// sixth, and the whole of it is longer than 18 lines.
    func testAQuestionWithARuleInsideItsChoicesKeepsThemAll() {
        let rule = String(repeating: "─", count: 73)
        let screen = [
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
        ].joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: screen)
        XCTAssertTrue(dialog.hasPrefix(" ☐ Logo source"), dialog)
        XCTAssertTrue(dialog.contains("Where should the Claude Code"))
        XCTAssertTrue(dialog.contains("❯ 1. Server first, then web (Recommended)"))
        XCTAssertTrue(dialog.contains("  6. Chat about this"))
        XCTAssertFalse(dialog.contains("─"), "the rule inside the list is left out")
        XCTAssertFalse(dialog.contains("checking the other sources"))
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3", "4", "5", "6"])

        // With the top of the question scrolled away, the screen's last lines.
        let cut = screen.components(separatedBy: "\n").dropFirst(4).joined(separator: "\n")
        let partial = AgentScreenText.dialog(fromScreen: cut)
        XCTAssertTrue(partial.contains("❯ 1. Server first"), partial)
        XCTAssertTrue(partial.hasSuffix("Esc to cancel"))
    }

    func testAPaneTitleThatIsOnlyTheCommandIsNotASessionTitle() {
        XCTAssertNil(HerdrAgent(paneId: "w1:p1", agent: "claude", title: "claude").sessionTitle)
        XCTAssertNil(HerdrAgent(paneId: "w1:p1", agent: "claude", title: "Claude Code").sessionTitle)
        XCTAssertNil(HerdrAgent(paneId: "w1:p1", agent: "codex", title: " Codex ").sessionTitle)
        XCTAssertNil(HerdrAgent(paneId: "w1:p1", agent: "claude", title: "").sessionTitle)
        XCTAssertNil(HerdrAgent(paneId: "w1:p1", agent: "claude").sessionTitle)
        XCTAssertEqual(HerdrAgent(paneId: "w1:p1", agent: "claude", title: "Hello.txt file creation").sessionTitle,
                       "Hello.txt file creation")
    }

    /// The file-creation question as Claude Code 2.1 draws it: a dashed box around the new file's text.
    func testDashedSeparatorsInsideADialogAreLeftOut() {
        let dashes = String(repeating: "╌", count: 119)
        let screen = [
            "❯ Create a file named hello.txt",
            String(repeating: "─", count: 119),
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
        ].joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: screen)
        XCTAssertFalse(dialog.contains("╌"))
        XCTAssertTrue(dialog.contains("  1 hi"))
        XCTAssertTrue(dialog.hasPrefix(" Create file\n hello.txt\n\n  1 hi\n\n Do you want to create hello.txt?"), dialog)
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3"])
    }
}
