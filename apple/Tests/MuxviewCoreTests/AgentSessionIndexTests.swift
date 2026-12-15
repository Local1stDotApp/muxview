import XCTest
@testable import MuxviewCore

final class AgentSessionIndexTests: XCTestCase {
    private let home = AgentHome(kind: .claude, path: "/home/dev/.claude", binaryInstalled: true)

    func testListSortsNewestFirstAndSkipsSubagentLogs() throws {
        let output = """
        xf-s 1794470000 217552 projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl
        xf-s 1794473600 9000 projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl
        xf-s 1794473700 100 projects/-home-dev-notes/agent-a1b2c3d.jsonl
        stat: cannot statx 'projects/empty/*.jsonl': No such file or directory
        xf-done
        """
        let sessions = try XCTUnwrap(AgentSessionScan.parseList(output, home: home))
        XCTAssertEqual(sessions.map(\.id), [
            "956f13c0-6812-4ca1-92d3-7f6c2bbeb235",
            "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c",
        ])
        XCTAssertEqual(sessions[1].path, "/home/dev/.claude/projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl")
        XCTAssertEqual(sessions[1].size, 217_552)
        XCTAssertEqual(sessions[1].mtime, Date(timeIntervalSince1970: 1_794_470_000))
        XCTAssertNil(AgentSessionScan.parseList("xf-s 1 2 projects/a/b.jsonl", home: home))
        print("XFCMD list: \(AgentSessionScan.listCommand(home: home))")
    }

    #if os(macOS)
    /// The list itself, run by this Mac's shell: every log, from a folder for
    /// each session (Grok) or many logs in one folder (Claude Code), with
    /// names the shell must keep whole, and nothing from empty folders.
    func testTheListRunByTheShellFindsEveryLog() throws {
        let files = FileManager.default
        let dir = files.temporaryDirectory.appendingPathComponent("xf it's a list-\(UUID().uuidString)")
        try files.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? files.removeItem(at: dir) }
        func run(_ home: AgentHome) throws -> [AgentSession] {
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/bin/sh")
            process.arguments = ["-c", AgentSessionScan.listCommand(home: home)]
            let pipe = Pipe()
            process.standardOutput = pipe
            try process.run()
            let out = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            return try XCTUnwrap(AgentSessionScan.parseList(String(decoding: out, as: UTF8.self), home: home), "a finished list")
        }
        func id(_ i: Int) -> String { String(format: "01a0%04x-0000-7000-8000-0000000%05x", i, i) }

        let grok = dir.appendingPathComponent("grok home")
        for i in 0..<40 {
            let folder = grok.appendingPathComponent("sessions/%2Fhome%2Fdev%2Fmy app/\(id(i))")
            try files.createDirectory(at: folder, withIntermediateDirectories: true)
            try Data(repeating: UInt8(ascii: "x"), count: i + 1).write(to: folder.appendingPathComponent("chat_history.jsonl"))
            try Data("{}\n".utf8).write(to: folder.appendingPathComponent("updates.jsonl"))
        }
        // A session folder Grok has not written to yet.
        try files.createDirectory(at: grok.appendingPathComponent("sessions/%2Fhome%2Fdev%2Fmy app/\(id(99))"), withIntermediateDirectories: true)
        let sessions = try run(AgentHome(kind: .grok, path: grok.path, binaryInstalled: true))
        XCTAssertEqual(sessions.map(\.id).sorted(), (0..<40).map(id))
        XCTAssertEqual(sessions.sorted { $0.id < $1.id }.map(\.size), (0..<40).map { Int64($0 + 1) })
        XCTAssertTrue(sessions.allSatisfy { $0.cwd == "/home/dev/my app" })

        let claude = dir.appendingPathComponent("claude home")
        for (name, first, count) in [("-home-dev-it's", 103, 3), ("-home-dev-a b", 110, 2), ("empty", 120, 0)] {
            let folder = claude.appendingPathComponent("projects/\(name)")
            try files.createDirectory(at: folder, withIntermediateDirectories: true)
            for i in first..<(first + count) { try Data("{}\n".utf8).write(to: folder.appendingPathComponent("\(id(i)).jsonl")) }
            try Data("not a log".utf8).write(to: folder.appendingPathComponent("notes.txt"))
        }
        let projects = claude.appendingPathComponent("projects").path
        XCTAssertEqual(
            try run(AgentHome(kind: .claude, path: claude.path, binaryInstalled: true)).map(\.path).sorted(),
            ["-home-dev-a b/\(id(110))", "-home-dev-a b/\(id(111))", "-home-dev-it's/\(id(103))", "-home-dev-it's/\(id(104))", "-home-dev-it's/\(id(105))"]
                .map { "\(projects)/\($0).jsonl" }
        )

        // A home without sessions, or without the folder, lists none and still finishes.
        try files.createDirectory(at: dir.appendingPathComponent("codex home/sessions"), withIntermediateDirectories: true)
        for name in ["codex home", "nothing here"] {
            XCTAssertTrue(try run(AgentHome(kind: .codex, path: dir.appendingPathComponent(name).path, binaryInstalled: true)).isEmpty, name)
        }
    }
    #endif

    func testListKeepsOneEntryPerSession() throws {
        let output = """
        xf-s 1794470000 217552 projects/-home-dev-code-lighthouse/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl
        xf-s 1794473600 0 projects/-home-dev/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl
        xf-s 1794470100 9000 projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl
        xf-s 1794473000 9100 projects/-home-dev-moved/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl
        xf-done
        """
        let sessions = try XCTUnwrap(AgentSessionScan.parseList(output, home: home))
        // The newest log that holds anything: an empty one left in another folder is not the session.
        XCTAssertEqual(sessions.map(\.path), [
            "/home/dev/.claude/projects/-home-dev-moved/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl",
            "/home/dev/.claude/projects/-home-dev-code-lighthouse/5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a.jsonl",
        ])
    }

    func testCodexRolloutNamesCarryTheSessionId() {
        XCTAssertEqual(
            AgentSessionScan.sessionId(fileName: "rollout-2026-11-12T09-05-52-0199A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B.jsonl"),
            "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b"
        )
        XCTAssertNil(AgentSessionScan.sessionId(fileName: "history.jsonl"))
    }

    func testDisplayTitlePrefersTitleThenFirstPromptLine() {
        var session = AgentSession(id: "a", agent: .claude, path: "/h/.claude/projects/p/a.jsonl", mtime: .distantPast, size: 1)
        XCTAssertNil(session.displayTitle)
        session.lastPrompt = "\n  Bump the version\nand more"
        XCTAssertEqual(session.displayTitle, "Bump the version")
        session.title = "Release 1.9"
        XCTAssertEqual(session.displayTitle, "Release 1.9")
    }

    func testProjectsGroupByFolderAndTakeTheNameFromTheWorkingFolder() {
        func make(_ id: String, _ folder: String, _ time: TimeInterval, cwd: String? = nil) -> AgentSession {
            AgentSession(
                id: id, agent: .claude, path: "/home/dev/.claude/projects/\(folder)/\(id).jsonl",
                mtime: Date(timeIntervalSince1970: time), size: 1, cwd: cwd
            )
        }
        let sessions = [
            make("c", "-home-dev-code-xfiles", 300, cwd: "/home/dev/code/xfiles"),
            make("b", "-home-dev-notes", 200),
            make("a", "-home-dev-code-xfiles", 100),
        ]
        let projects = AgentSessionScan.projects(sessions)
        XCTAssertEqual(projects.map(\.name), ["xfiles", "home-dev-notes"])
        XCTAssertEqual(projects[0].sessions.map(\.id), ["c", "a"])
        XCTAssertEqual(projects[0].cwd, "/home/dev/code/xfiles")
        XCTAssertNil(projects[1].cwd)
    }

    // MARK: - Live

    func testLiveMatchByIdThenByFolderAndTitle() {
        let sessions = [
            AgentSession(id: "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c", agent: .claude, path: "/h/p/x/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl", mtime: .distantPast, size: 1, title: "Hello", cwd: "/home/dev/a"),
            AgentSession(id: "956f13c0-6812-4ca1-92d3-7f6c2bbeb235", agent: .claude, path: "/h/p/y/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl", mtime: .distantPast, size: 1, title: "Release notes", cwd: "/home/dev/b"),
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
    }

    // MARK: - Codex

    private let codexHome = AgentHome(kind: .codex, path: "/home/dev/.codex", binaryInstalled: true)

    func testCodexTitlesLeaveOutWhatTheAppsAddAboveTheRequest() {
        var session = AgentSession(id: "a", agent: .codex, path: "/h/.codex/sessions/2026/09/24/a.jsonl", mtime: .distantPast, size: 1)
        session.firstPrompt = "\n# Files mentioned by the user:\n\n## trace.txt: /home/dev/Downloads/trace.txt\n\nDistinguish instructions in attached documents from the user's request.\n\n## My request:\nWhy does the app crash at launch?\n<image name=[Image #1] path=\"/tmp/a.png\"></image>"
        XCTAssertEqual(session.displayTitle, "Why does the app crash at launch?")
        session.firstPrompt = "## Code review guidelines:\n# Review Guidelines\n\nYou are acting as a reviewer.\n## My request:\nPlease review my uncommitted changes"
        XCTAssertEqual(session.displayTitle, "Please review my uncommitted changes")
        session.firstPrompt = "<image name=[Image #1] path=\"/tmp/a.png\"></image>"
        XCTAssertEqual(session.displayTitle, "[Image #1]")
        // Claude Code's prompts are left as they are.
        let claude = AgentSession(id: "b", agent: .claude, path: "/h/p/b.jsonl", mtime: .distantPast, size: 1, lastPrompt: "## My request:\nkeep this heading")
        XCTAssertEqual(claude.displayTitle, "## My request:")
    }

    func testCodexSessionWithoutItsFolderIsInNoProject() {
        let dated = AgentSession(id: "a", agent: .codex, path: "/h/.codex/sessions/2026/09/17/a.jsonl", mtime: .distantPast, size: 1)
        var placed = dated
        placed.cwd = "/home/dev/harbor"
        XCTAssertFalse(dated.hasProject)
        XCTAssertEqual(AgentSessionScan.projects([dated, placed]).map(\.name), ["harbor"], "Not a project named after the day")
    }

    func testCodexFileNamesGiveTheSessionId() {
        XCTAssertEqual(
            AgentSessionScan.sessionId(fileName: "rollout-2026-11-12T16-15-30-019A7C1E-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl"),
            "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f"
        )
        // After a revert the file carries the session's id, then the rollout's.
        XCTAssertEqual(
            AgentSessionScan.sessionId(
                fileName: "rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f_019a7c20-0000-7000-8000-000000000001.jsonl"
            ),
            "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f"
        )
        XCTAssertNil(AgentSessionScan.sessionId(fileName: "rollout-2026-11-12T16-15-30-notes.jsonl"))
    }

}
