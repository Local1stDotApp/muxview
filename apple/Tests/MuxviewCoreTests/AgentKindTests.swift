import XCTest
@testable import MuxviewCore

/// The agents' names and folders come from the Rust core: every kind the
/// apps save has a row there, with the values the apps have always used.
final class AgentKindTests: XCTestCase {
    func testEveryKindComesFromTheCore() {
        XCTAssertEqual(AgentKind.allCases.map(\.rawValue), ["claude", "codex", "grok", "agy"])
        XCTAssertEqual(AgentKind.allCases.map(\.folderName), [".claude", ".codex", ".grok", ".gemini/antigravity-cli"])
        XCTAssertEqual(AgentKind.allCases.map(\.displayName), ["Claude Code", "Codex", "Grok Build", "Antigravity CLI"])
        XCTAssertEqual(AgentKind.allCases.map(\.speakerName), ["Claude", "Codex", "Grok", "Antigravity"])
        XCTAssertEqual(AgentKind.allCases.map(\.binaryName), ["claude", "codex", "grok", "agy"])
        XCTAssertEqual(AgentKind.allCases.map(\.instructionsFileName), ["CLAUDE.md", "AGENTS.md", "AGENTS.md", "GEMINI.md"])
        XCTAssertEqual(AgentKind.allCases.map(\.settingsFileName), ["settings.json", "config.toml", "config.toml", "settings.json"])
    }

    func testFolderNamesFindTheirKind() {
        XCTAssertEqual(AgentKind.kind(forFolderName: "antigravity-cli"), .agy)
        XCTAssertEqual(AgentKind.kind(forFolderName: ".codex"), .codex)
        XCTAssertNil(AgentKind.kind(forFolderName: ".gemini"))
        XCTAssertEqual(AgentKind.agy.instructionsPath(home: "/home/dev/.gemini/antigravity-cli"), "/home/dev/.gemini/GEMINI.md")
    }

    /// The login's home, where a new session starts without a project: the
    /// Antigravity CLI's folder is two folders down.
    func testTheLoginsHomeHoldsTheAgentsFolder() {
        func home(_ kind: AgentKind, _ path: String) -> String {
            AgentHome(kind: kind, path: path, binaryInstalled: true).loginHome
        }
        XCTAssertEqual(home(.claude, "/home/dev/.claude"), "/home/dev")
        XCTAssertEqual(home(.agy, "/home/dev/.gemini/antigravity-cli"), "/home/dev")
        XCTAssertEqual(home(.claude, "/.claude"), "/")
        XCTAssertEqual(home(.claude, "/srv/agents/claude-home"), "/srv/agents")
    }
}
