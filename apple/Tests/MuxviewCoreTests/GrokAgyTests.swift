import XCTest
@testable import MuxviewCore

/// Grok Build (1.0.92) and the Antigravity CLI (1.5.22) as agent apps: where
/// their sessions are, how their logs read, what their screens show (read
/// through Herdr 0.9.5 on 2026-12-02, with the paths replaced), how XFiles
/// starts them, and how a running one is tied to its log.
final class GrokAgyTests: XCTestCase {
    private typealias Entry = SessionTranscript.Entry

    private static func fixture(_ name: String) throws -> String {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("Fixtures/\(name)")
        return try String(contentsOf: url, encoding: .utf8)
    }

    private let grok = AgentHome(kind: .grok, path: "/home/dev/.grok", binaryInstalled: true)
    private let agy = AgentHome(kind: .agy, path: "/home/dev/.gemini/antigravity-cli", binaryInstalled: true)
    private let agyId = "8abc0004-ef56-4a01-ab23-456789abcdef"

    // MARK: - Folders

    func testProbeFindsBothFolders() {
        let output = """
        xf-agent grok /home/dev/.grok
        xf-bin grok
        xf-agent agy /home/dev/.gemini/antigravity-cli
        xf-done
        """
        XCTAssertEqual(AgentProbe.parse(output), [
            AgentHome(kind: .grok, path: "/home/dev/.grok", binaryInstalled: true),
            AgentHome(kind: .agy, path: "/home/dev/.gemini/antigravity-cli", binaryInstalled: false),
        ])
        XCTAssertTrue(AgentProbe.command().contains("agy:.gemini/antigravity-cli"))
        XCTAssertEqual(AgentKind.kind(forFolderName: ".grok"), .grok)
        XCTAssertEqual(AgentKind.kind(forFolderName: "antigravity-cli"), .agy)
        XCTAssertNil(AgentKind.kind(forFolderName: ".gemini"))
    }

    func testInstructionsAndSettingsFiles() {
        XCTAssertEqual(AgentKind.grok.instructionsPath(home: grok.path), "/home/dev/.grok/AGENTS.md")
        // The Antigravity CLI reads ~/.gemini/GEMINI.md, beside its folder.
        XCTAssertEqual(AgentKind.agy.instructionsPath(home: agy.path), "/home/dev/.gemini/GEMINI.md")
        XCTAssertEqual(AgentKind.grok.settingsFileName, "config.toml")
        XCTAssertEqual(AgentKind.agy.settingsFileName, "settings.json")
        XCTAssertTrue(AgentDocumentKind.subagent.available(for: .grok))
        XCTAssertTrue(AgentDocumentKind.rule.available(for: .grok))
        XCTAssertFalse(AgentDocumentKind.memory.available(for: .grok))
        XCTAssertFalse(AgentDocumentKind.subagent.available(for: .agy))
    }

    // MARK: - Sessions

    func testGrokSessionsAreFoldersNamedByTheirId() throws {
        let output = """
        xf-s 1796223927 5120 sessions/%2Fhome%2Fdev%2Fmy%20project/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl
        xf-s 1796224000 900 sessions/%2Fhome%2Fdev%2F.grok%2Fworktrees%2Fproject%2Fsubagent-3f2a/01a2aaab-bbbb-7ccc-8ddd-eeeeffff0002/chat_history.jsonl
        xf-done
        """
        let sessions = try XCTUnwrap(AgentSessionScan.parseList(output, home: grok))
        // A subagent's worktree session is the subagent's, not one to open.
        XCTAssertEqual(sessions.map(\.id), ["01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001"])
        XCTAssertEqual(sessions[0].cwd, "/home/dev/my project")
        XCTAssertEqual(
            sessions[0].path,
            "/home/dev/.grok/sessions/%2Fhome%2Fdev%2Fmy%20project/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl"
        )
        XCTAssertTrue(AgentSessionScan.listScript(home: grok).joined().contains("sessions/*/*/"))
        XCTAssertEqual(AgentSessionScan.grokFolder(encoded: "%2Fhome%2Fdev"), "/home/dev")
        XCTAssertNil(AgentSessionScan.grokFolder(encoded: "relative"))
    }

    func testGrokDetailsComeFromItsSummary() {
        let path = "/home/dev/.grok/sessions/%2Fhome%2Fdev/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl"
        let output = """
        xf-f \(path)
        "aiTitle":"Run ls -la directory listing command"
        "cwd": "/home/dev/project"
        "firstPrompt":"Run the shell command 'ls -la' here.\\n</user_query>"
        xf-done
        """
        let detail = AgentSessionScan.parseDetails(output)[path]
        XCTAssertEqual(detail?.title, "Run ls -la directory listing command")
        XCTAssertEqual(detail?.cwd, "/home/dev/project")
        XCTAssertEqual(detail?.firstPrompt, "Run the shell command 'ls -la' here.")
    }

    func testAgySessionsAndTheirFolderFromTheConversationRecord() throws {
        let output = """
        xf-s 1796223927 4096 brain/\(agyId)/.system_generated/logs/transcript_full.jsonl
        xf-done
        """
        let sessions = try XCTUnwrap(AgentSessionScan.parseList(output, home: agy))
        XCTAssertEqual(sessions.map(\.id), [agyId])
        XCTAssertNil(sessions[0].cwd, "The folder is in the conversation's record, read with the details")

        // `<id>:` then the URI's length, as the record keeps it.
        let uri = "file:///home/dev/my%20project/"
        var bytes = Array((agyId + ":").utf8)
        bytes.append(UInt8(uri.utf8.count))
        bytes += Array(uri.utf8) + [0x12, 0x04]
        let hex = bytes.map { String(format: "%02x", $0) }.joined()
        let path = sessions[0].path
        let details = AgentSessionScan.parseDetails("""
        xf-f \(path)
        xf-title "List the folder\\'s files \\"now\\""
        "firstPrompt":"Run ls -la here.\\n</USER_REQUEST>\\n<ADDITIONAL_METADATA>\\nThe current local time is"
        xf-ws \(hex)
        xf-done
        """)
        XCTAssertEqual(details[path]?.title, "List the folder's files \"now\"")
        XCTAssertEqual(details[path]?.firstPrompt, "Run ls -la here.")
        XCTAssertEqual(details[path]?.cwd, "/home/dev/my project")
    }

    func testAgyTitlesAreTextFormatStrings() {
        XCTAssertEqual(AgyRecords.textFormatString(#""a\nb\t\"c\" \\ \303\251""#), "a\nb\t\"c\" \\ é")
        XCTAssertEqual(AgyRecords.textFormatString(#""cut sh"#), "cut sh…")
        XCTAssertNil(AgyRecords.textFormatString("no quote"))
        // A record of another conversation is not this one's.
        XCTAssertNil(AgyRecords.workspace(hex: "00", path: "/x/brain/\(agyId)/.system_generated/logs/transcript_full.jsonl"))
    }

    // MARK: - Logs

    /// Lines of a Grok Build session, as its `chat_history.jsonl` keeps them.
    private static let grokLog = [
        #"{"type":"system","content":"You are Grok 4.7 released by xAI."}"#,
        #"{"type":"user","content":[{"type":"text","text":"<user_info>\nWorkspace Path: /home/dev/project\n</user_info>"}]}"#,
        #"{"type":"user","content":[{"type":"text","text":"<system-reminder>\nThe following skills are available\n</system-reminder>"}],"synthetic_reason":"system_reminder"}"#,
        #"{"type":"user","content":[{"type":"text","text":"<user_query>\nRun ls -la here.\n</user_query>"}],"prompt_index":0}"#,
        #"{"type":"reasoning","id":"rs_1","summary":[],"encrypted_content":"x","status":"completed"}"#,
        #"{"type":"assistant","content":"I'll list the files.","tool_calls":[{"id":"c1","name":"run_terminal_command","arguments":"{\"command\":\"ls -la\",\"description\":\"List files\"}"}],"model_id":"grok-4.7-build","reasoning_effort":"high"}"#,
        #"{"type":"tool_result","tool_call_id":"c1","content":"exit: 0\ntotal 0\n"}"#,
        #"{"type":"tool_result","tool_call_id":"c2","content":"exit: 1\nls: missing: No such file or directory\n"}"#,
        #"{"type":"reasoning","id":"rs_2","summary":[{"type":"summary_text","text":"The directory is empty."}],"status":"completed"}"#,
        #"{"type":"assistant","content":"This directory is empty.","model_id":"grok-4.7-build","reasoning_effort":"high"}"#,
        #"{"type":"user","content":[{"type":"text","text":"<system-reminder>\nBackground command finished: npm test\n</system-reminder>"}],"synthetic_reason":"task_completed"}"#,
    ].joined(separator: "\n")

    func testGrokLogKeepsTheConversation() throws {
        let transcript = try XCTUnwrap(SessionTranscript.parse(Self.grokLog))
        XCTAssertEqual(transcript.agent, .grok)
        XCTAssertEqual(transcript.entries, [
            Entry(kind: .user, text: "Run ls -la here."),
            Entry(kind: .assistant, text: "I'll list the files."),
            Entry(kind: .tool(name: "Ran"), text: "ls -la"),
            Entry(kind: .toolResult(failed: false), text: "total 0"),
            Entry(kind: .toolResult(failed: true), text: "ls: missing: No such file or directory"),
            Entry(kind: .thinking, text: "The directory is empty."),
            Entry(kind: .assistant, text: "This directory is empty."),
            Entry(kind: .note, text: "Background command finished: npm test", mark: "•"),
        ])
    }

    // MARK: - How Grok's turns ended

    /// Grok Build 1.0.92's words for each kind of end, as its screen showed
    /// them for a made-up session resumed in a scratch terminal (2026-12-03).
    func testGrokTurnEndsInItsWords() {
        func words(_ stop: String?, _ ms: Double?, _ category: String? = nil, _ trigger: String? = nil, _ result: String? = nil) -> String {
            GrokTurnEnds.words(stopReason: stop, elapsedMs: ms, category: category, trigger: trigger, result: result).text
        }
        let finished: [(Double, String)] = [
            (7340, "7.3s"), (9940, "9.9s"), (9960, "10.0s"), (40, "0.0s"), (12600, "12s"), (59999, "59s"),
            (60000, "1m0s"), (65000, "1m5s"), (707_000, "11m47s"), (3_659_000, "1h0m"), (90_061_000, "25h1m"),
        ]
        for (ms, shown) in finished { XCTAssertEqual(words("end_turn", ms), "Worked for " + shown, "\(ms)") }
        XCTAssertEqual(words("end_turn", nil), "Turn completed.")
        XCTAssertEqual(words("max_tokens", 1500), "Worked for 1.5s", "a stop Grok does not name reads as finished")

        XCTAssertEqual(words("cancelled", 3200, "MidTurnAbort", "ctrl_c"), "Turn cancelled by user in 3.2s.")
        XCTAssertEqual(words("cancelled", 1500, nil, "ctrl_c"), "Turn cancelled by user in 1.5s.")
        XCTAssertEqual(words("cancelled", 4100, "MidTurnAbort"), "Turn cancelled in 4.1s.")
        XCTAssertEqual(words("cancelled", 5757, "PermissionCancelled"), "Turn cancelled because a permission prompt was dismissed in 5.8s.")
        XCTAssertEqual(words("cancelled", nil, "PermissionCancelled"), "Turn cancelled because a permission prompt was dismissed.")
        XCTAssertEqual(words("cancelled", 6200, "PermissionRejected"), "Turn cancelled because a permission was denied in 6.2s.")
        XCTAssertEqual(words("cancelled", 1500, "HookStopped", "session_close"), "Turn cancelled by a hook in 1.5s.", "the kind before the gesture")
        XCTAssertEqual(words("cancelled", 8100, "HookDenied"), "Turn blocked by a hook in 8.1s.")
        XCTAssertEqual(words("cancelled", 9100, "max_turns_reached"), "Turn cancelled after reaching the turn limit in 9.1s.")
        XCTAssertEqual(words("cancelled", 1500, "action_stationarity", "ctrl_c"), "Turn cancelled by user in 1.5s.")
        XCTAssertEqual(words("cancelled", 1500, "MidTurnAbort", "session_delete"), "Turn cancelled because the session closed in 1.5s.")
        XCTAssertEqual(words("cancelled", 1500, "MidTurnAbort", "shutdown"), "Turn cancelled because the session shut down in 1.5s.")
        XCTAssertEqual(words("cancelled", 1500, "MidTurnAbort", "daemon"), "Turn cancelled in 1.5s.")
        XCTAssertEqual(words("cancelled", 1500, nil, "Esc"), "Turn cancelled in 1.5s.")

        let failed = GrokTurnEnds.words(stopReason: "error", elapsedMs: 90000, category: nil, trigger: nil, result: "reqwest error stream: error sending request")
        XCTAssertEqual(failed.text, "Turn failed in 1m30s: reqwest error stream: error sending request. Try sending again.")
        XCTAssertTrue(failed.failed)
        XCTAssertEqual(words("error", 1500, nil, nil, "Stream ended."), "Turn failed in 1.5s: Stream ended. Try sending again.")
        XCTAssertEqual(words("error", 1500, nil, nil, "Request failed."), "Turn failed in 1.5s: Something went wrong. Try sending again.")
        XCTAssertEqual(words("error", 1500, nil, nil, "   "), "Turn failed in 1.5s: Something went wrong. Try sending again.")
        XCTAssertEqual(words("error", nil, nil, nil, "Stream ended"), "Turn failed: Stream ended. Try sending again.")
        XCTAssertEqual(words("interrupted", 1500, nil, nil, "Grok stopped."), "Turn failed in 1.5s: Grok stopped.")
        XCTAssertEqual(
            words("interrupted", nil),
            "Turn failed: Grok stopped before this turn finished (the agent process exited or was restarted). Committed tool results were kept."
        )
        XCTAssertFalse(GrokTurnEnds.words(stopReason: "cancelled", elapsedMs: 1, category: nil, trigger: nil, result: nil).failed)
    }

    private static func turnCompleted(_ stop: String, ms: Int?, at: Int, meta: String = "") -> String {
        let elapsed = ms.map { #","elapsed_ms":\#($0)"# } ?? ""
        return #"{"timestamp":\#(at / 1000),"method":"_x.ai/session/update","params":{"sessionId":"s","update":{"sessionUpdate":"turn_completed","prompt_id":"p","stop_reason":"\#(stop)","usage":{"modelUsage":{"grok-4.7-build":{"inputTokens":1}}}\#(elapsed)},"_meta":{"eventId":"e","agentTimestampMs":\#(at)\#(meta)}}}"#
    }

    /// The updates file is read as it grows: what the command printed is
    /// carried on from where the last reading stopped.
    func testGrokTurnEndsReadFromItsUpdates() throws {
        let first = [
            "xf-ends 0 5000",
            "u 0",
            Self.turnCompleted("end_turn", ms: 7340, at: 1_796_278_723_085),
            "u 1",
            "u 1",
            Self.turnCompleted("cancelled", ms: 3200, at: 1_796_278_800_000, meta: #","cancelTrigger":"ctrl_c","cancellationCategory":"MidTurnAbort""#),
            "xf-upto 4800",
        ].joined(separator: "\n")
        let read = try XCTUnwrap(GrokTurnEnds.read(Data(first.utf8), continuing: GrokTurnEnds.Reading()))
        XCTAssertEqual(read.offset, 4800, "up to the last whole line")
        XCTAssertEqual(read.prompt, 1)
        XCTAssertEqual(read.ends.byPrompt[0], [GrokTurnEnds.End(text: "Worked for 7.3s", at: Date(timeIntervalSince1970: 1_796_278_723.085), failed: false)])
        XCTAssertEqual(read.ends.byPrompt[1]?.map(\.text), ["Turn cancelled by user in 3.2s."])

        // A reply to a finished background task is a turn of its own, under the same prompt.
        let more = "xf-ends 4800 5200\n" + Self.turnCompleted("end_turn", ms: 2000, at: 1_796_278_900_000) + "\nxf-upto 400\n"
        let later = try XCTUnwrap(GrokTurnEnds.read(Data(more.utf8), continuing: read))
        XCTAssertEqual(later.offset, 5200)
        XCTAssertEqual(later.ends.byPrompt[1]?.map(\.text), ["Turn cancelled by user in 3.2s.", "Worked for 2.0s"])

        XCTAssertNil(GrokTurnEnds.read(Data("xf-ends 4800 5200\nu 2\n".utf8), continuing: read), "cut short on the way: asked again")
        XCTAssertNil(GrokTurnEnds.read(Data("xf-ends 100 5200\nxf-upto 0".utf8), continuing: read), "not where the reading stood")
        let anew = try XCTUnwrap(GrokTurnEnds.read(Data("xf-ends 0 90\nxf-upto 90".utf8), continuing: later))
        XCTAssertEqual(anew.ends, GrokTurnEnds(), "a file written anew is read anew")
        XCTAssertEqual(GrokTurnEnds.read(Data("xf-no-ends\n".utf8), continuing: later), GrokTurnEnds.Reading())
        XCTAssertNil(GrokTurnEnds.read(Data("grok: not found".utf8), continuing: later))

        let command = GrokTurnEnds.command(logPath: "/home/dev/.grok/sessions/%2Fhome%2Fdev/0199/chat_history.jsonl", from: 4800).joined(separator: "\n")
        XCTAssertTrue(command.contains("'/home/dev/.grok/sessions/%2Fhome%2Fdev/0199/updates.jsonl'"), command)
        XCTAssertTrue(command.contains("o=4800"), command)
    }

    /// Each end stands under its turn, in front of the next prompt, as
    /// Grok's screen sets it; a turn still running has none yet.
    func testGrokTurnEndsStandUnderTheirTurns() throws {
        func user(_ text: String, _ index: Int) -> String {
            #"{"type":"user","content":[{"type":"text","text":"<user_query>\n\#(text)\n</user_query>"}],"prompt_index":\#(index)}"#
        }
        func answer(_ text: String) -> String { #"{"type":"assistant","content":"\#(text)","model_id":"grok-4.7-build"}"# }
        let call = #"{"type":"assistant","content":"","tool_calls":[{"id":"c1","name":"run_terminal_command","arguments":"{\"command\":\"make\"}"}],"model_id":"grok-4.7-build"}"#
        let lines = [
            #"{"type":"system","content":"You are Grok 4.7 released by xAI."}"#,
            user("Hello", 0), answer("Hi."),
            user("Build it", 1), answer("Building."), user("Build it", 1),
            user("Again", 2), call,
        ]
        let ends = GrokTurnEnds(byPrompt: [
            0: [.init(text: "Worked for 3.6s", at: nil, failed: false)],
            1: [.init(text: "Turn failed in 1.5s: Stream ended. Try sending again.", at: nil, failed: true)],
        ])
        var scanner = SessionTranscriptScanner()
        scanner.feed(Data((lines.joined(separator: "\n") + "\n").utf8))
        let transcript = try XCTUnwrap(scanner.finish(turnEnds: ends))
        XCTAssertEqual(transcript.entries, [
            Entry(kind: .user, text: "Hello"),
            Entry(kind: .assistant, text: "Hi."),
            Entry(kind: .turn(at: nil), text: "Worked for 3.6s"),
            Entry(kind: .user, text: "Build it"),
            Entry(kind: .assistant, text: "Building."),
            Entry(kind: .user, text: "Build it"),
            Entry(kind: .note, text: "Turn failed in 1.5s: Stream ended. Try sending again."),
            Entry(kind: .user, text: "Again"),
            Entry(kind: .tool(name: "Ran"), text: "make"),
        ])
        XCTAssertEqual(transcript.entries[6].mark, "┃", "a failure carries Grok's bar")
        XCTAssertEqual(scanner.finish()?.entries.count, 7, "without the updates, the log as it is")

        // Read from inside the first turn: its end still stands in front of the next prompt.
        var tail = SessionTranscriptScanner()
        tail.feed(Data((lines[2...].joined(separator: "\n") + "\n").utf8))
        let fromInside = try XCTUnwrap(tail.finish(turnEnds: ends))
        XCTAssertEqual(fromInside.entries.prefix(3).map(\.text), ["Hi.", "Worked for 3.6s", "Build it"])

        // A stopped turn is not an answered one.
        let cancelled = SessionTranscript(agent: .grok, title: nil, entries: [
            Entry(kind: .user, text: "Again"), Entry(kind: .assistant, text: "Working on it."),
            Entry(kind: .turn(at: nil), text: "Turn cancelled by user in 3.2s."),
        ])
        XCTAssertEqual(AgentTurnWatch.ending(of: cancelled, sent: "Again"), .stopped)
        let done = SessionTranscript(agent: .grok, title: nil, entries: [
            Entry(kind: .user, text: "Again"), Entry(kind: .assistant, text: "Done."), Entry(kind: .turn(at: nil), text: "Worked for 3.2s"),
        ])
        XCTAssertEqual(AgentTurnWatch.ending(of: done, sent: "Again"), .answered)
        let failedTurn = SessionTranscript(agent: .grok, title: nil, entries: [
            Entry(kind: .user, text: "Again"), Entry(kind: .assistant, text: "Working on it."),
            Entry(kind: .note, text: "Turn failed in 1.5s: Stream ended. Try sending again.", mark: "┃"),
        ])
        XCTAssertEqual(AgentTurnWatch.ending(of: failedTurn, sent: "Again"), .stopped)
    }

    /// Grok, like Codex and the Antigravity CLI, heads each tool call on a
    /// line of its own; Claude Code folds a run into one line.
    func testStepAgentsHeadEachCall() throws {
        XCTAssertFalse(SessionTranscript.Agent.claudeCode.headsEachStep)
        XCTAssertTrue(SessionTranscript.Agent.codex.headsEachStep)
        XCTAssertTrue(SessionTranscript.Agent.grok.headsEachStep)
        XCTAssertTrue(SessionTranscript.Agent.antigravity.headsEachStep)
        let run = [
            Entry(kind: .tool(name: "Ran"), text: "ls -la"),
            Entry(kind: .toolResult(failed: false), text: "total 0"),
            Entry(kind: .tool(name: "Read"), text: "notes/todo.md"),
        ]
        XCTAssertEqual(SessionTranscript.stepHeadings(run), ["Ran  ls -la", "Read  notes/todo.md"])
    }

    func testGrokUserTextKeepsImagesAndDropsItsOwnContext() {
        XCTAssertEqual(
            GrokUserText.typed("<image_files>\n1. /tmp/a.png\n</image_files>\n<user_query>\nWhat is this?\n</user_query>", reason: nil, prompted: true),
            "[Image: /tmp/a.png]\nWhat is this?"
        )
        XCTAssertNil(GrokUserText.typed("<user_info>\nOS Version: linux\n</user_info>", reason: nil, prompted: false))
        XCTAssertNil(GrokUserText.typed("plain words", reason: "system_reminder", prompted: true))
    }

    /// Steps of an Antigravity CLI conversation, as `transcript_full.jsonl` keeps them.
    private static let agyLog = [
        #"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-02T15:05:27Z","content":"<USER_REQUEST>\nRun ls -la here.\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: 2026-12-02T23:05:27+08:00.\n</ADDITIONAL_METADATA>"}"#,
        #"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T15:05:27Z","model":"gemini-4-neon-high","tool_calls":[{"name":"run_command","args":{"CommandLine":"ls -la","WaitMsBeforeAsync":5000,"toolSummary":"List directory contents"}}]}"#,
        #"{"step_index":2,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-02T15:05:31Z","content":"Created At: 2026-12-02T23:05:31+08:00\nCompleted At: 2026-12-02T23:05:32+08:00\nCommand exited with code 0.\n\nCommand output:\ntotal 0\r\n"}"#,
        #"{"step_index":3,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-02T15:08:50Z","content":"Command exited with code 6.\n\nCommand output:\ncurl: (6) Could not resolve host"}"#,
        #"{"step_index":4,"source":"SYSTEM","type":"SYSTEM_MESSAGE","status":"DONE","content":"A note for the model"}"#,
        #"{"step_index":5,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T15:05:32Z","model":"gemini-4-neon-high","content":"The directory is empty."}"#,
    ].joined(separator: "\n")

    func testAgyLogKeepsTheConversation() throws {
        let transcript = try XCTUnwrap(SessionTranscript.parse(Self.agyLog))
        XCTAssertEqual(transcript.agent, .antigravity)
        XCTAssertEqual(transcript.entries, [
            Entry(kind: .user, text: "Run ls -la here."),
            Entry(kind: .tool(name: "Ran"), text: "ls -la"),
            Entry(kind: .toolResult(failed: false), text: "Command exited with code 0.\n\nCommand output:\ntotal 0"),
            Entry(kind: .toolResult(failed: true), text: "Command exited with code 6.\n\nCommand output:\ncurl: (6) Could not resolve host"),
            Entry(kind: .assistant, text: "The directory is empty."),
        ])
        XCTAssertEqual(AgyUserText.typed("<ADDITIONAL_METADATA>\nonly notes\n</ADDITIONAL_METADATA>"), nil)
        XCTAssertEqual(AgyUserText.typed("plain words"), "plain words")
    }

    // MARK: - Grok's screens

    func testGrokBoxEmptyAndTyped() throws {
        XCTAssertEqual(GrokScreens.inputBox(ansiScreen: try Self.fixture("grok/grok-ready.ansi"))?.isEmpty, true)
        XCTAssertEqual(GrokScreens.inputBox(ansiScreen: try Self.fixture("grok/grok-typed.ansi"))?.text, "first line draft")
        XCTAssertEqual(AgentScreens.inputBox(kind: .grok, ansiScreen: try Self.fixture("grok/grok-typed.ansi"))?.text, "first line draft")
    }

    func testGrokStatusLinesAreTheBoxEdgeAndTheKeys() throws {
        // Just started, Grok shows no keys under its box.
        XCTAssertEqual(GrokScreens.statusLines(screen: try Self.fixture("grok/grok-ready.ansi")), ["Grok 4.7 (high) · always-approve"])
        XCTAssertEqual(GrokScreens.statusLines(screen: try Self.fixture("grok/grok-working.txt")), [
            "Grok 4.7 (high) · always-approve",
            "Shift+Tab:mode  │  Ctrl+c:cancel  │  Ctrl+x:shortcuts",
        ])
    }

    func testGrokWorkingLine() throws {
        let activity = try XCTUnwrap(GrokScreens.activity(screen: try Self.fixture("grok/grok-working.txt")))
        XCTAssertEqual(activity.verb, "Waiting for response… 2.5s")
        XCTAssertEqual(activity.trailing, "2.5s ⇣1.33k")
        XCTAssertNil(GrokScreens.activity(screen: try Self.fixture("grok/grok-ready.ansi")))
    }

    func testGrokTrustQuestionIsADialogThoughHerdrSaysIdle() throws {
        let screen = try Self.fixture("grok/grok-trust.txt")
        let dialog = try XCTUnwrap(AgentScreens.idleDialog(kind: .grok, screen: screen))
        XCTAssertTrue(dialog.hasPrefix(GrokScreens.trustQuestion), dialog)
        XCTAssertTrue(dialog.hasSuffix("No, quit                     n"), dialog)
        XCTAssertEqual(AgentScreens.choiceKeys(kind: .grok, in: dialog), ["y", "n"])
        // No box: a message typed now would answer the question.
        XCTAssertNil(GrokScreens.inputBox(ansiScreen: screen))
        XCTAssertNil(AgentScreens.idleDialog(kind: .grok, screen: try Self.fixture("grok/grok-ready.ansi")))
    }

    func testGrokPermissionChoicesInTheirGutter() throws {
        let screen = try Self.fixture("grok/grok-permission.txt")
        let dialog = AgentScreens.dialog(kind: .grok, screen: screen)
        XCTAssertTrue(dialog.hasPrefix("›  Create hello.txt containing the word hi"), dialog)
        XCTAssertTrue(dialog.contains("2 (●) Yes, proceed"), dialog)
        XCTAssertTrue(dialog.contains("  (○) Yes, and don't ask again"), dialog)
        XCTAssertTrue(dialog.hasSuffix("Esc:scrollback"), dialog)
        XCTAssertEqual(AgentScreens.choiceKeys(kind: .grok, in: dialog), ["2", "3", "4"])
        XCTAssertNil(GrokScreens.inputBox(ansiScreen: screen))
        let asking = try XCTUnwrap(GrokScreens.activity(screen: screen))
        XCTAssertEqual(asking.verb, "Create hello.txt containing the word hi… 1.2s")
    }

    // MARK: - The Antigravity CLI's screens

    func testAgyBoxEmptyWithItsGreyHintAndTyped() throws {
        let ready = try Self.fixture("agy/agy-ready.ansi")
        XCTAssertEqual(AgyScreens.inputBox(ansiScreen: ready)?.isEmpty, true, "The grey hint is not typed text")
        XCTAssertEqual(AgyScreens.inputBox(ansiScreen: try Self.fixture("agy/agy-typed.ansi"))?.text, "first line draft")
        XCTAssertEqual(AgyScreens.statusLines(screen: ready)?.count, 1)
        XCTAssertTrue(AgyScreens.statusLines(screen: ready)?.first?.hasSuffix("auto · Gemini 4 Neon · high") == true)
    }

    func testAgyWorkingLineAndItsTip() throws {
        let activity = try XCTUnwrap(AgyScreens.activity(screen: try Self.fixture("agy/agy-working.txt")))
        XCTAssertEqual(activity.verb, "Running command...")
        XCTAssertEqual(activity.notes, ["Tip: When rejecting an edit, press tab to amend with feedback explaining why."])
        XCTAssertNil(AgyScreens.activity(screen: try Self.fixture("agy/agy-ready.ansi")))
    }

    func testAgyPermissionIsNumberedAsClaudeCodes() throws {
        let screen = try Self.fixture("agy/agy-permission.txt")
        let dialog = AgentScreens.dialog(kind: .agy, screen: screen)
        XCTAssertTrue(dialog.contains("Run this command?"), dialog)
        XCTAssertEqual(AgentScreens.choiceKeys(kind: .agy, in: dialog), ["1", "2", "3", "4"])
        XCTAssertNil(AgyScreens.inputBox(ansiScreen: screen))
    }

    func testAgyTrustDialogHasNoNumbers() throws {
        let dialog = AgentScreens.dialog(kind: .agy, screen: try Self.fixture("agy/agy-trust.txt"))
        XCTAssertTrue(dialog.contains("Yes, I trust this folder"), dialog)
        // The screen picks it with ↑ ↓ and Enter.
        XCTAssertEqual(AgentScreens.choiceKeys(kind: .agy, in: dialog), [])
    }

    // MARK: - Idle tabs

    func testIdleTabsReadBothScreens() throws {
        XCTAssertTrue(AgentIdleTabs.restsEmpty(screen: try Self.fixture("grok/grok-ready.ansi"), kind: .grok))
        XCTAssertFalse(AgentIdleTabs.restsEmpty(screen: try Self.fixture("grok/grok-typed.ansi"), kind: .grok))
        XCTAssertFalse(AgentIdleTabs.restsEmpty(screen: try Self.fixture("grok/grok-trust.txt"), kind: .grok))
        XCTAssertTrue(AgentIdleTabs.restsEmpty(screen: try Self.fixture("agy/agy-ready.ansi"), kind: .agy))
        XCTAssertFalse(AgentIdleTabs.restsEmpty(screen: try Self.fixture("agy/agy-working.txt"), kind: .agy))
        let command = AgentIdleTabs.logCommand(home: grok, sessionIds: ["01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001"])
        XCTAssertTrue(command.contains("sessions/*/01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001/chat_history.jsonl"), command)
        let agyCommand = AgentIdleTabs.logCommand(home: agy, sessionIds: [agyId])
        XCTAssertTrue(agyCommand.contains("brain/\(agyId)/.system_generated/logs/transcript_full.jsonl"), agyCommand)
        let logs = try XCTUnwrap(AgentIdleTabs.parseLogs("xf-log \(agyId) 0 1796223927\nxf-done", kind: .agy))
        XCTAssertEqual(logs[agyId]?.file.modified, Date(timeIntervalSince1970: 1_796_223_927))
    }

    // MARK: - Starting them

    func testStartAndResumeArguments() {
        let options = AgentStartOptions(mode: "plan", effort: "high", model: "grok-4.6")
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .grok, resume: nil, newSessionId: "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b", options: options),
            ["--permission-mode", "plan", "--model", "grok-4.6", "--reasoning-effort", "high", "--session-id", "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b"],
            "a model picked from Grok's own list goes on its command line"
        )
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .grok, resume: "abc", options: AgentStartOptions(mode: AgentStartOptions.bypassMode)),
            ["--permission-mode", "bypassPermissions", "--resume", "abc"]
        )
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .agy, resume: agyId, options: AgentStartOptions(mode: "acceptEdits", effort: "max")),
            ["--mode", "accept-edits", "--effort", "max", "--conversation", agyId]
        )
        XCTAssertEqual(
            HerdrCLI.agentArguments(kind: .agy, resume: nil, newSessionId: "ignored", options: AgentStartOptions(mode: AgentStartOptions.bypassMode)),
            ["--dangerously-skip-permissions"],
            "The Antigravity CLI takes no id for a new conversation"
        )
        XCTAssertEqual(AgentStartOptions(effort: "max").known(for: .grok).effort, nil)
        XCTAssertEqual(AgentStartOptions(mode: "default").known(for: .agy).mode, nil)
        XCTAssertTrue(AgentKind.grok.takesSessionId)
        XCTAssertFalse(AgentKind.agy.takesSessionId)
        // The form's /new tip only where the session screen follows /new.
        XCTAssertEqual(AgentKind.agy.herdrSource, "herdr:antigravity_cli")
        XCTAssertEqual(AgentKind.grok.herdrSource, "herdr:grok")
        XCTAssertTrue(HerdrCLI().reportSession(paneId: "w1:p2", kind: .agy, sessionId: agyId).contains("herdr:antigravity_cli"))
    }

    // MARK: - The session a process runs

    /// Grok Build's own model list (`~/.grok/models_cache.json`, its shape in
    /// 1.0.92): New Session offers its models in its order with the efforts
    /// each takes, and puts the pick on the command line.
    func testGrokModelListGivesTheStartOptions() throws {
        let file = """
        {"fetched_at":"2026-12-03T06:10:13Z","grok_version":"1.0.92","models":{
         "grok-4.7":{"info":{"id":"grok-4.7","name":"Grok 4.7","description":"The latest model","hidden":false,
          "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":[
           {"id":"xhigh","value":"xhigh","label":"Extra High","default":false},{"id":"high","value":"high","label":"High","default":true},
           {"id":"medium","value":"medium","label":"Medium","default":false},{"id":"low","value":"low","label":"Low","default":false}]}},
         "grok-4.7-build-fast":{"info":{"id":"grok-4.7-build-fast","name":"Grok 4.7 Fast","description":"Fast variant.","hidden":false,
          "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":[
           {"id":"high","value":"high","default":true},{"id":"low","value":"low","default":false}]}},
         "grok-4.5":{"info":{"id":"grok-4.5","name":"Grok 4.5","description":null,"hidden":false,
          "reasoning_effort":"high","supports_reasoning_effort":true,"reasoning_efforts":[
           {"id":"high","value":"high","default":true},{"id":"medium","value":"medium","default":false},{"id":"low","value":"low","default":false}]}},
         "grok-internal":{"info":{"id":"grok-internal","name":"Internal","hidden":true,"reasoning_efforts":[]}}
        }}
        """
        let catalog = try XCTUnwrap(CodexModelCatalog.parse(Data(file.utf8)))
        XCTAssertEqual(catalog.listed.map(\.slug), ["grok-4.7", "grok-4.7-build-fast", "grok-4.5"], "in the file's order, the hidden one left out")
        XCTAssertEqual(catalog.model("grok-4.7")?.efforts, ["low", "medium", "high", "xhigh"])
        XCTAssertEqual(catalog.model("grok-4.7")?.defaultEffort, "high")
        XCTAssertEqual(catalog.model("grok-4.7")?.summary, "The latest model")
        XCTAssertNil(catalog.model("grok-4.5")?.summary)
        XCTAssertEqual(CodexModelCatalog.displayName("grok-4.7-build-fast", in: catalog), "Grok 4.7 Fast")

        XCTAssertEqual(AgentStartOptions.models(for: .grok, codex: catalog), ["grok-4.7", "grok-4.7-build-fast", "grok-4.5"])
        XCTAssertEqual(AgentStartOptions.models(for: .grok, codex: nil), [], "no list read: its settings decide")
        XCTAssertEqual(AgentStartOptions.efforts(for: .grok, model: "grok-4.5", codex: catalog), ["low", "medium", "high"])
        XCTAssertEqual(AgentStartOptions.efforts(for: .grok, model: nil, codex: catalog), ["low", "medium", "high", "xhigh"])
        XCTAssertEqual(AgentStartOptions.efforts(for: .grok, model: nil, codex: nil), AgentStartOptions.grokEfforts)

        let picked = AgentStartOptions(mode: "default", effort: "high", model: "grok-4.7-build-fast")
        XCTAssertEqual(
            picked.arguments(for: .grok, codex: catalog),
            ["--permission-mode", "default", "--model", "grok-4.7-build-fast", "--reasoning-effort", "high"]
        )
        // An effort the model does not take, and a model the list lacks, are dropped.
        XCTAssertEqual(AgentStartOptions(effort: "xhigh", model: "grok-4.5").known(for: .grok, codex: catalog), AgentStartOptions(model: "grok-4.5"))
        XCTAssertNil(AgentStartOptions(model: "grok-9").known(for: .grok, codex: catalog).model)
        // Before the list is read, a model picked from it stays.
        XCTAssertEqual(AgentStartOptions(model: "grok-4.5").known(for: .grok).model, "grok-4.5")
    }

    func testProcessSessionsByAgent() {
        let output = """
        xf-ps default/w1:p2 8ABC0004-EF56-4A01-AB23-456789ABCDEF
        xf-ps default/w1:p3 not-a-session
        xf-ps w2:p1 01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001
        xf-done
        """
        XCTAssertEqual(AgentProcessSession.parse(output), [
            "default/w1:p2": agyId,
            "w2:p1": "01a2aaaa-bbbb-7ccc-8ddd-eeeeffff0001",
        ])
        let agents = [
            HerdrAgent(paneId: "w1:p2", agent: "agy", session: "default"),
            HerdrAgent(paneId: "w1:p3", agent: "codex", session: "default"),
            HerdrAgent(paneId: "w1:p4", agent: "grok", session: "flow"),
        ]
        let command = AgentProcessSession.herdrCommand(agents)
        XCTAssertTrue(command.contains("xf_sid agy"), command)
        XCTAssertTrue(command.contains("xf_sid grok"), command)
        XCTAssertFalse(command.contains("xf_sid codex"), "Codex keeps no record of its processes")
        XCTAssertTrue(command.contains("'\\''--session'\\'' '\\''flow'\\''"), command)
        let pids = AgentProcessSession.pidCommand([(id: "t1", kind: .claude, pid: 4242), (id: "t2", kind: .codex, pid: 7)])
        XCTAssertTrue(pids.contains("xf_rec 4242"), pids)
        XCTAssertFalse(pids.contains("xf_sid codex"), pids)
    }

    /// Claude Code merges each change into the record it reads back, so one
    /// short write over a longer record leaves bytes after the JSON, and the
    /// record names the same session from then on, through every `/clear`
    /// and `/resume`. Such a record is not read.
    func testAClaudeCodeRecordIsReadOnlyWhenItIsWholeJSON() {
        let old = "5a1b2c3d-0000-4000-8000-000000000000"
        let now = "c0ffee01-0000-4000-8000-000000000000"
        let output = """
        xf-rec default/w1:p1 {"pid":101,"sessionId":"\(old)","cwd":"/work/demo","kind":"interactive"}87,"waitingFor":"input needed"}
        xf-rec default/w1:p1 {"pid":102,"sessionId":"\(now)","procStart":"Sat Dec  5 10:00:00 2026","kind":"interactive","name":"a \\"quoted\\" name"}
        xf-rec default/w1:p2 {"pid":201,"sessionId":"\(old)","kind":"print"}
        xf-rec default/w1:p3 {"pid":301,"sessionId":"\(old.uppercased())"}
        xf-rec default/w1:p3 {"pid":302,"sessionId":"\(now)","kind":"interactive"}
        xf-rec default/w1:p4 {"pid":401,"sessionId":"not-a-session","kind":"interactive"}
        xf-done
        """
        XCTAssertEqual(AgentProcessSession.parse(output), [
            "default/w1:p1": now,
            "default/w1:p3": old,
        ], "the record with bytes after it, another Claude Code's task and a broken id are passed over; the first whole one counts")
        let pane = HerdrAgent(paneId: "w1:p1", agent: "claude", sessionId: old, session: "default")
        let command = AgentProcessSession.herdrCommand([pane])
        XCTAssertTrue(command.contains(#"r=$(xf_rec "$p")"#), command)
        XCTAssertFalse(command.contains("break"), "every process's record is printed: the first whole one counts")
        XCTAssertTrue(AgentProcessSession.lookup.contains(#"tr -d '\n\r'"#), AgentProcessSession.lookup)
    }

    func testNewSessionsInTheSameProcess() {
        XCTAssertTrue(AgentProcessSession.movesOn(.grok))
        XCTAssertTrue(AgentProcessSession.movesOn(.agy))
        XCTAssertFalse(AgentProcessSession.movesOn(.claude), "Herdr's hook follows Claude Code's /clear")
        XCTAssertTrue(AgentProcessSession.asksAgain(.claude), "without the hook, its record tells of a /clear or a /resume")
        XCTAssertTrue(AgentProcessSession.asksAgain(.grok))
        XCTAssertFalse(AgentProcessSession.asksAgain(.codex))
        XCTAssertTrue(AgentProcessSession.startsNew("/new", kind: .grok))
        XCTAssertTrue(AgentProcessSession.startsNew("  /new  \n", kind: .grok))
        XCTAssertFalse(AgentProcessSession.startsNew("/newer", kind: .grok))
        XCTAssertFalse(AgentProcessSession.startsNew("/clear", kind: .grok), "Grok's /clear empties the screen only")
        XCTAssertFalse(AgentProcessSession.startsNew("please run /new", kind: .grok))
        XCTAssertTrue(AgentProcessSession.startsNew("/clear", kind: .agy))
        XCTAssertTrue(AgentProcessSession.startsNew("/new", kind: .agy))
        XCTAssertFalse(AgentProcessSession.startsNew("/new", kind: .claude))
        // Grok Build keeps the old session beside the new one: the newest is read.
        XCTAssertTrue(AgentProcessSession.lookup.contains("opened_at"), AgentProcessSession.lookup)
        XCTAssertTrue(AgentProcessSession.lookup.contains("sort | tail -n 1"), AgentProcessSession.lookup)
    }

    func testPaneSessionMemoryHoldsUntilHerdrNamesAnother() {
        let memory = PaneSessionMemory()
        let old = "11111111-1111-4111-8111-111111111111"
        let new = "22222222-2222-4222-8222-222222222222"
        let pane = HerdrAgent(paneId: "w1:p1", agent: "grok", sessionId: old, session: "default")
        memory.remember("c", agent: pane, named: old, session: new)
        XCTAssertEqual(memory.session("c", agent: pane), new, "Herdr still names the old one")
        XCTAssertNil(memory.session("other", agent: pane))
        // A new process in the pane: Herdr names its session, and is right again.
        let restarted = HerdrAgent(paneId: "w1:p1", agent: "grok", sessionId: "33333333-3333-4333-8333-333333333333", session: "default")
        XCTAssertNil(memory.session("c", agent: restarted))
        XCTAssertNil(memory.session("c", agent: pane), "forgotten once Herdr moved on")
        // Found from the session screen: the next list says what Herdr names.
        memory.remember("c", agent: pane, named: nil, session: new)
        XCTAssertEqual(memory.session("c", agent: pane), new)
        XCTAssertEqual(memory.session("c", agent: pane), new)
        memory.forget("c", except: [])
        XCTAssertNil(memory.session("c", agent: pane))
        // Herdr caught up with the move.
        memory.remember("c", agent: pane, named: nil, session: old)
        XCTAssertNil(memory.session("c", agent: pane))
    }

    func testAPaneThatLeftItsSessionRunsNoKnownOneUntilHerdrNamesAnother() {
        let memory = PaneSessionMemory()
        let left = "11111111-1111-4111-8111-111111111111"
        let pane = HerdrAgent(paneId: "w1:p1", agent: "claude", sessionId: left, session: "default")
        memory.rememberUnknown("c", agent: pane, named: left)
        XCTAssertEqual(memory.look("c", agent: pane), .unknown)
        XCTAssertNil(memory.session("c", agent: pane), "no session to show")
        XCTAssertEqual(memory.unknownBasis("c", agentId: pane.id), left, "its logs are read from there")
        XCTAssertNil(memory.unknownBasis("other", agentId: pane.id))
        // Herdr was told the session the pane took up.
        let told = HerdrAgent(paneId: "w1:p1", agent: "claude", sessionId: "22222222-2222-4222-8222-222222222222", session: "default")
        XCTAssertEqual(memory.look("c", agent: told), .herdr)
        XCTAssertNil(memory.unknownBasis("c", agentId: pane.id), "forgotten")
        // A move found later replaces it.
        memory.rememberUnknown("c", agent: pane, named: left)
        memory.remember("c", agent: pane, named: nil, session: "33333333-3333-4333-8333-333333333333")
        XCTAssertEqual(memory.look("c", agent: pane), .session("33333333-3333-4333-8333-333333333333"))
        XCTAssertNil(memory.unknownBasis("c", agentId: pane.id))
    }

    // MARK: - Grok's dialog keys

    func testGrokPermissionKeysMoveWithTabAndCancelWithCtrlC() throws {
        let dialog = AgentScreens.dialog(kind: .grok, screen: try Self.fixture("grok/grok-permission.txt"))
        let keys = AgentScreens.dialogKeys(kind: .grok, in: dialog)
        // The always-approve row has no number: Tab reaches it, Enter picks it.
        XCTAssertEqual(keys.map(\.key), ["2", "3", "4", "tab", "enter", "ctrl+c"])
        XCTAssertFalse(keys.contains { $0.key == "esc" }, "Esc only moves the focus to the scrollback")
        // With the focus on the scrollback, Tab brings it back.
        let away = try Self.fixture("grok/grok-permission-scrollback.txt")
        let awayKeys = AgentScreens.dialogKeys(kind: .grok, in: AgentScreens.dialog(kind: .grok, screen: away)).map(\.key)
        XCTAssertTrue(awayKeys.contains("tab"), "\(awayKeys)")
        XCTAssertTrue(awayKeys.contains("ctrl+c"), "\(awayKeys)")
        // The trust question takes its letters and Enter.
        let trust = try XCTUnwrap(AgentScreens.idleDialog(kind: .grok, screen: try Self.fixture("grok/grok-trust.txt")))
        XCTAssertEqual(AgentScreens.dialogKeys(kind: .grok, in: trust).map(\.key), ["y", "n", "enter"])
        // The Antigravity CLI's keep Esc.
        let agy = AgentScreens.dialog(kind: .agy, screen: try Self.fixture("agy/agy-permission.txt"))
        XCTAssertEqual(AgentScreens.dialogKeys(kind: .agy, in: agy).suffix(2).map(\.key), ["esc", "enter"])
    }

    // MARK: - Switching a running one

    func testGrokLookIsTheBoxEdge() throws {
        let cases: [(String, String)] = [
            ("grok/grok-mode-normal.ansi", "default"),
            ("grok/grok-mode-plan.ansi", "plan"),
            ("grok/grok-mode-auto-review.ansi", "auto"),
            ("grok/grok-mode-always-approve.ansi", AgentStartOptions.bypassMode),
        ]
        for (name, mode) in cases {
            let look = try XCTUnwrap(AgentRemote.liveLook(kind: .grok, screen: try Self.fixture(name)), name)
            XCTAssertEqual(look, AgentLiveLook(mode: mode, model: "Grok 4.7", effort: "high"), name)
        }
        let switched = try XCTUnwrap(AgentRemote.liveLook(kind: .grok, screen: try Self.fixture("grok/grok-model-switched.ansi")))
        XCTAssertEqual(switched.model, "Grok 4.6")
        XCTAssertNil(AgentRemote.liveLook(kind: .grok, screen: try Self.fixture("grok/grok-permission.txt")), "a dialog is up")
    }

    func testGrokPickerStepsInItsWords() throws {
        let models = try XCTUnwrap(AgentRemote.step(kind: .grok, screen: try Self.fixture("grok/grok-model.txt")))
        XCTAssertEqual(models, AgentLiveStep(choice: .model, rows: ["Grok 4.7", "Grok 4.7 Fast", "Grok 4.6", "Grok 4.5"], current: 0))
        XCTAssertEqual(GrokScreens.picker(screen: try Self.fixture("grok/grok-model.txt"))?.cursor, 0)
        XCTAssertEqual(GrokScreens.picker(screen: try Self.fixture("grok/grok-model-cursor.ansi"))?.cursor, 2)
        let windows = try XCTUnwrap(AgentRemote.step(kind: .grok, screen: try Self.fixture("grok/grok-model-window.txt")))
        XCTAssertEqual(windows.choice, .window)
        XCTAssertEqual(windows.rows, ["256k Default · 256000 tokens", "500k 500000 tokens"])
        let efforts = try XCTUnwrap(GrokScreens.picker(screen: try Self.fixture("grok/grok-model-effort.ansi")))
        XCTAssertEqual(efforts.choice, .effort)
        XCTAssertEqual(efforts.rows.map(\.label), ["Extra High", "High", "Medium", "Low"])
        XCTAssertEqual(efforts.cursor, 1)
        // `/effort` marks the level it runs "(active)".
        let effort = try XCTUnwrap(AgentRemote.step(kind: .grok, screen: try Self.fixture("grok/grok-effort.ansi")))
        XCTAssertEqual(effort, AgentLiveStep(choice: .effort, rows: ["Extra High", "High", "Medium", "Low"], current: 1, mark: "(active)"))
        // The list of commands while one is typed is not a picker.
        XCTAssertNil(AgentRemote.step(kind: .grok, screen: try Self.fixture("grok/grok-slash.txt")))
        XCTAssertNil(AgentRemote.step(kind: .grok, screen: try Self.fixture("grok/grok-mode-normal.ansi")))
    }

    func testAgyFooterNamesModeModelAndEffort() throws {
        let cases: [(String, String)] = [
            ("agy/agy-mode-plan.ansi", "plan"),
            ("agy/agy-mode-default.ansi", "default"),
            ("agy/agy-mode-accept-edits.ansi", "acceptEdits"),
            ("agy/agy-mode-auto.ansi", "auto"),
        ]
        for (name, mode) in cases {
            let look = try XCTUnwrap(AgentRemote.liveLook(kind: .agy, screen: try Self.fixture(name)), name)
            XCTAssertEqual(look, AgentLiveLook(mode: mode, model: "Gemini 4 Neon", effort: "high"), name)
        }
        // A picker over the box: not back yet.
        XCTAssertNil(AgyScreens.footer(screen: try Self.fixture("agy/agy-model.txt")))
        XCTAssertNil(AgyScreens.footer(screen: try Self.fixture("agy/agy-effort.txt")))
    }

    func testAgyPickersAndTheirEffortSlider() throws {
        let picker = try XCTUnwrap(AgyScreens.modelPicker(screen: try Self.fixture("agy/agy-model.txt")))
        XCTAssertEqual(picker.rows.map(\.label), [
            "Gemini 4 Neon", "Gemini 4 Carbon", "Gemini 4 Hydrogen", "Orchestrator", "Claude Opus 5.5", "Claude Sonnet 5.5",
        ])
        XCTAssertEqual(picker.rows.firstIndex(where: \.isCurrent), 0)
        XCTAssertEqual(picker.cursor, 0)
        XCTAssertEqual(picker.slider, AgyScreens.EffortSlider(levels: ["low", "medium", "high", "xhigh"], selected: 2))
        let carbon = try XCTUnwrap(AgyScreens.modelPicker(screen: try Self.fixture("agy/agy-model-carbon.ansi")))
        XCTAssertEqual(carbon.cursor, 1)
        XCTAssertEqual(carbon.slider?.levels, ["low", "medium", "high"])
        let step = try XCTUnwrap(AgentRemote.step(kind: .agy, screen: try Self.fixture("agy/agy-model.txt")))
        XCTAssertEqual(step.choice, .model)
        let effort = try XCTUnwrap(AgentRemote.step(kind: .agy, screen: try Self.fixture("agy/agy-effort.txt")))
        XCTAssertEqual(effort, AgentLiveStep(choice: .effort, rows: ["low", "medium", "high"], current: 0))
        XCTAssertNil(AgentRemote.step(kind: .agy, screen: try Self.fixture("agy/agy-mode-auto.ansi")))
    }

    func testWhichSwitchesTheAgentSaves() {
        let grok = "~/.grok/config.toml"
        XCTAssertEqual(AgentKind.grok.liveSwitchSaves(.model), grok)
        XCTAssertEqual(AgentKind.agy.liveSwitchSaves(.model), "~/.gemini/antigravity-cli/settings.json")
        XCTAssertNil(AgentKind.agy.liveSwitchSaves(.mode), "its modes stay with the session")
        XCTAssertNil(AgentKind.claude.liveSwitchSaves(.model))
        // Grok Build saves every mode Shift+Tab stops at, but Plan.
        XCTAssertNil(AgentKind.grok.liveModeSaves(from: "default", to: "plan"))
        XCTAssertEqual(AgentKind.grok.liveModeSaves(from: AgentStartOptions.bypassMode, to: "plan"), grok, "passes Normal")
        XCTAssertEqual(AgentKind.grok.liveModeSaves(from: "plan", to: "auto"), grok)
        XCTAssertNil(AgentKind.grok.liveModeSaves(from: "plan", to: "plan"))
        XCTAssertEqual(AgentKind.grok.liveModeSaves(from: nil, to: "plan"), grok, "not known: named to be safe")
        XCTAssertNil(AgentKind.agy.liveModeSaves(from: "auto", to: "plan"))
        XCTAssertEqual(AgentKind.grok.liveModes, [AgentStartOptions.bypassMode, "default", "plan", "auto"])
        XCTAssertEqual(AgentKind.agy.liveModes, ["auto", "plan", "default", "acceptEdits"])
    }

    // MARK: - Marks

    func testGrokMarkIsItsBrailleLogo() {
        let art = TerminalPixelArt.grokBuild
        XCTAssertEqual(art.width, 28)
        XCTAssertEqual(art.height, 28)
        // ⣀ in the first row's seventh cell: its two bottom dots.
        XCTAssertEqual(art.pixel(x: 12, y: 3), 0x6C6C6C)
        XCTAssertEqual(art.pixel(x: 13, y: 3), 0x6C6C6C)
        XCTAssertNil(art.pixel(x: 12, y: 2))
        XCTAssertEqual(AgentMark.of(.grok), .pixels(.grokBuild))
    }

    func testAgyMarkKeepsEveryCellsColours() throws {
        let art = TerminalPixelArt.antigravityCLI
        XCTAssertEqual(art.width, 14)
        XCTAssertEqual(art.height, 10)
        // ▄ then ▀ on a background: the top of the A.
        XCTAssertNil(art.pixel(x: 6, y: 0))
        XCTAssertEqual(art.pixel(x: 6, y: 1), 0xDBB131)
        XCTAssertEqual(art.pixel(x: 7, y: 0), 0xF2922E)
        XCTAssertEqual(art.pixel(x: 7, y: 1), 0xF6912E)
        // The hole under the crossbar.
        XCTAssertEqual(art.pixel(x: 7, y: 4), 0x5C91B3)
        XCTAssertNil(art.pixel(x: 7, y: 5))
        let bounds = try XCTUnwrap(art.paintedBounds)
        XCTAssertEqual(bounds.x, 2)
        XCTAssertEqual(bounds.width, 12)
        XCTAssertEqual(bounds.height, 10)
    }
}
