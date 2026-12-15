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

    /// Steps of an Antigravity CLI conversation, as `transcript_full.jsonl` keeps them.
    private static let agyLog = [
        #"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-02T15:05:27Z","content":"<USER_REQUEST>\nRun ls -la here.\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: 2026-12-02T23:05:27+08:00.\n</ADDITIONAL_METADATA>"}"#,
        #"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T15:05:27Z","model":"gemini-4-neon-high","tool_calls":[{"name":"run_command","args":{"CommandLine":"ls -la","WaitMsBeforeAsync":5000,"toolSummary":"List directory contents"}}]}"#,
        #"{"step_index":2,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-02T15:05:31Z","content":"Created At: 2026-12-02T23:05:31+08:00\nCompleted At: 2026-12-02T23:05:32+08:00\nCommand exited with code 0.\n\nCommand output:\ntotal 0\r\n"}"#,
        #"{"step_index":3,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-02T15:08:50Z","content":"Command exited with code 6.\n\nCommand output:\ncurl: (6) Could not resolve host"}"#,
        #"{"step_index":4,"source":"SYSTEM","type":"SYSTEM_MESSAGE","status":"DONE","content":"A note for the model"}"#,
        #"{"step_index":5,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-02T15:05:32Z","model":"gemini-4-neon-high","content":"The directory is empty."}"#,
    ].joined(separator: "\n")

    // MARK: - Grok's screens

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

    // MARK: - The Antigravity CLI's screens

    // MARK: - Idle tabs

    // MARK: - Starting them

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

    // MARK: - Grok's dialog keys

    // MARK: - Switching a running one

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
