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

    #endif
}
