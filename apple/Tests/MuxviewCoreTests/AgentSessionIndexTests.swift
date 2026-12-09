import XCTest
@testable import MuxviewCore

final class AgentSessionIndexTests: XCTestCase {
    private let home = AgentHome(kind: .claude, path: "/home/dev/.claude", binaryInstalled: true)

    func testProbeFindsFoldersAndCommands() {
        let output = """
        Last login: Thu Nov 12
        xf-agent claude /home/dev/.claude
        xf-bin claude
        xf-agent codex /home/dev/.codex
        xf-done
        """
        XCTAssertEqual(AgentProbe.parse(output), [
            AgentHome(kind: .claude, path: "/home/dev/.claude", binaryInstalled: true),
            AgentHome(kind: .codex, path: "/home/dev/.codex", binaryInstalled: false),
        ])
        XCTAssertEqual(AgentProbe.parse("xf-done"), [])
        XCTAssertNil(AgentProbe.parse("xf-agent claude /home/dev/.claude"), "An exec that died is not an answer")
        print("XFCMD probe: \(AgentProbe.command())")
    }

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

    func testDetailsDecodeJsonStringsAndCutOnes() {
        let path = "projects/-home-dev-code-xfiles/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl"
        let output = """
        xf-f \(path)
        "aiTitle":"An earlier title"
        "aiTitle":"Fix the \\"deep folder\\" guide"
        "lastPrompt":"Bump the version\\nand draft notes \\u2014 tha
        "cwd": "/home/dev/code/xfiles"
        "cwd":"/somewhere/else"
        xf-f projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl
        xf-done
        """
        let details = AgentSessionScan.parseDetails(output)
        XCTAssertEqual(details[path]?.title, #"Fix the "deep folder" guide"#)
        XCTAssertEqual(details[path]?.lastPrompt, "Bump the version\nand draft notes — tha…")
        XCTAssertEqual(details[path]?.cwd, "/home/dev/code/xfiles")
        XCTAssertEqual(
            details["projects/-home-dev-notes/956f13c0-6812-4ca1-92d3-7f6c2bbeb235.jsonl"],
            AgentSessionScan.Detail()
        )
        // A byte-wise `cut` split the last character.
        XCTAssertEqual(AgentSessionScan.jsonValue("\"aiTitle\":\"渲染\u{FFFD}", key: "aiTitle"), "渲染…")
        print("XFCMD detail: \(AgentSessionScan.detailCommand(paths: [path, "it's here.jsonl"]))")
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

    func testDetailCandidatesCoverEveryProject() {
        let sessions = (0..<100).map { index in
            AgentSession(
                id: "s\(index)", agent: .claude,
                path: "/h/.claude/projects/\(index < 70 ? "busy" : "p\(index)")/s\(index).jsonl",
                mtime: Date(timeIntervalSince1970: TimeInterval(1000 - index)), size: 1
            )
        }
        let picked = AgentSessionScan.detailCandidates(sessions, newest: 60, limit: 80)
        XCTAssertEqual(picked.count, 80)
        XCTAssertEqual(picked.prefix(60).map(\.id), sessions.prefix(60).map(\.id))
        // Past the newest 60: one per project not seen yet, not more of "busy".
        XCTAssertFalse(picked.dropFirst(60).contains { $0.folder.hasSuffix("/busy") })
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

    func testCodexSessionsTakeTheirTitleFromTheFirstPrompt() {
        let path = "/home/dev/.codex/sessions/2026/11/12/rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl"
        let output = """
        xf-f \(path)
        "firstPrompt":"## My request for Codex:\\nFix the \\"login\\" test\\nand keep it short"
        "cwd":"/home/dev/harbor api"
        xf-done
        """
        let details = AgentSessionScan.parseDetails(output)
        XCTAssertEqual(details[path]?.firstPrompt, "## My request for Codex:\nFix the \"login\" test\nand keep it short")
        XCTAssertEqual(details[path]?.cwd, "/home/dev/harbor api")

        let listed = AgentSession(id: "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f", agent: .codex, path: path, mtime: .distantPast, size: 1)
        let session = AgentSessionScan.apply(details, to: [listed])[0]
        XCTAssertEqual(session.displayTitle, "Fix the \"login\" test", "The IDE's heading is not the title")
        XCTAssertEqual(session.projectKey, "/home/dev/harbor api")

        let command = AgentSessionScan.detailCommand(paths: [path], kind: .codex)
        XCTAssertTrue(command.contains("head -n 210"), "Codex's first prompt is near the top, not in the tail")
        XCTAssertFalse(command.contains("aiTitle"))
        XCTAssertTrue(AgentSessionScan.detailCommand(paths: [path]).contains("aiTitle"))
        print("XFCMD codex detail: \(command)")
    }

    private let codexHome = AgentHome(kind: .codex, path: "/home/dev/.codex", binaryInstalled: true)

    func testCodexIndexGivesEverySessionItsFolderAndName() throws {
        let output = """
        ==> /dev/null <==
        ==> sessions/2026/09/17/rollout-2026-09-17T10-18-11-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl <==
        "cwd":"/home/dev/harbor"
        ==> sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl <==
        "cwd":"/home/dev/harbor"
        "source":{"subagent"
        ==> sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl <==
        "cwd": "/home/dev/Documents/Codex/2026-09-24/notes"
        "cwd":"/somewhere/else"
        xf-names
        {"id":"01a0ad28-417e-7c71-a09e-5f3b2596cab6","thread_name":"Why does the login test fail","updated_at":"2026-09-17T02:18:20Z"}
        {"id":"01a0ad28-417e-7c71-a09e-5f3b2596cab6","thread_name":"Fix the login test","updated_at":"2026-09-17T02:18:26Z"}
        {"id":"01A0D181-0059-79b2-8831-7a9bc40ee9bb","thread_name":"Plan the trip","updated_at":"2026-09-24T03:41:30Z"}
        {"id":"01a0d181-0059-79b2-8831-7a9bc40ee9bb","thread_name":"","updated_at":"2026-09-24T03:50:00Z"}
        {"id":"cut short","thread_na
        xf-done
        """
        let index = try XCTUnwrap(AgentSessionScan.parseCodexIndex(output))
        XCTAssertEqual(index.cwd.count, 3)
        XCTAssertEqual(
            index.cwd["sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl"],
            "/home/dev/Documents/Codex/2026-09-24/notes",
            "The session's own folder comes first in its record"
        )
        XCTAssertEqual(index.subagents, ["sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl"])
        XCTAssertEqual(index.names, ["01a0ad28-417e-7c71-a09e-5f3b2596cab6": "Fix the login test"], "The last name wins; an empty one clears it")
        XCTAssertNil(AgentSessionScan.parseCodexIndex("xf-names\n"), "An exec that died is not an answer")

        func listed(_ relative: String) -> AgentSession {
            AgentSession(
                id: AgentSessionScan.sessionId(fileName: (relative as NSString).lastPathComponent)!,
                agent: .codex, path: "/home/dev/.codex/" + relative, mtime: .distantPast, size: 1
            )
        }
        let sessions = AgentSessionScan.apply(index, to: [
            listed("sessions/2026/09/24/rollout-2026-09-24T11-41-27-01a0d181-0059-79b2-8831-7a9bc40ee9bb.jsonl"),
            listed("sessions/2026/09/22/rollout-2026-09-22T16-17-22-01a0c830-e613-7370-906f-02ced4a2b4d8.jsonl"),
            listed("sessions/2026/09/17/rollout-2026-09-17T10-18-11-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl"),
        ], home: codexHome)
        XCTAssertEqual(sessions.map(\.id), ["01a0d181-0059-79b2-8831-7a9bc40ee9bb", "01a0ad28-417e-7c71-a09e-5f3b2596cab6"], "A subagent's log is not a session of its own")
        XCTAssertEqual(sessions[1].displayTitle, "Fix the login test")
        XCTAssertFalse(sessions[1].needsDetails, "Named, with its folder: nothing to read")
        XCTAssertTrue(sessions[0].needsDetails, "No name yet: the first prompt stands in")
        XCTAssertEqual(AgentSessionScan.projects(sessions).map(\.name), ["notes", "harbor"])

        let command = AgentSessionScan.codexIndexCommand(home: codexHome)
        XCTAssertTrue(command.hasPrefix("exec /bin/sh -c "), "Only reads files; a zsh login shell would stop at an empty glob")
        XCTAssertTrue(command.contains("-exec head -n 1 /dev/null {} +"))
        XCTAssertTrue(command.contains("session_index.jsonl"))
        print("XFCMD codex index: \(command)")
        print("XFCMD codex name: \(AgentSessionScan.codexNameCommand(home: codexHome, sessionId: "01a0ad28-417e-7c71-a09e-5f3b2596cab6"))")
    }

    func testCodexThreadInSeveralFilesIsOneSession() throws {
        let output = """
        xf-s 1790234826 183353 sessions/2026/09/24/rollout-2026-09-24T15-27-06-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0d24f-976f-72b0-b214-9d77ebc79edd.jsonl
        xf-s 1790150000 69454827 sessions/2026/09/18/rollout-2026-09-18T15-00-07-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl
        xf-s 1790220000 18109942 sessions/2026/09/23/rollout-2026-09-23T17-10-42-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0cd88-1401-7df0-aa3c-07f2902be483.jsonl
        xf-s 1790200000 500 sessions/2026/09/20/rollout-2026-09-20T09-00-00-01a0c000-0000-7000-8000-000000000001.jsonl
        xf-done
        """
        let sessions = try XCTUnwrap(AgentSessionScan.parseList(output, home: codexHome))
        XCTAssertEqual(sessions.map(\.id), ["01a0b350-baec-7a11-ab4b-10ef5c8e0a2e", "01a0c000-0000-7000-8000-000000000001"])
        let thread = sessions[0]
        XCTAssertEqual((thread.path as NSString).lastPathComponent, "rollout-2026-09-24T15-27-06-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_01a0d24f-976f-72b0-b214-9d77ebc79edd.jsonl")
        XCTAssertEqual(thread.parts.map { ($0 as NSString).lastPathComponent.prefix(27) }, [
            "rollout-2026-09-18T15-00-07", "rollout-2026-09-23T17-10-42", "rollout-2026-09-24T15-27-06",
        ])
        XCTAssertEqual(thread.detailPath, "/home/dev/.codex/sessions/2026/09/18/rollout-2026-09-18T15-00-07-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl", "The first prompt is in the first file")
        XCTAssertEqual(thread.mtime, Date(timeIntervalSince1970: 1_790_234_826))
        XCTAssertEqual(sessions[1].parts, [sessions[1].path])

        // Details read from the first file land on the thread.
        let details = AgentSessionScan.parseDetails("xf-f \(thread.detailPath)\n\"firstPrompt\":\"Find the old screens\"\nxf-done")
        XCTAssertEqual(AgentSessionScan.apply(details, to: sessions)[0].displayTitle, "Find the old screens")

        let find = AgentSessionScan.findCommand(home: codexHome, sessionId: thread.id)
        XCTAssertTrue(find.contains("rollout-*-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e.jsonl"))
        XCTAssertTrue(find.contains("rollout-*-01a0b350-baec-7a11-ab4b-10ef5c8e0a2e_*.jsonl"), "A thread opened again goes on in a new file")
    }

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

    func testListReadAgainKeepsDetailsOfLogsThatDidNotChange() {
        let path = "/h/.claude/projects/p/f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl"
        let read = AgentSession(
            id: "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c", agent: .claude, path: path,
            mtime: Date(timeIntervalSince1970: 100), size: 10, title: "Release notes", cwd: "/home/dev/p", detailsLoaded: true
        )
        let same = AgentSession(id: read.id, agent: .claude, path: path, mtime: read.mtime, size: 10)
        let grown = AgentSession(id: read.id, agent: .claude, path: path, mtime: Date(timeIntervalSince1970: 200), size: 20)
        let carried = AgentSessionScan.carry([path: read], into: [same])[0]
        XCTAssertEqual(carried.title, "Release notes")
        XCTAssertFalse(carried.needsDetails)
        XCTAssertTrue(AgentSessionScan.carry([path: read], into: [grown])[0].needsDetails, "A log that changed is read again")

        // Codex's names come from its index each time, not from an old read.
        let codexPath = "/h/.codex/sessions/2026/09/17/rollout-x-01a0ad28-417e-7c71-a09e-5f3b2596cab6.jsonl"
        let codexRead = AgentSession(id: "01a0ad28-417e-7c71-a09e-5f3b2596cab6", agent: .codex, path: codexPath, mtime: read.mtime, size: 1, title: "Old name", firstPrompt: "Fix it", cwd: "/home/dev/p", detailsLoaded: true)
        let codexAgain = AgentSession(id: codexRead.id, agent: .codex, path: codexPath, mtime: read.mtime, size: 1)
        let codexCarried = AgentSessionScan.carry([codexPath: codexRead], into: [codexAgain])[0]
        XCTAssertNil(codexCarried.title)
        XCTAssertEqual(codexCarried.displayTitle, "Fix it")
    }

    func testDetailsCutOffBeforeTheEndLeaveTheLastLogForLater() {
        let output = """
        xf-f /h/a.jsonl
        "aiTitle":"First"
        xf-f /h/b.jsonl
        "aiTitle":"Sec
        """
        let details = AgentSessionScan.parseDetails(output)
        XCTAssertEqual(details["/h/a.jsonl"]?.title, "First")
        XCTAssertNil(details["/h/b.jsonl"], "Its lines may be missing")
    }

    func testListOnlyReadsFilesWithPlainSh() {
        // zsh ends a script at a glob that matches nothing, as in a Codex
        // folder with no sessions yet; `sh` passes the pattern on.
        XCTAssertTrue(AgentSessionScan.listCommand(home: codexHome).hasPrefix("exec /bin/sh -c "))
        XCTAssertTrue(AgentSessionScan.findCommand(home: codexHome, sessionId: "x").hasPrefix("exec /bin/sh -c "))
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

    func testANewCodexSessionIsTheNewestLogInItsFolder() {
        let output = """
        ==> sessions/2026/11/15/rollout-2026-11-15T02-01-00-01a1db20-0000-7000-8000-00000000abcd.jsonl <==
        "cwd":"/Users/sam/code/harbor"
        ==> sessions/2026/11/15/rollout-2026-11-15T02-09-07-01a1db3f-b2dd-7401-aca2-38434c37170d.jsonl <==
        "cwd":"/Users/sam"
        ==> sessions/2026/11/15/rollout-2026-11-15T02-09-30-01a1db40-0000-7401-aca2-38434c37170d.jsonl <==
        "cwd":"/Users/sam"
        "source":{"subagent"
        ==> sessions/2026/11/15/rollout-2026-11-15T02-08-00-01a1db3e-0000-7401-aca2-38434c37170d.jsonl <==
        "cwd":"/Users/sam/"
        xf-done
        """
        let index = AgentSessionScan.parseCodexIndex(output)!
        // The subagent's log is newer but not a session; the folder matches with or without its slash.
        XCTAssertEqual(AgentSessionScan.newCodexSession(in: index, cwd: "/Users/sam", excluding: []),
                       "01a1db3f-b2dd-7401-aca2-38434c37170d")
        // One another agent runs is not ours.
        XCTAssertEqual(AgentSessionScan.newCodexSession(in: index, cwd: "/Users/sam",
                                                        excluding: ["01a1db3f-b2dd-7401-aca2-38434c37170d"]),
                       "01a1db3e-0000-7401-aca2-38434c37170d")
        XCTAssertNil(AgentSessionScan.newCodexSession(in: index, cwd: "/Users/sam/notes", excluding: []))
        let home = AgentHome(kind: .codex, path: "/Users/sam/.codex", binaryInstalled: true)
        XCTAssertTrue(AgentSessionScan.codexRecentCommand(home: home, withinMinutes: 3).contains("-mmin -3 "))
    }

}
