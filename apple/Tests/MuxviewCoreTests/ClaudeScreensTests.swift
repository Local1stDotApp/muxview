import XCTest
@testable import MuxviewCore

/// Claude Code 2.1.325's screens, as `herdr agent read --source visible`
/// printed them on 2026-11-14.
final class ClaudeScreensTests: XCTestCase {
}

final class TranscriptSearchTests: XCTestCase {
    private let transcript = SessionTranscript(
        agent: .claudeCode,
        title: "Fix the Crash",
        entries: [
            .init(kind: .user, text: "Why does the app crash on launch?"),
            .init(kind: .tool(name: "Bash"), text: "grep -rn crash Sources"),
            .init(kind: .toolResult(failed: false), text: "Sources/App.swift:12: // crash here, CRASH there"),
            .init(kind: .assistant, text: "The **crash** comes from a force unwrap."),
            .init(kind: .compacted(automatic: true), text: "Summary: we fixed the crash."),
            .init(kind: .user, text: "Thanks"),
        ]
    )

    func testFindsEveryPlaceInReadingOrder() {
        let matches = TranscriptSearch.matches(of: "crash", in: transcript, outgoing: ["Any other crash?"])
        XCTAssertEqual(matches.map(\.place), [
            .title, .entry(0), .entry(1), .entry(2), .entry(2), .entry(3), .entry(4), .outgoing(0),
        ])
        XCTAssertEqual(matches.filter { $0.place == .entry(2) }.map(\.occurrence), [0, 1])
    }

    func testIgnoresCaseAccentsAndWidth() {
        XCTAssertEqual(TranscriptSearch.count(of: "CAFE", in: "café, Café, ｃａｆｅ"), 3)
        XCTAssertEqual(TranscriptSearch.count(of: "  bash ", in: "Bash  ls"), 1, "the query is trimmed")
        XCTAssertTrue(TranscriptSearch.matches(of: "   ", in: transcript).isEmpty)
    }

    func testToolCallsAreSearchedByNameAndArgument() {
        XCTAssertEqual(TranscriptSearch.matches(of: "bash", in: transcript).map(\.place), [.entry(1)])
        XCTAssertEqual(TranscriptSearch.text(of: .init(kind: .tool(name: "Read"), text: "")), "Read")
    }

    func testStartsNearWhatIsOnScreenAndWraps() {
        let matches = TranscriptSearch.matches(of: "crash", in: transcript)
        XCTAssertEqual(TranscriptSearch.startIndex(in: matches, near: nil), matches.count - 1, "at the end: the newest")
        XCTAssertEqual(TranscriptSearch.startIndex(in: matches, near: .entry(2)), 4, "the last match at or before the place")
        XCTAssertEqual(TranscriptSearch.startIndex(in: matches, near: .title), 0)
        XCTAssertNil(TranscriptSearch.startIndex(in: [], near: nil))
        XCTAssertEqual(TranscriptSearch.step(0, by: -1, count: 5), 4)
        XCTAssertEqual(TranscriptSearch.step(4, by: 1, count: 5), 0)
    }

    func testRangesForHighlighting() {
        let ranges = TranscriptSearch.ranges(of: "ab", in: "abab xAB" as NSString)
        XCTAssertEqual(ranges.map(\.location), [0, 2, 6])
    }

    /// The samples in spec/find/cases.json, which Android, the Rust core and the web page run too.
    func testSharedSamples() throws {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("spec/find/cases.json")
        let spec = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
        for sample in try XCTUnwrap(spec["cases"] as? [[String: Any]]) {
            let name = try XCTUnwrap(sample["name"] as? String)
            let needle = try XCTUnwrap(sample["needle"] as? String)
            let text = try XCTUnwrap(sample["text"] as? String)
            let ranges = try XCTUnwrap(sample["ranges"] as? [[Int]])
            XCTAssertEqual(TranscriptSearch.ranges(of: needle, in: text as NSString).map { [$0.location, NSMaxRange($0)] }, ranges, name)
            XCTAssertEqual(TranscriptSearch.count(of: needle, in: text), ranges.count, name)
            let titled = SessionTranscript(agent: .claudeCode, title: text, entries: [])
            XCTAssertEqual(TranscriptSearch.matches(of: needle, in: titled).count, ranges.count, name)
        }
    }
}

final class SessionTranscriptBackgroundTests: XCTestCase {
    /// Lines shaped as Claude Code 2.1.325 writes them.
    private func line(_ object: [String: Any]) -> String {
        String(decoding: try! JSONSerialization.data(withJSONObject: object), as: UTF8.self)
    }

    func testBackgroundWorkOpensAndReportsBack() throws {
        let lines = [
            line(["type": "user", "uuid": "u1", "parentUuid": NSNull(), "message": ["role": "user", "content": "Run the tests and check the docs"]]),
            line(["type": "assistant", "uuid": "a1", "message": ["role": "assistant", "model": "claude-opus-5-5", "content": [
                ["type": "tool_use", "id": "toolu_1", "name": "Bash", "input": ["command": "swift test", "description": "Run the tests", "run_in_background": true]],
                ["type": "tool_use", "id": "toolu_2", "name": "Agent", "input": ["description": "Check the docs", "prompt": "…", "run_in_background": true]],
            ]]]),
            line(["type": "user", "uuid": "r1", "toolUseResult": ["stdout": "", "backgroundTaskId": "bk1"], "message": ["role": "user", "content": [
                ["type": "tool_result", "tool_use_id": "toolu_1", "content": "Command running in background with ID: bk1."],
            ]]]),
            line(["type": "user", "uuid": "r2", "toolUseResult": ["isAsync": true, "status": "async_launched", "agentId": "ag1", "description": "Check the docs"],
                  "message": ["role": "user", "content": [["type": "tool_result", "tool_use_id": "toolu_2", "content": "Async agent launched successfully."]]]]),
        ]
        let started = try XCTUnwrap(SessionTranscript.parse(lines.joined(separator: "\n")))
        XCTAssertEqual(started.background, [
            .init(id: "bk1", kind: .shell, title: "Run the tests"),
            .init(id: "ag1", kind: .agent, title: "Check the docs"),
        ])

        let notice = "<task-notification>\n<task-id>bk1</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<status>completed</status>\n<summary>Background command \"Run the tests\" completed (exit code 0)</summary>\n</task-notification>"
        let reported = lines + [
            line(["type": "user", "uuid": "n1", "parentUuid": "r2", "origin": ["kind": "task-notification"], "message": ["role": "user", "content": notice]]),
            line(["type": "attachment", "attachment": ["type": "queued_command", "origin": ["kind": "task-notification"], "commandMode": "task-notification",
                  "prompt": "<task-notification>\n<task-id>ag1</task-id>\n<status>completed</status>\n<summary>Agent \"Check the docs\" finished</summary>\n</task-notification>"]]),
        ]
        let done = try XCTUnwrap(SessionTranscript.parse(reported.joined(separator: "\n")))
        XCTAssertEqual(done.background, [])
        // Claude Code's own words, between the turns; not the person's message.
        XCTAssertEqual(done.entries.suffix(2).map(\.kind), [.note, .note])
        XCTAssertEqual(done.entries.suffix(2).map(\.text), [
            "Background command \"Run the tests\" completed (exit code 0)", "Agent \"Check the docs\" finished",
        ])
        XCTAssertFalse(done.entries.contains { $0.kind == .user && $0.text.contains("task-notification") })
        XCTAssertEqual(done.entries.filter { $0.kind == .user }.count, 1)
    }
}
