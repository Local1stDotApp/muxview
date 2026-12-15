import XCTest
@testable import MuxviewCore

/// Screens as `herdr agent read --source visible --format ansi` printed them
/// for Claude Code 2.1.325 on 2026-11-14, cut to the box and its footer.
final class ClaudeInputBoxTests: XCTestCase {
    private static let esc = "\u{1B}"
    private static let rule = "\(esc)[0m\(esc)[38;2;136;136;136m" + String(repeating: "─", count: 80) + "\(esc)[0m\r"
    private static let footer = [
        "  \(esc)[0m\(esc)[38;5;6mOpus 5.5\(esc)[0m\(esc)[38;2;153;153;153m \(esc)[0m\(esc)[2m\(esc)[38;2;153;153;153mxhigh │ \(esc)[0m\(esc)[38;5;4m~/code/app\(esc)[0m\r",
        "  \(esc)[0m\(esc)[38;2;255;193;7m⏵⏵ auto mode on\(esc)[0m\(esc)[38;2;153;153;153m (shift+tab to cycle)\(esc)[0m",
    ]

    private static func screen(_ box: [String], above: [String] = ["⏺ Done.\r", "\r"]) -> String {
        (above + [rule] + box + [rule] + footer).joined(separator: "\n")
    }

    func testAnEmptyBoxIsEmpty() throws {
        let box = try XCTUnwrap(ClaudeInputBox.parse(screen: Self.screen(["❯\u{00A0}\r"])))
        XCTAssertTrue(box.isEmpty)
        XCTAssertEqual(box.lines, 1)
    }

    func testTheSuggestionAFreshSessionShowsIsNotText() throws {
        let fresh = Self.screen(["❯\u{00A0}\(Self.esc)[0m\(Self.esc)[2mTry \"how does <filepath> work?\"\(Self.esc)[0m\r"])
        XCTAssertEqual(ClaudeInputBox.parse(screen: fresh)?.isEmpty, true)
        // With a client attached, the cursor sits on its first letter in reverse video.
        let focused = Self.screen(["❯\u{00A0}\(Self.esc)[7mT\(Self.esc)[0m\(Self.esc)[2mry \"fix lint errors\"\(Self.esc)[0m\r"])
        XCTAssertEqual(ClaudeInputBox.parse(screen: focused)?.isEmpty, true)
    }

    func testAStoppedMessageIsBackInTheBox() throws {
        let screen = Self.screen([
            "❯\u{00A0}Tell me a 400 word story\r",
            "    indented second line ❯ with a chevron\r",
        ])
        let box = try XCTUnwrap(ClaudeInputBox.parse(screen: screen))
        XCTAssertEqual(box.text, "Tell me a 400 word story\n  indented second line ❯ with a chevron")
        XCTAssertEqual(box.lines, 2)
        XCTAssertTrue(box.shows("Tell me a 400 word story\n  indented second line ❯ with a chevron"))
        XCTAssertFalse(box.shows("Tell me a 400 word story"))
    }

    func testAWrappedLineStillShowsWhatWasTyped() throws {
        let screen = Self.screen([
            "❯\u{00A0}This first line is long enough that the box wraps it, This first line\r",
            "  is long enough that the box wraps it,\r",
            "  Second short line\r",
            "  页面已经加载完了。为什么\r",
            "  列表滚动还是这么卡顿\r",
        ])
        let box = try XCTUnwrap(ClaudeInputBox.parse(screen: screen))
        XCTAssertEqual(box.lines, 5)
        XCTAssertTrue(box.shows(
            "This first line is long enough that the box wraps it, This first line is long enough that the box wraps it, \nSecond short line\n页面已经加载完了。为什么列表滚动还是这么卡顿"
        ))
    }

    func testWhileWorkingTheBoxIsStillThere() throws {
        let working = Self.screen(
            ["\(Self.esc)[0m\(Self.esc)[38;2;153;153;153m❯\u{00A0}\(Self.esc)[0m\r"],
            above: ["\(Self.esc)[0m\(Self.esc)[38;2;215;119;87m✢ \(Self.esc)[0m\(Self.esc)[38;2;235;159;127mNuc\(Self.esc)[0m\(Self.esc)[38;2;215;119;87mleating… \(Self.esc)[0m\r"]
        )
        XCTAssertEqual(ClaudeInputBox.parse(screen: working)?.isEmpty, true)
    }

    func testNoBoxOnADialogOrAnotherScreen() {
        let dialog = [
            Self.rule,
            " Do you want to create hello.txt?\r",
            " ❯ 1. Yes\r",
            "   2. No\r",
            "\r",
            " Enter to confirm · Esc to cancel",
        ].joined(separator: "\n")
        XCTAssertNil(ClaudeInputBox.parse(screen: dialog))
        // A question with a rule between its choices: the lines between the
        // rules are not a box.
        let question = [
            Self.rule,
            " ☐ Logo source\r",
            "❯ 1. Server first\r",
            "  5. Type something.\r",
            Self.rule,
            "  6. Chat about this",
        ].joined(separator: "\n")
        XCTAssertNil(ClaudeInputBox.parse(screen: question))
        XCTAssertNil(ClaudeInputBox.parse(screen: "user@host:~$ \r\n"))
        XCTAssertNil(ClaudeInputBox.parse(screen: ""))
    }

}
