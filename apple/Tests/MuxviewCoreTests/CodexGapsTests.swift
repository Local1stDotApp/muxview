import XCTest
@testable import MuxviewCore

/// What Claude Code showed and Codex did not: Codex's model list (start
/// options, Setup, model names), what its slash commands print, its
/// memories and plugins. Screens and files from the Codex CLI 0.169 lab
/// on 2026-11-16 (a lab account; the address in `/status` replaced).
final class CodexGapsTests: XCTestCase {
    // MARK: - Models

    // MARK: - What a slash command printed

    func testWhichTextsAreCommands() {
        XCTAssertTrue(CodexCommandOutput.isCommand("/status"))
        XCTAssertTrue(CodexCommandOutput.isCommand(" /mcp verbose "))
        XCTAssertTrue(CodexCommandOutput.isCommand("/debug-config"))
        XCTAssertFalse(CodexCommandOutput.isCommand("/new"))
        XCTAssertFalse(CodexCommandOutput.isCommand("/clear"))
        XCTAssertFalse(CodexCommandOutput.isCommand("/Users/me/file.txt is broken"))
        XCTAssertFalse(CodexCommandOutput.isCommand("/status\nand more"))
        XCTAssertFalse(CodexCommandOutput.isCommand("status"))
        XCTAssertFalse(CodexCommandOutput.isCommand("// comment"))
    }

    // MARK: - Setup: memories and plugins

    func testSetupReadsCodexMemoriesAndPlugins() {
        let home = AgentHome(kind: .codex, path: "/home/dev/.codex", binaryInstalled: true)
        let command = AgentSetupSummary.command(home: home)
        XCTAssertTrue(command.contains("/memories"))
        XCTAssertTrue(command.contains("/plugins/cache/*/*/*/.codex-plugin/plugin.json"))
        let manifest = #"{"name":"visualize","version":"1.0.89","description":"Create interactive charts.","interface":{"displayName":"Visualize","shortDescription":"Create interactive visuals"}}"#
        let older = #"{"name":"visualize","version":"1.0.9","interface":{"displayName":"Visualize"}}"#
        let pets = #"{"name":"work-pets","version":"0.1.6","description":"Pets that keep you company."}"#
        let root = "/home/dev/.codex/plugins/cache/openai-curated-remote"
        let output = [
            "xf-count skill 2",
            "xf-count memory 4",
            "xf-none settings",
            "xf-plugin \(root)/visualize/1.0.89/.codex-plugin/plugin.json", manifest, "xf-plugin-end",
            "xf-plugin \(root)/visualize/1.0.9/.codex-plugin/plugin.json", older, "xf-plugin-end",
            "xf-plugin \(root)/work-pets/0.1.6/.codex-plugin/plugin.json", pets, "xf-plugin-end",
            "xf-plugin \(root)/broken/1.0.0/.codex-plugin/plugin.json", "{not json", "xf-plugin-end",
            "xf-done",
        ].joined(separator: "\n")
        let summary = AgentSetupSummary.parse(output)
        XCTAssertEqual(summary?.count(.memory), 4)
        XCTAssertEqual(summary?.codexPlugins.map(\.displayName), ["Visualize", "work-pets"])
        let visualize = summary?.codexPlugins.first
        XCTAssertEqual(visualize?.version, "1.0.89")
        XCTAssertEqual(visualize?.summary, "Create interactive visuals")
        XCTAssertEqual(visualize?.marketplace, "openai-curated-remote")
        XCTAssertEqual(visualize?.folder, "\(root)/visualize/1.0.89")
        XCTAssertEqual(summary?.codexPlugins.last?.summary, "Pets that keep you company.")
    }

    func testCodexMemoriesAsDocuments() {
        let home = AgentHome(kind: .codex, path: "/home/dev/.codex", binaryInstalled: true)
        XCTAssertTrue(AgentDocumentKind.memory.available(for: .codex))
        XCTAssertEqual(AgentDocumentKind.memory.folder(for: .codex), "memories")
        XCTAssertEqual(AgentDocumentKind.memory.folder(for: .claude), "projects")
        let command = AgentDocuments.listCommand(kind: .memory, home: home)
        XCTAssertTrue(command.contains("/home/dev/.codex/memories"))
        let root = "/home/dev/.codex/memories"
        let output = [
            "xf-doc \(root)/MEMORY.md", "xf-body", "# Handbook", "", "xf-end",
            "xf-doc \(root)/memory_summary.md", "xf-body", "v1", "", "xf-end",
            "xf-doc \(root)/rollout_summaries/2026-11-15-hello.md", "xf-body", "Added hello.sh", "", "xf-end",
            "xf-done",
        ].joined(separator: "\n")
        let items = AgentDocuments.parseList(output, kind: .memory, home: home)
        // Codex's MEMORY.md is a memory, unlike Claude Code's index.
        XCTAssertEqual(items?.map(\.name), ["MEMORY", "memory_summary", "2026-11-15-hello"])
        XCTAssertEqual(items?.map(\.group), [nil, nil, "rollout_summaries"])
        XCTAssertEqual(items?.first?.excerpt, "Handbook")
    }
}
