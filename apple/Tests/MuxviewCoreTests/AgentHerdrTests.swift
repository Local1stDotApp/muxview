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

    /// The preset a Codex turn ran under, as its log's turn_context says.
    func testCodexPresetFromTurnContext() {
        XCTAssertEqual(AgentStartOptions.codexPreset(approval: "on-request", reviewer: "user", sandbox: "workspace-write"), AgentStartOptions.codexAsk)
        XCTAssertEqual(AgentStartOptions.codexPreset(approval: "on-request", reviewer: "auto_review", sandbox: "workspace-write"), AgentStartOptions.codexApproveForMe)
        XCTAssertEqual(AgentStartOptions.codexPreset(approval: "never", reviewer: "user", sandbox: "danger-full-access"), AgentStartOptions.codexFullAccess)
        XCTAssertEqual(AgentStartOptions.codexPreset(approval: "on-request", reviewer: nil, sandbox: "read-only"), AgentStartOptions.codexReadOnly)
        XCTAssertNil(AgentStartOptions.codexPreset(approval: "untrusted", reviewer: "user", sandbox: "workspace-write"))
        XCTAssertNil(AgentStartOptions.codexPreset(approval: nil, reviewer: nil, sandbox: nil))
    }

    func testSessionNameIsSanitized() {
        XCTAssertEqual(HerdrCLI(session: "x; rm -rf ~").session.contains(";"), false)
        XCTAssertEqual(HerdrCLI(session: "").session, "default", "Herdr's own default session, the desk's")
    }

    /// Codex 0.169's approval: no rule above it, and › marks the choice.
    func testCodexApprovalShowsFromItsLastLineWithItsKeys() {
        let screen = [
            "  >_ OpenAI Codex (v0.169.0)",
            "     ~",
            "",
            "  To get started, describe a task or try one of these commands:",
            "",
            "  /init - create an AGENTS.md file with instructions for Codex",
            "",
            "› Run curl -sI https://example.com and tell me only the HTTP status line.",
            "",
            "• I’ll run the requested HEAD request and return only its status line.",
            "",
            "• Running curl -sI https://example.com",
            "",
            "  Would you like to run the following command?",
            "",
            "  Environment: local",
            "",
            "  Reason: May I run the requested curl HEAD request outside the sandbox to access example.com?",
            "",
            "  $ curl -sI https://example.com",
            "",
            "› 1. Yes, proceed (y)",
            "  2. Yes, and don't ask again for commands that start with `curl -sI https://example.com` (p)",
            "  3. No, and tell Codex what to do differently (esc)",
            "",
            "  Press enter to confirm or esc to cancel"
        ].joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: screen)
        XCTAssertTrue(dialog.hasPrefix("• Running curl -sI https://example.com"), dialog)
        XCTAssertFalse(dialog.contains("OpenAI Codex"), dialog)
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3"])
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

    func testDialogIsWhatFollowsTheLastRule() {
        let dialog = AgentScreenText.dialog(fromScreen: writeDialog)
        XCTAssertTrue(dialog.hasPrefix(" Create file"))
        XCTAssertTrue(dialog.contains("Do you want to create hello.txt?"))
        XCTAssertTrue(dialog.hasSuffix("Esc to cancel · Tab to amend"))
        XCTAssertFalse(dialog.contains("Claude Code v2.1.322"))
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3"])
    }

    func testDialogWithoutNumbersOffersNoDigitKeys() {
        let trust = """
        ───────────────────────────────────────────────────────────────────────
         Accessing workspace:

         /home/dev/code/xfiles

         ❯ No, exit
           Yes, I trust this folder

         Enter to confirm · Esc to cancel
        """
        let dialog = AgentScreenText.dialog(fromScreen: trust)
        XCTAssertTrue(dialog.contains("Yes, I trust this folder"))
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), [])
    }

    func testLongDialogKeepsItsEnd() {
        let lines = (1...60).map { "line \($0)" }.joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: lines, maxLines: 10)
        XCTAssertEqual(dialog.split(separator: "\n").count, 10)
        XCTAssertTrue(dialog.hasSuffix("line 60"))
    }

    /// The file-creation question as Claude Code 2.1 draws it: a dashed box around the new file's text.
    func testDashedSeparatorsInsideADialogAreLeftOut() {
        let dashes = String(repeating: "╌", count: 119)
        let screen = [
            "❯ Create a file named hello.txt",
            String(repeating: "─", count: 119),
            " Create file",
            " hello.txt",
            dashes,
            "  1 hi",
            dashes,
            " Do you want to create hello.txt?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend",
        ].joined(separator: "\n")
        let dialog = AgentScreenText.dialog(fromScreen: screen)
        XCTAssertFalse(dialog.contains("╌"))
        XCTAssertTrue(dialog.contains("  1 hi"))
        XCTAssertTrue(dialog.hasPrefix(" Create file\n hello.txt\n\n  1 hi\n\n Do you want to create hello.txt?"), dialog)
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3"])
    }
}
