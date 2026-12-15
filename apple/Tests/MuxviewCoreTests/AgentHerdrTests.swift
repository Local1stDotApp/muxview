import XCTest
@testable import MuxviewCore

/// Replies captured from Herdr 0.9.5 running Claude Code 2.1.322 (2026-11-12).
final class AgentHerdrTests: XCTestCase {
    private let listWithHook = #"""
    {"id":"cli:agent:list","result":{"agents":[{"agent":"claude","agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"},"agent_status":"blocked","cwd":"/home/dev/code/xfiles","focused":true,"foreground_cwd":"/home/dev/code/xfiles","interactive_ready":true,"name":"cc2","pane_id":"w1:p1","revision":8,"state_change_seq":8,"tab_id":"w1:t1","terminal_id":"term_660109987c5811","terminal_title":"✳ Hello.txt file creation","terminal_title_stripped":"Hello.txt file creation","workspace_id":"w1"},{"agent":"claude","agent_status":"working","cwd":"/home/dev/notes","focused":false,"pane_id":"w1:p2","revision":2,"tab_id":"w1:t2","terminal_id":"term_2","terminal_title_stripped":"Claude Code","workspace_id":"w1"}],"type":"agent_list"}}
    """#

    private let notRunning = #"""
    {"id":"cli:agent:list","error":{"code":"server_not_running","message":"no herdr server is running at /home/dev/.config/herdr/sessions/xfiles/herdr.sock; run `herdr session attach xfiles` to start or attach it"}}
    """#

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

    // MARK: - Screen

    /// `herdr agent read --source visible` while Claude Code asked to write a file.
    private let writeDialog = """
     ▐▛███▛█   Claude Code v2.1.322
    ▝▜██████▀  Haiku 5.5 · Claude Ultra

    ❯ Create a file named hello.txt containing the word hi. Use the Write tool.

    ⏺ Write(hello.txt)

    ───────────────────────────────────────────────────────────────────────
     Create file
     hello.txt
    ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
      1 hi
    ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
     Do you want to create hello.txt?
     ❯ 1. Yes
       2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)
       3. No

     Esc to cancel · Tab to amend


    """

}
