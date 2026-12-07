import XCTest
@testable import MuxviewCore

/// The samples in spec/completion/cases.json, which Android runs too, and the generated lists.
final class AgentCompletionTests: XCTestCase {
    private static let spec = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .appendingPathComponent("spec/completion")

    private static func json(_ name: String) throws -> [String: Any] {
        let data = try Data(contentsOf: spec.appendingPathComponent(name))
        return try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    private static func kind(_ name: String) -> AgentKind {
        AgentKind(rawValue: name)!
    }

    private static func token(_ value: Any?) -> AgentCompletionToken? {
        guard let parts = value as? [Any], parts.count == 4 else { return nil }
        return AgentCompletionToken(
            kind: (parts[0] as? String) == "command" ? .command : .file,
            start: (parts[1] as? Int) ?? -1, end: (parts[2] as? Int) ?? -1, query: (parts[3] as? String) ?? ""
        )
    }

    private static func source(_ tag: String) -> AgentCommandSource {
        switch tag {
        case "user": .user
        case "project": .project
        case "builtIn": .builtIn
        default: .plugin
        }
    }

    private static func tag(_ source: AgentCommandSource) -> String {
        switch source {
        case .user: "user"
        case .project: "project"
        case .builtIn: "builtIn"
        case .plugin: "plugin"
        }
    }

    func testTokens() throws {
        for sample in try XCTUnwrap(Self.json("cases.json")["tokens"] as? [[String: Any]]) {
            let text = try XCTUnwrap(sample["text"] as? String)
            let cursor = try XCTUnwrap(sample["cursor"] as? Int)
            XCTAssertEqual(AgentCompletion.token(text: text, cursor: cursor), Self.token(sample["token"]), "\(text) @ \(cursor)")
        }
    }

    func testCommands() throws {
        for sample in try XCTUnwrap(Self.json("cases.json")["commands"] as? [[String: Any]]) {
            let agent = try XCTUnwrap(sample["agent"] as? String)
            let kind = Self.kind(agent)
            let custom = ((sample["custom"] as? [[String]]) ?? []).map { AgentCommand($0[0], $0[1], source: Self.source($0[2])) }
            let query = try XCTUnwrap(sample["query"] as? String)
            let items = AgentCompletion.commandItems(AgentCompletion.merged(kind, custom: custom), query: query, kind: kind)
            let labels = items.map(\.label)
            let name = "\(agent) /\(query)"
            if let all = sample["all"] as? [String] { XCTAssertEqual(labels, all, name) }
            if let first = sample["first"] as? [String] { XCTAssertEqual(Array(labels.prefix(first.count)), first, name) }
            for (label, hint) in (sample["hints"] as? [String: String]) ?? [:] {
                XCTAssertEqual(items.first { $0.label == label }?.hint, hint, "\(name) \(label)")
            }
            for item in items { XCTAssertTrue(item.insert.hasPrefix("/") && item.insert.hasSuffix(" "), name) }
        }
    }

    func testFiles() throws {
        for sample in try XCTUnwrap(Self.json("cases.json")["files"] as? [[String: Any]]) {
            let agent = try XCTUnwrap(sample["agent"] as? String)
            let paths = try XCTUnwrap(sample["paths"] as? [String])
            let query = try XCTUnwrap(sample["query"] as? String)
            let got = AgentCompletion.fileItems(paths, query: query, kind: Self.kind(agent)).map { [$0.label, $0.insert] }
            let name = "\(agent) @\(query)"
            if let all = sample["all"] as? [[String]] { XCTAssertEqual(got, all, name) }
            if let first = sample["first"] as? [[String]] { XCTAssertEqual(Array(got.prefix(first.count)), first, name) }
        }
    }

    func testApply() throws {
        for sample in try XCTUnwrap(Self.json("cases.json")["apply"] as? [[String: Any]]) {
            let text = try XCTUnwrap(sample["text"] as? String)
            let token = try XCTUnwrap(Self.token(sample["token"]))
            let insert = try XCTUnwrap(sample["insert"] as? String)
            let item = AgentCompletionItem(
                label: insert.trimmingCharacters(in: .whitespaces), detail: "", insert: insert,
                kind: token.kind == .command ? .command : .file
            )
            let edit = AgentCompletion.apply(text: text, token: token, item: item)
            XCTAssertEqual(edit, AgentCompletionEdit(text: try XCTUnwrap(sample["result"] as? String), cursor: try XCTUnwrap(sample["cursor"] as? Int)), text)
        }
    }

    func testPatterns() throws {
        for pair in try XCTUnwrap(Self.json("cases.json")["patterns"] as? [[String]]) {
            XCTAssertEqual(AgentFileSearch.pattern(pair[0]), pair[1], pair[0])
        }
    }

    func testNarrowed() throws {
        for sample in try XCTUnwrap(Self.json("cases.json")["narrowed"] as? [[String: Any]]) {
            let name = try XCTUnwrap(sample["name"] as? String)
            let paths = try XCTUnwrap(sample["paths"] as? [String])
            let narrowed = AgentFileSearch.narrowed(
                listedFor: try XCTUnwrap(sample["listedFor"] as? String), paths: paths, query: try XCTUnwrap(sample["query"] as? String))
            XCTAssertEqual(narrowed, sample["narrowed"] as? [String], name)
        }
        // A listing the server cut short may lack what the longer word wants.
        XCTAssertNil(AgentFileSearch.narrowed(listedFor: "a", paths: (0..<AgentFileSearch.most).map { "a\($0)" }, query: "ab"))
    }

    func testSuggestions() throws {
        for sample in try XCTUnwrap(Self.json("cases.json")["suggestions"] as? [[String: Any]]) {
            let name = try XCTUnwrap(sample["name"] as? String)
            let screen = try XCTUnwrap(sample["screen"] as? [String]).joined(separator: "\n")
            let box = ClaudeInputBox.parse(screen: screen)
            XCTAssertEqual(box?.suggestion, sample["suggestion"] as? String, name)
            XCTAssertEqual(box?.text, (sample["text"] as? String) ?? "", name)
        }
    }

    func testCustomCommands() throws {
        for sample in try XCTUnwrap(Self.json("cases.json")["customCommands"] as? [[String: Any]]) {
            let home = AgentHome(
                kind: Self.kind(try XCTUnwrap(sample["agent"] as? String)), path: try XCTUnwrap(sample["home"] as? String), binaryInstalled: true
            )
            let cwd = sample["cwd"] as? String
            let output = try XCTUnwrap(sample["output"] as? [String]).joined(separator: "\n")
            let got = AgentCommandFiles.parse(output, home: home, cwd: cwd)
            guard let wanted = sample["commands"] as? [[Any]] else {
                XCTAssertNil(got)
                continue
            }
            let rows = try XCTUnwrap(got).map { [$0.name, $0.description, $0.plugin ?? Self.tag($0.source), $0.hint ?? "-"] }
            XCTAssertEqual(rows, wanted.map { $0.map { ($0 as? String) ?? "-" } })
        }
    }

    /// The scripts are Android's (cases.json holds what both print).
    func testScriptsMatchTheSamples() throws {
        let scripts = try XCTUnwrap(Self.json("cases.json")["scripts"] as? [String: Any])
        for sample in try XCTUnwrap(scripts["fileSearch"] as? [[String: Any]]) {
            let command = AgentFileSearch.command(cwd: try XCTUnwrap(sample["cwd"] as? String), query: try XCTUnwrap(sample["query"] as? String))
            XCTAssertEqual(command, sample["command"] as? String)
        }
        for sample in try XCTUnwrap(scripts["commandFiles"] as? [[String: Any]]) {
            let home = AgentHome(
                kind: Self.kind(try XCTUnwrap(sample["agent"] as? String)), path: try XCTUnwrap(sample["home"] as? String), binaryInstalled: true
            )
            XCTAssertEqual(AgentCommandFiles.listCommand(home: home, cwd: sample["cwd"] as? String), sample["command"] as? String)
        }
    }

    /// The compiled lists are commands.json's (run spec/completion/generate.py).
    func testCompiledListsMatchTheJson() throws {
        let json = try Self.json("commands.json")
        for kind in AgentKind.allCases {
            let entry = try XCTUnwrap(json[kind.rawValue] as? [String: Any])
            let wanted = try XCTUnwrap(entry["commands"] as? [[String: Any]]).map {
                AgentCommand(
                    $0["name"] as? String ?? "", $0["description"] as? String ?? "",
                    hint: $0["hint"] as? String, aliases: $0["aliases"] as? [String] ?? []
                )
            }
            XCTAssertEqual(AgentCompletion.builtIn(kind), wanted, kind.rawValue)
        }
    }

    func testCustomCommandsReachEveryRoot() {
        let claude = AgentCommandFiles.roots(
            home: AgentHome(kind: .claude, path: "/home/dev/.claude", binaryInstalled: true), cwd: "/home/dev/code/atlas"
        ).map(\.path)
        XCTAssertEqual(claude, [
            "/home/dev/code/atlas/.claude/commands",
            "/home/dev/code/atlas/.claude/skills",
            "/home/dev/.claude/commands",
            "/home/dev/.claude/skills",
        ])
        let grok = AgentCommandFiles.roots(home: AgentHome(kind: .grok, path: "/home/dev/.grok", binaryInstalled: true), cwd: nil).map(\.path)
        XCTAssertEqual(grok, [
            "/home/dev/.grok/commands", "/home/dev/.grok/skills", "/home/dev/.claude/commands", "/home/dev/.claude/skills", "/home/dev/.agents/skills",
        ])
        XCTAssertNil(AgentCommandFiles.listCommand(home: AgentHome(kind: .codex, path: "/home/dev/.codex", binaryInstalled: true), cwd: "/home/dev/code"))
        // A session in the home folder reads the person's files as theirs.
        let nested = AgentCommandFiles.roots(home: AgentHome(kind: .claude, path: "/home/dev/.claude", binaryInstalled: true), cwd: "/home/dev")
        XCTAssertEqual(nested.map(\.source), [.user, .user])
    }

    func testNearScoreFollowsTheFuzzySearch() {
        XCTAssertEqual(AgentCompletion.nearScore(query: "mod", text: "model") ?? -1, 0, accuracy: 1e-9)
        XCTAssertEqual(AgentCompletion.nearScore(query: "rev", text: "ultrareview") ?? -1, 0.05, accuracy: 1e-9)
        XCTAssertEqual(AgentCompletion.nearScore(query: "stats", text: "status") ?? -1, 0.2, accuracy: 1e-9)
        XCTAssertNil(AgentCompletion.nearScore(query: "mdl", text: "model"))
        XCTAssertNil(AgentCompletion.nearScore(query: "xyz", text: "model"))
    }

    func testFileSearchParsesToTheEndMarker() {
        XCTAssertEqual(AgentFileSearch.parse("a.md\nsrc/b.ts\nxf-done\n"), ["a.md", "src/b.ts"])
        XCTAssertNil(AgentFileSearch.parse("a.md\n"))
    }

    func testPositionsCountUTF16() {
        // An emoji is two UTF-16 units, as NSRange counts it.
        let text = "😀 @sr"
        XCTAssertEqual(AgentCompletion.token(text: text, cursor: 6), AgentCompletionToken(kind: .file, start: 3, end: 6, query: "sr"))
        let item = AgentCompletionItem(label: "src/", detail: "", insert: "@src/", kind: .folder)
        let edit = AgentCompletion.apply(text: text, token: AgentCompletionToken(kind: .file, start: 3, end: 6, query: "sr"), item: item)
        XCTAssertEqual(edit, AgentCompletionEdit(text: "😀 @src/", cursor: 8))
    }

    #if os(macOS)
    // MARK: - The scripts, run here by /bin/sh on made-up folders

    private func sh(_ command: String) throws -> String {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/sh")
        process.arguments = ["-c", command]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        try process.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        return String(decoding: data, as: UTF8.self)
    }

    private func write(_ url: URL, _ text: String) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try text.write(to: url, atomically: true, encoding: .utf8)
    }

    func testFileSearchRunsInAFolder() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("muxview-files-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }
        try write(dir.appendingPathComponent("src/components/Button.tsx"), "x")
        try write(dir.appendingPathComponent("src/main.ts"), "x")
        try write(dir.appendingPathComponent("README.md"), "x")
        try write(dir.appendingPathComponent(".hidden/notes.md"), "x")
        try write(dir.appendingPathComponent("it's here.txt"), "x")
        let top = try XCTUnwrap(AgentFileSearch.parse(try sh(AgentFileSearch.command(cwd: dir.path, query: ""))))
        XCTAssertEqual(Set(top), [".hidden/", "README.md", "it's here.txt", "src/"])
        XCTAssertEqual(AgentFileSearch.parse(try sh(AgentFileSearch.command(cwd: dir.path, query: "btn"))), ["src/components/Button.tsx"])
        XCTAssertEqual(AgentFileSearch.parse(try sh(AgentFileSearch.command(cwd: dir.path, query: "t's"))), ["it's here.txt"])
        let listed = try XCTUnwrap(AgentFileSearch.parse(try sh(AgentFileSearch.command(cwd: dir.path, query: "src/"))))
        XCTAssertEqual(
            AgentCompletion.fileItems(listed, query: "src/", kind: .claude).map(\.label),
            ["src/components/", "src/main.ts", "src/components/Button.tsx"]
        )
        XCTAssertEqual(AgentFileSearch.parse(try sh(AgentFileSearch.command(cwd: dir.path + "/gone", query: "a"))), [])
    }

    func testCommandFilesRunInAHome() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("muxview-home-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: root) }
        let home = root.appendingPathComponent(".claude")
        let project = root.appendingPathComponent("code/atlas")
        try write(project.appendingPathComponent(".claude/commands/deploy.md"), "---\ndescription: Deploy the site\nargument-hint: [env]\n---\n\nDeploy to $1\n")
        try write(home.appendingPathComponent("commands/frontend/component.md"), "---\ndescription: Make a component\n---\nMake it.\n")
        try write(home.appendingPathComponent("commands/plain.md"), "# Explain the build\n\nMore words.\n")
        try write(home.appendingPathComponent("skills/notes-helper/SKILL.md"), "---\nname: notes-helper\ndescription: Keep notes tidy\n---\nBody\n")
        try write(home.appendingPathComponent("skills/hidden/SKILL.md"), "---\nname: hidden\ndescription: Only for the model\nuser-invocable: false\n---\nBody\n")
        try write(home.appendingPathComponent("skills/synced/acct/shared/SKILL.md"), "---\nname: shared\ndescription: From the account\n---\n")
        let plugin = home.appendingPathComponent("plugins/cache/demo-market/tiles/1.0.0")
        try write(plugin.appendingPathComponent("skills/tile-cache/SKILL.md"), "---\nname: tile-cache\ndescription: Tune the tile cache\n---\n")
        try write(plugin.appendingPathComponent("commands/tiles-help.md"), "---\ndescription: Tile help\n---\n")
        let quiet = home.appendingPathComponent("plugins/cache/demo-market/quiet/2.0.0")
        try write(quiet.appendingPathComponent("commands/hush.md"), "---\ndescription: Should not show\n---\n")
        try write(
            home.appendingPathComponent("plugins/installed_plugins.json"),
            "{\n  \"version\": 2,\n  \"plugins\": {\n    \"tiles@demo-market\": [\n      {\n        \"scope\": \"user\",\n        \"installPath\": \"\(plugin.path)\"\n      }\n    ],\n"
                + "    \"quiet@demo-market\": [\n      {\n        \"installPath\": \"\(quiet.path)\"\n      }\n    ]\n  }\n}\n"
        )
        try write(home.appendingPathComponent("settings.json"), "{\n  \"enabledPlugins\": { \"tiles@demo-market\": true, \"quiet@demo-market\": false }\n}\n")
        let agent = AgentHome(kind: .claude, path: home.path, binaryInstalled: true)
        let command = try XCTUnwrap(AgentCommandFiles.listCommand(home: agent, cwd: project.path))
        let listed = try XCTUnwrap(AgentCommandFiles.parse(try sh(command), home: agent, cwd: project.path))
        XCTAssertEqual(listed.map { [$0.name, $0.description, $0.plugin ?? Self.tag($0.source), $0.hint ?? "-"] }, [
            ["deploy", "Deploy the site", "project", "[env]"],
            ["frontend:component", "Make a component", "user", "-"],
            ["plain", "Explain the build", "user", "-"],
            ["notes-helper", "Keep notes tidy", "user", "-"],
            ["shared", "From the account", "user", "-"],
            ["tiles:tiles-help", "Tile help", "tiles", "-"],
            ["tiles:tile-cache", "Tune the tile cache", "tiles", "-"],
        ])
        let first = AgentCompletion.commandItems(AgentCompletion.merged(.claude, custom: listed), query: "dep", kind: .claude).first
        XCTAssertEqual(first?.label, "/deploy")
        XCTAssertEqual(first?.tag, "project")
    }
    #endif
}
