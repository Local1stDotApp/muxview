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

}
