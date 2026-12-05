import XCTest
@testable import MuxviewCore

/// What Claude Code had fixed, checked on Codex CLI 0.169: its input box
/// before a message, its pickers Herdr reads as idle, its background
/// terminals, `/new`, idle tabs, and compactions and plans in the log.
/// Screens as `herdr agent read` printed them on 2026-11-15 (a lab session,
/// not anyone's own).
final class CodexParityTests: XCTestCase {
    private static let esc = "\u{1B}"
    private static let band = "\(esc)[0m\(esc)[48;2;30;30;30m"
    private static let footer = "  \(esc)[0m\(esc)[38;2;246;226;183mGPT-6-Luna max\(esc)[0m\(esc)[38;2;117;117;117m · \(esc)[0m\(esc)[38;2;171;223;167m~\(esc)[0m\(esc)[38;2;117;117;117m · \(esc)[0m\(esc)[38;2;235;160;172mStart\(esc)[0m\r"
    private static let shortcuts = "  \(esc)[0m\(esc)[1m\(esc)[38;2;138;138;138m←\(esc)[0m\(esc)[38;2;117;117;117m for agents · \(esc)[0m\(esc)[1m\(esc)[38;2;138;138;138m?\(esc)[0m\(esc)[38;2;117;117;117m for shortcuts\(esc)[0m"

    /// Codex's screen with `box` as its input box lines, read with `--format ansi`.
    private static func screen(_ box: [String], above: [String] = []) -> String {
        let prompt = "\(esc)[0m\(esc)[1m\(esc)[38;2;238;172;76m\(esc)[48;2;30;30;30m›\(esc)[0m\(band) "
        var lines = ["• resumed\r", "\r", "  Worked for 2s • 10:49 AM\r", "\r"] + above + ["\(band)" + String(repeating: " ", count: 40) + "\(esc)[0m\r"]
        lines.append(prompt + box[0] + "\(esc)[0m\r")
        lines += box.dropFirst().map { "\(band)  " + $0 + "\(esc)[0m\r" }
        lines += ["\(band)" + String(repeating: " ", count: 40) + "\(esc)[0m\r", footer, shortcuts]
        return lines.joined(separator: "\n")
    }

    private static let hint = "\(esc)[0m\(esc)[2m\(esc)[48;2;30;30;30mAsk Codex to do anything"

    // MARK: - The input box

    func testEmptyBoxShowsItsHint() throws {
        let box = try XCTUnwrap(CodexScreens.inputBox(ansiScreen: Self.screen([Self.hint])))
        XCTAssertTrue(box.isEmpty)
        XCTAssertEqual(CodexScreens.inputIsEmpty(ansiScreen: Self.screen([Self.hint])), true)
    }

    /// Codex 0.173 wraps a long thread name onto a line under the footer;
    /// the footer is no part of the box above it.
    func testAWrappedThreadNameStaysOutOfTheBox() throws {
        let rest = "\n  \(Self.esc)[0m\(Self.esc)[38;2;235;160;172mstatus line\(Self.esc)[0m\r"
        let empty = Self.screen([Self.hint]).replacingOccurrences(of: Self.footer, with: Self.footer + rest)
        XCTAssertEqual(CodexScreens.inputIsEmpty(ansiScreen: empty), true)
        let typed = Self.screen(["words typed at the desk"]).replacingOccurrences(of: Self.footer, with: Self.footer + rest)
        XCTAssertEqual(try XCTUnwrap(CodexScreens.inputBox(ansiScreen: typed)).text, "words typed at the desk")
    }

    /// Text typed at the desk: Herdr's paste would go after it, so it is
    /// emptied first, with the keys that cleared it on the real Codex.
    func testTextLeftInTheBoxOverSeveralLines() throws {
        let screen = Self.screen(["leftover words here", "second line", "third line that wraps", "around the edge"])
        let box = try XCTUnwrap(CodexScreens.inputBox(ansiScreen: screen))
        XCTAssertEqual(box.text, "leftover words here\nsecond line\nthird line that wraps\naround the edge")
        XCTAssertEqual(box.lines, 4)
        XCTAssertEqual(box.clearingKeys, ["ctrl+e"] + Array(repeating: ["ctrl+u", "backspace"], count: 4).flatMap { $0 } + ["ctrl+u"])
        XCTAssertEqual(CodexScreens.inputIsEmpty(ansiScreen: screen), false)
        XCTAssertEqual(CodexScreens.footer(screen: ClaudeInputBox.plainText(screen: screen))?.model, "GPT-6-Luna")
    }

    func testAPasteShowsAsAStandIn() throws {
        let box = try XCTUnwrap(CodexScreens.inputBox(ansiScreen: Self.screen(["Fix this: [Pasted Content 1520 chars]"])))
        XCTAssertTrue(box.hasStandIns)
        XCTAssertTrue(box.shows("Fix this: " + String(repeating: "x", count: 1520)))
    }

    /// A message of the person's in the conversation starts with `›` too.
    func testAMessageAboveIsNotTheBox() {
        let screen = Self.screen([Self.hint], above: ["› Reply with only the word started.\r", "\r"])
        XCTAssertEqual(CodexScreens.inputBox(ansiScreen: screen)?.isEmpty, true)
    }

    // MARK: - Background terminals

    func testBackgroundTerminalsOverTheBox() {
        let screen = ClaudeInputBox.plainText(screen: Self.screen(
            [Self.hint], above: ["  1 background terminal running · /ps to view · /stop to close\r", "\r", "\r"]
        ))
        XCTAssertEqual(CodexScreens.backgroundTerminals(screen: screen), 1)
        let three = screen.replacingOccurrences(of: "1 background terminal running", with: "3 background terminals running")
        XCTAssertEqual(CodexScreens.backgroundTerminals(screen: three), 3)
        XCTAssertEqual(CodexScreens.backgroundTerminals(screen: ClaudeInputBox.plainText(screen: Self.screen([Self.hint]))), 0)
        XCTAssertNil(CodexScreens.backgroundTerminals(screen: Self.planPicker), "no box under a picker")
    }

    // MARK: - Pickers Herdr reads as idle

    /// After a plan Codex asks this with Herdr calling it idle; a digit answers it.
    private static let planPicker = """
      ## Assumptions

      • Use the filename hello.sh.


      Worked for 26s • 11:02 AM


      Implement this plan?


    › 1. Yes, implement this plan          Switch to Default and start coding
      2. Yes, clear context and implement  Start a fresh thread (current context: 2% used)
      3. No, stay in Plan mode             Continue planning with the model

      enter select · esc back
    """

    /// Its question tool; Herdr reads this one as blocked.
    private static let question = """
    › I want a tiny plan for a hello-world script. Before planning, ask me exactly one multiple-choice question with your
      question tool: should it be Python or Bash?



      Question 1/1 (1 unanswered)
      Should the hello-world script be Python or Bash?

      › 1. Python             Use a Python script that prints Hello, world!.
        2. Bash               Use a Bash script that prints Hello, world!.
        3. None of the above  Optionally, add details in notes (tab)

      tab to add notes | enter to submit answer | esc to interrupt
    """

    func testAPickerAfterAPlanIsAQuestion() throws {
        let dialog = try XCTUnwrap(CodexScreens.dialog(screen: Self.planPicker))
        XCTAssertTrue(dialog.hasPrefix("  Implement this plan?"))
        XCTAssertTrue(dialog.hasSuffix("enter select · esc back"))
        XCTAssertFalse(dialog.contains("hello.sh"), "the plan stays in the conversation")
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3"])
        XCTAssertTrue(CodexNewSession.startsFresh(dialog: dialog, key: "2"))
        XCTAssertFalse(CodexNewSession.startsFresh(dialog: dialog, key: "1"))
        XCTAssertFalse(CodexNewSession.startsFresh(dialog: dialog, key: "3"))
        let look = CodexScreens.look(screen: Self.planPicker)
        XCTAssertNotNil(look.dialog)
        XCTAssertNil(look.footer)
        XCTAssertNil(look.background)
    }

    func testTheQuestionToolStartsAtItsQuestion() throws {
        let dialog = try XCTUnwrap(CodexScreens.dialog(screen: Self.question))
        XCTAssertTrue(dialog.hasPrefix("  Question 1/1 (1 unanswered)\n  Should the hello-world script be Python or Bash?"))
        XCTAssertFalse(dialog.contains("I want a tiny plan"), "the person's own message is not part of it")
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2", "3"])
    }

    /// Codex 0.173's folder trust question, as `herdr agent read` printed it.
    private static let trustFolder = """

      Folder access
      /home/dev/code/probe

      Trust this folder? Codex can read, edit, and run files here, subject to your permission settings. Folder settings
      can run code automatically, even without a model request. Continue only if you trust these files. Your trust
      decision will be saved.

    › 1. Trust and continue
      2. Back to Agent Command Center

      enter continue · esc back
    """

    /// Codex 0.173 asks this after `/new` in a Git folder, before the new
    /// conversation starts; its digits work, as at the desk.
    private static let newWorktree = """
    › Reply with only the word switched.

    • switched

      Worked for 4s • 4:49 PM


      Where should the new conversation run?


    › 1. Use current Git worktree  Keep using the current working directory
      2. Create new Git worktree   Create a separate checkout of this repository in another directory

      enter select · esc back
    """

    func testTheWorktreeQuestionAfterNewTakesDigits() throws {
        let dialog = try XCTUnwrap(CodexScreens.dialog(screen: Self.newWorktree))
        XCTAssertTrue(dialog.hasPrefix("  Where should the new conversation run?"), dialog)
        XCTAssertFalse(dialog.contains("switched"), "the conversation stays out of the card")
        XCTAssertEqual(AgentScreenText.choiceKeys(in: dialog), ["1", "2"])
        XCTAssertFalse(CodexScreens.picksWithArrows(dialog))
        XCTAssertEqual(AgentScreens.keysPressed(for: "1", kind: .codex, in: dialog), ["1"])
        XCTAssertNil(CodexScreens.footer(screen: Self.newWorktree), "no box while it asks")
    }

    func testTheFolderTrustQuestionIsAnsweredWithTheArrows() throws {
        let dialog = AgentScreens.dialog(kind: .codex, screen: Self.trustFolder)
        XCTAssertTrue(dialog.contains("Trust this folder?"), dialog)
        XCTAssertEqual(AgentScreens.dialogKeys(kind: .codex, in: dialog).map(\.key), ["1", "2", "esc", "enter"])
        // A digit does nothing there: the arrows move to the choice, Enter picks it.
        XCTAssertTrue(CodexScreens.picksWithArrows(dialog))
        XCTAssertEqual(AgentScreens.keysPressed(for: "1", kind: .codex, in: dialog), ["enter"])
        XCTAssertEqual(AgentScreens.keysPressed(for: "2", kind: .codex, in: dialog), ["down", "enter"])
        let moved = dialog.replacingOccurrences(of: "› 1. Trust", with: "  1. Trust")
            .replacingOccurrences(of: "  2. Back", with: "› 2. Back")
        XCTAssertEqual(AgentScreenText.markedChoice(in: moved), 2)
        XCTAssertEqual(AgentScreens.keysPressed(for: "1", kind: .codex, in: moved), ["up", "enter"])
        XCTAssertEqual(AgentScreens.keysPressed(for: "esc", kind: .codex, in: dialog), ["esc"])
        XCTAssertEqual(AgentScreens.keysPressed(for: "1", kind: .claude, in: dialog), ["1"])
        // The plan picker, approvals and questions take their digits as before.
        let plan = try XCTUnwrap(CodexScreens.dialog(screen: Self.planPicker))
        XCTAssertFalse(CodexScreens.picksWithArrows(plan))
        XCTAssertEqual(AgentScreens.keysPressed(for: "2", kind: .codex, in: plan), ["2"])
        let question = try XCTUnwrap(CodexScreens.dialog(screen: Self.question))
        XCTAssertEqual(AgentScreens.keysPressed(for: "1", kind: .codex, in: question), ["1"])
    }

    func testTheBoxIsNoQuestion() {
        let screen = ClaudeInputBox.plainText(screen: Self.screen([Self.hint], above: ["› 1. not a picker\r"]))
        XCTAssertNil(CodexScreens.dialog(screen: screen))
        let look = CodexScreens.look(screen: screen)
        XCTAssertNil(look.dialog)
        XCTAssertEqual(look.background, 0)
        XCTAssertEqual(look.footer?.effort, "max")
    }

    func testAWaitingCodexShowsAsWaiting() {
        let agent = HerdrAgent(paneId: "w1:p1", name: "xf-1", agent: "codex", status: .idle, sessionId: "s", session: "default")
        XCTAssertEqual(agent.with(status: .blocked).status, .blocked)
        XCTAssertEqual(agent.with(status: .blocked).sessionId, "s")
        XCTAssertNil(agent.withoutSession().sessionId)
        XCTAssertEqual(agent.withoutSession().id, agent.id)
    }

    // MARK: - /new

    func testCommandsThatStartANewConversation() {
        XCTAssertTrue(CodexNewSession.starts("/new"))
        XCTAssertTrue(CodexNewSession.starts("  /clear "))
        XCTAssertTrue(CodexNewSession.starts("/fork"))
        XCTAssertFalse(CodexNewSession.starts("/newer"))
        XCTAssertFalse(CodexNewSession.starts("please /new"))
        XCTAssertFalse(CodexNewSession.starts("/compact"))
    }

    func testAThreadIdCarriesItsStartTime() throws {
        // session_meta said 2026-11-15T02:59:06.155Z for this thread.
        let time = try XCTUnwrap(CodexNewSession.startTime(ofThread: "01a1dd24-e91e-7f12-ae40-37f91de268ee"))
        XCTAssertEqual(time, 1_794_711_546.142, accuracy: 0.5)
        XCTAssertNil(CodexNewSession.startTime(ofThread: "7a1c2e90-3b4d-4c5e-8f90-0123456789ab"), "a v4 id has no time")
    }

    /// The new conversation's log is the newest in the folder begun since the
    /// `/new`; an older one written to a moment ago is not it.
    func testTheNewLogIsAThreadBegunSinceTheNew() throws {
        let output = """
        xf-now 1794711600
        ==> sessions/2026/11/15/rollout-2026-11-15T10-44-15-01a1dd17-52ad-7150-b511-81d6287dc57f.jsonl <==
        "cwd":"/Users/Shared/codexlab"
        ==> sessions/2026/11/15/rollout-2026-11-15T10-59-06-01a1dd24-e91e-7f12-ae40-37f91de268ee.jsonl <==
        "cwd":"/Users/Shared/codexlab"
        ==> sessions/2026/11/15/rollout-2026-11-15T09-34-16-01a1dcd7-3e33-7e01-885c-0d685d605302.jsonl <==
        "cwd":"/Users/Shared/codexlab"
        xf-done
        """
        let index = try XCTUnwrap(AgentSessionScan.parseCodexIndex(output))
        XCTAssertEqual(AgentSessionScan.serverNow(in: output), 1_794_711_600)
        let new = "01a1dd24-e91e-7f12-ae40-37f91de268ee"
        let old = "01a1dd17-52ad-7150-b511-81d6287dc57f"
        XCTAssertEqual(
            AgentSessionScan.newCodexSession(in: index, cwd: "/Users/Shared/codexlab", excluding: [old], bornAfter: 1_794_711_540),
            new
        )
        XCTAssertNil(
            AgentSessionScan.newCodexSession(in: index, cwd: "/Users/Shared/codexlab", excluding: [old, new], bornAfter: 1_794_711_540),
            "the 09:34 thread began before the /new"
        )
        XCTAssertEqual(
            AgentSessionScan.newCodexSession(in: index, cwd: "/Users/Shared/codexlab", excluding: [old, new]),
            "01a1dcd7-3e33-7e01-885c-0d685d605302",
            "without a time, as before"
        )
        XCTAssertTrue(AgentSessionScan.codexRecentCommand(home: AgentHome(kind: .codex, path: "/h/.codex", binaryInstalled: true), withinMinutes: 3)
            .contains("xf-now"))
    }

    /// After a `/new` at the desk Herdr names the old conversation; a message
    /// sent from here is found in the log that holds it.
    func testAMessageIsLookedForInTheOtherLogs() {
        XCTAssertEqual(CodexNewSession.needle(for: "Reply with only the word phone.\nsecond line"), "Reply with only the word phone.")
        XCTAssertNil(CodexNewSession.needle(for: "Rename \"a\" to b and more words"), "cut at a quote, too short")
        XCTAssertEqual(CodexNewSession.needle(for: "Fix the build in apps/web \"now\""), "Fix the build in apps/web")
        XCTAssertNil(CodexNewSession.needle(for: "ok"), "too short to tell apart")
        let command = CodexNewSession.holdingCommand(
            home: AgentHome(kind: .codex, path: "/h/.codex", binaryInstalled: true), needle: "it's here", withinMinutes: 10
        )
        XCTAssertTrue(command.contains("grep -F -- ") && command.contains("s here"), command)
        XCTAssertTrue(command.contains("-mmin -10"))
        XCTAssertTrue(command.contains("xf-now"))
    }

    /// Only a log line written since the message was sent counts: the same
    /// words sent in another conversation a few minutes earlier do not.
    func testTheLogThatTookTheMessageNow() {
        let output = """
        xf-now 1794715740
        ==> sessions/2026/11/15/rollout-2026-11-15T11-52-16-01a1dd55-960c-7792-aec6-391cb99f3bc3.jsonl <==
        "timestamp":"2026-11-15T04:03:31.000Z"
        "cwd":"/Users/Shared/codexlab"
        ==> sessions/2026/11/15/rollout-2026-11-15T12-08-17-01a1dd64-42d8-78b0-81bb-aeaf69d5c667.jsonl <==
        "timestamp":"2026-11-15T04:08:47.000Z"
        "cwd":"/Users/Shared/codexlab"
        ==> sessions/2026/11/15/rollout-2026-11-15T12-08-30-01a1dd64-5555-7555-8555-555555555555.jsonl <==
        "timestamp":"2026-11-15T04:08:50.000Z"
        "cwd":"/Users/Shared/elsewhere"
        xf-done
        """
        XCTAssertEqual(
            CodexNewSession.parseHolding(output, cwd: "/Users/Shared/codexlab", excluding: [], sentSecondsAgo: 15),
            "01a1dd64-42d8-78b0-81bb-aeaf69d5c667"
        )
        XCTAssertNil(
            CodexNewSession.parseHolding(output, cwd: "/Users/Shared/codexlab", excluding: ["01a1dd64-42d8-78b0-81bb-aeaf69d5c667"], sentSecondsAgo: 15),
            "the 04:03 match is older than the message"
        )
        XCTAssertNil(CodexNewSession.parseHolding("xf-done\n", cwd: "/x", excluding: [], sentSecondsAgo: 5), "no server time")
    }

    // MARK: - Idle tabs

    private static let codexHome = AgentHome(kind: .codex, path: "/home/me/.codex", binaryInstalled: true)
    private static let now = Date(timeIntervalSince1970: 1_800_000_000)

    func testCodexTabsAreLookedAtFromTheCodexHome() {
        let codex = HerdrAgent(paneId: "w1:p1", name: "xf-1", agent: "codex", status: .idle, sessionId: "c", session: "default")
        let claude = HerdrAgent(paneId: "w1:p2", name: "xf-2", agent: "claude", status: .idle, sessionId: "d", session: "default")
        XCTAssertEqual(AgentIdleTabs.candidates([codex, claude], kind: .codex), [codex])
        XCTAssertEqual(AgentIdleTabs.candidates([codex, claude]), [claude])
        XCTAssertTrue(AgentIdleTabs.moved([codex], logs: [:], claimed: []).isEmpty)
    }

    func testCodexLogsAndTheConversationsAfterThem() throws {
        let command = AgentIdleTabs.logCommand(home: Self.codexHome, sessionIds: ["01A1DD17-52ad-7150-b511-81d6287dc57f", "../x"])
        XCTAssertTrue(command.contains("sessions/*/*/*/rollout-*-01a1dd17-52ad-7150-b511-81d6287dc57f.jsonl"))
        XCTAssertFalse(command.contains("../x"))
        XCTAssertFalse(command.contains("input_tokens"), "no token counts for Codex")

        let output = """
        xf-log 01a1dd17-52ad-7150-b511-81d6287dc57f 1794710655 1794711502
        xf-sib rollout-2026-11-15T10-59-06-01a1dd24-e91e-7f12-ae40-37f91de268ee.jsonl 1794711557 1794711654
        xf-done
        """
        let logs = try XCTUnwrap(AgentIdleTabs.parseLogs(output, kind: .codex))
        let log = try XCTUnwrap(logs["01a1dd17-52ad-7150-b511-81d6287dc57f"])
        XCTAssertEqual(log.kind, .codex)
        XCTAssertEqual(log.cleared.map(\.id), ["01a1dd24-e91e-7f12-ae40-37f91de268ee"])
        // A /new at the desk: the pane goes on in the new log, which keeps the tab.
        XCTAssertEqual(AgentIdleTabs.current(log, claimed: []).id, "01a1dd24-e91e-7f12-ae40-37f91de268ee")
        XCTAssertFalse(AgentIdleTabs.isIdle(log, claimed: [], now: Date(timeIntervalSince1970: 1_794_711_654 + 1_800)))
        XCTAssertTrue(AgentIdleTabs.isIdle(log, claimed: [], now: Date(timeIntervalSince1970: 1_794_711_654 + 3_700)))
        XCTAssertEqual(AgentIdleTabs.current(log, claimed: ["01a1dd24-e91e-7f12-ae40-37f91de268ee"]).id,
                       "01a1dd17-52ad-7150-b511-81d6287dc57f", "another agent runs it")
        // One begun before the old log last changed is another conversation.
        let before = AgentIdleTabs.Log(
            file: log.file,
            cleared: [.init(id: "e", born: log.file.modified.addingTimeInterval(-600), modified: Self.now, contextTokens: nil)],
            kind: .codex
        )
        XCTAssertEqual(AgentIdleTabs.current(before, claimed: []).id, log.file.id)
    }

    func testAnIdleCodexTabClosesOnlyWithAnEmptyBoxAndNothingRunning() {
        let agent = HerdrAgent(paneId: "w1:p1", name: "xf-1", agent: "codex", status: .idle, sessionId: "c", session: "default")
        let hourAgo = AgentIdleTabs.Log(file: .init(id: "c", modified: Self.now.addingTimeInterval(-3_700), contextTokens: nil), kind: .codex)
        func closes(_ screen: String, log: AgentIdleTabs.Log = hourAgo) -> Bool {
            !AgentIdleTabs.closable([agent], logs: ["c": log], screens: [agent.id: screen], now: Self.now).isEmpty
        }
        XCTAssertTrue(closes(Self.screen([Self.hint])))
        XCTAssertFalse(closes(Self.screen(["half a message"])), "a draft keeps it")
        XCTAssertFalse(closes(Self.screen([Self.hint], above: ["  1 background terminal running · /ps to view · /stop to close\r"])))
        XCTAssertFalse(closes(Self.planPicker), "a picker keeps it")
        XCTAssertFalse(closes(Self.screen([Self.hint]), log: AgentIdleTabs.Log(
            file: .init(id: "c", modified: Self.now.addingTimeInterval(-1_800), contextTokens: nil), kind: .codex
        )))
    }

    // MARK: - The log

    func testCompactionsInTheLog() throws {
        let log = [
            #"{"timestamp":"2026-11-15T02:59:52.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t1"}}"#,
            #"{"timestamp":"2026-11-15T02:59:52.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Start sleep 150"}]}}"#,
            #"{"timestamp":"2026-11-15T02:59:55.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"started"}]}}"#,
            // /compact: a turn with no message of the person's.
            #"{"timestamp":"2026-11-15T03:00:48.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t2"}}"#,
            #"{"timestamp":"2026-11-15T03:00:54.000Z","type":"compacted","payload":{"message":"","replacement_history":[{"type":"message","role":"user","content":[{"type":"input_text","text":"Start sleep 150"}]},{"type":"compaction"}]}}"#,
            #"{"timestamp":"2026-11-15T03:01:00.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t3"}}"#,
            #"{"timestamp":"2026-11-15T03:01:00.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Go on"}]}}"#,
            // Codex's own, inside a turn; an older Codex wrote the summary out.
            #"{"timestamp":"2026-11-15T03:05:00.000Z","type":"compacted","payload":{"message":"Summary of the work so far."}}"#,
            #"{"timestamp":"2026-11-15T03:05:09.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"<proposed_plan>\n# Tiny Bash Hello World Script\n\n## Summary\nCreate `hello.sh`.\n</proposed_plan>"}]}}"#,
        ].joined(separator: "\n")
        XCTAssertEqual(try XCTUnwrap(SessionTranscript.parse(log)).entries, [
            .init(kind: .user, text: "Start sleep 150"),
            .init(kind: .assistant, text: "started"),
            .init(kind: .compacted(automatic: false), text: ""),
            .init(kind: .user, text: "Go on"),
            .init(kind: .compacted(automatic: true), text: "Summary of the work so far."),
            .init(kind: .assistant, text: "# Tiny Bash Hello World Script\n\n## Summary\nCreate `hello.sh`."),
        ])
    }

    func testACompactionAtTheEndShows() throws {
        let log = [
            #"{"timestamp":"2026-11-15T02:59:52.100Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}}"#,
            #"{"timestamp":"2026-11-15T03:00:48.000Z","type":"event_msg","payload":{"type":"task_started","turn_id":"t2"}}"#,
            #"{"timestamp":"2026-11-15T03:00:54.000Z","type":"compacted","payload":{"message":""}}"#,
        ].joined(separator: "\n")
        XCTAssertEqual(try XCTUnwrap(SessionTranscript.parse(log)).entries.last, .init(kind: .compacted(automatic: false), text: ""))
    }
}
