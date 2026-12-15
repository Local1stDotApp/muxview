import XCTest
@testable import MuxviewCore

/// The steps Claude Code draws as under way over its working line, read off
/// a screen with its colours, as the Feishu bridge reads them
/// (feishu-bridge/src/screens/claude_screens.rs, whose cases these
/// are), and told from calls the log already holds with their result.
final class ClaudeStepsTests: XCTestCase {
    // MARK: - Beside the log

    private func log(_ lines: [String]) throws -> SessionTranscript {
        try XCTUnwrap(SessionTranscript.parse(lines.joined(separator: "\n")))
    }

    private let asked = #"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Fetch the guide and the shots."}}"#
    private let fetchCall = #"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"wf1","name":"Agent","input":{"description":"Read the heading guide","subagent_type":"web-fetch","prompt":"Read https://example.com/guide/headings and list the heading rules."}}]}}"#
    private let downloadCall = #"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"curl -sO https://example.com/a.png","description":"Downloading four screenshots"}}]}}"#
    private let fetched = #"{"type":"user","toolUseResult":{"status":"completed","agentId":"a1","agentType":"web-fetch","content":[{"type":"text","text":"Headings use sentence case."}],"totalDurationMs":4100,"totalTokens":9100,"totalToolUseCount":1},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"wf1","content":[{"type":"text","text":"Headings use sentence case."}]}]}}"#
    private let downloaded = #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b1","content":""}]}}"#

    /// The log names each call, and holds which have not come back yet.
    func testTheLogKeepsWhichCallsHaveNotComeBack() throws {
        let running = try log([asked, fetchCall, downloadCall, fetched])
        XCTAssertEqual(running.entries.compactMap(\.call), ["wf1", "b1"])
        XCTAssertEqual(running.openCalls, ["b1"])
        // A call whose output was empty has come back too, though nothing shows of it.
        XCTAssertEqual(try log([asked, fetchCall, downloadCall, fetched, downloaded]).openCalls, [])
    }
}
