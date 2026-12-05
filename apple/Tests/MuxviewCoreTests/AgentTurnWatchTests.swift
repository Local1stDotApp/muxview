import XCTest
@testable import MuxviewCore

/// Which agent turns sent from the phone count towards the rating prompt:
/// the ones that ended with the agent's answer, and nothing else.
final class AgentTurnWatchTests: XCTestCase {
    private typealias Entry = SessionTranscript.Entry

    private func log(_ entries: [Entry]) -> SessionTranscript {
        SessionTranscript(agent: .claudeCode, title: nil, entries: entries)
    }

    private let earlier: [Entry] = [Entry(kind: .user, text: "Hello"), Entry(kind: .assistant, text: "Hi.")]

    func testATurnThatEndsWithItsAnswerCountsOnce() {
        var watch = AgentTurnWatch()
        watch.sent("Run  the\ntests", outboxId: 1)
        XCTAssertFalse(watch.look(status: .working, transcript: log(earlier)))
        let answered = log(earlier + [
            Entry(kind: .user, text: "Run the tests"),
            Entry(kind: .thinking, text: "Which runner?"),
            Entry(kind: .tool(name: "Bash"), text: "make test"),
            Entry(kind: .toolResult(failed: false), text: "ok"),
            Entry(kind: .assistant, text: "All 42 pass."),
            Entry(kind: .turn(at: nil), text: "Cooked for 9s"),
        ])
        XCTAssertTrue(watch.look(status: .idle, transcript: answered))
        XCTAssertEqual(watch.finished, 1)
        XCTAssertNil(watch.awaiting)
        // Later looks at the same answer add nothing.
        XCTAssertFalse(watch.look(status: .idle, transcript: answered))
        XCTAssertEqual(watch.finished, 1)
    }

    func testATurnFasterThanALookCountsOnceTheLogHasTheMessage() {
        var watch = AgentTurnWatch()
        watch.sent("Say hi", outboxId: 7)
        let answered = log(earlier + [Entry(kind: .user, text: "Say hi"), Entry(kind: .assistant, text: "Hi!")])
        // Never seen at work, but the outbox found the message in the log.
        XCTAssertTrue(watch.look(status: .idle, transcript: answered, landed: [7]))
        XCTAssertEqual(watch.finished, 1)
    }

    func testAMessageAlreadyInTheLogWhenTheSendReturnedHasBegun() {
        var watch = AgentTurnWatch()
        watch.sent("Say hi", outboxId: 7, inLog: true)
        let answered = log(earlier + [Entry(kind: .user, text: "Say hi"), Entry(kind: .assistant, text: "Hi!")])
        XCTAssertTrue(watch.look(status: .done, transcript: answered))
    }

    /// "go on" after "go on": the answer to the first is not the second's.
    func testTheSameWordsAsTheTurnBeforeWaitForTheNewTurn() {
        let before = [Entry(kind: .user, text: "go on"), Entry(kind: .assistant, text: "Step one done.")]
        var watch = AgentTurnWatch()
        watch.sent("go on", outboxId: 2)
        XCTAssertFalse(watch.look(status: .idle, transcript: log(before)))
        XCTAssertFalse(watch.look(status: .idle, transcript: log(before)))
        XCTAssertEqual(watch.finished, 0)
        let after = log(before + [Entry(kind: .user, text: "go on"), Entry(kind: .assistant, text: "Step two done.")])
        XCTAssertTrue(watch.look(status: .idle, transcript: after, landed: [2]))
    }

    func testStopFromTheAppDoesNotCount() {
        var watch = AgentTurnWatch()
        watch.sent("Refactor the cache", outboxId: 3)
        XCTAssertFalse(watch.look(status: .working, transcript: log(earlier)))
        watch.cancel()
        let answered = log(earlier + [Entry(kind: .user, text: "Refactor the cache"), Entry(kind: .assistant, text: "Partly done.")])
        XCTAssertFalse(watch.look(status: .idle, transcript: answered))
        XCTAssertEqual(watch.finished, 0)
    }

    func testAQuestionKeepsTheTurnGoing() {
        var watch = AgentTurnWatch()
        watch.sent("Create hello.txt", outboxId: 4)
        for _ in 0..<(AgentTurnWatch.restingLimit + 2) {
            XCTAssertFalse(watch.look(status: .blocked, transcript: log(earlier + [Entry(kind: .user, text: "Create hello.txt")])))
        }
        let answered = log(earlier + [
            Entry(kind: .user, text: "Create hello.txt"),
            Entry(kind: .tool(name: "Write"), text: "hello.txt"),
            Entry(kind: .toolResult(failed: false), text: "1 line"),
            Entry(kind: .assistant, text: "Created hello.txt."),
        ])
        XCTAssertTrue(watch.look(status: .idle, transcript: answered))
    }

    /// Esc at the desk, or "No" to a permission prompt: Claude Code writes
    /// "[Request interrupted by user for tool use]" under the refused call.
    func testATurnStoppedAtTheDeskDoesNotCount() throws {
        let lines = [
            #"{"type":"user","message":{"role":"user","content":"Fix the crash"},"uuid":"u1"}"#,
            #"{"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"Looking at the log."}]},"uuid":"a1"}"#,
            #"{"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"rm -rf build"}}]},"uuid":"a2"}"#,
            #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"The user doesn't want to proceed with this tool use."}]},"uuid":"u2"}"#,
            #"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]},"uuid":"u3"}"#,
        ]
        let stopped = try XCTUnwrap(SessionTranscript.parse(lines.joined(separator: "\n")))
        XCTAssertEqual(AgentTurnWatch.ending(of: stopped, sent: "Fix the crash"), .stopped)
        var watch = AgentTurnWatch()
        watch.sent("Fix the crash", outboxId: 5, inLog: true)
        XCTAssertFalse(watch.look(status: .idle, transcript: stopped))
        XCTAssertNil(watch.awaiting)
        XCTAssertEqual(watch.finished, 0)
    }

    /// Claude Code writes an API error as an answer of its own.
    func testATurnThatEndsInAnErrorDoesNotCount() throws {
        let lines = [
            #"{"type":"user","message":{"role":"user","content":"Fix it"},"uuid":"u1"}"#,
            #"{"type":"assistant","isApiErrorMessage":true,"message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"API Error: 529 Overloaded"}]},"uuid":"a1"}"#,
        ]
        let failed = try XCTUnwrap(SessionTranscript.parse(lines.joined(separator: "\n")))
        XCTAssertEqual(AgentTurnWatch.ending(of: failed, sent: "Fix it"), .stopped)
        XCTAssertEqual(
            AgentTurnWatch.ending(of: log([Entry(kind: .user, text: "Fix it"), Entry(kind: .assistant, text: "API Error: Request timed out")]), sent: "Fix it"),
            .stopped
        )
    }

    func testCodexInterruptedOrFailedTurnsDoNotCount() throws {
        let lines = [
            #"{"timestamp":"2026-11-15T02:43:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Run the build"}]}}"#,
            #"{"timestamp":"2026-11-15T02:43:01.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Starting the build."}]}}"#,
            #"{"timestamp":"2026-11-15T02:43:10.000Z","type":"event_msg","payload":{"type":"turn_aborted","turn_id":"t1","reason":"interrupted"}}"#,
        ]
        let aborted = try XCTUnwrap(SessionTranscript.parse(lines.joined(separator: "\n")))
        XCTAssertEqual(AgentTurnWatch.ending(of: aborted, sent: "Run the build"), .stopped)
        let limit = SessionTranscript(agent: .codex, title: nil, entries: [
            Entry(kind: .user, text: "Run the build"),
            Entry(kind: .note, text: "You've hit your usage limit.", mark: "■"),
        ])
        XCTAssertEqual(AgentTurnWatch.ending(of: limit, sent: "Run the build"), .stopped)
        let answered = SessionTranscript(agent: .codex, title: nil, entries: [
            Entry(kind: .user, text: "Run the build"),
            Entry(kind: .assistant, text: "The build passes."),
            Entry(kind: .turn(at: nil), text: "Worked for 1m 50s"),
        ])
        XCTAssertEqual(AgentTurnWatch.ending(of: answered, sent: "Run the build"), .answered)
    }

    func testATurnEndingInACallOrWithoutAnAnswerIsStillOpen() {
        XCTAssertEqual(AgentTurnWatch.ending(of: log([Entry(kind: .user, text: "Go")]), sent: "Go"), .open)
        XCTAssertEqual(
            AgentTurnWatch.ending(of: log([Entry(kind: .user, text: "Go"), Entry(kind: .tool(name: "Bash"), text: "ls")]), sent: "Go"),
            .open
        )
        // Another message is the log's latest: not this turn's answer.
        XCTAssertEqual(
            AgentTurnWatch.ending(of: log([Entry(kind: .user, text: "Go"), Entry(kind: .assistant, text: "Gone.")]), sent: "Stop"),
            .open
        )
        XCTAssertEqual(AgentTurnWatch.ending(of: nil, sent: "Go"), .open)
        // The log keeps the start of a long message, cut with an ellipsis.
        XCTAssertEqual(
            AgentTurnWatch.ending(of: log([Entry(kind: .user, text: "Explain the cache…"), Entry(kind: .assistant, text: "Sure.")]),
                                  sent: "Explain the cache eviction order in detail"),
            .answered
        )
    }

    /// A command the log never shows (`/model`), or a message that went
    /// nowhere: after a few resting looks the watch lets it go.
    func testAMessageTheLogNeverShowsIsLetGo() {
        var watch = AgentTurnWatch()
        watch.sent("/model", outboxId: 6)
        for _ in 0..<(AgentTurnWatch.restingLimit - 1) {
            XCTAssertFalse(watch.look(status: .idle, transcript: log(earlier)))
            XCTAssertNotNil(watch.awaiting)
        }
        XCTAssertFalse(watch.look(status: .idle, transcript: log(earlier)))
        XCTAssertNil(watch.awaiting)
    }

    func testTheAgentGoingAwayEndsTheTurnUncounted() {
        var watch = AgentTurnWatch()
        watch.sent("Run it", outboxId: 8)
        XCTAssertFalse(watch.look(status: .working, transcript: log(earlier)))
        XCTAssertFalse(watch.look(status: nil, transcript: log(earlier)))
        XCTAssertNil(watch.awaiting)
        // An unknown state waits.
        watch.sent("Run it", outboxId: 9)
        XCTAssertFalse(watch.look(status: .unknown, transcript: log(earlier)))
        XCTAssertNotNil(watch.awaiting)
    }

    func testOutboxReportsTheMessagesItFoundInTheLog() {
        var outbox = AgentOutbox()
        let before = log(earlier)
        let id = outbox.add("Say hi", state: .sent, after: before)
        XCTAssertEqual(outbox.reconcile(with: before, agentIdle: false), [])
        let after = log(earlier + [Entry(kind: .user, text: "Say hi")])
        XCTAssertEqual(outbox.reconcile(with: after, agentIdle: false), [id])
        XCTAssertTrue(outbox.isEmpty)
    }
}
