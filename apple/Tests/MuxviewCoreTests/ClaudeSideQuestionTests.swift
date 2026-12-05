import XCTest
@testable import MuxviewCore

/// Claude Code 2.1.329's `/btw` panel, as `herdr agent read --source visible`
/// printed it on 2026-11-20 (119 columns).
final class ClaudeSideQuestionTests: XCTestCase {
    private let edge = String(repeating: "▔", count: 119)
    private let rule = String(repeating: "─", count: 119)

    /// Asked while a turn runs: the working line stays over the panel.
    private var duringTurn: String {
        [
            "❯ Run the shell command: sleep 25 && echo done. Then say ok.",
            "  Ran 2 shell commands · 1 failed",
            "",
            "⏺ Waiting for background work…",
            "",
            "· Combobulating… (13s · ↓ 307 tokens)",
            "  ⎿  Tip: Use git worktrees to run multiple Claude sessions in parallel.",
            "",
            edge,
            "  /btw which of those is the oldest, in one sentence?",
            "  /btw what does the sleep command do, briefly?",
            "",
            "    sleep pauses for the number of seconds you give it, so sleep 25 && echo done waits 25 seconds and then prints",
            "    \"done\". When I tried to run it earlier, the harness blocked it because it doesn't allow plain foreground sleeps,",
            "    so nothing was printed.",
            "",
            "  ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close",
            "",
        ].joined(separator: "\n")
    }

    func testReadsTheQuestionsTheAnswerAndTheKeys() throws {
        let side = try XCTUnwrap(ClaudeScreens.sideQuestion(screen: duringTurn))
        XCTAssertEqual(side.question, "what does the sleep command do, briefly?")
        // The terminal's line breaks are undone; a phone wraps it to its own width.
        XCTAssertEqual(
            side.answer,
            "sleep pauses for the number of seconds you give it, so sleep 25 && echo done waits 25 seconds and then prints"
                + " \"done\". When I tried to run it earlier, the harness blocked it because it doesn't allow plain foreground sleeps,"
                + " so nothing was printed."
        )
        XCTAssertFalse(side.scrolls)
        XCTAssertEqual(side.keys.map(\.label), ["⇧←", "⇧→", "c", "f", "x", "esc"])
        XCTAssertEqual(side.keys.map(\.key), ["shift+left", "shift+right", ClaudeScreens.SideQuestion.copyKey, "f", "x", "esc"])
        XCTAssertEqual(side.keys.map(\.action), ["browse", "browse", "copy", "fork", "clear history", "close"])
        XCTAssertEqual(side.text, """
        /btw which of those is the oldest, in one sentence?
        /btw what does the sleep command do, briefly?

        \(side.answer)

        ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close
        """)
    }

    func testTheWorkingLineStaysReadableOverThePanel() throws {
        let activity = try XCTUnwrap(ClaudeScreens.activity(screen: duringTurn))
        XCTAssertEqual(activity.verb, "· Combobulating…")
        XCTAssertEqual(activity.elapsed, 13)
        XCTAssertEqual(activity.notes, ["⎿  Tip: Use git worktrees to run multiple Claude sessions in parallel."])
        // An answer that numbers things is not a question waiting on a choice.
        XCTAssertNil(ClaudeScreens.question(screen: duringTurn))
    }

    func testWhileItIsAnswered() throws {
        let screen = [
            "✻ Baked for 5s · done 9:13 AM",
            edge,
            "  /btw which of those is the oldest, in one sentence?",
            "",
            "    ✳ Answering…",
            "",
            "  ⇧←/→ to browse · x to clear history · Esc to close",
        ].joined(separator: "\n")
        let side = try XCTUnwrap(ClaudeScreens.sideQuestion(screen: screen))
        XCTAssertEqual(side.answer, "")
        XCTAssertTrue(side.text.contains("✳ Answering…"))
        XCTAssertEqual(side.keys.map(\.key), ["shift+left", "shift+right", "x", "esc"])
        // No working line: the turn before it ended.
        XCTAssertNil(ClaudeScreens.activity(screen: screen))
    }

    func testALongAnswerScrollsInItsBox() throws {
        var lines = [edge, "  (+1 earlier /btw)", "  /btw what does the sleep command do, briefly?",
                     "  /btw list the numbers 1 to 60, one per line, each followed by its square", ""]
        for number in 7...30 {
            var line = "    \(number) — \(number * number)"
            if number == 7 { line += String(repeating: " ", count: 116 - line.count) + "↑" }
            if number == 30 { line += String(repeating: " ", count: 116 - line.count) + "↓" }
            lines.append(line)
        }
        lines += ["", "  ↑/↓ to scroll · ⇧←/→ to browse · c to copy · f to fork · x to clear history · Esc to close"]
        let side = try XCTUnwrap(ClaudeScreens.sideQuestion(screen: lines.joined(separator: "\n")))
        XCTAssertTrue(side.scrolls)
        // Its own lines stay, without the box's scroll marks.
        XCTAssertEqual(side.answer.split(separator: "\n").first, "7 — 49")
        XCTAssertEqual(side.answer.split(separator: "\n").last, "30 — 900")
        XCTAssertTrue(side.text.hasPrefix("(+1 earlier /btw)\n/btw what does"))
        // Part of an answer is not copied from here; ↑/↓ read on, as at the desk.
        XCTAssertEqual(side.keys.map(\.label), ["↑", "↓", "⇧←", "⇧→", "f", "x", "esc"])
    }

    func testListsAndWideTextKeepTheirLines() {
        let lines = [
            "    Steps:",
            "    1. Open the panel",
            "    2. Read the answer",
            "    灯塔在挪威南端，最早在一六五五年点亮，是挪威最",
            "    古老的灯塔。",
        ]
        // A 47-column box holds 23 wide characters (46 columns); the next one did not fit.
        XCTAssertEqual(
            ClaudeScreens.unwrapped(lines, columns: 52, indent: 4),
            "Steps:\n1. Open the panel\n2. Read the answer\n灯塔在挪威南端，最早在一六五五年点亮，是挪威最古老的灯塔。"
        )
        XCTAssertEqual(ClaudeScreens.displayWidth("灯塔 ok"), 7)
    }

    func testNoPanelOnAnIdleScreenOrUnderOtherPanels() {
        let idle = ["✻ Baked for 5s", rule, "❯ ", rule, "  ⏵⏵ auto mode on"].joined(separator: "\n")
        XCTAssertNil(ClaudeScreens.sideQuestion(screen: idle))
        let picker = [edge, "  Select model", "  ❯ 1. Default (recommended)", "    2. Opus 5.5"].joined(separator: "\n")
        XCTAssertNil(ClaudeScreens.sideQuestion(screen: picker))
    }

    func testTellsASideQuestionFromOtherMessages() {
        XCTAssertTrue(ClaudeScreens.isSideQuestion("/btw why?"))
        XCTAssertTrue(ClaudeScreens.isSideQuestion("  /btw what next  "))
        XCTAssertFalse(ClaudeScreens.isSideQuestion("/btwx"))
        XCTAssertFalse(ClaudeScreens.isSideQuestion("by the way /btw"))
    }
}
