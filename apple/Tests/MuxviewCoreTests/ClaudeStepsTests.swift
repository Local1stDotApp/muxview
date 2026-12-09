import XCTest
@testable import MuxviewCore

/// The steps Claude Code draws as under way over its working line, read off
/// a screen with its colours, as the Feishu bridge reads them
/// (feishu-bridge/src/screens/claude_screens.rs, whose cases these
/// are), and told from calls the log already holds with their result.
final class ClaudeStepsTests: XCTestCase {
    // Claude Code 2.1.333's colours, as `herdr agent read --source visible
    // --format ansi` printed them on 2026-12-01 (its dark theme): grey for a
    // step under way and for what is under any step, white for the model's
    // words, green for a finished call.
    private let grey = "\u{1B}[0m\u{1B}[38;2;153;153;153m"
    private let white = "\u{1B}[0m\u{1B}[38;2;255;255;255m"
    private let green = "\u{1B}[0m\u{1B}[38;2;78;186;101m"
    private let orange = "\u{1B}[0m\u{1B}[38;2;215;119;87m"
    private let reset = "\u{1B}[0m"
    private let bold = "\u{1B}[1m"

    /// A turn under way: what the screen shows over the working line, then
    /// the working line, the input box (60 columns) and the footer.
    private func working(_ over: [String]) -> String {
        let rule = String(repeating: "─", count: 60)
        var lines = ["\(white)● \(reset)The shots are missing; fetching them.", ""]
        lines += over
        lines += [
            "",
            "\(orange)✽\(reset) \(orange)Processing… \(reset)\(grey)(2m 5s · ↓ 9.2k tokens)\(reset)",
            "",
            "\(grey)\(rule)\(reset)",
            "❯\u{00A0}",
            "\(grey)\(rule)\(reset)",
            "  ⏵⏵ bypass permissions on (shift+tab to cycle) · esc to interrupt",
        ]
        return lines.joined(separator: "\r\n")
    }

    private func download(_ mark: String) -> [String] {
        [
            "\(grey)\(mark)\(reset)Downloading four screenshots · 6s",
            "\(grey)  ⎿  $ curl -sO https://example.com/a.png (7s)\(reset)",
            "\(grey)     (ctrl+b to run in background)\(reset)",
        ]
    }

    private let downloading = ClaudeScreens.Step(
        title: "Downloading four screenshots · 6s",
        under: ["⎿ $ curl -sO https://example.com/a.png (7s)", "(ctrl+b to run in background)"]
    )

    private var fetch: [String] {
        [
            "\(grey)● \(reset)\(bold)Fetch\(reset)(https://example.com/guide/headings)",
            "\(grey)  ⎿ \u{00A0}Fetching…\(reset)",
        ]
    }

    private let fetching = ClaudeScreens.Step(title: "Fetch(https://example.com/guide/headings)", under: ["⎿ Fetching…"])

    func testTheStepUnderWayComesOffTheScreen() throws {
        XCTAssertEqual(ClaudeScreens.steps(screen: working(download("● "))), [downloading])
        // The dot blinks: grey spaces stand where it was.
        XCTAssertEqual(ClaudeScreens.steps(screen: working(download("  "))), [downloading])
        // On macOS the dot is `⏺` (Claude Code 2.1.340), in both blinks.
        XCTAssertEqual(ClaudeScreens.steps(screen: working(download("⏺\(reset) "))), [downloading])
        XCTAssertEqual(ClaudeScreens.steps(screen: working(download(" \(reset) "))), [downloading])
        // The working line the same screen has is read as before, with the
        // step over it; the plain reading's guess under the nearest call gives way.
        let activity = try XCTUnwrap(ClaudeScreens.activity(ansiScreen: working(download("● "))))
        XCTAssertEqual(activity.line(), "✽ Processing… (2m 5s · ↓ 9.2k tokens)")
        XCTAssertEqual(activity.steps, [downloading])
        XCTAssertEqual(activity.progress, [])
    }

    /// Calls made together run side by side: each Claude Code doesn't fold
    /// is a step of its own behind its own dot, read top first.
    func testStepsSideBySideComeOffTheScreenTopFirst() {
        let both = fetch + [""] + download("● ")
        XCTAssertEqual(ClaudeScreens.steps(screen: working(both)), [fetching, downloading])
        // A message waiting to be sent stands under them.
        let queued = both + ["", "❯ and the lists too", "\(grey)  ⎿  Queued · ctrl+enter to send now\(reset)"]
        XCTAssertEqual(ClaudeScreens.steps(screen: working(queued)), [fetching, downloading])
        // Over a call that has ended, only what runs under it is read; the
        // log holds the calls made before that one.
        let finished = ["\(green)● \(reset)\(bold)Update\(reset)(notes.md)", "\(grey)  ⎿  Added 3 lines\(reset)"]
        let over = fetch + [""] + finished + [""] + download("● ")
        XCTAssertEqual(ClaudeScreens.steps(screen: working(over)), [downloading])
    }

    /// The bridge caps a step's lines and the steps for its card; the apps
    /// show all the screen has.
    func testEveryStepAndLineTheScreenShowsComesOff() {
        let suite = ["\(grey)● \(reset)Running the suite", "\(grey)  ⎿  test 1 passed\(reset)"]
            + (2...14).map { "\(grey)     test \($0) passed\(reset)" }
        XCTAssertEqual(ClaudeScreens.steps(screen: working(suite)).first?.under.count, 14)
        let agents = (1...10).flatMap { ["\(grey)● \(reset)Agent(Check part \($0))", "\(grey)  ⎿  Reading\(reset)", ""] }.dropLast()
        XCTAssertEqual(ClaudeScreens.steps(screen: working(Array(agents))).map(\.title), (1...10).map { "Agent(Check part \($0))" })
    }

    func testAMessageWaitingToBeSentStandsUnderTheStep() {
        let over = download("● ") + ["", "❯ and the fifth one too", "\(grey)  ⎿  Queued · ctrl+enter to send now\(reset)"]
        XCTAssertEqual(ClaudeScreens.steps(screen: working(over)), [downloading])
    }

    func testAStepWithNothingUnderItIsItsLine() {
        // A run of calls under way, and the advisor.
        let run = "\(grey)●\(reset) Running \(reset)\(bold)1\(reset) shell command, writing \(reset)\(bold)1\(reset) memory…"
        XCTAssertEqual(
            ClaudeScreens.steps(screen: working([run])),
            [ClaudeScreens.Step(title: "Running 1 shell command, writing 1 memory…", under: [])]
        )
        let advisor = "\(grey)●\(reset) \(reset)\(bold)Advising\(reset)\(grey) using Fable 5.2\(reset)"
        XCTAssertEqual(ClaudeScreens.steps(screen: working([advisor])).map(\.title), ["Advising using Fable 5.2"])
    }

    func testLinesTheTerminalBrokeRunOn() {
        // Broken between words: the words keep their space.
        let command = [
            "\(grey)● \(reset)Copying the shots",
            "\(grey)  ⎿  $ for shot in menu boost-tap boost-press settings; do\(reset)",
            "\(grey)     cp shots/$shot.png out/; done; ls out | wc -l; echo\(reset)",
            "\(grey)     copied…\(reset)",
        ]
        XCTAssertEqual(
            ClaudeScreens.steps(screen: working(command)).last?.under,
            ["⎿ $ for shot in menu boost-tap boost-press settings; do cp shots/$shot.png out/; done; ls out | wc -l; echo copied…"]
        )
        // A path cut at the screen's edge goes on with no space; a command
        // with line breaks of its own keeps them.
        let path = [
            "\(grey)● \(reset)Reading /tmp/shots/2026-12-01/long-press-menu-on-a-message-b",
            "  ubble.png",
            "\(grey)  ⎿  $ python3 - <<'EOF'\(reset)",
            "\(grey)     print(1)\(reset)",
        ]
        XCTAssertEqual(ClaudeScreens.steps(screen: working(path)), [ClaudeScreens.Step(
            title: "Reading /tmp/shots/2026-12-01/long-press-menu-on-a-message-bubble.png",
            under: ["⎿ $ python3 - <<'EOF'", "print(1)"]
        )])
    }

    func testWhatHasEndedIsNotAStepUnderWay() throws {
        // The model's words, a finished call, a folded run of finished
        // calls: the log holds all of them.
        let words = "\(white)● \(reset)All four are there now."
        let finished = ["\(green)● \(reset)\(bold)Update\(reset)(notes.md)", "\(grey)  ⎿  Added 3 lines\(reset)"]
        let folded = "  \(grey)Read \(reset)\(bold)\(grey)3\(reset)\(grey) files, ran \(reset)\(bold)\(grey)2\(reset)\(grey) shell commands\(reset)"
        XCTAssertEqual(ClaudeScreens.steps(screen: working([words])), [])
        XCTAssertEqual(ClaudeScreens.steps(screen: working(finished)), [])
        XCTAssertEqual(ClaudeScreens.steps(screen: working([folded])), [])
        XCTAssertEqual(ClaudeScreens.steps(screen: working([])), [])
        // At its prompt Claude Code draws no working line, and no step.
        let rule = String(repeating: "─", count: 60)
        XCTAssertEqual(ClaudeScreens.steps(screen: (download("● ") + ["", rule, "❯ ", rule]).joined(separator: "\n")), [])
        // A screen read without its colours can't tell; herdr-core keeps
        // none, and there the plain reading under the nearest call stays.
        let plain = ClaudeInputBox.plainText(screen: working(download("● ")))
        XCTAssertEqual(ClaudeScreens.steps(screen: plain), [])
        let agent = [
            "● Agent(Check the docs)",
            "  ⎿  Bash(ls docs)",
            "     +12 more tool uses (ctrl+o to expand)",
            "",
            "✻ Cooking… (1m 2s · ↓ 3.1k tokens)",
            rule,
            "❯ ",
            rule,
        ].joined(separator: "\n")
        let core = try XCTUnwrap(ClaudeScreens.activity(ansiScreen: agent))
        XCTAssertEqual(core.progress, ["⎿  Bash(ls docs)", "+12 more tool uses (ctrl+o to expand)"])
        XCTAssertEqual(core.steps, [])
    }

    // MARK: - Beside the log

    private func log(_ lines: [String]) throws -> SessionTranscript {
        try XCTUnwrap(SessionTranscript.parse(lines.joined(separator: "\n")))
    }

    private let asked = #"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Fetch the guide and the shots."}}"#
    private let fetchCall = #"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"wf1","name":"Agent","input":{"description":"Read the heading guide","subagent_type":"web-fetch","prompt":"Read https://example.com/guide/headings and list the heading rules."}}]}}"#
    private let downloadCall = #"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"curl -sO https://example.com/a.png","description":"Downloading four screenshots"}}]}}"#
    private let fetched = #"{"type":"user","toolUseResult":{"status":"completed","agentId":"a1","agentType":"web-fetch","content":[{"type":"text","text":"Headings use sentence case."}],"totalDurationMs":4100,"totalTokens":9100,"totalToolUseCount":1},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"wf1","content":[{"type":"text","text":"Headings use sentence case."}]}]}}"#
    private let downloaded = #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b1","content":""}]}}"#

    /// The log names each call, and holds which have not come back yet.
    func testTheLogKeepsWhichCallsHaveNotComeBack() throws {
        let running = try log([asked, fetchCall, downloadCall, fetched])
        XCTAssertEqual(running.entries.compactMap(\.call), ["wf1", "b1"])
        XCTAssertEqual(running.openCalls, ["b1"])
        // A call whose output was empty has come back too, though nothing shows of it.
        XCTAssertEqual(try log([asked, fetchCall, downloadCall, fetched, downloaded]).openCalls, [])
    }

    /// Claude Code 2.1.333 writes a call when it ends: while it runs, only
    /// the screen has it, and every step shows.
    func testStepsTheLogDoesNotHoldShow() throws {
        let steps = [fetching, downloading]
        XCTAssertEqual(ClaudeScreens.unlogged(steps, beside: try log([asked])), steps)
        XCTAssertEqual(ClaudeScreens.unlogged(steps, beside: nil), steps)
    }

    /// 2.1.334 and later write some calls as they start: one the log holds
    /// without its result still runs, and shows with what is under it.
    func testACallStillUnderWayShowsThoughTheLogHoldsIt() throws {
        let steps = [fetching, downloading]
        XCTAssertEqual(ClaudeScreens.unlogged(steps, beside: try log([asked, fetchCall, downloadCall])), steps)
        // The fetch came back: its step goes, the shell command's stays.
        XCTAssertEqual(ClaudeScreens.unlogged(steps, beside: try log([asked, fetchCall, downloadCall, fetched])), [downloading])
    }

    /// The terminal keeps a call that has ended drawn as its step, its dot
    /// still grey, until something follows; the conversation shows it from
    /// the log by then, so it shows once.
    func testAStepWhoseCallHasComeBackShowsOnlyInTheConversation() throws {
        let done = try log([asked, fetchCall, downloadCall, fetched, downloaded])
        XCTAssertEqual(ClaudeScreens.unlogged([downloading], beside: done), [])
        XCTAssertEqual(ClaudeScreens.unlogged([fetching], beside: done), [])
        // A step that shows nothing of the call is another one, and shows.
        let other = ClaudeScreens.Step(title: "Listing the shots", under: ["⎿ $ ls out"])
        XCTAssertEqual(ClaudeScreens.unlogged([other], beside: done), [other])
        // A call that only starts like the log's last one is a later one,
        // still running: Claude Code writes it to the log once it has ended,
        // and commands often start with a `cd` into the same folder.
        let listed = try log([
            asked,
            #"{"type":"assistant","message":{"id":"m2","role":"assistant","content":[{"type":"tool_use","id":"b2","name":"Bash","input":{"command":"cd /home/sam/projects/lighthouse-site/web && grep -rn steps src | head -30","description":"Finding where the page draws the steps"}}]}}"#,
            #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b2","content":"src/a.tsx:3: steps"}]}}"#,
        ])
        let reading = ClaudeScreens.Step(
            title: "Reading the page's working line",
            under: ["⎿ $ cd /home/sam/projects/lighthouse-site/web && sed -n 540,640p src/composer.tsx"])
        XCTAssertEqual(ClaudeScreens.unlogged([reading], beside: listed), [reading])
        // The screen cutting the call short still shows it.
        let cut = ClaudeScreens.Step(
            title: "Finding where the page draws the steps",
            under: ["⎿ $ cd /home/sam/projects/lighthouse-site/web && grep -rn st…"])
        XCTAssertEqual(ClaudeScreens.unlogged([cut], beside: listed), [])
        // Words after the call: a step under them is a later one.
        let answered = try log([asked, fetchCall, downloadCall, fetched, downloaded,
                                #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Got them; checking the sizes."}]}}"#])
        XCTAssertEqual(ClaudeScreens.unlogged([downloading], beside: answered), [downloading])
    }
}
