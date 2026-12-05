import XCTest
@testable import MuxviewCore

/// Codex CLI 0.169's screens, as `herdr agent read --source visible`
/// printed them on 2026-11-15 (a lab session, not anyone's own).
final class CodexScreensTests: XCTestCase {
    private let idle = #"""
    › Ask Codex to do anything

      GPT-6-Luna default · ~ · Check example.com status
      ← for agents · ? for shortcuts
    """#

    private let plan = #"""
    › Ask Codex to do anything

      GPT-6-Luna medium · ~ · Check example.com status
      ← for agents · ? for shortcuts                                                             Plan mode (⇧tab to cycle)
    """#

    private let modelList = #"""
      Select Model and Effort


    › 1. GPT-6-Luna (current)  Fast and affordable model for easier tasks.
      2. GPT-5.6-Terra         Older balanced model for straightforward work.
      3. GPT-5.6-Luna          Older fast and efficient model.

      enter select · esc back
    """#

    private let reasoning = #"""
      Select Reasoning Level for GPT-6-Luna


      1. Low                   Fast responses with lighter reasoning
      2. Medium (default)      Balances speed and reasoning depth for everyday tasks
      3. High                  Greater reasoning depth for complex problems
    › 4. Extra high (current)  Extra high reasoning depth for complex problems
      5. More reasoning…       Max consumes usage limits faster

      enter default · s session · esc back
    """#

    private let reasoningOnMore = #"""
      Select Reasoning Level for GPT-6-Luna


      1. Low                   Fast responses with lighter reasoning
      2. Medium (default)      Balances speed and reasoning depth for everyday tasks
      3. High                  Greater reasoning depth for complex problems
      4. Extra high (current)  Extra high reasoning depth for complex problems
    › 5. More reasoning…       Max consumes usage limits faster

      enter select · esc back
    """#

    private let advanced = #"""
      Advanced Reasoning
      ⚠ Consumes usage limits faster


    › 1. Max  For difficult problems when quality matters more than speed · higher usage

      enter default · s session · esc back
    """#

    private let permissions = #"""
      Update Model Permissions


    › 1. Ask for approval (current)  Read and edit workspace files and run commands, with approval required for internet
                                     access or edits outside the workspace
      2. Approve for me              Only ask for actions detected as potentially unsafe
      3. Full Access                 Use with caution: Codex can edit files outside this workspace and access the internet
                                     without approval
      4. Read Only                   Read workspace files, with approval required for edits or internet access

      enter select · esc back
    """#

    private let fullAccessQuestion = #"""
      Worked for 4s • 6:38   Exercise caution when enabling full access. This significantly
                             increases the risk of data loss, leaks, or unexpected behavior.
    • Model changed to gpt-

    • Model changed to gpt-› 1. Yes, continue anyway  Apply full access for this session
                             2. Cancel                Go back without enabling full access
    • Model changed to gpt-
                             enter select · esc back











    › Ask Codex to do anything

      GPT-6-Luna xhigh · ~ · Check example.com status
    """#

    private let otherModel = #"""
      Select Reasoning Level for GPT-5.6-Terra


      1. Low               Fast responses with lighter reasoning
    › 2. Medium (default)  Balances speed and reasoning depth for everyday tasks
      3. High              Greater reasoning depth for complex problems
      4. Extra high        Extra high reasoning depth for complex problems
      5. More reasoning…   Max and Ultra consume usage limits faster

      enter default · s session · esc back
    """#

    func testFooterNamesModelEffortAndPlan() {
        XCTAssertEqual(
            CodexScreens.footer(screen: idle),
            CodexScreens.Footer(model: "GPT-6-Luna", effort: nil, plan: false),
            "\"default\" is Codex's own effort"
        )
        XCTAssertEqual(CodexScreens.footer(screen: plan), CodexScreens.Footer(model: "GPT-6-Luna", effort: "medium", plan: true))
        let high = idle.replacingOccurrences(of: "GPT-6-Luna default", with: "GPT-6-Luna xhigh")
        XCTAssertEqual(CodexScreens.footer(screen: high)?.effort, "xhigh")
        // No box while a picker is up.
        XCTAssertNil(CodexScreens.footer(screen: modelList))
        XCTAssertNil(CodexScreens.footer(screen: permissions))
    }

    /// Codex 0.173, as `herdr agent read` printed it on 2026-12-03 (a lab
    /// session): a long thread name wraps onto a line under the footer, and
    /// Plan mode sits at the end of the shortcuts line.
    private let wrapped = #"""
    › Ask Codex to do anything

      GPT-6-Luna max · ~/code/probe · Request curl
      status line
      ← for agents · ? for shortcuts
    """#

    private let wrappedPlan = #"""
    › Ask Codex to do anything

      GPT-6-Luna medium · ~/code/probe · Request curl
      status line
      ← for agents         Plan mode (⇧tab to cycle)
    """#

    /// For about 2.5 s after a switch Codex 0.173 shows the new effort big
    /// where the footer was.
    private let effortBanner = #"""

    › Ask Codex to do anything

                           M A X
      ← for agents · ? for shortcuts
    """#

    func testFooterOverAWrappedThreadName() {
        XCTAssertEqual(CodexScreens.footer(screen: wrapped), CodexScreens.Footer(model: "GPT-6-Luna", effort: "max", plan: false))
        XCTAssertEqual(CodexScreens.footer(screen: wrappedPlan), CodexScreens.Footer(model: "GPT-6-Luna", effort: "medium", plan: true))
        // The shortcuts line is never the footer: no footer while the banner stands.
        XCTAssertNil(CodexScreens.footer(screen: effortBanner))
        // A wrapped line with a dot of its own is not the footer either.
        let dotted = wrapped.replacingOccurrences(of: "  status line", with: "  status · line")
        XCTAssertEqual(CodexScreens.footer(screen: dotted)?.effort, "max")
        // A thread name that says "Plan mode" is not Plan mode.
        let named = wrapped.replacingOccurrences(of: "  status line", with: "  Plan mode copy")
        XCTAssertEqual(CodexScreens.footer(screen: named)?.plan, false)
    }

    func testAMessageInTheConversationIsNotTheBox() {
        // Codex shows the person's messages with the same mark as its box.
        let screen = "› What does this project do?\n\n• A shipments API.\n" + idle
        XCTAssertEqual(CodexScreens.footer(screen: screen)?.model, "GPT-6-Luna")
        // Only the bottom of the screen holds the box: a message higher up
        // with a dotted line under it is not it (a picker is up below).
        XCTAssertNil(CodexScreens.footer(screen: "› What does this project do?\n\n  Lists · books · ships\n\n" + modelList))
    }

    func testEmptyBoxShowsItsHintInDimText() {
        let footer = "\u{1B}[0m\u{1B}[48;2;30;30;30m \u{1B}[0m\r\n  \u{1B}[0m\u{1B}[38;2;246;226;183mGPT-6-Luna xhigh\u{1B}[0m\u{1B}[38;2;117;117;117m · \u{1B}[0m~\u{1B}[38;2;117;117;117m · \u{1B}[0mCheck example.com status\u{1B}[0m\r\n"
        let hint = "\u{1B}[0m\u{1B}[1m\u{1B}[48;2;30;30;30m›\u{1B}[0m\u{1B}[48;2;30;30;30m \u{1B}[0m\u{1B}[2m\u{1B}[48;2;30;30;30mAsk Codex to do anything\u{1B}[0m\u{1B}[48;2;30;30;30m      \u{1B}[0m\r\n"
        let typed = "\u{1B}[0m\u{1B}[1m\u{1B}[48;2;30;30;30m›\u{1B}[0m\u{1B}[48;2;30;30;30m hi      \u{1B}[0m\r\n"
        XCTAssertEqual(CodexScreens.inputIsEmpty(ansiScreen: hint + footer), true)
        XCTAssertEqual(CodexScreens.inputIsEmpty(ansiScreen: typed + footer), false)
        XCTAssertNil(CodexScreens.inputIsEmpty(ansiScreen: modelList))
    }

    func testModelListThenReasoningLevels() throws {
        let models = try XCTUnwrap(CodexScreens.picker(screen: modelList))
        XCTAssertTrue(models.isModelList)
        XCTAssertEqual(models.rows.map(\.label), ["GPT-6-Luna", "GPT-5.6-Terra", "GPT-5.6-Luna"])
        XCTAssertEqual(models.current, 0)
        XCTAssertEqual(models.cursor, 0)
        XCTAssertFalse(models.offersSessionOnly)
        XCTAssertFalse(models.enterSavesDefault, "Enter goes on to the levels")

        let levels = try XCTUnwrap(CodexScreens.picker(screen: reasoning))
        XCTAssertTrue(levels.isReasoning)
        XCTAssertEqual(levels.reasoningModel, "GPT-6-Luna")
        XCTAssertEqual(levels.rows.map(\.label), ["Low", "Medium", "High", "Extra high", "More reasoning…"])
        XCTAssertEqual(levels.current, 3)
        XCTAssertEqual(levels.cursor, 3)
        XCTAssertTrue(levels.rows[1].isDefault)
        XCTAssertEqual(levels.rows[2].detail, "Greater reasoning depth for complex problems")
        XCTAssertEqual(levels.levels, [0: "low", 1: "medium", 2: "high", 3: "xhigh"])
        XCTAssertEqual(levels.moreRow, 4)
        XCTAssertTrue(levels.offersSessionOnly)
        XCTAssertTrue(levels.enterSavesDefault, "Enter would save it in config.toml")

        // On "More reasoning…" Enter opens the next step and saves nothing.
        let onMore = try XCTUnwrap(CodexScreens.picker(screen: reasoningOnMore))
        XCTAssertEqual(onMore.cursor, 4)
        XCTAssertFalse(onMore.enterSavesDefault)

        let more = try XCTUnwrap(CodexScreens.picker(screen: advanced))
        XCTAssertTrue(more.isReasoning)
        XCTAssertEqual(more.rows.map(\.label), ["Max"])
        XCTAssertEqual(more.levels, [0: "max"])
        XCTAssertTrue(more.offersSessionOnly)

        let other = try XCTUnwrap(CodexScreens.picker(screen: otherModel))
        XCTAssertEqual(other.reasoningModel, "GPT-5.6-Terra")
        XCTAssertNil(other.current)
        XCTAssertEqual(other.cursor, 1, "the cursor starts on the default")
    }

    func testPermissionPresetsWithWrappedDetails() throws {
        let picker = try XCTUnwrap(CodexScreens.picker(screen: permissions))
        XCTAssertTrue(picker.isPermissions)
        XCTAssertEqual(picker.rows.map(\.label), ["Ask for approval", "Approve for me", "Full Access", "Read Only"])
        XCTAssertEqual(picker.current, 0)
        XCTAssertEqual(
            picker.rows[2].detail,
            "Use with caution: Codex can edit files outside this workspace and access the internet without approval"
        )
        XCTAssertFalse(picker.offersSessionOnly)
        XCTAssertFalse(picker.enterSavesDefault)
    }

    func testFullAccessQuestionDrawnOverTheConversation() throws {
        let question = try XCTUnwrap(CodexScreens.picker(screen: fullAccessQuestion))
        XCTAssertEqual(question.rows.map(\.label), ["Yes, continue anyway", "Cancel"])
        XCTAssertEqual(question.rows[0].detail, "Apply full access for this session")
        XCTAssertEqual(question.cursor, 0)
        XCTAssertTrue(question.title.hasPrefix("Exercise caution when enabling full access."), question.title)
        XCTAssertTrue(question.title.hasSuffix("unexpected behavior."), question.title)
        XCTAssertFalse(question.isPermissions)
        XCTAssertNil(CodexScreens.footer(screen: fullAccessQuestion), "the box under it is not free")
    }

    func testFooterShowsWhatWasPicked() {
        let max = CodexScreens.Footer(model: "GPT-6-Luna", effort: "max", plan: false)
        XCTAssertTrue(AgentRemote.footer(max, shows: "max", model: "GPT-6-Luna", isDefault: false))
        XCTAssertTrue(AgentRemote.footer(max, shows: "max", model: nil, isDefault: false), "More reasoning names no model")
        XCTAssertFalse(AgentRemote.footer(max, shows: "high", model: nil, isDefault: false), "the footer has not caught up")
        XCTAssertFalse(AgentRemote.footer(max, shows: "max", model: "GPT-5.6-Terra", isDefault: false))
        let plain = CodexScreens.Footer(model: "GPT-6-Luna", effort: nil, plan: false)
        XCTAssertTrue(AgentRemote.footer(plain, shows: "medium", model: nil, isDefault: true), "the default reads as default")
        XCTAssertFalse(AgentRemote.footer(plain, shows: "low", model: nil, isDefault: false))
    }

    func testMovesBetweenRows() {
        XCTAssertEqual(CodexScreens.moves(from: 3, to: 1), ["up", "up"])
        XCTAssertEqual(CodexScreens.moves(from: 0, to: 2), ["down", "down"])
        XCTAssertEqual(CodexScreens.moves(from: 2, to: 2), [])
    }
}
