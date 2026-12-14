import XCTest
@testable import MuxviewCore

/// Claude Code 2.1.325's screens, as `herdr agent read --source visible`
/// printed them on 2026-11-14.
final class ClaudeScreensTests: XCTestCase {
    private let rule = String(repeating: "─", count: 80)
    private let edge = String(repeating: "▔", count: 80)

    private func idle(footer: String) -> String {
        """
         ▐▛███▛█   Claude Code v2.1.325

                                                                              ◉ xhigh · /effort
        \(rule)
        ❯\u{00A0}Try "fix lint errors"
        \(rule)
          Opus 5.5 xhigh │ ~/code/harbor │  main
          ░░░░░░░░░░░░ --% │ $0.00 │ 0m │ +0 -0
          \(footer)
        """
    }

    func testFooterNamesEachMode() {
        XCTAssertEqual(ClaudeScreens.permissionMode(screen: idle(footer: "⏵⏵ auto mode on (shift+tab to cycle) · ← 1 agent")), "auto")
        XCTAssertEqual(ClaudeScreens.permissionMode(screen: idle(footer: "⏸ manual mode on · ← 1 agent")), "default")
        XCTAssertEqual(ClaudeScreens.permissionMode(screen: idle(footer: "⏵⏵ accept edits on (shift+tab to cycle)")), "acceptEdits")
        XCTAssertEqual(ClaudeScreens.permissionMode(screen: idle(footer: "⏸ plan mode on (shift+tab to cycle)")), "plan")
        XCTAssertEqual(
            ClaudeScreens.permissionMode(screen: idle(footer: "⏵⏵ bypass permissions on (shift+tab to cycle) · ← 1 agent")),
            "bypassPermissions"
        )
        XCTAssertNil(ClaudeScreens.permissionMode(screen: idle(footer: "? for shortcuts")))
    }

    func testEffortOverTheBox() {
        XCTAssertEqual(ClaudeScreens.effortIndicator(screen: idle(footer: "⏵⏵ auto mode on")), "xhigh")
        let low = idle(footer: "⏵⏵ auto mode on").replacingOccurrences(of: "◉ xhigh · /effort", with: "○ low · /effort")
        XCTAssertEqual(ClaudeScreens.effortIndicator(screen: low), "low")
        let none = idle(footer: "⏵⏵ auto mode on").replacingOccurrences(of: "◉ xhigh · /effort", with: "")
        XCTAssertNil(ClaudeScreens.effortIndicator(screen: none))
    }

    func testFooterIsReadBelowTheBoxOnly() {
        // The words in the conversation above the box are not the footer.
        let screen = "⏺ Turn plan mode on (shift+tab to cycle) when you are ready.\n" + idle(footer: "⏸ manual mode on")
        XCTAssertEqual(ClaudeScreens.permissionMode(screen: screen), "default")
    }

    private let modelPicker = """
         ▐▛███▛█   Claude Code v2.1.325

    \(String(repeating: "▔", count: 80))
       Select model
       Switch between Claude models. Your pick becomes the default for new sessions. For other/previous model names,
       specify with --model.

         1.  Default (recommended)  Sonnet 5.5 · Efficient for routine tasks
       ❯ 2.  Opus 5.5 ✔             For complex work and everyday tasks
         3.  Fable 5.2              For your toughest challenges
         4.  Sonnet 5.5             Most efficient for simpler tasks
         5.  Haiku 5.5              Fastest for quick answers
         ▸   More models

       ◉ xHigh effort ←/→ to adjust

       Enter to set as default · s to use this session only · Esc to cancel
    """

    func testModelPickerRows() throws {
        let picker = try XCTUnwrap(ClaudeScreens.modelPicker(screen: modelPicker))
        XCTAssertEqual(picker.rows.map(\.label), ["Default (recommended)", "Opus 5.5", "Fable 5.2", "Sonnet 5.5", "Haiku 5.5"])
        XCTAssertEqual(picker.rows.map(\.isCurrent), [false, true, false, false, false])
        XCTAssertEqual(picker.cursor, 1)
        XCTAssertTrue(picker.offersSessionOnly)
        XCTAssertEqual(picker.effort, "xhigh")
        let medium = try XCTUnwrap(ClaudeScreens.modelPicker(screen: modelPicker.replacingOccurrences(
            of: "◉ xHigh effort ←/→ to adjust", with: "◐ Medium effort (default) ←/→ to adjust"
        )))
        XCTAssertEqual(medium.effort, "medium")
        XCTAssertEqual(picker.index(ofModel: "sonnet"), 3, "the named row, not Default, which mentions Sonnet")
        XCTAssertEqual(picker.index(ofModel: "fable"), 2)
        XCTAssertNil(picker.index(ofModel: "opusplan"))
        XCTAssertEqual(ClaudeScreens.moves(from: 1, to: 3, back: "up", forward: "down"), ["down", "down"])
        XCTAssertEqual(ClaudeScreens.moves(from: 3, to: 1, back: "up", forward: "down"), ["up", "up"])
    }

    func testNoPickerOnAnIdleScreen() {
        XCTAssertNil(ClaudeScreens.modelPicker(screen: idle(footer: "⏵⏵ auto mode on")))
        XCTAssertNil(ClaudeScreens.effortSlider(screen: idle(footer: "⏵⏵ auto mode on")))
        XCTAssertNil(ClaudeScreens.question(screen: idle(footer: "⏵⏵ auto mode on")))
    }

    private func slider(markAt column: Int?) -> String {
        let track = column.map { String(repeating: " ", count: 29) + String(repeating: "─", count: $0 - 29) + "▲" + String(repeating: "─", count: 70 - $0) }
            ?? String(repeating: " ", count: 29) + String(repeating: "─", count: 42)
        return """
        \(String(repeating: "▔", count: 60)) ○ low · /effort ▔
           Effort

                                     Faster                             Smarter
        \(track)      Ultracode  off
                                     low     medium     high     xhigh      max      Tab to toggle

                                            ~0.9x the estimated cost of medium (the default)


           ←/→ to adjust · Enter to confirm · s for this session only · Esc to cancel
        """
    }

    func testEffortSliderReadsTheMark() throws {
        let low = try XCTUnwrap(ClaudeScreens.effortSlider(screen: slider(markAt: 30)))
        XCTAssertEqual(low.levels, ["low", "medium", "high", "xhigh", "max"])
        XCTAssertEqual(low.selected, 0)
        XCTAssertTrue(low.offersSessionOnly)
        XCTAssertEqual(ClaudeScreens.effortSlider(screen: slider(markAt: 49))?.selected, 2)
        XCTAssertEqual(ClaudeScreens.effortSlider(screen: slider(markAt: 69))?.selected, 4)
        XCTAssertNil(ClaudeScreens.effortSlider(screen: slider(markAt: nil))?.selected, "automatic effort has no mark")
    }

    func testSwitchQuestion() throws {
        let screen = """
        ✻ Cogitated for 1s · done 6:16 PM

        \(edge)
           Switch model?
           Your next response will be slower and use more tokens

           This conversation is cached for the current model. Switching to Opus 5.5 means the full history gets re-read.

           ❯ 1. Yes, switch to Opus 5.5
             2. No, go back
        """
        let question = try XCTUnwrap(ClaudeScreens.question(screen: screen))
        XCTAssertEqual(question.title, "Switch model?")
        XCTAssertTrue(question.message.hasPrefix("Your next response will be slower"))
        XCTAssertTrue(question.message.hasSuffix("gets re-read."))
        XCTAssertEqual(question.choices.map(\.key), ["1", "2"])
        XCTAssertEqual(question.choices.map(\.label), ["Yes, switch to Opus 5.5", "No, go back"])
        XCTAssertNil(ClaudeScreens.question(screen: modelPicker), "the picker asks nothing")
    }

    func testBackgroundWorkUnderTheFooter() throws {
        let screen = """
        ✻ Crunched for 11s · done 8:10 PM · 2 shells still running

        \(rule)
        ❯ is the sleep 150 finished yet
        \(rule)
          Sonnet 5.5 low │ /private/tmp/claude-501/xf9proj
          ░░░░░░░░░░░░ 6% │ 7d 7% ↻6d0h │ $0.79 │ 91m │ +0 -0
          ⏵⏵ bypass permissions on · 2 shells · ← 1 agent

          ⏺ main
          ◯ general-purpose  Run sleep 120                                                                6s · ↓ 31.2k tokens
        """
        let work = try XCTUnwrap(ClaudeScreens.background(screen: screen))
        XCTAssertEqual(work.shells, 2)
        XCTAssertEqual(work.agents, [.init(name: "general-purpose", activity: "Run sleep 120", elapsed: "6s")])
        XCTAssertEqual(work.count, 3)
        XCTAssertEqual(ClaudeScreens.background(screen: idle(footer: "⏵⏵ auto mode on (shift+tab to cycle) · ← 1 agent")), ClaudeScreens.Background.none)
        XCTAssertEqual(ClaudeScreens.background(screen: idle(footer: "⏸ plan mode on · 1 active shell"))?.shells, 1)
        XCTAssertNil(ClaudeScreens.background(screen: modelPicker), "no input box: a menu is up")
        XCTAssertEqual(
            HerdrReply.screenBottoms("banner\nxf-screen default/w1:p1\n\(screen)\nxf-screen default/w1:p2\n{\"error\":{\"code\":\"agent_not_found\"}}\nxf-done\n").keys.sorted(),
            ["default/w1:p1"], "a failed read is left out"
        )
    }

    func testCycleHasEveryModeTheMenuOffers() {
        XCTAssertEqual(Set(ClaudeScreens.modeCycle), Set(AgentStartOptions.modes))
    }
    /// The working line is on the screen only (2.1.327, read off a live pane).
    func testTheWorkingLineOverTheBoxIsReadAsTheTerminalShowsIt() throws {
        let rule = String(repeating: "─", count: 60)
        let screen = [
            "● Reading the log.",
            "",
            "✽ Processing… (25m 7s · ↓ 105.6k tokens · thinking with xhigh effort)",
            "  ⎿  Tip: Use /rewind to go back to an earlier point",
            "                                   Update available · run mise upgrade claude",
            rule,
            "❯ ",
            rule,
            "  ⏵⏵ bypass permissions on · 1 shell · esc to interrupt · ↓ to manage",
        ].joined(separator: "\n")
        let activity = try XCTUnwrap(ClaudeScreens.activity(screen: screen))
        XCTAssertEqual(activity.verb, "✽ Processing…")
        XCTAssertEqual(activity.elapsed, 25 * 60 + 7)
        XCTAssertEqual(activity.details, ["↓ 105.6k tokens", "thinking with xhigh effort"])
        XCTAssertEqual(activity.notes, ["⎿  Tip: Use /rewind to go back to an earlier point", "Update available · run mise upgrade claude"])
        XCTAssertEqual(activity.line(), "✽ Processing… (25m 7s · ↓ 105.6k tokens · thinking with xhigh effort)")
        // It ticks on between reads, as the terminal's does.
        XCTAssertEqual(activity.line(after: 55), "✽ Processing… (26m 2s · ↓ 105.6k tokens · thinking with xhigh effort)")

        // A turn's end line is not a working line, nor is an answer further up.
        let idle = ["✻ Worked for 5s · done 6:06 PM", rule, "❯ ", rule].joined(separator: "\n")
        XCTAssertNil(ClaudeScreens.activity(screen: idle))
        XCTAssertEqual(ClaudeScreens.seconds("1h 2m 5s"), 3725)
        XCTAssertNil(ClaudeScreens.seconds("↓ 9.2k tokens"))

        // What the terminal draws under the call in progress shows with it;
        // what is around the box shows when the title is tapped.
        let running = [
            "● Agent(Check the docs)",
            "  ⎿  Bash(ls docs)",
            "     Read(docs/api.md)",
            "     +12 more tool uses (ctrl+o to expand)",
            "",
            "✻ Cooking… (1m 2s · ↓ 3.1k tokens)",
            "                                   Update available · run mise upgrade claude",
            rule,
            "❯ ",
            rule,
            "  Opus 5.5 xhigh │ ~/Work/app │  main",
            "  ⏵⏵ bypass permissions on · 1 shell · ↓ to manage",
            "",
            "  ◯ general-purpose  Reading the docs      16m 41s · ↓ 229.7k tokens",
        ].joined(separator: "\n")
        let inFlight = try XCTUnwrap(ClaudeScreens.activity(screen: running))
        XCTAssertEqual(inFlight.progress, ["⎿  Bash(ls docs)", "Read(docs/api.md)", "+12 more tool uses (ctrl+o to expand)"])
        XCTAssertEqual(activity.progress, [], "an answer over the working line is not a call in progress")
        XCTAssertEqual(ClaudeScreens.statusLines(screen: running), [
            "Update available · run mise upgrade claude",
            "  Opus 5.5 xhigh │ ~/Work/app │  main",
            "  ⏵⏵ bypass permissions on · 1 shell · ↓ to manage",
            "  ◯ general-purpose  Reading the docs      16m 41s · ↓ 229.7k tokens",
        ])
        XCTAssertNil(ClaudeScreens.statusLines(screen: "Do you want to proceed?\n ❯ 1. Yes"))

        // Codex's status line, with what it thinks about in place of "Working".
        let codex = ["• Reading the change log (1m 05s • esc to interrupt) · 2 background terminals", "", "› Ask Codex", "  gpt-5.6 high · 80% context left"].joined(separator: "\n")
        let working = try XCTUnwrap(CodexScreens.activity(screen: codex))
        XCTAssertEqual(working.verb, "• Reading the change log")
        XCTAssertEqual(working.line(), "• Reading the change log (1m 05s • esc to interrupt) · 2 background terminals")
        XCTAssertEqual(working.line(after: 3600), "• Reading the change log (1h 01m 05s • esc to interrupt) · 2 background terminals")
        XCTAssertNil(CodexScreens.activity(screen: "› Ask Codex\n  gpt-5.6 high · 80% context left"))
        XCTAssertEqual(CodexScreens.statusLines(screen: "• Done.\n\n› Ask Codex\n\n  gpt-5.6 high · 80% context left · ~/app\n  Pursuing goal (12m)"),
                       ["gpt-5.6 high · 80% context left · ~/app", "Pursuing goal (12m)"])
    }
}

final class TranscriptSearchTests: XCTestCase {
    private let transcript = SessionTranscript(
        agent: .claudeCode,
        title: "Fix the Crash",
        entries: [
            .init(kind: .user, text: "Why does the app crash on launch?"),
            .init(kind: .tool(name: "Bash"), text: "grep -rn crash Sources"),
            .init(kind: .toolResult(failed: false), text: "Sources/App.swift:12: // crash here, CRASH there"),
            .init(kind: .assistant, text: "The **crash** comes from a force unwrap."),
            .init(kind: .compacted(automatic: true), text: "Summary: we fixed the crash."),
            .init(kind: .user, text: "Thanks"),
        ]
    )

    func testFindsEveryPlaceInReadingOrder() {
        let matches = TranscriptSearch.matches(of: "crash", in: transcript, outgoing: ["Any other crash?"])
        XCTAssertEqual(matches.map(\.place), [
            .title, .entry(0), .entry(1), .entry(2), .entry(2), .entry(3), .entry(4), .outgoing(0),
        ])
        XCTAssertEqual(matches.filter { $0.place == .entry(2) }.map(\.occurrence), [0, 1])
    }

    func testIgnoresCaseAccentsAndWidth() {
        XCTAssertEqual(TranscriptSearch.count(of: "CAFE", in: "café, Café, ｃａｆｅ"), 3)
        XCTAssertEqual(TranscriptSearch.count(of: "  bash ", in: "Bash  ls"), 1, "the query is trimmed")
        XCTAssertTrue(TranscriptSearch.matches(of: "   ", in: transcript).isEmpty)
    }

    func testToolCallsAreSearchedByNameAndArgument() {
        XCTAssertEqual(TranscriptSearch.matches(of: "bash", in: transcript).map(\.place), [.entry(1)])
        XCTAssertEqual(TranscriptSearch.text(of: .init(kind: .tool(name: "Read"), text: "")), "Read")
    }

    func testStartsNearWhatIsOnScreenAndWraps() {
        let matches = TranscriptSearch.matches(of: "crash", in: transcript)
        XCTAssertEqual(TranscriptSearch.startIndex(in: matches, near: nil), matches.count - 1, "at the end: the newest")
        XCTAssertEqual(TranscriptSearch.startIndex(in: matches, near: .entry(2)), 4, "the last match at or before the place")
        XCTAssertEqual(TranscriptSearch.startIndex(in: matches, near: .title), 0)
        XCTAssertNil(TranscriptSearch.startIndex(in: [], near: nil))
        XCTAssertEqual(TranscriptSearch.step(0, by: -1, count: 5), 4)
        XCTAssertEqual(TranscriptSearch.step(4, by: 1, count: 5), 0)
    }

    func testRangesForHighlighting() {
        let ranges = TranscriptSearch.ranges(of: "ab", in: "abab xAB" as NSString)
        XCTAssertEqual(ranges.map(\.location), [0, 2, 6])
    }

    /// The samples in spec/find/cases.json, which Android, the Rust core and the web page run too.
    func testSharedSamples() throws {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("spec/find/cases.json")
        let spec = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
        for sample in try XCTUnwrap(spec["cases"] as? [[String: Any]]) {
            let name = try XCTUnwrap(sample["name"] as? String)
            let needle = try XCTUnwrap(sample["needle"] as? String)
            let text = try XCTUnwrap(sample["text"] as? String)
            let ranges = try XCTUnwrap(sample["ranges"] as? [[Int]])
            XCTAssertEqual(TranscriptSearch.ranges(of: needle, in: text as NSString).map { [$0.location, NSMaxRange($0)] }, ranges, name)
            XCTAssertEqual(TranscriptSearch.count(of: needle, in: text), ranges.count, name)
            let titled = SessionTranscript(agent: .claudeCode, title: text, entries: [])
            XCTAssertEqual(TranscriptSearch.matches(of: needle, in: titled).count, ranges.count, name)
        }
    }
}

final class SessionTranscriptBackgroundTests: XCTestCase {
    /// Lines shaped as Claude Code 2.1.325 writes them.
    private func line(_ object: [String: Any]) -> String {
        String(decoding: try! JSONSerialization.data(withJSONObject: object), as: UTF8.self)
    }

    func testBackgroundWorkOpensAndReportsBack() throws {
        let lines = [
            line(["type": "user", "uuid": "u1", "parentUuid": NSNull(), "message": ["role": "user", "content": "Run the tests and check the docs"]]),
            line(["type": "assistant", "uuid": "a1", "message": ["role": "assistant", "model": "claude-opus-5-5", "content": [
                ["type": "tool_use", "id": "toolu_1", "name": "Bash", "input": ["command": "swift test", "description": "Run the tests", "run_in_background": true]],
                ["type": "tool_use", "id": "toolu_2", "name": "Agent", "input": ["description": "Check the docs", "prompt": "…", "run_in_background": true]],
            ]]]),
            line(["type": "user", "uuid": "r1", "toolUseResult": ["stdout": "", "backgroundTaskId": "bk1"], "message": ["role": "user", "content": [
                ["type": "tool_result", "tool_use_id": "toolu_1", "content": "Command running in background with ID: bk1."],
            ]]]),
            line(["type": "user", "uuid": "r2", "toolUseResult": ["isAsync": true, "status": "async_launched", "agentId": "ag1", "description": "Check the docs"],
                  "message": ["role": "user", "content": [["type": "tool_result", "tool_use_id": "toolu_2", "content": "Async agent launched successfully."]]]]),
        ]
        let started = try XCTUnwrap(SessionTranscript.parse(lines.joined(separator: "\n")))
        XCTAssertEqual(started.background, [
            .init(id: "bk1", kind: .shell, title: "Run the tests"),
            .init(id: "ag1", kind: .agent, title: "Check the docs"),
        ])

        let notice = "<task-notification>\n<task-id>bk1</task-id>\n<tool-use-id>toolu_1</tool-use-id>\n<status>completed</status>\n<summary>Background command \"Run the tests\" completed (exit code 0)</summary>\n</task-notification>"
        let reported = lines + [
            line(["type": "user", "uuid": "n1", "parentUuid": "r2", "origin": ["kind": "task-notification"], "message": ["role": "user", "content": notice]]),
            line(["type": "attachment", "attachment": ["type": "queued_command", "origin": ["kind": "task-notification"], "commandMode": "task-notification",
                  "prompt": "<task-notification>\n<task-id>ag1</task-id>\n<status>completed</status>\n<summary>Agent \"Check the docs\" finished</summary>\n</task-notification>"]]),
        ]
        let done = try XCTUnwrap(SessionTranscript.parse(reported.joined(separator: "\n")))
        XCTAssertEqual(done.background, [])
        // Claude Code's own words, between the turns; not the person's message.
        XCTAssertEqual(done.entries.suffix(2).map(\.kind), [.note, .note])
        XCTAssertEqual(done.entries.suffix(2).map(\.text), [
            "Background command \"Run the tests\" completed (exit code 0)", "Agent \"Check the docs\" finished",
        ])
        XCTAssertFalse(done.entries.contains { $0.kind == .user && $0.text.contains("task-notification") })
        XCTAssertEqual(done.entries.filter { $0.kind == .user }.count, 1)
    }

}
