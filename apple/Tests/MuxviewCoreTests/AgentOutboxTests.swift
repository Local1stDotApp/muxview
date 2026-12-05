import XCTest
@testable import MuxviewCore

final class AgentOutboxTests: XCTestCase {
    private typealias Entry = SessionTranscript.Entry

    private func log(_ users: [String], queued: [String] = []) -> SessionTranscript {
        var entries: [Entry] = []
        for text in users {
            entries.append(Entry(kind: .user, text: text))
            entries.append(Entry(kind: .assistant, text: "Answer to " + text))
        }
        return SessionTranscript(agent: .claudeCode, title: nil, entries: entries, queued: queued)
    }

    func testSentMessageLeavesWhenTheLogHasIt() {
        var outbox = AgentOutbox()
        let before = log(["Hello"])
        let id = outbox.add("Run  the\ntests", state: .sending, after: before)
        // On its way: nothing in the log yet.
        outbox.reconcile(with: before, agentIdle: true)
        XCTAssertEqual(outbox.state(of: id), .sending)
        outbox.setState(.sent, of: id)
        outbox.reconcile(with: before, agentIdle: false)
        XCTAssertEqual(outbox.state(of: id), .sent)
        // The log keeps it with its own spacing.
        outbox.reconcile(with: log(["Hello", "Run the tests"]), agentIdle: false)
        XCTAssertTrue(outbox.isEmpty)
    }

    func testAnEarlierIdenticalMessageIsNotThisOne() {
        var outbox = AgentOutbox()
        let before = log(["yes"])
        let id = outbox.add("yes", state: .sent, after: before)
        outbox.reconcile(with: before, agentIdle: false)
        XCTAssertEqual(outbox.state(of: id), .sent)
        outbox.reconcile(with: log(["yes", "yes"]), agentIdle: false)
        XCTAssertTrue(outbox.isEmpty)
    }

    func testTwoIdenticalMessagesEachNeedTheirOwnLine() {
        var outbox = AgentOutbox()
        let before = log([])
        let first = outbox.add("go on", state: .sent, after: before)
        let second = outbox.add("go on", state: .sent, after: before)
        outbox.reconcile(with: log(["go on"]), agentIdle: false)
        XCTAssertNil(outbox.state(of: first))
        XCTAssertEqual(outbox.state(of: second), .sent)
    }

    func testBusyAgentQueuesItThenReadsIt() {
        var outbox = AgentOutbox()
        let before = log(["Fix the build"])
        let id = outbox.add("Also run the tests", state: .sent, after: before)
        outbox.reconcile(with: log(["Fix the build"], queued: ["Also run the tests"]), agentIdle: false)
        XCTAssertEqual(outbox.state(of: id), .queued)
        // Off the queue, its line not read yet.
        outbox.reconcile(with: log(["Fix the build"]), agentIdle: false)
        XCTAssertEqual(outbox.state(of: id), .sent)
        outbox.reconcile(with: log(["Fix the build", "Also run the tests"]), agentIdle: false)
        XCTAssertTrue(outbox.isEmpty)
    }

    func testMessageStillSendingIsNotMarkedQueued() {
        var outbox = AgentOutbox()
        let id = outbox.add("Later", state: .sending, after: nil)
        outbox.reconcile(with: log([], queued: ["Later"]), agentIdle: false)
        XCTAssertEqual(outbox.state(of: id), .sending)
    }

    func testIdleAgentWithoutTheMessageLetsItGo() {
        var outbox = AgentOutbox()
        let before = log(["Hello"])
        let id = outbox.add("/clear", state: .sent, after: before)
        for _ in 1..<AgentOutbox.missLimit {
            outbox.reconcile(with: before, agentIdle: true)
            XCTAssertEqual(outbox.state(of: id), .sent)
        }
        // A busy read in between starts the count again.
        outbox.reconcile(with: before, agentIdle: false)
        for _ in 1..<AgentOutbox.missLimit { outbox.reconcile(with: before, agentIdle: true) }
        XCTAssertEqual(outbox.state(of: id), .sent)
        outbox.reconcile(with: before, agentIdle: true)
        XCTAssertTrue(outbox.isEmpty)
    }

    func testWaitingMessageStaysUntilSent() {
        var outbox = AgentOutbox()
        let id = outbox.add("Start here", state: .waiting, after: nil)
        for _ in 0..<5 { outbox.reconcile(with: nil, agentIdle: true) }
        XCTAssertEqual(outbox.state(of: id), .waiting)
        outbox.setState(.sent, of: id)
        outbox.reconcile(with: log(["Start here"]), agentIdle: false)
        XCTAssertTrue(outbox.isEmpty)
    }

    /// Real Claude Code 2.1.325 logs what Herdr types in, and its queue entry,
    /// inside paste tags.
    func testPasteTagsAroundTheLoggedMessageStillMatch() {
        var outbox = AgentOutbox()
        let wrapped = "<pasted_content id=\"313e\">\nAlso run the tests\n</pasted_content id=\"313e\">"
        let queued = outbox.add("Also run the tests", state: .sent, after: nil)
        outbox.reconcile(with: log([], queued: [wrapped]), agentIdle: false)
        XCTAssertEqual(outbox.state(of: queued), .queued)
        outbox.reconcile(with: log([wrapped]), agentIdle: false)
        XCTAssertTrue(outbox.isEmpty)
    }

    func testClippedLongMessageStillMatches() {
        var outbox = AgentOutbox()
        let long = String(repeating: "word ", count: 5000)
        outbox.add(long, state: .sent, after: nil)
        let clipped = SessionTranscriptScanner.clipped(long.trimmingCharacters(in: .whitespaces), to: SessionTranscriptScanner.messageLimit)
        outbox.reconcile(with: log([clipped]), agentIdle: false)
        XCTAssertTrue(outbox.isEmpty)
    }

    /// Stopped before its answer, Claude Code takes a message back; the one
    /// sent after it follows the same line and takes its place in the log,
    /// so the log has no more of the person's messages than before.
    func testAMessageSentAfterStopTakesTheStoppedOnesPlace() throws {
        func lines(_ more: [String]) -> String {
            ([
                #"{"parentUuid":null,"type":"user","message":{"role":"user","content":"Ship it"},"uuid":"u1"}"#,
                #"{"parentUuid":"u1","type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Shipped."}]},"uuid":"a1"}"#,
                #"{"parentUuid":"a1","type":"user","message":{"role":"user","content":"Fix the typo in teh title"},"uuid":"u2"}"#,
            ] + more).joined(separator: "\n")
        }
        let stopped = try XCTUnwrap(SessionTranscript.parse(lines([])))
        var outbox = AgentOutbox()
        let id = outbox.add("Fix the typo in the title", state: .sent, after: stopped)
        outbox.reconcile(with: stopped, agentIdle: false)
        XCTAssertEqual(outbox.state(of: id), .sent)
        let resent = try XCTUnwrap(SessionTranscript.parse(lines([
            #"{"parentUuid":"a1","type":"user","message":{"role":"user","content":"Fix the typo in the title"},"uuid":"u3"}"#,
        ])))
        XCTAssertEqual(resent.takenBackMessages, 1)
        XCTAssertEqual(resent.entries.filter { $0.kind == .user }.count, 2)
        outbox.reconcile(with: resent, agentIdle: false)
        XCTAssertTrue(outbox.isEmpty)
    }

    func testTheStoppedLineIsNotTheMessageSentAgainUnchanged() throws {
        let line1 = #"{"parentUuid":null,"type":"user","message":{"role":"user","content":"Go on"},"uuid":"u1"}"#
        let stopped = try XCTUnwrap(SessionTranscript.parse(line1))
        var outbox = AgentOutbox()
        let id = outbox.add("Go on", state: .sent, after: stopped)
        // The stopped line still in the log reads the same, but came first.
        outbox.reconcile(with: stopped, agentIdle: false)
        XCTAssertEqual(outbox.state(of: id), .sent)
        let resent = try XCTUnwrap(SessionTranscript.parse(line1 + "\n" + #"{"parentUuid":null,"type":"user","message":{"role":"user","content":"Go on"},"uuid":"u2"}"#))
        outbox.reconcile(with: resent, agentIdle: false)
        XCTAssertTrue(outbox.isEmpty)
    }
}
