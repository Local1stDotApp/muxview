import XCTest
@testable import MuxviewCore

/// Claude Code's dialogs as `herdr agent read --source visible` returned
/// them from Claude Code 2.1.337 (119 columns), sorted for the native card.
final class AgentDialogLayoutTests: XCTestCase {
    private let rule = String(repeating: "─", count: 119)
    private let dashes = String(repeating: "╌", count: 119)

    private func screen(_ lines: [String]) -> String { lines.joined(separator: "\n") }

    func testAnEditShowsItsDiffQuestionAndChoices() throws {
        let text = screen([
            "⏺ Update(Sources/Map/TileCache.swift)",
            "",
            rule,
            " Edit file",
            " Sources/Map/TileCache.swift",
            "",
            dashes,
            "  4",
            "  5  /// Keeps map tiles on disk between launches.",
            "  6  final class TileCache {",
            "  7 -    let capacity = 200 * MB",
            "  7 +    let capacity = 500 * MB",
            "  8      private var used = 0",
            dashes,
            "",
            " Do you want to make this edit to TileCache.swift?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session (shift+tab)",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [
            .title("Edit file", note: nil),
            .text("Sources/Map/TileCache.swift"),
            .code([
                .plain("4"),
                .plain("5  /// Keeps map tiles on disk between launches."),
                .plain("6  final class TileCache {"),
                .removed("7 -    let capacity = 200 * MB"),
                .added("7 +    let capacity = 500 * MB"),
                .plain("8      private var used = 0"),
            ]),
            .question("Do you want to make this edit to TileCache.swift?"),
        ])
        XCTAssertEqual(layout.choices.map(\.label), [
            "Yes",
            "Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session",
            "No",
        ])
        XCTAssertEqual(layout.choices.map(\.key), ["1", "2", "3"])
        XCTAssertEqual(layout.choices.map(\.hint), [nil, "shift+tab", nil])
        XCTAssertEqual(layout.choices.map(\.marked), [true, false, false])
        XCTAssertEqual(layout.footer, "Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt")
        XCTAssertEqual(layout.keys(for: layout.choices[1]), ["2"])
    }

    func testABashCommandKeepsItsDescriptionAndTheChoiceNote() throws {
        let text = screen([
            rule,
            " Bash command",
            " Create build.log and print ok",
            "",
            dashes,
            " touch build.log && echo ok",
            dashes,
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. Yes, and always allow access to /home/dev/atlas from this project",
            "   3. Yes, and switch to auto mode · auto mode handles these prompts for you",
            "   4. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x r to report unwanted prompt",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [
            .title("Bash command", note: nil),
            .text("Create build.log and print ok"),
            .code([.plain("touch build.log && echo ok")]),
            .question("Do you want to proceed?"),
        ])
        XCTAssertEqual(layout.choices[2].label, "Yes, and switch to auto mode")
        XCTAssertEqual(layout.choices[2].note, "auto mode handles these prompts for you")
        XCTAssertEqual(layout.choices[1].label, "Yes, and always allow access to /home/dev/atlas from this project")
        XCTAssertEqual(layout.choices.count, 4)
    }

    func testAFetchTitleKeepsTheHintAtItsFarEnd() throws {
        let title = " Fetch · from the web-fetch agent" + String(repeating: " ", count: 51) + "ctrl+x r to report unwanted prompt"
        let text = screen([
            rule,
            title,
            " Claude wants to fetch content from example.com",
            "",
            dashes,
            " url: https://example.com/",
            " │ prompt: Return only the exact text content of the page's <title> element. Output nothing else.",
            dashes,
            "",
            " Do you want to allow Claude to fetch this content?",
            " ❯ 1. Yes",
            "   2. Yes, and don't ask again for example.com",
            "   3. No, and tell Claude what to do differently (esc)",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts.first, .title("Fetch · from the web-fetch agent", note: "ctrl+x r to report unwanted prompt"))
        XCTAssertEqual(layout.parts[2], .code([
            .plain("url: https://example.com/"),
            .plain("│ prompt: Return only the exact text content of the page's <title> element. Output nothing else."),
        ]))
        XCTAssertEqual(layout.choices[2].label, "No, and tell Claude what to do differently")
        XCTAssertEqual(layout.choices[2].hint, "esc")
        XCTAssertNil(layout.footer)
    }

    func testAQuestionKeepsDescriptionsAndSetsChatApart() throws {
        let text = screen([
            "⏺ Asking which size you want.",
            rule,
            " ☐ Cache size",
            "",
            "Which cache capacity should TileCache use?",
            "",
            "❯ 1. 100 MB",
            "     Smaller on-disk tile cache; less storage used, more re-downloads.",
            "  2. 500 MB",
            "     Mid-sized tile cache; the change you asked for earlier.",
            "  3. 1 GB",
            "     Largest option; most offline tiles kept, uses the most storage.",
            "  4. Type something.",
            rule,
            "  5. Chat about this",
            "",
            "Enter to select · ↑/↓ to navigate · Esc to cancel",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [.tabs("☐ Cache size"), .question("Which cache capacity should TileCache use?")])
        XCTAssertEqual(layout.choices.map(\.label), ["100 MB", "500 MB", "1 GB", "Type something.", "Chat about this"])
        XCTAssertEqual(layout.choices[0].detail, "Smaller on-disk tile cache; less storage used, more re-downloads.")
        XCTAssertNil(layout.choices[3].detail)
        XCTAssertEqual(layout.choices.map(\.setApart), [false, false, false, false, true])
        XCTAssertEqual(layout.footer, "Enter to select · ↑/↓ to navigate · Esc to cancel")
    }

    func testAMultiSelectQuestionHasBoxesAndANextEntry() throws {
        let text = screen([
            rule,
            "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →",
            "",
            "Which platforms should the tile cache support?",
            "",
            "❯ 1. [ ] iOS",
            "         Support the iOS platform.",
            "  2. [✔] Android",
            "         Support the Android platform.",
            "  3. [ ] macOS",
            "         Support the macOS platform.",
            "  4. [ ] Type something",
            "     Next",
            rule,
            "  5. Chat about this",
            "",
            "Enter to select · Tab/Arrow keys to navigate · Esc to cancel",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts.first, .tabs("←  ☒ Platforms  ☐ Eviction  ✔ Submit  →"))
        XCTAssertEqual(layout.choices.map(\.label), ["iOS", "Android", "macOS", "Type something", "Next", "Chat about this"])
        XCTAssertEqual(layout.choices.map(\.checked), [false, true, false, false, nil, nil])
        XCTAssertEqual(layout.choices.map(\.key), ["1", "2", "3", "4", nil, "5"])
        XCTAssertEqual(layout.choices[1].detail, "Support the Android platform.")
        // Next has no digit: down from the marked choice, then Enter.
        XCTAssertEqual(layout.keys(for: layout.choices[4]), ["down", "down", "down", "down", "enter"])
    }

    func testTheReviewOfAnswersKeepsItsList() throws {
        let text = screen([
            rule,
            "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →",
            "",
            "Review your answers",
            "",
            "⚠ Some questions are unanswered",
            "",
            " ● Which platforms should the tile cache support?",
            "   → Android",
            "",
            "❯ 1. Submit answers",
            "  2. Cancel",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [
            .tabs("←  ☒ Platforms  ☐ Eviction  ✔ Submit  →"),
            .title("Review your answers", note: nil),
            .text("⚠ Some questions are unanswered"),
            .text("● Which platforms should the tile cache support?\n→ Android"),
        ])
        XCTAssertEqual(layout.choices.map(\.label), ["Submit answers", "Cancel"])
    }

    func testAPlanApprovalKeepsTheFeedbackLineUnderItsChoice() throws {
        let inner = "  " + String(repeating: "─", count: 115)
        let text = screen([
            "  ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            "",
            inner,
            "   Would you like to proceed?",
            "",
            "   ❯ 1. Yes, and use auto mode",
            "     2. Yes, manually approve edits",
            "     3. Tell Claude what to change",
            "        shift+tab to approve with this feedback",
            "",
            "   ctrl+g to edit in VS Code · ~/…/plan-making-the-tilecache-configurable.md",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [.question("Would you like to proceed?")])
        XCTAssertEqual(layout.choices.map(\.label), ["Yes, and use auto mode", "Yes, manually approve edits", "Tell Claude what to change"])
        XCTAssertEqual(layout.choices[2].detail, "shift+tab to approve with this feedback")
        XCTAssertEqual(layout.footer, "ctrl+g to edit in VS Code · ~/…/plan-making-the-tilecache-configurable.md")
    }

    func testALabelTheTerminalWrappedStaysOneLabel() throws {
        // 73 columns: the accept-edits choice wraps under itself.
        let narrow = String(repeating: "─", count: 73)
        let text = screen([
            narrow,
            " Create file",
            " hello.txt",
            String(repeating: "╌", count: 73),
            "  1 hi",
            String(repeating: "╌", count: 73),
            " Do you want to create hello.txt?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits (auto-approve file edits and common",
            "      file commands) for this session (shift+tab)",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.choices[1].label,
                       "Yes, and switch to accept edits (auto-approve file edits and common file commands) for this session")
        XCTAssertEqual(layout.choices[1].hint, "shift+tab")
        XCTAssertNil(layout.choices[1].detail)
        XCTAssertEqual(layout.parts, [
            .title("Create file", note: nil),
            .text("hello.txt"),
            .code([.plain("1 hi")]),
            .question("Do you want to create hello.txt?"),
        ])
    }

    func testATallBashCommandWhoseTopScrolledOffKeepsItsWarning() throws {
        let text = screen([
            "   │ out = {}",
            "   │ for name in names:",
            "   │     time.sleep(1.0)",
            "   │ rm -f $D/*.png $D/*.mp4",
            " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            "   Dangerous rm operation on possibly-empty variable path: $D/*.png in",
            "   `rm -f $D/*.png $D/*.mp4` (rewrite it as \"${D:?}\"/*.png or use a",
            "   literal path)",
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [
            // The gutter the terminal draws down the command is left to the card's block.
            .code([
                .plain("out = {}"), .plain("for name in names:"), .plain("    time.sleep(1.0)"),
                .plain("rm -f $D/*.png $D/*.mp4"),
            ]),
            .text("Dangerous rm operation on possibly-empty variable path: $D/*.png in `rm -f $D/*.png $D/*.mp4` (rewrite it as \"${D:?}\"/*.png or use a literal path)"),
            .question("Do you want to proceed?"),
        ])
        XCTAssertEqual(layout.choices.map(\.label), ["Yes", "No"])
    }

    func testDialogsWithoutNumberedChoicesKeepTheTerminalCard() {
        // The folder trust question numbers nothing; the arrows pick there.
        let trust = screen([
            rule,
            " Accessing workspace:",
            "",
            " /home/dev/atlas",
            "",
            " Claude Code'll be able to read, edit, and execute files here.",
            "",
            " ❯ No, exit",
            "   Yes, I trust this folder",
            "",
            " Enter to confirm · Esc to cancel",
        ])
        XCTAssertNil(AgentDialogLayout.claude(screen: trust))
        // Numbers out of order: something else is on screen.
        XCTAssertNil(AgentDialogLayout.claude(screen: screen([rule, " Pick", " ❯ 2. Two", "   3. Three"])))
        XCTAssertNil(AgentDialogLayout.claude(screen: screen([rule, " Esc to interrupt"])))
    }

    func testEveryLineOfTheDialogLandsInTheLayout() throws {
        // Nothing the terminal shows is dropped: each word is in a part, a choice or the footer.
        let text = screen([
            rule, " Bash command", " Create build.log and print ok", "", dashes, " touch build.log && echo ok", dashes, "",
            " Do you want to proceed?", " ❯ 1. Yes", "   2. Yes, and switch to auto mode · auto mode handles these prompts for you",
            "   3. No, and tell Claude what to do differently (esc)", "", " Esc to cancel · Tab to amend",
        ])
        assertEveryWordLands(text)
    }

    // MARK: - Older versions' layouts

    /// The stand-in `claude` of the agent fixture draws the dialogs of
    /// Claude Code versions before 2.1.33x (the App Store frame is taken from
    /// it): a diff without dashed lines around it, one dashed line under a
    /// long diff, and a gutter (│) down a command and a question.
    private let oldRule = String(repeating: "─", count: 72)

    func testAnOlderEditWithoutDashedLinesSortsItsTitleDiffAndQuestion() throws {
        let edit = screen([
            "⏺ Update(Sources/Map/TileCache.swift)", "", oldRule,
            " Edit file",
            " Sources/Map/TileCache.swift",
            "  12 -  let capacity = 200 * MB",
            "  12 +  let capacity = 500 * MB",
            " Do you want to make this edit to TileCache.swift?",
            " ❯ 1. Yes",
            "   2. Yes, allow all edits during this session (shift+tab)",
            "   3. No, and tell Claude what to do differently (esc)",
            "",
            " Enter to confirm · Esc to cancel",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: edit))
        XCTAssertEqual(layout.parts, [
            .title("Edit file", note: nil),
            .text("Sources/Map/TileCache.swift"),
            .code([.removed("12 -  let capacity = 200 * MB"), .added("12 +  let capacity = 500 * MB")]),
            .question("Do you want to make this edit to TileCache.swift?"),
        ])
        XCTAssertEqual(layout.choices.map(\.label), [
            "Yes", "Yes, allow all edits during this session", "No, and tell Claude what to do differently",
        ])
        XCTAssertEqual(layout.choices.map(\.hint), [nil, "shift+tab", "esc"])
        XCTAssertEqual(layout.footer, "Enter to confirm · Esc to cancel")
        assertEveryWordLands(edit)

        let create = screen([
            oldRule, " Create file", " hello.txt", "  1 hi", " Do you want to create hello.txt?",
            " ❯ 1. Yes", "   2. Yes, and switch to accept edits for this session", "   3. No", "",
            " Enter to confirm · Esc to cancel",
        ])
        XCTAssertEqual(try XCTUnwrap(AgentDialogLayout.claude(screen: create)).parts, [
            .title("Create file", note: nil), .text("hello.txt"), .code([.plain("1 hi")]),
            .question("Do you want to create hello.txt?"),
        ])
        assertEveryWordLands(create)
    }

    func testAnOlderLongDiffWithOneDashedLineKeepsItsTitleOutOfTheCode() throws {
        let text = screen([
            oldRule,
            " Overwrite file",
            " src/theme/tokens.ts",
            "  29 +  export const surface29 = { light: \"#f4f1ea\" };",
            "  30 +  export const surface30 = { light: \"#f4f1ea\" };",
            " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            " Do you want to overwrite tokens.ts?",
            " ❯ 1. Yes",
            "   2. Yes, and switch to accept edits for this session (shift+tab)",
            "   3. No",
            "",
            " Esc to cancel · Tab to amend",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [
            .title("Overwrite file", note: nil),
            .text("src/theme/tokens.ts"),
            .code([
                .added("29 +  export const surface29 = { light: \"#f4f1ea\" };"),
                .added("30 +  export const surface30 = { light: \"#f4f1ea\" };"),
            ]),
            .question("Do you want to overwrite tokens.ts?"),
        ])
        assertEveryWordLands(text)
    }

    func testAnOlderTallCommandKeepsItsDescriptionApartFromItsWarning() throws {
        // Its rule and title scrolled off; the gutter marks where the command ends.
        let text = screen([
            "   │ shot(\"frame-29\", wait=1.0)   # walk step 29 of 30",
            "   │ shot(\"frame-30\", wait=1.0)   # walk step 30 of 30",
            "   │ EOF",
            "   │ rm -f $D/*.png $D/*.mp4",
            "   Clear the old shots and take new ones",
            " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
            "   Dangerous rm operation on possibly-empty variable path: $D/*.png in",
            "   `rm -f $D/*.png $D/*.mp4` (rewrite it as \"${D:?}\"/*.png or use a",
            "   literal path)",
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. No",
            "",
            " Esc to cancel · Tab to amend · ctrl+x ctrl+k twice to stop background …",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [
            .code([
                .plain("shot(\"frame-29\", wait=1.0)   # walk step 29 of 30"),
                .plain("shot(\"frame-30\", wait=1.0)   # walk step 30 of 30"),
                .plain("EOF"),
                .plain("rm -f $D/*.png $D/*.mp4"),
            ]),
            .text("Clear the old shots and take new ones"),
            .text("Dangerous rm operation on possibly-empty variable path: $D/*.png in `rm -f $D/*.png $D/*.mp4` (rewrite it as \"${D:?}\"/*.png or use a literal path)"),
            .question("Do you want to proceed?"),
        ])
        assertEveryWordLands(text)
    }

    func testAScrolledCommandWithoutAGutterIsAllCode() throws {
        // Today's versions draw no gutter: with the top gone, a line that
        // starts with a digit is still the command's.
        let text = screen([
            "  print(sum(range(10)))",
            "  10 * 2",
            "  EOF",
            dashes,
            "",
            " Do you want to proceed?",
            " ❯ 1. Yes",
            "   2. No",
        ])
        XCTAssertEqual(try XCTUnwrap(AgentDialogLayout.claude(screen: text)).parts, [
            .code([.plain("print(sum(range(10)))"), .plain("10 * 2"), .plain("EOF")]),
            .question("Do you want to proceed?"),
        ])
    }

    func testAnOlderQuestionBehindAGutterIsTheQuestion() throws {
        let text = screen([
            oldRule,
            " ☐ Logo source",
            "",
            "│ Where should the rows get their logos? (Every option keeps",
            "│ today's generic icons as the fallback.)",
            "",
            "❯ 1. Server first, then web (Recommended)",
            "     Read from the server; if missing, download and cache it.",
            "  2. Only from the server",
            "     Use a logo only if that server has one, never go online.",
            "  3. Type something.",
            oldRule,
            "  4. Chat about this",
            "",
            "Enter to select · ↑/↓ to navigate · Esc to cancel",
        ])
        let layout = try XCTUnwrap(AgentDialogLayout.claude(screen: text))
        XCTAssertEqual(layout.parts, [
            .tabs("☐ Logo source"),
            .question("Where should the rows get their logos? (Every option keeps today's generic icons as the fallback.)"),
        ])
        XCTAssertEqual(layout.choices.map(\.setApart), [false, false, false, true])
        assertEveryWordLands(text)
    }

    /// Nothing the terminal shows is dropped: each word is in a part, a
    /// choice or the footer. The marker, the gutter and choice numbers are
    /// drawn by the card itself.
    private func assertEveryWordLands(_ text: String, file: StaticString = #filePath, line: UInt = #line) {
        guard let layout = AgentDialogLayout.claude(screen: text) else {
            return XCTFail("no layout", file: file, line: line)
        }
        var shown: [String] = []
        for part in layout.parts {
            switch part {
            case .tabs(let words), .text(let words), .question(let words): shown.append(words)
            case .title(let words, let note): shown.append(words); shown.append(note ?? "")
            case .code(let lines): shown += lines.map(\.text)
            }
        }
        for choice in layout.choices {
            shown += [choice.key ?? "", choice.label, choice.note ?? "", choice.hint ?? "", choice.detail ?? ""]
        }
        shown.append(layout.footer ?? "")
        let words = Set(shown.joined(separator: " ").split(whereSeparator: { $0.isWhitespace || $0 == "(" || $0 == ")" }).map(String.init))
        let wanted = AgentScreenText.dialog(fromScreen: text)
            .split(whereSeparator: { $0.isWhitespace || $0 == "(" || $0 == ")" || $0 == "❯" || $0 == "│" })
            .map(String.init)
            .filter { !$0.hasSuffix(".") || Int($0.dropLast()) == nil }
        for word in wanted { XCTAssertTrue(words.contains(word), "\(word) is missing", file: file, line: line) }
    }
}
