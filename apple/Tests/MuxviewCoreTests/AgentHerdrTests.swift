import XCTest
@testable import MuxviewCore

/// Replies captured from Herdr 0.9.5 running Claude Code 2.1.322 (2026-11-12).
final class AgentHerdrTests: XCTestCase {
    // MARK: - Commands

    func testSessionNameIsSanitized() {
        XCTAssertEqual(HerdrCLI(session: "x; rm -rf ~").session.contains(";"), false)
        XCTAssertEqual(HerdrCLI(session: "").session, "default", "Herdr's own default session, the desk's")
    }

    func testALongDialogOpensAtItsQuestion() {
        // Claude Code's overwrite question under its diff; the dashed
        // separator above the question became a blank line.
        let edit = (["Overwrite file", "src/theme/tokens.ts"] + (29...50).map { "\($0) +  line \($0)" } + [
            "", "Do you want to overwrite tokens.ts?", "❯ 1. Yes",
            "  2. Yes, and switch to accept edits for this session (shift+tab)", "  3. No", "",
            "Esc to cancel · Tab to amend",
        ]).joined(separator: "\n")
        XCTAssertEqual(AgentScreenText.questionLine(in: edit), 25)
        // AskUserQuestion: a question over two lines, a header above it.
        let ask = [
            "☐ Logo source", "", "│ Where should the rows get their logos? (Every option keeps",
            "│ today's generic icons as the fallback.)", "", "❯ 1. Server first, then web (Recommended)",
            "  2. Only from the server",
        ].joined(separator: "\n")
        XCTAssertEqual(AgentScreenText.questionLine(in: ask), 2)
        // No blank line above the question: at most four lines of it.
        let tight = ["Edit file", "Sources/Map/TileCache.swift", "12 -  let capacity = 200 * MB",
                     "12 +  let capacity = 500 * MB", "Do you want to make this edit to TileCache.swift?", "❯ 1. Yes"]
        XCTAssertEqual(AgentScreenText.questionLine(in: tight.joined(separator: "\n")), 1)
        XCTAssertNil(AgentScreenText.questionLine(in: "Esc to interrupt"))
    }
}
