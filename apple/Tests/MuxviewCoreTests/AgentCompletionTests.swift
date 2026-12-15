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

    #endif
}
