import XCTest
@testable import MuxviewCore

/// Grok Build (1.0.92) and the Antigravity CLI (1.5.22) as agent apps: where
/// their sessions are, how their logs read, what their screens show (read
/// through Herdr 0.9.5 on 2026-12-02, with the paths replaced), how XFiles
/// starts them, and how a running one is tied to its log.
final class GrokAgyTests: XCTestCase {
    private typealias Entry = SessionTranscript.Entry

    private let grok = AgentHome(kind: .grok, path: "/home/dev/.grok", binaryInstalled: true)
    private let agy = AgentHome(kind: .agy, path: "/home/dev/.gemini/antigravity-cli", binaryInstalled: true)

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
