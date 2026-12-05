import XCTest
@testable import MuxviewCore

/// What Claude Code showed and Codex did not: Codex's model list (start
/// options, Setup, model names), what its slash commands print, its
/// memories and plugins. Screens and files from the Codex CLI 0.169 lab
/// on 2026-11-16 (a lab account; the address in `/status` replaced).
final class CodexGapsTests: XCTestCase {
    private static func fixture(_ name: String) throws -> String {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("Fixtures/codex/\(name)")
        return try String(contentsOf: url, encoding: .utf8)
    }

    private static func catalog() throws -> CodexModelCatalog {
        try XCTUnwrap(CodexModelCatalog.parse(Data(try fixture("models_cache.json").utf8)))
    }

    // MARK: - Models

    func testModelListAsCodexOrdersIt() throws {
        let catalog = try Self.catalog()
        XCTAssertEqual(catalog.models.map(\.slug), ["gpt-reserve", "gpt-6-luna", "gpt-5.6-terra", "gpt-5.6-luna", "codex-auto-review"])
        // `/model` lists the visible ones only.
        XCTAssertEqual(catalog.listed.map(\.slug), ["gpt-6-luna", "gpt-5.6-terra", "gpt-5.6-luna"])
        let terra = try XCTUnwrap(catalog.model("gpt-5.6-terra"))
        XCTAssertEqual(terra.displayName, "GPT-5.6-Terra")
        XCTAssertEqual(terra.efforts, ["low", "medium", "high", "xhigh", "max", "ultra"])
        XCTAssertEqual(terra.defaultEffort, "medium")
        XCTAssertEqual(terra.summary, "Older balanced model for straightforward work.")
    }

    func testEffortsFollowTheModel() throws {
        let catalog = try Self.catalog()
        XCTAssertEqual(catalog.efforts(for: "gpt-6-luna"), ["low", "medium", "high", "xhigh", "max"])
        // No model picked: whatever a listed model takes.
        XCTAssertEqual(catalog.efforts(for: nil), ["low", "medium", "high", "xhigh", "max", "ultra"])
        XCTAssertEqual(AgentStartOptions.efforts(for: .codex, model: "gpt-5.6-terra", codex: catalog).last, "ultra")
        XCTAssertEqual(AgentStartOptions.efforts(for: .codex, model: nil, codex: nil), AgentStartOptions.codexEfforts)
        XCTAssertEqual(AgentStartOptions.models(for: .codex, codex: catalog), ["gpt-6-luna", "gpt-5.6-terra", "gpt-5.6-luna"])
        XCTAssertEqual(AgentStartOptions.models(for: .codex), [])
    }

    func testStartOptionsCheckedAgainstTheList() throws {
        let catalog = try Self.catalog()
        let picked = AgentStartOptions(mode: AgentStartOptions.codexAsk, effort: "ultra", model: "gpt-5.6-terra")
        XCTAssertEqual(picked.known(for: .codex, codex: catalog), picked)
        XCTAssertEqual(
            picked.arguments(for: .codex, codex: catalog),
            ["--sandbox", "workspace-write", "--ask-for-approval", "on-request", "--model", "gpt-5.6-terra", "-c", "model_reasoning_effort=\"ultra\""]
        )
        // Luna has no Ultra: the effort falls away, the model stays.
        var luna = picked
        luna.model = "gpt-6-luna"
        XCTAssertEqual(luna.known(for: .codex, codex: catalog), AgentStartOptions(mode: AgentStartOptions.codexAsk, effort: nil, model: "gpt-6-luna"))
        // A model Codex no longer lists is dropped.
        XCTAssertNil(AgentStartOptions(model: "gpt-4-old").known(for: .codex, codex: catalog).model)
        // Without the list nothing can be checked, so nothing is dropped.
        XCTAssertEqual(picked.known(for: .codex), picked)
        XCTAssertEqual(AgentStartOptions(effort: "ultra").known(for: .claude).effort, nil)
    }

    func testModelNamesAsCodexShowsThem() throws {
        let catalog = try Self.catalog()
        XCTAssertEqual(CodexModelCatalog.displayName("gpt-6-luna", in: catalog), "GPT-6-Luna")
        XCTAssertEqual(CodexModelCatalog.displayName("GPT-6-LUNA", in: catalog), "GPT-6-Luna")
        // Not in the list (or no list yet): named the way Codex names them.
        XCTAssertEqual(CodexModelCatalog.displayName("gpt-5.6-terra", in: nil), "GPT-5.6-Terra")
        XCTAssertEqual(CodexModelCatalog.displayName("gpt-5-codex", in: nil), "GPT-5-Codex")
        XCTAssertEqual(CodexModelCatalog.displayName("o3", in: nil), "O3")
        XCTAssertNil(CodexModelCatalog.parse(Data("{\"models\":[]}".utf8)))
        XCTAssertNil(CodexModelCatalog.parse(Data("not json".utf8)))
    }

    func testUltraOnCodexScreens() {
        XCTAssertEqual(CodexScreens.effortValue("Ultra"), "ultra")
        let footer = CodexScreens.footer(screen: "• done\n\n› Ask Codex to do anything\n\n  GPT-5.6-Terra ultra · ~/code/probe\n  ← for agents · ? for shortcuts")
        XCTAssertEqual(footer?.model, "GPT-5.6-Terra")
        XCTAssertEqual(footer?.effort, "ultra")
    }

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

    private func printed(_ before: String, _ after: String, _ command: String) throws -> String? {
        let old = try XCTUnwrap(CodexScreens.conversation(screen: try Self.fixture(before)))
        let new = try XCTUnwrap(CodexScreens.conversation(screen: try Self.fixture(after)))
        return CodexCommandOutput.printed(before: old, after: new, command: command)
    }

    func testPsPrintsItsBlock() throws {
        XCTAssertEqual(try printed("ps-before.txt", "ps-after.txt", "/ps"), "Background terminals\n\n  • No background terminals running.")
    }

    func testPsNamesTheBackgroundCommands() {
        XCTAssertEqual(CodexCommandOutput.backgroundCommands("Background terminals\n\n  • sleep 240\n  • sleep 300"), ["sleep 240", "sleep 300"])
        XCTAssertEqual(CodexCommandOutput.backgroundCommands("Background terminals\n\n  • No background terminals running."), [])
        XCTAssertNil(CodexCommandOutput.backgroundCommands("🔌  MCP Tools"))
    }

    /// The same block twice in a row: only the second is new.
    func testTheSameOutputAgainIsStillNew() throws {
        XCTAssertEqual(try printed("ps-after.txt", "ps-again.txt", "/ps"), "Background terminals\n\n  • No background terminals running.")
    }

    /// `/pwd` prints a line without echoing the command.
    func testOutputWithoutAnEcho() throws {
        XCTAssertEqual(try printed("ps-again.txt", "pwd-after.txt", "/pwd"), "• Current working directory: /Users/Shared/codexlab/code/probe")
    }

    func testStatusKeepsItsColumns() throws {
        let text = try XCTUnwrap(try printed("status-before.txt", "status-after.txt", "/status"))
        let lines = text.components(separatedBy: "\n")
        XCTAssertEqual(lines.first, ">_ OpenAI Codex (v0.169.0)")
        XCTAssertTrue(lines.contains("Model:               GPT-6-Luna (reasoning medium)"), text)
        XCTAssertTrue(lines.contains("Permissions:         Workspace (Ask for approval)"), text)
        XCTAssertFalse(text.contains("Ask Codex to do anything"))
    }

    func testNothingNewIsNoOutput() throws {
        XCTAssertNil(try printed("ps-after.txt", "ps-after.txt", "/ps"))
    }

    func testConversationStopsAtTheBox() throws {
        let lines = try XCTUnwrap(CodexScreens.conversation(screen: try Self.fixture("ps-after.txt")))
        XCTAssertEqual(lines.last, "  • No background terminals running.")
        // A full-screen view has no box.
        XCTAssertNil(CodexScreens.conversation(screen: try Self.fixture("diff-page1.txt")))
        XCTAssertFalse(CodexScreens.isWorking(screen: try Self.fixture("ps-after.txt")))
        XCTAssertTrue(CodexScreens.isWorking(screen: "› Run it\n\n• Working (3s • esc to interrupt)\n\n› Ask Codex to do anything\n\n  GPT-6-Luna default · ~"))
    }

    // MARK: - Full-screen views

    func testDiffViewPageByPage() throws {
        let first = try XCTUnwrap(CodexCommandOutput.page(screen: try Self.fixture("diff-page1.txt")))
        XCTAssertEqual(first.title, "DIFF")
        XCTAssertEqual(first.percent, 0)
        XCTAssertEqual(first.lines.first, "diff --git a/a.txt b/a.txt")
        let second = try XCTUnwrap(CodexCommandOutput.page(screen: try Self.fixture("diff-page2.txt")))
        let end = try XCTUnwrap(CodexCommandOutput.page(screen: try Self.fixture("diff-end.txt")))
        XCTAssertEqual(end.percent, 100)
        XCTAssertEqual(end.lines.last, "+120")
        var read = CodexCommandOutput.appending(first.lines, to: [])
        read = CodexCommandOutput.appending(second.lines, to: read)
        read = CodexCommandOutput.appending(end.lines, to: read)
        let numbers = read.filter { $0.hasPrefix("+") && Int($0.dropFirst()) != nil }.compactMap { Int($0.dropFirst()) }
        // The fixture's second read jumped to the end, so 57–85 never showed;
        // each line that did comes once, in order, the pages lined up.
        XCTAssertEqual(numbers, Array(1...56) + Array(86...120), "each line once, in order")
        XCTAssertNil(CodexCommandOutput.page(screen: try Self.fixture("ps-after.txt")))
    }

    func testPagesLineUpOnTheirOverlap() {
        XCTAssertEqual(CodexCommandOutput.appending(["c", "d", "e"], to: ["a", "b", "c"]), ["a", "b", "c", "d", "e"])
        XCTAssertEqual(CodexCommandOutput.appending(["x"], to: ["a"]), ["a", "x"])
        XCTAssertEqual(CodexCommandOutput.appending(["b", "c"], to: ["a", "b", "c"]), ["a", "b", "c"])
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
