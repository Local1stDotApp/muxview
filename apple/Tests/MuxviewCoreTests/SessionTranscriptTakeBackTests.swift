import XCTest
@testable import MuxviewCore

/// Claude Code takes a message back when it is stopped before it answers
/// (the message goes back into its input box) and on a rewind; the log keeps
/// the old line, and the next message follows the same line it did. Shapes
/// from Claude Code 2.1.325 logs, 2026-11-14.
final class SessionTranscriptTakeBackTests: XCTestCase {
    private typealias Entry = SessionTranscript.Entry

    private static func user(_ uuid: String, parent: String?, _ text: String) -> String {
        let parentJSON = parent.map { "\"\($0)\"" } ?? "null"
        return #"{"parentUuid":\#(parentJSON),"isSidechain":false,"type":"user","message":{"role":"user","content":"\#(text)"},"uuid":"\#(uuid)"}"#
    }

    private static func assistant(_ uuid: String, parent: String, _ text: String) -> String {
        #"{"parentUuid":"\#(parent)","isSidechain":false,"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"\#(text)"}]},"uuid":"\#(uuid)"}"#
    }

    private static func parse(_ lines: [String]) throws -> [Entry] {
        let text = lines.joined(separator: "\n")
        let whole = try XCTUnwrap(SessionTranscript.parse(text)).entries
        // Read line by line, as a growing log is, the same.
        var scanner = SessionTranscriptScanner()
        for line in lines { scanner.feed(Data((line + "\n").utf8)) }
        XCTAssertEqual(scanner.finish()?.entries, whole)
        return whole
    }

    func testAMessageStoppedBeforeItsAnswerLeavesForTheOneSentAgain() throws {
        let entries = try Self.parse([
            Self.user("u1", parent: nil, "Ship it"),
            Self.assistant("a1", parent: "u1", "Shipped."),
            #"{"parentUuid":"a1","type":"system","subtype":"turn_duration","durationMs":4000,"uuid":"s1"}"#,
            Self.user("u2", parent: "s1", "Why is the input box so fragile"),
            #"{"type":"last-prompt","lastPrompt":"Why is the input box so fragile","sessionId":"s"}"#,
            Self.user("u3", parent: "s1", "Is the input box fixed? Why was it so fragile"),
            Self.assistant("a3", parent: "u3", "Fixed."),
        ])
        XCTAssertEqual(entries, [
            Entry(kind: .user, text: "Ship it"),
            Entry(kind: .assistant, text: "Shipped."),
            Entry(kind: .turn(at: nil), text: "Sautéed for 4s"),
            Entry(kind: .user, text: "Is the input box fixed? Why was it so fragile"),
            Entry(kind: .assistant, text: "Fixed."),
        ])
    }

    func testStoppedFirstMessagesAllFollowTheStart() throws {
        let entries = try Self.parse([
            Self.user("u1", parent: nil, "Write a story"),
            Self.user("u2", parent: nil, "Write a short story"),
            Self.user("u3", parent: nil, "Reply with OK"),
            Self.assistant("a3", parent: "u3", "OK"),
        ])
        XCTAssertEqual(entries, [Entry(kind: .user, text: "Reply with OK"), Entry(kind: .assistant, text: "OK")])
    }

    func testARewindDropsTheTurnsAfterThePointItWentBackTo() throws {
        let entries = try Self.parse([
            Self.user("u1", parent: nil, "Plan the release"),
            Self.assistant("a1", parent: "u1", "Here is a plan."),
            Self.user("u2", parent: "a1", "Do step one"),
            Self.assistant("a2", parent: "u2", "Done with step one."),
            Self.user("u3", parent: "a2", "Do step two"),
            Self.assistant("a3", parent: "u3", "Done with step two."),
            Self.user("u4", parent: "a1", "Do step three first"),
            Self.assistant("a4", parent: "u4", "Done with step three."),
        ])
        XCTAssertEqual(entries, [
            Entry(kind: .user, text: "Plan the release"),
            Entry(kind: .assistant, text: "Here is a plan."),
            Entry(kind: .user, text: "Do step three first"),
            Entry(kind: .assistant, text: "Done with step three."),
        ])
    }

    func testTheSameLineWrittenTwiceIsNotATakeBack() throws {
        let entries = try Self.parse([
            Self.user("u1", parent: nil, "Hello"),
            Self.assistant("a1", parent: "u1", "Hi."),
            Self.user("u1", parent: nil, "Hello"),
        ])
        XCTAssertEqual(entries.first, Entry(kind: .user, text: "Hello"))
        XCTAssertEqual(entries.count, 3)
    }

    func testToolResultsAndLogsWithoutParentsAreLeftAlone() throws {
        let entries = try Self.parse([
            #"{"type":"user","message":{"role":"user","content":"One"}}"#,
            #"{"type":"user","message":{"role":"user","content":"Two"}}"#,
            Self.user("u1", parent: nil, "Three"),
            #"{"parentUuid":"u1","type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]},"uuid":"a1"}"#,
            #"{"parentUuid":"a1","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a.txt"}]},"uuid":"r1"}"#,
            #"{"parentUuid":"a1","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","content":"b.txt"}]},"uuid":"r2"}"#,
        ])
        XCTAssertEqual(entries, [
            Entry(kind: .user, text: "One"),
            Entry(kind: .user, text: "Two"),
            Entry(kind: .user, text: "Three"),
            Entry(kind: .tool(name: "Bash"), text: "ls"),
            Entry(kind: .toolResult(failed: false), text: "a.txt"),
            Entry(kind: .toolResult(failed: false), text: "b.txt"),
        ])
    }

    func testACompactionBreakInFrontOfAStoppedMessageStays() throws {
        let entries = try Self.parse([
            Self.user("u1", parent: nil, "Ship it"),
            Self.assistant("a1", parent: "u1", "Shipped."),
            #"{"parentUuid":null,"logicalParentUuid":"a1","type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto"},"uuid":"b1"}"#,
            #"{"parentUuid":"b1","type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nShipped the release."},"uuid":"c1"}"#,
            Self.user("u2", parent: "c1", "Next thnig"),
            Self.user("u3", parent: "c1", "Next thing"),
            Self.assistant("a3", parent: "u3", "On it."),
        ])
        XCTAssertEqual(entries, [
            Entry(kind: .user, text: "Ship it"),
            Entry(kind: .assistant, text: "Shipped."),
            Entry(kind: .compacted(automatic: true), text: "Shipped the release."),
            Entry(kind: .user, text: "Next thing"),
            Entry(kind: .assistant, text: "On it."),
        ])
    }
}
