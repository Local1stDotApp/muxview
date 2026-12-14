import XCTest
@testable import MuxviewCore

/// The samples in spec/fold/cases.json, which the Rust and Kotlin cores run
/// too: a folded run of tool calls in one line, and the run under way.
final class TranscriptFoldTests: XCTestCase {
    private typealias Entry = SessionTranscript.Entry

    /// A sample the tests cannot read: it fails them, never skips them.
    private struct Unreadable: Error {
        let what: String
    }

    private static let spec = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .appendingPathComponent("spec/fold")

    private static func cases() throws -> [String: Any] {
        let data = try Data(contentsOf: spec.appendingPathComponent("cases.json"))
        return try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    /// An entry kind as spec/transcripts/cases.json writes it.
    private static func kind(_ name: String) throws -> Entry.Kind {
        switch name {
        case "user": return .user
        case "assistant": return .assistant
        case "thinking": return .thinking
        case "note": return .note
        case "result": return .toolResult(failed: false)
        case "failed result": return .toolResult(failed: true)
        case "compacted": return .compacted(automatic: false)
        case "compacted (auto)": return .compacted(automatic: true)
        case "turn": return .turn(at: nil)
        default:
            guard name.hasPrefix("tool:") else { throw Unreadable(what: "an entry kind: \(name)") }
            return .tool(name: String(name.dropFirst("tool:".count)))
        }
    }

    /// Entries as the cases write them: kind, text, and a call's id.
    private static func entries(_ value: Any?, _ name: String) throws -> [Entry] {
        let rows = try XCTUnwrap(value as? [[String]], name)
        return try rows.map { row in
            Entry(kind: try kind(row[0]), text: row[1], call: row.count > 2 ? row[2] : nil)
        }
    }

    private static func agent(_ name: String?) throws -> SessionTranscript.Agent {
        switch name {
        case "claudeCode": return .claudeCode
        case "codex": return .codex
        case "grok": return .grok
        case "antigravity": return .antigravity
        default: throw Unreadable(what: "an agent: \(name ?? "none")")
        }
    }

    /// Each run reads as its sample says, here, in the Rust core and on Android.
    func testSharedSummaries() throws {
        let samples = try XCTUnwrap(Self.cases()["summaries"] as? [[String: Any]])
        XCTAssertFalse(samples.isEmpty)
        for sample in samples {
            let name = sample["name"] as? String ?? "?"
            let run = try Self.entries(sample["entries"], name)
            let agent = try Self.agent(sample["agent"] as? String)
            let running = try XCTUnwrap(sample["running"] as? Bool, name)
            XCTAssertEqual(SessionTranscript.toolsSummary(run, agent: agent, running: running), sample["summary"] as? String, name)
        }
    }

    /// The run under way is the one each sample names, here, in the Rust core and on Android.
    func testSharedRunsUnderWay() throws {
        let samples = try XCTUnwrap(Self.cases()["underWay"] as? [[String: Any]])
        XCTAssertFalse(samples.isEmpty)
        for sample in samples {
            let name = sample["name"] as? String ?? "?"
            let entries = try Self.entries(sample["entries"], name)
            let openCalls = Set(try XCTUnwrap(sample["openCalls"] as? [String], name))
            let working = try XCTUnwrap(sample["working"] as? Bool, name)
            let start = sample["start"] as? Int
            XCTAssertEqual(SessionTranscript.toolsUnderWay(entries, openCalls: openCalls, working: working), start, name)
        }
    }

    /// The failures show beside the line, not in it.
    func testASummaryLeavesFailuresToTheCaller() {
        let run = [Entry(kind: .tool(name: "Bash"), text: "make"), Entry(kind: .toolResult(failed: true), text: "error")]
        XCTAssertEqual(SessionTranscript.toolsSummary(run, agent: .claudeCode, running: false), "Ran 1 shell command")
        XCTAssertEqual(SessionTranscript.failedCount(run), 1)
    }
}
