import XCTest
@testable import MuxviewCore

/// herdr-core (`hc` 0.1.23) as XFiles reads it, from what it printed on the
/// agent fixture (`XFILES_AGENT_FIXTURE_MUX=core`).
final class HerdrCoreTests: XCTestCase {
    /// `hc ls --json`: a summary only.
    static let list = #"{"hidden_finished":0,"terminals":[{"address":"t1","agent":"claude-code","cwd":"/home/xfiles/code","name":"desk-93c993b8","state":"live","status":"idle","turn":0},{"address":"t5","agent":"bash","cwd":"/home/xfiles/code","name":"shonly","state":"live","turn":0}]}"#
    /// `hc get --json t1`: Claude Code started at the desk with `hc run`.
    static let desk = #"{"address":"t1","argv":["claude","--session-id","93c993b8-e00f-49b6-bb8f-1bafe54c10c3"],"cols":200,"created_ms":1796227877835,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":null,"finished_ms":null,"foreground":{"argv":["/bin/bash","/usr/local/bin/claude","--session-id","93c993b8-e00f-49b6-bb8f-1bafe54c10c3"],"cwd":"/home/xfiles/code","name":"claude","pid":457},"identity":"ghostty 1.3.2-dev","keep":false,"labels":{},"name":"desk-93c993b8","notify":true,"parent":null,"pid":457,"reason":null,"reported":true,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"live","status":{"app":"claude-code","state":"idle"},"status_ms":1796227877850,"template":null,"title":"","turn":0}"#
    /// A shell XFiles opened, the agent not (or no longer) in it.
    static let shell = #"{"address":"t5","argv":["/bin/bash"],"cols":200,"created_ms":1796228073778,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":null,"finished_ms":null,"foreground":{"argv":["/bin/bash"],"cwd":"/home/xfiles/code","name":"bash","pid":1037},"identity":"ghostty 1.3.2-dev","keep":false,"labels":{"herdr.space":"xfiles","herdr.tab":"shonly"},"name":"shonly","notify":true,"parent":null,"pid":1037,"reason":null,"reported":false,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"live","status":null,"status_ms":null,"template":null,"title":"","turn":0}"#
    static let finished = #"{"address":"t6","argv":["true"],"cols":200,"created_ms":1796228074793,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":0,"finished_ms":1796228074795,"identity":"ghostty 1.3.2-dev","keep":false,"labels":{},"name":"gone","notify":true,"parent":null,"pid":1044,"reason":"exited","reported":false,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"finished","status":null,"status_ms":null,"template":null,"title":"","turn":0}"#

    func testAgentsFromTheListAndEachRecord() throws {
        let agents = try HerdrCore.agents([Self.list, Self.desk, Self.shell, ""].joined(separator: "\n"))
        XCTAssertEqual(agents.count, 1, "a bare shell runs no agent")
        let desk = try XCTUnwrap(agents.first)
        XCTAssertEqual(desk.paneId, "t1")
        XCTAssertEqual(desk.id, "@hc/t1")
        XCTAssertTrue(desk.isCore)
        XCTAssertEqual(desk.kind, .claude)
        XCTAssertEqual(desk.status, .idle)
        XCTAssertEqual(desk.processId, 457)
        XCTAssertEqual(desk.cwd, "/home/xfiles/code")
        XCTAssertEqual(desk.name, "desk-93c993b8")
        XCTAssertNil(desk.sessionId, "core keeps no sessions; the process says (AgentProcessSession)")
        XCTAssertFalse(AgentIdleTabs.isOwn(desk))
        XCTAssertEqual(desk.terminalSession, "@hc/t1")

        XCTAssertThrowsError(try HerdrCore.agents("hc: command not found"), "another `hc` is not core")
        XCTAssertThrowsError(try HerdrCore.agents(#"{"error":{"kind":"unavailable","message":"cannot start core"}}"#))
    }

    func testWhichAgentATerminalRuns() {
        XCTAssertEqual(HerdrCore.kind(app: "codex", foreground: nil), .codex)
        XCTAssertEqual(HerdrCore.kind(app: "Grok Build", foreground: nil), .grok)
        XCTAssertEqual(HerdrCore.kind(app: "antigravity-cli", foreground: nil), .agy)
        // Before it reports: by the program in front, a Node launcher too.
        XCTAssertEqual(HerdrCore.kind(app: nil, foreground: ["name": "node", "argv": ["node", "/usr/lib/node_modules/.bin/claude"]]), .claude)
        XCTAssertEqual(HerdrCore.kind(app: nil, foreground: ["name": "agy", "argv": ["agy"]]), .agy)
        XCTAssertNil(HerdrCore.kind(app: nil, foreground: ["name": "bash", "argv": ["/bin/bash"]]))
        XCTAssertEqual(HerdrCore.status("error"), .idle)
        XCTAssertEqual(HerdrCore.status("blocked"), .blocked)
        XCTAssertEqual(HerdrCore.status(nil), .unknown)
    }

    func testTerminalStates() throws {
        let shell = try XCTUnwrap(HerdrCore.terminalState(Self.shell))
        XCTAssertTrue(shell.shellOnly)
        XCTAssertFalse(shell.finished)
        let gone = try XCTUnwrap(HerdrCore.terminalState(Self.finished))
        XCTAssertTrue(gone.finished)
        XCTAssertFalse(gone.shellOnly)
        XCTAssertNil(try HerdrCore.agent(Self.finished))
        XCTAssertFalse(try XCTUnwrap(HerdrCore.terminalState(Self.desk)).shellOnly)
        XCTAssertThrowsError(try HerdrCore.check(#"{"error":{"kind":"blocked","message":"t1 is blocked (permission)"}}"#)) { error in
            XCTAssertEqual((error as? HerdrError)?.code, HerdrError.agentBlocked)
        }
    }

    /// One look at the server: Herdr's sessions and core's terminals together;
    /// not installed only where neither is.
    func testLiveStateAcrossHerdrAndCore() throws {
        let tui = #"{"id":"cli:agent:list","result":{"agents":[{"pane_id":"w1:p1","agent":"codex","agent_status":"working","cwd":"/home/xfiles/code"}]}}"#
        let both = ["xf-session default", tui, "", "xf-core", Self.list, Self.desk, Self.shell, "", "xf-done"].joined(separator: "\n")
        guard case .running(let agents) = try HerdrReply.liveAcrossSessions(both) else { return XCTFail("running") }
        XCTAssertEqual(agents.map(\.id), ["default/w1:p1", "@hc/t1"])

        let coreOnly = ["xf-no-herdr", "xf-core", Self.list, Self.desk, "", "xf-done"].joined(separator: "\n")
        guard case .running(let only) = try HerdrReply.liveAcrossSessions(coreOnly) else { return XCTFail("running") }
        XCTAssertEqual(only.map(\.id), ["@hc/t1"])

        XCTAssertEqual(try HerdrReply.liveAcrossSessions("xf-no-herdr\nxf-no-hc\nxf-done"), .notInstalled)
        XCTAssertEqual(try HerdrReply.liveAcrossSessions("xf-no-herdr\nxf-core-stopped\nxf-done"), .notRunning)
        // An older script stopped at a missing Herdr.
        XCTAssertEqual(try HerdrReply.liveAcrossSessions("xf-no-herdr"), .notInstalled)
        // A reply that is not herdr-core's counts as no core.
        XCTAssertEqual(try HerdrReply.liveAcrossSessions("xf-no-herdr\nxf-core\nusage: hc [-x]\n\nxf-done"), .notInstalled)
    }

    func testScriptsReachCoreTerminals() throws {
        let core = HerdrAgent(paneId: "t1", agent: "claude", session: HerdrCore.session)
        let pane = HerdrAgent(paneId: "w1:p1", agent: "claude", session: "default")
        let bottoms = HerdrCLI.screenBottoms(of: [core, pane], ansi: true)
        XCTAssertTrue(bottoms.contains(#""$hc" read '\''t1'\'' </dev/null 2>&1 | tail -n 24"#), bottoms)
        XCTAssertTrue(bottoms.contains("w1:p1") && bottoms.contains("ansi"), "a TUI pane as before: \(bottoms)")
        XCTAssertTrue(HerdrReply.screenBottoms("xf-screen @hc/t1\n❯ \nxf-done")["@hc/t1"] != nil)

        let closing = HerdrCLI.closePanes(of: [core])
        XCTAssertTrue(closing.contains("kill --json"), closing)
        XCTAssertTrue(closing.contains("rm --json"), closing)
        XCTAssertFalse(closing.contains("command -v herdr >"), "no Herdr needed: \(closing)")
        XCTAssertTrue(closing.contains("command -v herdr-core"), "by core's full name: \(closing)")

        let live = HerdrCLI.liveAcrossSessions()
        XCTAssertTrue(live.contains("get --json"), live)
        XCTAssertTrue(live.contains("herdr-core/$hn.sock"), "core is asked only where it runs: \(live)")

        let open = HerdrCore.openShell(name: "xf-abc", cwd: "/home/xfiles/code")
        for word in ["--bg", "--keep", "--no-parent", "--no-notify", "herdr.space=xfiles", "herdr.tab=xf-abc"] {
            XCTAssertTrue(open.contains(word), word)
        }
        XCTAssertEqual(
            HerdrCore.commandLine(kind: .claude, arguments: ["--resume", "abc", "it's done"]),
            #"claude '--resume' 'abc' 'it'\''s done'"#,
            "the command bare, as Herdr types it into a pane"
        )
        for kind in AgentKind.allCases {
            XCTAssertTrue(kind.binaryName.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }, kind.binaryName)
        }
    }

    /// Core reads its screens without colours: an empty box's hint is known
    /// by its words.
    func testPlainScreensKnowEachAgentsHint() {
        let rule = String(repeating: "─", count: 72)
        let claude = "\(rule)\n❯ Try \"how does <filepath> work?\"\n\(rule)\n  ? for shortcuts"
        XCTAssertEqual(AgentScreens.inputBox(kind: .claude, ansiScreen: claude, plain: true)?.isEmpty, true)
        XCTAssertEqual(AgentScreens.inputBox(kind: .claude, ansiScreen: claude)?.isEmpty, false, "with colours, only dim text is a hint")
        XCTAssertTrue(AgentScreens.isHint(kind: .codex, "Ask Codex to do anything"))
        XCTAssertTrue(AgentScreens.isHint(kind: .agy, "Auto mode: edits & safe commands auto-approved (shift+tab to cycle)"))
        XCTAssertFalse(AgentScreens.isHint(kind: .claude, "fix the build"))
        XCTAssertFalse(AgentScreens.isHint(kind: .grok, "anything"))
    }

    func testCoreSessionsAreRememberedForTheirProcess() {
        let memory = CoreSessionMemory()
        let started = HerdrAgent(paneId: "t3", agent: "claude", session: HerdrCore.session)
        memory.remember("loc", agent: started, session: "s1")
        let running = HerdrAgent(paneId: "t3", agent: "claude", session: HerdrCore.session, processId: 41)
        XCTAssertEqual(memory.session("loc", agent: running), "s1", "found before core named the process")
        let again = HerdrAgent(paneId: "t3", agent: "claude", session: HerdrCore.session, processId: 77)
        XCTAssertNil(memory.session("loc", agent: again), "a new process in the terminal starts over")
        memory.forget("loc", except: [])
        XCTAssertNil(memory.session("loc", agent: running))
    }
}
