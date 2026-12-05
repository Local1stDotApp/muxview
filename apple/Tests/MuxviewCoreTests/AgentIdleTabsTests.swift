import XCTest
@testable import MuxviewCore

/// Closing the Herdr tabs XFiles opened once their agents sit idle past the
/// prompt cache, and following Claude Code's own `/new` in the same tab.
final class AgentIdleTabsTests: XCTestCase {
    private static let esc = "\u{1B}"
    private static let rule = "\(esc)[0m\(esc)[38;2;136;136;136m" + String(repeating: "─", count: 80) + "\(esc)[0m\r"
    private static let footer = "  \(esc)[0m\(esc)[38;2;255;193;7m⏵⏵ auto mode on\(esc)[0m\(esc)[38;2;153;153;153m (shift+tab to cycle)\(esc)[0m"

    /// A Claude Code screen as `agent read --format ansi` prints it.
    private static func screen(box: String = "❯\u{00A0}\r", footer: [String] = [footer]) -> String {
        (["⏺ Done.\r", "\r", rule, box, rule] + footer).joined(separator: "\n")
    }

    private static let home = AgentHome(kind: .claude, path: "/home/me/.claude", binaryInstalled: true)
    private static let now = Date(timeIntervalSince1970: 1_800_000_000)

    private static func agent(
        _ pane: String,
        name: String? = nil,
        kind: String = "claude",
        status: HerdrAgentStatus = .idle,
        session: String? = nil,
        focused: Bool = false
    ) -> HerdrAgent {
        HerdrAgent(
            paneId: pane, name: name ?? "xf-" + pane.filter(\.isNumber), agent: kind, status: status,
            sessionId: session ?? "aaaaaaaa-0000-0000-0000-00000000000" + pane.filter(\.isNumber).suffix(1),
            session: "default", tabId: "w1:t" + pane.filter(\.isNumber), focused: focused
        )
    }

    // MARK: - Candidates

    func testOnlyXFilesOwnResting_claudeAgentsAreLookedAt() {
        let mine = Self.agent("w1:p1")
        let done = Self.agent("w1:p2", status: .done)
        let agents = [
            mine, done,
            Self.agent("w1:p3", name: "desk"), // started at the desk
            HerdrAgent(paneId: "w1:p4", agent: "claude", status: .idle, sessionId: "x", session: "default"), // no name
            Self.agent("w1:p5", kind: "codex"),
            Self.agent("w1:p6", status: .working),
            Self.agent("w1:p7", status: .blocked),
            Self.agent("w1:p8", focused: true), // the pane in front
            HerdrAgent(paneId: "w1:p9", name: "xf-9", agent: "claude", status: .idle, session: "default"), // no session
        ]
        XCTAssertEqual(AgentIdleTabs.candidates(agents), [mine, done])
        XCTAssertEqual(AgentIdleTabs.candidates(agents, keep: [mine.id]), [done])
        XCTAssertEqual(AgentIdleTabs.candidates(agents, keep: [done.sessionId!]), [mine])
    }

    // MARK: - Logs

    func testLogsReadTheLastAnswersContext() throws {
        let output = """
        banner
        xf-log 11111111-2222-3333-4444-555555555555 1799990000 1799996000
        "input_tokens":2
        "cache_creation_input_tokens":361
        "cache_read_input_tokens":219483
        "input_tokens":2
        xf-sib 22222222-2222-3333-4444-555555555555 1799996001 1799999000
        "input_tokens":5
        xf-log 66666666-7777-8888-9999-000000000000 0 1799990000
        xf-done
        """
        let logs = try XCTUnwrap(AgentIdleTabs.parseLogs(output))
        let big = try XCTUnwrap(logs["11111111-2222-3333-4444-555555555555"])
        XCTAssertEqual(big.file.modified, Date(timeIntervalSince1970: 1_799_996_000))
        XCTAssertEqual(big.file.born, Date(timeIntervalSince1970: 1_799_990_000))
        XCTAssertEqual(big.file.contextTokens, 219_846)
        XCTAssertEqual(big.cleared.map(\.id), ["22222222-2222-3333-4444-555555555555"])
        XCTAssertEqual(big.cleared.first?.contextTokens, 5)
        let fresh = try XCTUnwrap(logs["66666666-7777-8888-9999-000000000000"])
        XCTAssertNil(fresh.file.contextTokens, "no answer yet")
        XCTAssertNil(fresh.file.born, "the file system keeps no birth time")
        XCTAssertNil(AgentIdleTabs.parseLogs("xf-log 1111 0 1799996000\n"), "cut off")
    }

    /// `/clear` without Herdr's hook left Herdr naming 5a1b2c3d, whose log
    /// stopped when 7e5f6071 began; the conversation went on in 7e5f6071.
    func testAClearHerdrWasNotToldAboutIsFollowed() {
        let stopped = Self.now.addingTimeInterval(-2 * 3_600)
        let old = AgentIdleTabs.LogFile(id: "5a1b2c3d", born: stopped.addingTimeInterval(-9_000), modified: stopped, contextTokens: 50_000)
        let next = AgentIdleTabs.LogFile(id: "7e5f6071", born: stopped, modified: Self.now.addingTimeInterval(-120), contextTokens: 60_000)
        let elsewhere = AgentIdleTabs.LogFile(id: "c0ffee01", born: stopped.addingTimeInterval(1), modified: Self.now, contextTokens: 10)
        let log = AgentIdleTabs.Log(file: old, cleared: [elsewhere, next])
        XCTAssertEqual(AgentIdleTabs.current(log, claimed: ["c0ffee01"]).id, "7e5f6071")
        XCTAssertFalse(AgentIdleTabs.isIdle(log, claimed: ["c0ffee01"], now: Self.now), "the new conversation is two minutes old")
        XCTAssertTrue(
            AgentIdleTabs.isIdle(AgentIdleTabs.Log(file: old), claimed: [], now: Self.now),
            "without the chain the tab would have closed under the person"
        )
        // A cleared log begun long after the old one stopped is another pane's.
        let unrelated = AgentIdleTabs.LogFile(id: "9", born: stopped.addingTimeInterval(600), modified: Self.now, contextTokens: 1)
        XCTAssertEqual(AgentIdleTabs.current(AgentIdleTabs.Log(file: old, cleared: [unrelated]), claimed: []).id, "5a1b2c3d")
        // Two /new in a row.
        let third = AgentIdleTabs.LogFile(id: "third", born: next.modified, modified: Self.now, contextTokens: 1)
        XCTAssertEqual(AgentIdleTabs.current(AgentIdleTabs.Log(file: old, cleared: [third, next]), claimed: []).id, "third")
        // No birth time: followed when it changed later, which only keeps tabs.
        let unknown = AgentIdleTabs.LogFile(id: "u", born: nil, modified: Self.now, contextTokens: 1)
        XCTAssertEqual(AgentIdleTabs.current(AgentIdleTabs.Log(file: old, cleared: [unknown]), claimed: []).id, "u")
    }

    func testLogCommandReadsOnlyTheTailOfEachLog() {
        let command = AgentIdleTabs.logCommand(home: Self.home, sessionIds: ["ABCDEF12-3456-7890-abcd-ef1234567890", "../../etc"])
        XCTAssertTrue(command.contains("projects/*/abcdef12-3456-7890-abcd-ef1234567890.jsonl"))
        XCTAssertTrue(command.contains("tail -c 1000000"))
        XCTAssertFalse(command.contains("etc"), "only hex digits and dashes reach the shell")
    }

    func testABigConversationWaitsLonger() {
        func file(_ tokens: Int?) -> AgentIdleTabs.LogFile { .init(id: "a", modified: Self.now, contextTokens: tokens) }
        XCTAssertEqual(AgentIdleTabs.idleLimit(file(40_000)), AgentIdleTabs.idleAfter)
        XCTAssertEqual(AgentIdleTabs.idleLimit(file(nil)), AgentIdleTabs.idleAfter)
        XCTAssertEqual(AgentIdleTabs.idleLimit(file(120_000)), AgentIdleTabs.bigIdleAfter)
    }

    func testAPaneThatMovedOnIsReported() {
        let stale = Self.agent("w1:p3", session: "5a1b2c3d", focused: true)
        let stopped = Self.now.addingTimeInterval(-600)
        let logs: [String: AgentIdleTabs.Log] = [
            "5a1b2c3d": .init(
                file: .init(id: "5a1b2c3d", modified: stopped, contextTokens: 1),
                cleared: [.init(id: "7e5f6071", born: stopped, modified: Self.now, contextTokens: 1)]
            ),
        ]
        let moved = AgentIdleTabs.moved([stale], logs: logs, claimed: ["5a1b2c3d"])
        XCTAssertEqual(moved.map(\.sessionId), ["7e5f6071"])
        XCTAssertEqual(moved.map(\.agent), [stale], "a pane in front is put right too")
        XCTAssertTrue(AgentIdleTabs.moved([stale], logs: logs, claimed: ["5a1b2c3d", "7e5f6071"]).isEmpty, "another agent runs it")
    }

    /// A tab started at the desk: two `/clear`s typed there
    /// without Herdr's hook left Herdr naming the session before both, and
    /// the one the tab ran looked as if nothing ran it (2026-12-05).
    func testADeskPaneThatMovedOnIsReportedToo() {
        let desk = HerdrAgent(paneId: "w6:pM", agent: "claude", status: .idle, sessionId: "3abc0001", session: "default")
        let codex = HerdrAgent(paneId: "w6:pX", agent: "codex", status: .idle, sessionId: "019a0000", session: "default")
        let bare = HerdrAgent(paneId: "w6:pY", agent: "claude", status: .idle, session: "default")
        XCTAssertEqual(AgentIdleTabs.followed([desk, codex, bare]), [desk], "every Claude Code pane with a session, not only XFiles' own")
        XCTAssertTrue(AgentIdleTabs.candidates([desk]).isEmpty, "still never closed: not XFiles' tab")

        let first = Self.now.addingTimeInterval(-15_000)
        let second = Self.now.addingTimeInterval(-1_600)
        let logs: [String: AgentIdleTabs.Log] = [
            "3abc0001": .init(
                file: .init(id: "3abc0001", born: first.addingTimeInterval(-3_600), modified: first, contextTokens: 1),
                cleared: [
                    .init(id: "2abc0003", born: second, modified: Self.now, contextTokens: nil, parent: "cabc0002"),
                    .init(id: "cabc0002", born: first, modified: second, contextTokens: nil, parent: "3abc0001"),
                ]
            ),
        ]
        let moved = AgentIdleTabs.moved([desk], logs: logs, claimed: ["3abc0001"])
        XCTAssertEqual(moved.map(\.agent), [desk])
        XCTAssertEqual(moved.map(\.sessionId), ["2abc0003"], "both steps are followed")
    }

    func testALogThatNamesWhereItWasClearedFromFollowsOnlyThatOne() {
        let old = AgentIdleTabs.LogFile(id: "old", born: nil, modified: Self.now.addingTimeInterval(-600), contextTokens: 1)
        // Another pane's /clear landed the same second: its log says where it came from.
        let other = AgentIdleTabs.LogFile(id: "other", born: old.modified, modified: Self.now, contextTokens: 1, parent: "elsewhere")
        let mine = AgentIdleTabs.LogFile(id: "mine", born: old.modified.addingTimeInterval(1), modified: Self.now, contextTokens: 1, parent: "old")
        XCTAssertEqual(AgentIdleTabs.current(.init(file: old, cleared: [other, mine]), claimed: [], sure: true).id, "mine")
        XCTAssertEqual(AgentIdleTabs.current(.init(file: old, cleared: [other]), claimed: [], sure: true).id, "old")
        // Named, it is followed even where the clocks disagree.
        let late = AgentIdleTabs.LogFile(id: "late", born: old.modified.addingTimeInterval(90), modified: Self.now, contextTokens: 1, parent: "old")
        XCTAssertEqual(AgentIdleTabs.current(.init(file: old, cleared: [late]), claimed: [], sure: true).id, "late")
    }

    func testASureFollowTakesNoGuessFromTheChangeTime() {
        let old = AgentIdleTabs.LogFile(id: "old", born: nil, modified: Self.now.addingTimeInterval(-600), contextTokens: 1)
        let unknown = AgentIdleTabs.LogFile(id: "u", born: nil, modified: Self.now, contextTokens: 1)
        let log = AgentIdleTabs.Log(file: old, cleared: [unknown])
        XCTAssertEqual(AgentIdleTabs.current(log, claimed: []).id, "u", "it only keeps a tab open")
        XCTAssertEqual(AgentIdleTabs.current(log, claimed: [], sure: true).id, "old", "Herdr is not told a guess")
        let pane = Self.agent("w1:p1", session: "old")
        XCTAssertTrue(AgentIdleTabs.moved([pane], logs: ["old": log], claimed: ["old"]).isEmpty)
    }

    func testTheLogCommandSaysWhereEachClearedLogCameFrom() throws {
        let command = AgentIdleTabs.logCommand(home: Self.home, sessionIds: ["3abc0001-ab12-4cde-8f01-23456789abcd"], tokens: false)
        XCTAssertFalse(command.contains("tail -c"), "following reads no token counts")
        XCTAssertTrue(command.contains(#""type":"derived-from""#))
        XCTAssertTrue(AgentIdleTabs.logCommand(home: Self.home, sessionIds: ["a"]).contains("tail -c 1000000"))

        let output = """
        xf-log 3abc0001-ab12-4cde-8f01-23456789abcd 1799990000 1799996000
        xf-sib cabc0002-cd34-4ef0-9a12-3456789abcde 1799996000 1799999000 3ABC0001-AB12-4CDE-8F01-23456789ABCD
        xf-sib 7a7a7a7a-0000-0000-0000-000000000000 1799996000 1799999500
        xf-done
        """
        let log = try XCTUnwrap(AgentIdleTabs.parseLogs(output)?["3abc0001-ab12-4cde-8f01-23456789abcd"])
        XCTAssertEqual(log.cleared.map(\.parent), ["3abc0001-ab12-4cde-8f01-23456789abcd", nil])
        XCTAssertEqual(log.cleared.map(\.id), ["cabc0002-cd34-4ef0-9a12-3456789abcde", "7a7a7a7a-0000-0000-0000-000000000000"])
    }

    // MARK: - Closable

    func testAnIdleTabWithAnEmptyBoxCloses() {
        let agent = Self.agent("w1:p1")
        let id = agent.sessionId!
        func closes(log: AgentIdleTabs.Log?, screen: String?) -> Bool {
            !AgentIdleTabs.closable(
                [agent],
                logs: log.map { [id: $0] } ?? [:],
                screens: screen.map { [agent.id: $0] } ?? [:],
                now: Self.now
            ).isEmpty
        }
        func log(_ ago: TimeInterval, _ tokens: Int) -> AgentIdleTabs.Log {
            .init(file: .init(id: id, modified: Self.now.addingTimeInterval(-ago), contextTokens: tokens))
        }
        let hourAgo = log(3_700, 30_000)
        XCTAssertTrue(closes(log: hourAgo, screen: Self.screen()))
        XCTAssertTrue(
            closes(log: hourAgo, screen: Self.screen(box: "❯\u{00A0}\(Self.esc)[0m\(Self.esc)[2mTry \"fix lint errors\"\(Self.esc)[0m\r")),
            "a dim suggestion is no draft"
        )
        XCTAssertFalse(closes(log: hourAgo, screen: Self.screen(box: "❯\u{00A0}half a message\r")), "a draft keeps it")
        XCTAssertFalse(
            closes(log: hourAgo, screen: Self.screen(footer: [Self.footer + " · 2 shells"])),
            "background shells keep it"
        )
        XCTAssertFalse(closes(log: hourAgo, screen: "Select model\n❯ 1. Opus 5.5 ✔"), "a menu keeps it")
        XCTAssertFalse(closes(log: hourAgo, screen: nil), "an unread screen keeps it")
        XCTAssertFalse(closes(log: nil, screen: Self.screen()), "an unread log keeps it")
        XCTAssertFalse(
            closes(log: log(1_800, 30_000), screen: Self.screen()),
            "written half an hour ago"
        )
        XCTAssertFalse(
            closes(log: log(3_700, 150_000), screen: Self.screen()),
            "may hold an idle-compaction summary"
        )
        XCTAssertTrue(
            closes(log: log(7 * 3_600, 150_000), screen: Self.screen())
        )
    }

    /// Herdr 0.9.5 ends an ANSI read without a line break, which glued the
    /// end marker to the footer: no screen was read and no tab ever closed.
    func testAnAnsiReadEndsOnItsOwnLine() {
        let agent = Self.agent("w1:p1")
        XCTAssertTrue(HerdrCLI.screenBottoms(of: [agent], ansi: true).contains("2>&1; echo; echo"))
        XCTAssertFalse(HerdrCLI.screenBottoms(of: [agent]).contains("2>&1; echo; echo"), "a plain read ends on a line break already")
        let output = "xf-screen \(agent.id)\n" + Self.screen() + "\n" + "xf-done\n"
        XCTAssertNotNil(HerdrReply.screenBottoms(output)[agent.id])
    }

    func testClosingIsOneCommandAcrossSessions() {
        let other = HerdrAgent(paneId: "w2:p1", name: "xf-b", agent: "claude", status: .idle, sessionId: "b", session: "work")
        let command = HerdrCLI.closePanes(of: [Self.agent("w1:p1"), other])
        XCTAssertTrue(command.contains("herdr pane close w1:p1") || command.contains(#"'\''herdr'\'' '\''pane'\'' '\''close'\'' '\''w1:p1'\''"#))
        XCTAssertTrue(command.contains("work"))
        XCTAssertTrue(command.contains("xf-closed"))
    }

    func testHerdrReportsTabAndFocus() throws {
        let output = #"{"id":"cli:agent:list","result":{"agents":[{"agent":"claude","agent_status":"idle","focused":true,"name":"xf-1","pane_id":"w6:p2","tab_id":"w6:t2","workspace_id":"w6"}]}}"#
        let agent = try XCTUnwrap(HerdrReply.agents(output).first)
        XCTAssertEqual(agent.tabId, "w6:t2")
        XCTAssertTrue(agent.focused)
        XCTAssertEqual(agent.inSession("default").tabId, "w6:t2")
        XCTAssertEqual(agent.running(sessionId: "new").sessionId, "new")
        XCTAssertEqual(agent.running(sessionId: "new").paneId, "w6:p2")
    }

    // MARK: - /new

    func testNewClearAndResetStartANewConversation() {
        for text in ["/new", "/clear", "/reset", "  /new  ", "/new refactor auth", "/clear\n"] {
            XCTAssertTrue(ClaudeNewSession.starts(text), text)
        }
        for text in ["/newer", "new", "please /new", "/compact", "/New", ""] {
            XCTAssertFalse(ClaudeNewSession.starts(text), text)
        }
    }

    func testTheNewLogIsTheOneBegunAfterTheCommand() {
        let old = "7f836650-9909-4dee-a65b-1b774343e714"
        let fresh = "897a2c32-779b-4327-988a-72353b198ac6"
        let earlier = "11111111-2222-3333-4444-555555555555"
        let output = """
        xf-now 1800000100
        xf-new 1800000098 1800000099 \(fresh).jsonl
        xf-new 1799999000 1800000050 \(earlier).jsonl
        xf-new 1799990000 1800000090 \(old).jsonl
        xf-done
        """
        XCTAssertEqual(ClaudeNewSession.parse(output, excluding: [old], sentSecondsAgo: 3), fresh)
        XCTAssertNil(
            ClaudeNewSession.parse(output, excluding: [old, fresh], sentSecondsAgo: 3),
            "a /clear log from before the command is someone else's"
        )
        // The phone's clock need not match the server's: only the time since sending counts.
        XCTAssertEqual(ClaudeNewSession.parse(output, excluding: [old], sentSecondsAgo: 1), fresh)
        XCTAssertNil(ClaudeNewSession.parse("xf-now 1800000100\nxf-new 1800000098 1800000099 \(fresh).jsonl\n", excluding: [], sentSecondsAgo: 3))
    }

    func testWithoutBirthTimesTheChangeTimeStandsIn() {
        let fresh = "897a2c32-779b-4327-988a-72353b198ac6"
        let output = "xf-now 1800000100\nxf-new 0 1800000099 \(fresh).jsonl\nxf-done\n"
        XCTAssertEqual(ClaudeNewSession.parse(output, excluding: [], sentSecondsAgo: 3), fresh)
    }

    /// Herdr 0.9.5 keeps the report with the highest sequence and moves a
    /// pane to another session only for a "clear" (or "resume") report; one
    /// without either was ignored, and the screen fell back to the old session.
    func testTheReportAfterNewSaysItCameFromAClear() {
        let report = HerdrCLI().reportSession(paneId: "w1:p1", kind: .claude, sessionId: "9d126a5c", startSource: "clear")
        XCTAssertTrue(report.contains(#"'\''--session-start-source'\'' '\''clear'\''"#), report)
        XCTAssertTrue(report.contains(#"--seq "$(date +%s)999999999""#), report)
        XCTAssertFalse(HerdrCLI().reportSession(paneId: "w1:p1", kind: .claude, sessionId: "a").contains("session-start-source"))
    }

    func testTheSearchStaysInTheOldLogsFolder() {
        let command = ClaudeNewSession.findCommand(nextTo: "/home/me/.claude/projects/-home-me-app/7f83.jsonl", withinMinutes: 2)
        XCTAssertTrue(command.contains("-home-me-app"))
        XCTAssertTrue(command.contains("-maxdepth 1"))
        XCTAssertTrue(command.contains("<command-name>/clear</command-name>"))
        XCTAssertTrue(command.contains("-mmin -2"))
    }
}
