import XCTest
@testable import MuxviewCore

/// What the app makes of the sessions and agents the core hands it.
final class AgentSessionIndexTests: XCTestCase {
    private func session(_ id: String, title: String? = nil, cwd: String? = nil, project: String? = nil) -> AgentSession {
        let folder = "/h/.claude/projects/\(project ?? "p")"
        var session = AgentSession(
            id: id, agent: .claude, path: "\(folder)/\(id).jsonl", mtime: .distantPast, size: 1, title: title, cwd: cwd
        )
        session.projectKey = folder
        session.projectName = project
        return session
    }

    func testProjectsTakeTheirNameFromTheLogThatNamesTheFolder() {
        var named = session("a", cwd: "/home/dev/code/xfiles", project: "-home-dev-code-xfiles")
        named.projectName = "xfiles"
        let projects = AgentSessionScan.projects([
            session("c", project: "-home-dev-code-xfiles"), session("b", project: "-home-dev-notes"), named, session("z"),
        ])
        XCTAssertEqual(projects.map(\.name), ["xfiles", "-home-dev-notes"])
        XCTAssertEqual(projects[0].sessions.map(\.id), ["c", "a"])
        XCTAssertEqual(projects[0].cwd, "/home/dev/code/xfiles")
        XCTAssertNil(projects[1].cwd)
    }

    func testLiveMatchByIdThenByFolderAndTitle() {
        let sessions = [
            session("f52dbfce-0ad1-4d3e-8917-3f2ca95a152c", title: "Hello", cwd: "/home/dev/a"),
            session("956f13c0-6812-4ca1-92d3-7f6c2bbeb235", title: "Release notes", cwd: "/home/dev/b"),
        ]
        let agents = [
            HerdrAgent(paneId: "w1:p1", agent: "claude", status: .working, sessionId: "F52DBFCE-0ad1-4d3e-8917-3f2ca95a152c"),
            HerdrAgent(paneId: "w1:p2", agent: "claude", status: .blocked, cwd: "/home/dev/b", title: "Release notes"),
            HerdrAgent(paneId: "w1:p3", agent: "claude", status: .idle, cwd: "/home/dev/b", title: "Claude Code"),
            HerdrAgent(paneId: "w1:p4", agent: "codex", status: .working, sessionId: "zzz"),
        ]
        let result = AgentLiveMatch.match(sessions: sessions, agents: agents, kind: .claude)
        XCTAssertEqual(result.bySession["f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"]?.paneId, "w1:p1")
        XCTAssertEqual(result.bySession["956f13c0-6812-4ca1-92d3-7f6c2bbeb235"]?.paneId, "w1:p2")
        XCTAssertEqual(result.unmatched.map(\.paneId), ["w1:p3"], "A bare folder match is a guess, so it stays unmatched")
        XCTAssertEqual(AgentLiveSummary.byKind(agents), [
            .claude: AgentLiveSummary(waiting: 1, working: 1), .codex: AgentLiveSummary(working: 1),
        ])
        XCTAssertEqual(agents.map(\.sessionTitle), [nil, "Release notes", nil, nil])
    }
}
