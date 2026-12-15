import XCTest
@testable import MuxviewCore

/// What Claude Code had fixed, checked on Codex CLI 0.169: its input box
/// before a message, its pickers Herdr reads as idle, its background
/// terminals, `/new`, idle tabs, and compactions and plans in the log.
/// Screens as `herdr agent read` printed them on 2026-11-15 (a lab session,
/// not anyone's own).
final class CodexParityTests: XCTestCase {
    // MARK: - The log

    func testCompactionsInTheLog() throws {
        let log = [
            #"{"timestamp":"2026-11-15T02:59:52.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t1"}}"#,
            #"{"timestamp":"2026-11-15T02:59:52.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Start sleep 150"}]}}"#,
            #"{"timestamp":"2026-11-15T02:59:55.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"started"}]}}"#,
            // /compact: a turn with no message of the person's.
            #"{"timestamp":"2026-11-15T03:00:48.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t2"}}"#,
            #"{"timestamp":"2026-11-15T03:00:54.000Z","type":"compacted","payload":{"message":"","replacement_history":[{"type":"message","role":"user","content":[{"type":"input_text","text":"Start sleep 150"}]},{"type":"compaction"}]}}"#,
            #"{"timestamp":"2026-11-15T03:01:00.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t3"}}"#,
            #"{"timestamp":"2026-11-15T03:01:00.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Go on"}]}}"#,
            // Codex's own, inside a turn; an older Codex wrote the summary out.
            #"{"timestamp":"2026-11-15T03:05:00.000Z","type":"compacted","payload":{"message":"Summary of the work so far."}}"#,
            #"{"timestamp":"2026-11-15T03:05:09.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"<proposed_plan>\n# Tiny Bash Hello World Script\n\n## Summary\nCreate `hello.sh`.\n</proposed_plan>"}]}}"#,
        ].joined(separator: "\n")
        XCTAssertEqual(try XCTUnwrap(SessionTranscript.parse(log)).entries, [
            .init(kind: .user, text: "Start sleep 150"),
            .init(kind: .assistant, text: "started"),
            .init(kind: .compacted(automatic: false), text: ""),
            .init(kind: .user, text: "Go on"),
            .init(kind: .compacted(automatic: true), text: "Summary of the work so far."),
            .init(kind: .assistant, text: "# Tiny Bash Hello World Script\n\n## Summary\nCreate `hello.sh`."),
        ])
    }

    func testACompactionAtTheEndShows() throws {
        let log = [
            #"{"timestamp":"2026-11-15T02:59:52.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}}"#,
            #"{"timestamp":"2026-11-15T03:00:48.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t2"}}"#,
            #"{"timestamp":"2026-11-15T03:00:54.000Z","type":"compacted","payload":{"message":""}}"#,
        ].joined(separator: "\n")
        XCTAssertEqual(try XCTUnwrap(SessionTranscript.parse(log)).entries.last, .init(kind: .compacted(automatic: false), text: ""))
    }
}
