import Foundation
import XCTest
@testable import MuxviewCore

/// The options an app keeps for a server's next start: read back after an
/// update, and turned into the command.
final class AgentStartOptionsTests: XCTestCase {
    private func kept(_ json: String) throws -> AgentStartOptions {
        try JSONDecoder().decode(AgentStartOptions.self, from: Data(json.utf8))
    }

    func testOptionsKeptBeforeUltracodeStillRead() throws {
        XCTAssertEqual(
            try kept(#"{"mode":"bypassPermissions","effort":"max","model":"opus"}"#),
            AgentStartOptions(mode: "bypassPermissions", effort: "max", model: "opus")
        )
        XCTAssertFalse(try kept(#"{"effort":"max"}"#).ultracode)
        XCTAssertEqual(try kept("{}"), AgentStartOptions())
    }

    func testUltracodeIsKept() throws {
        XCTAssertEqual(
            try kept(#"{"effort":"max","ultracode":true}"#), AgentStartOptions(effort: "max", ultracode: true)
        )
        for options in [AgentStartOptions(ultracode: true), AgentStartOptions(mode: "plan", ultracode: true), AgentStartOptions(effort: "low")] {
            XCTAssertEqual(try JSONDecoder().decode(AgentStartOptions.self, from: JSONEncoder().encode(options)), options)
        }
    }

    /// Alone it is a choice to remember; another agent has no such switch.
    func testUltracodeIsClaudeCodesOnly() {
        let options = AgentStartOptions(ultracode: true)
        for kind in AgentKind.allCases {
            XCTAssertEqual(options.known(for: kind).ultracode, kind == .claude, "\(kind)")
            XCTAssertEqual(options.isEmpty(for: kind), kind != .claude, "\(kind)")
        }
    }

    /// The effort's own word stays: Ultracode is turned on beside it.
    func testTheCommandNamesBothTheEffortAndUltracode() {
        let both = HerdrCLI.agentArguments(kind: .claude, resume: nil, options: AgentStartOptions(effort: "high", ultracode: true))
        XCTAssertEqual(both, ["--effort", "high", "--settings", #"{"ultracode":true}"#])
        XCTAssertEqual(HerdrCLI.agentArguments(kind: .claude, resume: nil, options: AgentStartOptions(effort: "high")), ["--effort", "high"])
    }
}
