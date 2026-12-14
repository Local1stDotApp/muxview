import XCTest
@testable import MuxviewCore

final class SessionTranscriptTests: XCTestCase {
    private typealias Entry = SessionTranscript.Entry

    private static let claudeLog = [
        #"{"type":"mode","mode":"default","sessionId":"s"}"#,
        #"{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>ignore</local-command-caveat>"}}"#,
        #"{"type":"user","message":{"role":"user","content":"Why does the build fail?<system-reminder>hidden note</system-reminder>"}}"#,
        #"{"type":"ai-title","aiTitle":"Fix the build","sessionId":"s"}"#,
        #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"","signature":"x"}]}}"#,
        #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"swift build\n2>&1 | tail -5","description":"Build"}}]}}"#,
        #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":[{"type":"text","text":"error: no such module"}]}]}}"#,
        #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"The module is **missing**."}]}}"#,
        #"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"subagent chatter"}]}}"#,
        #"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued"}}"#,
        #"{"type":"user","message":{"role":"user","content":"<command-name>/compact</command-name><command-args>keep the plan</command-args>"}}"#,
    ].joined(separator: "\n")

    func testClaudeCodeSessionKeepsOnlyTheConversation() throws {
        let transcript = try XCTUnwrap(SessionTranscript.parse(Self.claudeLog))
        XCTAssertEqual(transcript.agent, .claudeCode)
        XCTAssertEqual(transcript.title, "Fix the build")
        XCTAssertEqual(transcript.entries, [
            Entry(kind: .user, text: "Why does the build fail?"),
            Entry(kind: .tool(name: "Bash"), text: "swift build\n2>&1 | tail -5"),
            Entry(kind: .toolResult(failed: true), text: "error: no such module"),
            Entry(kind: .assistant, text: "The module is **missing**."),
            Entry(kind: .user, text: "/compact keep the plan"),
            Entry(kind: .compacted(automatic: false), text: "This session is being continued"),
        ])
    }

    /// The lines Claude Code 2.1.325 wrote for a /compact and an automatic
    /// compaction in one session, cut short; a /restart and a /fast between.
    private static let compactedLog = [
        #"{"type":"user","message":{"role":"user","content":"Ship it"}}"#,
        #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Shipped."}]}}"#,
        #"{"type":"system","subtype":"local_command","content":"<command-name>/restart</command-name>\n<command-message>restart</command-message>\n<command-args></command-args>","level":"info"}"#,
        #"{"type":"system","subtype":"local_command","content":"<local-command-stdout>Successfully updated from 2.1.323 to version 2.1.325</local-command-stdout>","level":"info"}"#,
        #"{"parentUuid":null,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","level":"info","compactMetadata":{"trigger":"manual","preTokens":544289,"postTokens":14580}}"#,
        #"{"type":"user","isVisibleInTranscriptOnly":true,"isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context. The summary below covers the earlier portion of the conversation.\n\n<system-reminder>\n<tools-used-before-summary>Agent, Bash</tools-used-before-summary>\n</system-reminder>\nSummary:\n1. Primary Request and Intent:\n   Ship the release.\n\nIf you need specific details from before compaction (like exact code snippets), read the full transcript at: /home/me/.claude/projects/p/s.jsonl\nContinue the conversation from where it left off."}}"#,
        #"{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>The command below was run directly in Claude Code.</local-command-caveat>"}}"#,
        #"{"type":"user","message":{"role":"user","content":"<command-name>/compact</command-name>\n            <command-message>compact</command-message>\n            <command-args></command-args>"}}"#,
        #"{"type":"user","message":{"role":"user","content":"<local-command-stdout>\u001b[2mCompacted (ctrl+o to see full summary)\u001b[22m</local-command-stdout>"}}"#,
        #"{"type":"user","message":{"role":"user","content":"<command-name>/fast</command-name>\n<command-args></command-args>"}}"#,
        #"{"type":"user","message":{"role":"user","content":"<local-command-stdout>\u001b[1mFast mode OFF\u001b[22m</local-command-stdout>"}}"#,
        #"{"type":"system","subtype":"local_command","content":"<local-command-stdout></local-command-stdout>","level":"info"}"#,
        #"{"type":"system","subtype":"turn_duration","durationMs":474236,"messageCount":108}"#,
        #"{"type":"user","message":{"role":"user","content":"Next question"}}"#,
        #"{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto","preTokens":249046}}"#,
        #"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":[{"type":"text","text":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nAuto summary"}]}}"#,
        #"{"type":"system","subtype":"informational","content":"Compacted while idle, before the prompt cache expired","level":"notice"}"#,
        #"{"type":"system","subtype":"away_summary","content":"Recap of the work"}"#,
        #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Continuing."}]}}"#,
    ].joined(separator: "\n")

    func testACompactionShowsWhereItHappenedWithItsSummary() throws {
        let transcript = try XCTUnwrap(SessionTranscript.parse(Self.compactedLog))
        XCTAssertEqual(transcript.entries, [
            Entry(kind: .user, text: "Ship it"),
            Entry(kind: .assistant, text: "Shipped."),
            Entry(kind: .user, text: "/restart"),
            Entry(kind: .note, text: "Successfully updated from 2.1.323 to version 2.1.325"),
            // Written after the break, the command goes above it, and the
            // break stands for "Compacted (ctrl+o to see full summary)".
            Entry(kind: .user, text: "/compact"),
            Entry(kind: .compacted(automatic: false), text: "1. Primary Request and Intent:\n   Ship the release."),
            Entry(kind: .user, text: "/fast"),
            Entry(kind: .note, text: "Fast mode OFF"),
            // "✻ Baked for 7m 54s", as the turn ends at the desk.
            Entry(kind: .turn(at: nil), text: "Baked for 7m 54s"),
            Entry(kind: .user, text: "Next question"),
            Entry(kind: .compacted(automatic: true), text: "Auto summary"),
            // Claude Code's own notices and its recap show, as at the desk.
            Entry(kind: .note, text: "Compacted while idle, before the prompt cache expired"),
            Entry(kind: .note, text: "recap: Recap of the work"),
            Entry(kind: .assistant, text: "Continuing."),
        ])
        // Each set off from the left with the mark the terminal gives it.
        XCTAssertEqual(transcript.entries.filter { $0.kind == .note }.map(\.mark), ["⎿", "⎿", "●", "※"])

        // Read line by line, as a growing log is, the same.
        var scanner = SessionTranscriptScanner()
        for line in Self.compactedLog.split(separator: "\n") { scanner.feed(Data((line + "\n").utf8)) }
        XCTAssertEqual(scanner.finish()?.entries, transcript.entries)
    }

    func testACompactionStillBeingWrittenShowsAtTheEnd() throws {
        let lines = Self.compactedLog.split(separator: "\n")
        let summarized = try XCTUnwrap(SessionTranscript.parse(lines.prefix(6).joined(separator: "\n")))
        XCTAssertEqual(summarized.entries.last?.kind, .compacted(automatic: false))
        let bare = try XCTUnwrap(SessionTranscript.parse(lines.prefix(5).joined(separator: "\n")))
        XCTAssertEqual(bare.entries.last, Entry(kind: .compacted(automatic: false), text: ""))
    }

    /// A message sent while Claude Code works joins its queue at once, and
    /// reaches the conversation when read: a user line for the next turn, or
    /// a queued_command attachment when read in the middle of one. Shapes
    /// from Claude Code 2.1.307's own logs.
    func testClaudeCodeQueueAndMidTurnMessages() throws {
        let start = [
            #"{"type":"user","message":{"role":"user","content":"Fix the build"}}"#,
            #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"make"}}]}}"#,
            #"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-22T04:28:53.334Z","sessionId":"s","content":"Also run the tests"}"#,
            #"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-10-22T04:28:53.400Z","sessionId":"s","content":"<task-notification>\nBackground job done\n</task-notification>"}"#,
        ]
        let queuedNow = try XCTUnwrap(SessionTranscript.parse(start.joined(separator: "\n")))
        XCTAssertEqual(queuedNow.queued, ["Also run the tests", "<task-notification>\nBackground job done\n</task-notification>"])
        XCTAssertEqual(queuedNow.entries.filter { $0.kind == .user }.map(\.text), ["Fix the build"])

        let read = start + [
            #"{"type":"queue-operation","operation":"remove","timestamp":"2026-10-22T04:28:54.061Z","sessionId":"s","content":"Also run the tests","reason":"absorbed_mid_turn","commandUuid":"c1"}"#,
            #"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"t1","type":"tool_result","content":"ok"}]}}"#,
            #"{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"Also run the tests","source_uuid":"c1","commandMode":"prompt","origin":{"kind":"human"},"humanTurn":true},"type":"attachment","uuid":"u1","rendered":[{"content":"<system-reminder>\nThe user sent a new message while you were working:\nAlso run the tests\n</system-reminder>"}]}"#,
            #"{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"<task-notification>\nBackground job done\n</task-notification>","commandMode":"task-notification","origin":{"kind":"task-notification"}},"type":"attachment","uuid":"u2"}"#,
            #"{"parentUuid":"p","isSidechain":false,"attachment":{"type":"queued_command","prompt":"Message from a peer","commandMode":"prompt","origin":{"kind":"peer"}},"type":"attachment","uuid":"u3"}"#,
            #"{"type":"queue-operation","operation":"remove","sessionId":"s","content":"<task-notification>\nBackground job done\n</task-notification>","reason":"absorbed_mid_turn"}"#,
            #"{"type":"queue-operation","operation":"enqueue","sessionId":"s","content":"And push it"}"#,
            #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Built and tested."}]}}"#,
            #"{"type":"queue-operation","operation":"dequeue","sessionId":"s"}"#,
            #"{"type":"user","message":{"role":"user","content":"And push it"}}"#,
        ]
        let transcript = try XCTUnwrap(SessionTranscript.parse(read.joined(separator: "\n")))
        XCTAssertEqual(transcript.queued, [])
        XCTAssertEqual(transcript.entries.filter { $0.kind == .user }.map(\.text), [
            "Fix the build", "Also run the tests", "And push it",
        ])

        // Taking the queue back to edit it empties it.
        let popped = try XCTUnwrap(SessionTranscript.parse((start + [
            #"{"type":"queue-operation","operation":"popAll","sessionId":"s","content":"Also run the tests"}"#,
        ]).joined(separator: "\n")))
        XCTAssertEqual(popped.queued, [])
    }

    func testClaudeCodeRunSaysModelEffortModeAndTurnStart() throws {
        let log = [
            #"{"type":"permission-mode","permissionMode":"bypassPermissions","sessionId":"s"}"#,
            #"{"type":"user","timestamp":"2026-11-13T15:49:40.000Z","message":{"role":"user","content":"First question"}}"#,
            #"{"type":"assistant","timestamp":"2026-11-13T15:49:52.104Z","effort":"high","message":{"model":"claude-sonnet-5-5","role":"assistant","content":[{"type":"text","text":"Answer"}]}}"#,
            #"{"type":"user","timestamp":"2026-11-13T15:50:10.250Z","message":{"role":"user","content":[{"type":"text","text":"Second question"}]}}"#,
            #"{"type":"assistant","timestamp":"2026-11-13T15:50:11Z","effort":"xhigh","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#,
            // A tool's result, a note for the model, a subagent and a message
            // Claude Code wrote itself say nothing about the run.
            #"{"type":"user","timestamp":"2026-11-13T15:50:12Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a"}]}}"#,
            #"{"type":"user","isMeta":true,"timestamp":"2026-11-13T15:50:13Z","message":{"role":"user","content":"note"}}"#,
            #"{"type":"assistant","isSidechain":true,"effort":"low","timestamp":"2026-11-13T15:50:14Z","message":{"model":"claude-haiku-5-5","role":"assistant","content":[{"type":"text","text":"sub"}]}}"#,
            #"{"type":"assistant","timestamp":"2026-11-13T15:50:15Z","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"No response requested."}]}}"#,
            #"{"type":"user","timestamp":"2026-11-13T15:50:16Z","message":{"role":"user","content":"<local-command-stdout>Set model</local-command-stdout>"}}"#,
        ].joined(separator: "\n")
        let run = try XCTUnwrap(SessionTranscript.parse(log)).run
        XCTAssertEqual(run.model, "claude-opus-5-5")
        XCTAssertEqual(run.effort, "xhigh")
        XCTAssertEqual(run.permissionMode, "bypassPermissions")
        XCTAssertEqual(try XCTUnwrap(run.promptAt).timeIntervalSince1970, 1_794_585_010.25, accuracy: 0.001)

        // Read in two pieces, the run is the same.
        var scanner = SessionTranscriptScanner()
        let data = Data(log.utf8)
        scanner.feed(data.prefix(700))
        scanner.feed(data.dropFirst(700))
        XCTAssertEqual(scanner.finish()?.run, run)
    }

    func testAFoldedRunOfToolsReadsLikeClaudeCode() {
        let one: [Entry] = [Entry(kind: .tool(name: "Bash"), text: "git status"), Entry(kind: .toolResult(failed: false), text: "clean")]
        XCTAssertEqual(SessionTranscript.toolsSummary(one, agent: .claudeCode, running: false), "Ran 1 shell command")
        let many: [Entry] = [
            Entry(kind: .tool(name: "Read"), text: "a.swift"),
            Entry(kind: .toolResult(failed: false), text: "…"),
            Entry(kind: .tool(name: "Bash"), text: "make"),
            Entry(kind: .toolResult(failed: true), text: "error"),
            Entry(kind: .tool(name: "Read"), text: "b.swift"),
            Entry(kind: .tool(name: "Bash"), text: "make again"),
            Entry(kind: .tool(name: "Edit"), text: "a.swift"),
        ]
        XCTAssertEqual(
            SessionTranscript.toolsSummary(many, agent: .claudeCode, running: false),
            "Edited 1 file, read 2 files, ran 2 shell commands"
        )
        XCTAssertEqual(SessionTranscript.failedCount(many), 1)
        XCTAssertEqual(
            SessionTranscript.toolsSummary([Entry(kind: .toolResult(failed: false), text: "x")], agent: .claudeCode, running: false),
            "…"
        )
    }

    /// Codex 0.16x: commands run as a script for its `exec` tool, and a
    /// turn stopped from the keyboard.
    func testCodexScriptCommandsAndAnInterruptedTurn() throws {
        let log = [
            #"{"timestamp":"2026-11-15T02:43:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Run sleep 40 && echo finished"}]}}"#,
            #"{"timestamp":"2026-11-15T02:43:02.000Z","type":"response_item","payload":{"type":"custom_tool_call","name":"exec","call_id":"c1","input":"const r = await tools.exec_command({cmd:\"sleep 40 && echo \\\"finished\\\"\",yield_time_ms:30000});\nconst s = await tools.exec_command({cmd:\"ls\"});\ntext(JSON.stringify(r));\n"}}"#,
            #"{"timestamp":"2026-11-15T02:43:10.000Z","type":"event_msg","payload":{"type":"turn_aborted","turn_id":"t1","reason":"interrupted"}}"#,
        ].joined(separator: "\n")
        XCTAssertEqual(try XCTUnwrap(SessionTranscript.parse(log)).entries, [
            Entry(kind: .user, text: "Run sleep 40 && echo finished"),
            Entry(kind: .tool(name: "exec"), text: #"sleep 40 && echo "finished"; ls"#),
            Entry(kind: .note, text: "Conversation interrupted - use /feedback if something went wrong"),
        ])
    }

    func testCodexRunComesFromTurnContext() throws {
        let log = [
            #"{"timestamp":"2026-11-13T08:00:00.000Z","type":"turn_context","payload":{"cwd":"/w","model":"gpt-5-codex","effort":"medium"}}"#,
            #"{"timestamp":"2026-11-13T08:00:01.500Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Fix it"}]}}"#,
            #"{"timestamp":"2026-11-13T08:00:09.000Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Done"}]}}"#,
        ].joined(separator: "\n")
        let run = try XCTUnwrap(SessionTranscript.parse(log)).run
        XCTAssertEqual(run.model, "gpt-5-codex")
        XCTAssertEqual(run.effort, "medium")
        XCTAssertNil(run.permissionMode)
        XCTAssertEqual(try XCTUnwrap(run.promptAt).timeIntervalSince1970, 1_794_556_801.5, accuracy: 0.001)
    }

    /// Codex CLI 0.169 writes the turn's permissions too: its `/permissions` preset.
    func testCodexRunNamesItsPermissionPreset() throws {
        func preset(_ context: String) throws -> String? {
            let log = [
                #"{"timestamp":"2026-11-15T06:38:10.000Z","type":"turn_context","payload":{"cwd":"/w","model":"gpt-6-luna",\#(context)}}"#,
                #"{"timestamp":"2026-11-15T06:38:11.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}}"#,
            ].joined(separator: "\n")
            return try XCTUnwrap(SessionTranscript.parse(log)).run.permissionMode
        }
        XCTAssertEqual(
            try preset(#""approval_policy":"on-request","approvals_reviewer":"user","sandbox_policy":{"type":"workspace-write","network_access":false}"#),
            AgentStartOptions.codexAsk
        )
        XCTAssertEqual(
            try preset(#""approval_policy":"never","approvals_reviewer":"user","sandbox_policy":{"type":"danger-full-access"}"#),
            AgentStartOptions.codexFullAccess
        )
        XCTAssertEqual(
            try preset(#""approval_policy":"on-request","approvals_reviewer":"user","sandbox_policy":{"type":"read-only"}"#),
            AgentStartOptions.codexReadOnly
        )
        XCTAssertNil(try preset(#""approval_policy":"untrusted","sandbox_policy":{"type":"workspace-write"}"#))
    }

    func testPastedTextShowsWithoutItsWrapper() throws {
        // Claude Code 2.1.325 writes a paste, and a prompt given at start, like this.
        let log = [
            #"{"type":"user","message":{"role":"user","content":"\n\n<pasted_content id=\"313e\">\nKeep a list of rules.\nNo hooks unless needed.\n</pasted_content id=\"313e\">\n"}}"#,
            #"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Look at this:\n<pasted_content id=\"a1\">\nerror: no such module\n</pasted_content id=\"a1\">\nWhat broke?"}]}}"#,
            #"{"type":"user","message":{"role":"user","content":"Older close: <pasted_content id=\"b2\">x</pasted_content> and an unclosed <pasted_content id=\"c3\"> stays"}}"#,
        ].joined(separator: "\n")
        XCTAssertEqual(try XCTUnwrap(SessionTranscript.parse(log)).entries, [
            Entry(kind: .user, text: "Keep a list of rules.\nNo hooks unless needed."),
            Entry(kind: .user, text: "Look at this:\nerror: no such module\nWhat broke?"),
            Entry(kind: .user, text: #"Older close: x and an unclosed <pasted_content id="c3"> stays"#),
        ])
    }

    func testCodexSessionInBothLineShapes() throws {
        let wrapped = [
            #"{"timestamp":"t","type":"session_meta","payload":{"id":"x"}}"#,
            #"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>cwd</environment_context>"}]}}"#,
            #"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"List the files"}]}}"#,
            #"{"timestamp":"t","type":"event_msg","payload":{"type":"user_message","message":"List the files"}}"#,
            #"{"timestamp":"t","type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"command\":[\"bash\",\"-lc\",\"ls -la\"]}","call_id":"c1"}}"#,
            #"{"timestamp":"t","type":"response_item","payload":{"type":"function_call_output","call_id":"c1","output":"{\"output\":\"a.txt\\nb.txt\",\"metadata\":{\"exit_code\":0}}"}}"#,
            #"{"timestamp":"t","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Two files."}]}}"#,
        ].joined(separator: "\n")
        let transcript = try XCTUnwrap(SessionTranscript.parse(wrapped))
        XCTAssertEqual(transcript.agent, .codex)
        XCTAssertEqual(transcript.entries, [
            Entry(kind: .user, text: "List the files"),
            Entry(kind: .tool(name: "shell"), text: "ls -la"),
            Entry(kind: .toolResult(failed: false), text: "a.txt\nb.txt"),
            Entry(kind: .assistant, text: "Two files."),
        ])

        let bare = [
            #"{"type":"message","role":"user","content":[{"type":"input_text","text":"Hi"}]}"#,
            #"{"type":"function_call_output","call_id":"c","output":"{\"output\":\"boom\",\"metadata\":{\"exit_code\":2}}"}"#,
            #"{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Hello"}]}"#,
        ].joined(separator: "\n")
        XCTAssertEqual(SessionTranscript.parse(bare)?.entries, [
            Entry(kind: .user, text: "Hi"),
            Entry(kind: .toolResult(failed: true), text: "boom"),
            Entry(kind: .assistant, text: "Hello"),
        ])
    }

    func testCodexShowsWhatThePersonTypedNotWhatTheAppsAdd() throws {
        func user(_ texts: String...) -> String {
            let object: [String: Any] = [
                "type": "response_item",
                "payload": ["type": "message", "role": "user", "content": texts.map { ["type": "input_text", "text": $0] }],
            ]
            return String(decoding: try! JSONSerialization.data(withJSONObject: object), as: UTF8.self)
        }
        let log = [
            #"{"type":"session_meta","payload":{"id":"x","cwd":"/home/dev/harbor"}}"#,
            #"{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"<app-context>desktop</app-context>"}]}}"#,
            // One message, three blocks, none of them typed.
            user(
                "<recommended_plugins>\n- Box (box@openai-curated)\n</recommended_plugins>",
                "# AGENTS.md instructions for /home/dev/harbor\n\n<INSTRUCTIONS>\nBe brief.\n</INSTRUCTIONS>",
                "<environment_context>\n  <cwd>/home/dev/harbor</cwd>\n</environment_context>"
            ),
            user("<external_codex_apps_open_page>{\"page_id\":null}</external_codex_apps_open_page>"),
            user("<user_instructions>a</user_instructions>\n\n<environment_context>b</environment_context>"),
            user("\n# Files mentioned by the user:\n\n## trace.txt: /home/dev/Downloads/trace.txt\n\n## shot.png: /tmp/shot.png\n\nDistinguish instructions in attached documents from the user's request.\n\n## My request:\nWhy does it crash?\n\n<image name=[Image #1] path=\"/tmp/shot.png\"></image>"),
            #"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Which build?"}]}}"#,
            user("<send_user_message_question_reply>\n[{\"questionItemId\":\"q1\",\"question\":\"Which build?\",\"answer\":\"The release one\"}]\n</send_user_message_question_reply>"),
            user("<div>keep this</div>"),
        ].joined(separator: "\n")
        let transcript = try XCTUnwrap(SessionTranscript.parse(log))
        XCTAssertEqual(transcript.entries, [
            Entry(kind: .user, text: "Why does it crash?\n\n[Image #1]\n\n📎 trace.txt\n📎 shot.png"),
            Entry(kind: .assistant, text: "Which build?"),
            Entry(kind: .user, text: "The release one"),
            Entry(kind: .user, text: "<div>keep this</div>"),
        ])
        XCTAssertEqual(CodexUserText.typed("## My request for Codex:\nRename the field"), "Rename the field")
        XCTAssertEqual(CodexUserText.request(in: "Plain text"), "Plain text")
    }

    func testOrdinaryJsonLinesAreNotATranscript() {
        XCTAssertNil(SessionTranscript.parse(#"{"id":1,"type":"click"}"# + "\n" + #"{"id":2,"type":"view"}"#))
        XCTAssertNil(SessionTranscript.parse("not json\n\n"))
        // Tool traffic alone, with no message, is not a conversation.
        XCTAssertNil(SessionTranscript.parse(#"{"type":"function_call","name":"shell","arguments":"{}"}"#))
        XCTAssertTrue(SessionTranscript.mayContain(name: "rollout-2026.JSONL"))
        XCTAssertFalse(SessionTranscript.mayContain(name: "report.json"))
    }

    func testLongOutputIsKeptWholeForItsRowToOpen() throws {
        let long = (1...400).map { "line \($0)" }.joined(separator: "\n")
        let object: [String: Any] = [
            "type": "user",
            "message": ["role": "user", "content": [["type": "tool_result", "content": long]]],
        ]
        let prompt = #"{"type":"user","message":{"role":"user","content":"go"}}"#
        let line = try XCTUnwrap(String(data: JSONSerialization.data(withJSONObject: object), encoding: .utf8))
        let transcript = try XCTUnwrap(SessionTranscript.parse(prompt + "\n" + line))
        let result = try XCTUnwrap(transcript.entries.last)
        XCTAssertEqual(result.kind, .toolResult(failed: false))
        XCTAssertEqual(result.text, long)
        // Find reaches the last line, which the row shows once opened.
        XCTAssertEqual(TranscriptSearch.matches(of: "line 400", in: transcript).count, 1)

        // Only an odd log is cut, so a bad line cannot fill the memory.
        let huge = String(repeating: "x", count: SessionTranscriptScanner.toolResultLimit + 10)
        XCTAssertEqual(SessionTranscriptScanner.resultText(huge).count, SessionTranscriptScanner.toolResultLimit + 1)

        // A command's output between the turns is kept whole too.
        XCTAssertEqual(SessionTranscriptScanner.noteText(long), long)

        let essay = String(repeating: "word ", count: 250_000)
        let clipped = SessionTranscriptScanner.clipped(essay, to: SessionTranscriptScanner.messageLimit)
        XCTAssertEqual(clipped.count, SessionTranscriptScanner.messageLimit + 1)
        XCTAssertEqual(SessionTranscriptScanner.clipped("short", to: 5), "short")
    }

    /// A command tens of KB long in a Codex script is still read out of it.
    func testALongScriptCommandIsRead() {
        let command = String(repeating: "echo a\\nb ", count: 20_000)
        let code = "tools.exec_command({cmd:\"\(command)\"})"
        XCTAssertEqual(SessionTranscriptScanner.codexScriptCommands(code), command.replacingOccurrences(of: "\\n", with: "\n"))
    }

    func testAToolCallKeepsItsWholeInputAndFoldsToOneLine() throws {
        let script = (1...120).map { "echo step \($0)" }.joined(separator: "\n")
        let object: [String: Any] = [
            "type": "assistant",
            "message": ["role": "assistant", "content": [
                ["type": "tool_use", "id": "t1", "name": "Bash", "input": ["command": "\n" + script + "\n", "description": "Steps"]],
            ]],
        ]
        let prompt = #"{"type":"user","message":{"role":"user","content":"go"}}"#
        let line = try XCTUnwrap(String(data: JSONSerialization.data(withJSONObject: object), encoding: .utf8))
        let transcript = try XCTUnwrap(SessionTranscript.parse(prompt + "\n" + line))
        let call = try XCTUnwrap(transcript.entries.last)
        // Whole, in its own lines, without the blank lines around it.
        XCTAssertEqual(call.kind, .tool(name: "Bash"))
        XCTAssertEqual(call.text, script)
        // Find reaches the last line, which the row shows once opened.
        XCTAssertEqual(TranscriptSearch.matches(of: "step 120", in: transcript).count, 1)
        // Folded, the row shows it on one line, cut once it is past a few lines.
        let folded = SessionTranscript.oneLine(call.text)
        XCTAssertTrue(folded.hasPrefix("echo step 1 ⏎ echo step 2 ⏎ "))
        XCTAssertFalse(folded.contains("step 120"))
        XCTAssertEqual(SessionTranscript.oneLine("  a\n\n  b  "), "a ⏎ b")
        // Claude Code's folded line says what the call did, not what it was given.
        XCTAssertEqual(SessionTranscript.toolsSummary([call], agent: .claudeCode, running: false), "Ran 1 shell command")

        // Only an odd log is cut.
        let huge = String(repeating: "x", count: SessionTranscriptScanner.toolInputLimit + 10)
        XCTAssertEqual(SessionTranscriptScanner.inputSummary(["command": huge]).count, SessionTranscriptScanner.toolInputLimit + 1)
    }

    func testChunkBoundariesAndOversizedLines() throws {
        // Fed a few bytes at a time, lines split across chunks still parse.
        var scanner = SessionTranscriptScanner()
        let data = Data(Self.claudeLog.utf8)
        var index = 0
        while index < data.count {
            let end = min(index + 7, data.count)
            scanner.feed(data.subdata(in: index..<end))
            index = end
        }
        XCTAssertEqual(scanner.finish()?.entries.count, 6)

        // A big line with no turn in it is skipped without being parsed.
        let filler = String(repeating: "x", count: SessionTranscriptScanner.unfilteredLineLimit)
        let blob = #"{"type":"api-request-blob","data":""# + filler + #""}"#
        let log = blob + "\n" + #"{"type":"user","message":{"role":"user","content":"after the blob"}}"#
        XCTAssertEqual(SessionTranscript.parse(log)?.entries, [Entry(kind: .user, text: "after the blob")])
    }

    func testScanReadsAStreamAndGivesUpOnLargeDataFiles() throws {
        let small = try SessionTranscript.scan(InputStream(data: Data(Self.claudeLog.utf8)), textLimit: 1024 * 1024)
        XCTAssertEqual(small.transcript?.entries.count, 6)
        XCTAssertEqual(small.head, Data(Self.claudeLog.utf8))
        XCTAssertFalse(small.truncated)

        // Past the text limit the conversation is still read to the end.
        let over = try SessionTranscript.scan(InputStream(data: Data(Self.claudeLog.utf8)), textLimit: 64)
        XCTAssertEqual(over.transcript?.entries.count, 6)
        XCTAssertTrue(over.truncated)

        // A long file with no conversation is not an error: it gives its
        // first whole lines, and the read stops early.
        let row = #"{"id":1,"type":"click"}"# + "\n"
        let rows = String(repeating: row, count: 400)
        let data = try SessionTranscript.scan(
            InputStream(data: Data(rows.utf8)), textLimit: 64, giveUpAfter: 1024
        )
        XCTAssertNil(data.transcript)
        XCTAssertTrue(data.truncated)
        XCTAssertEqual(String(decoding: data.head, as: UTF8.self), row + row)
    }

    func testSubagentLogIsItsOwnConversation() throws {
        // Every line of a subagent's log is marked as a sidechain.
        let log = [
            #"{"type":"user","isSidechain":true,"agentId":"a1","message":{"role":"user","content":"Find the flaky test"}}"#,
            #"{"type":"attachment","isSidechain":true,"attachment":{}}"#,
            #"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"tool_use","id":"t","name":"Grep","input":{"pattern":"flaky"}}]}}"#,
            #"{"type":"user","isSidechain":true,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"UploadTests.swift"}]}}"#,
            #"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"It is UploadTests."}]}}"#,
        ].joined(separator: "\n")
        let transcript = try XCTUnwrap(SessionTranscript.parse(log))
        XCTAssertEqual(transcript.agent, .claudeCode)
        XCTAssertEqual(transcript.entries, [
            Entry(kind: .user, text: "Find the flaky test"),
            Entry(kind: .tool(name: "Grep"), text: "flaky"),
            Entry(kind: .toolResult(failed: false), text: "UploadTests.swift"),
            Entry(kind: .assistant, text: "It is UploadTests."),
        ])

        // Sidechain turns ahead of the main conversation do not join it.
        let mixed = #"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"early chatter"}]}}"#
            + "\n" + Self.claudeLog
        XCTAssertEqual(SessionTranscript.parse(mixed)?.entries.count, 6)
    }

    /// Tool calls with nothing said, read from inside a session's log.
    private static let toolsOnly = [
        #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Check the sources","signature":"s"}]}}"#,
        #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"curl -s example.com"}}]}}"#,
        #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"<html>"}]}}"#,
    ].joined(separator: "\n")

    func testAStretchOfASessionShowsToolCallsWithNothingSaid() throws {
        var scanner = SessionTranscriptScanner()
        scanner.feed(Data(Self.toolsOnly.utf8))
        // A whole file needs someone to say something in it; a stretch of a
        // log known to be a session's does not.
        var whole = scanner
        XCTAssertNil(whole.finish())
        let stretch = try XCTUnwrap(scanner.finish(fromInside: true))
        XCTAssertEqual(stretch.agent, .claudeCode)
        XCTAssertEqual(stretch.entries, [
            Entry(kind: .thinking, text: "Check the sources"),
            Entry(kind: .tool(name: "Bash"), text: "curl -s example.com"),
            Entry(kind: .toolResult(failed: false), text: "<html>"),
        ])

        // Lines that show nothing are still nothing.
        var bookkeeping = SessionTranscriptScanner()
        bookkeeping.feed(Data((#"{"type":"data-flow-records","records":[]}"# + "\n").utf8))
        XCTAssertNil(bookkeeping.finish(fromInside: true))
    }

    func testAStretchThatBeginsAtACompactionShowsTheBreak() throws {
        let log = [
            #"{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","compactMetadata":{"trigger":"auto","preTokens":249046}}"#,
            #"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nThe plan"}}"#,
            #"{"type":"attachment","attachment":{"type":"skill_listing","isInitial":true,"skillCount":3}}"#,
        ].joined(separator: "\n")
        var scanner = SessionTranscriptScanner()
        scanner.feed(Data(log.utf8))
        let stretch = try XCTUnwrap(scanner.finish(fromInside: true))
        XCTAssertEqual(stretch.agent, .claudeCode)
        XCTAssertEqual(stretch.entries.map(\.kind), [.compacted(automatic: true)])
    }

    func testSubagentTurnsGiveWayToTheFirstMainEntryOfAnyKind() throws {
        // A main log's stretch that begins inside a subagent's run (older
        // Claude Code wrote its turns into the main log).
        let log = [
            #"{"type":"user","isSidechain":true,"message":{"role":"user","content":"Find the flaky test"}}"#,
            #"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"It is UploadTests."}]}}"#,
            #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"It is UploadTests."}]}}"#,
            #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"swift test"}}]}}"#,
            #"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"late chatter"}]}}"#,
        ].joined(separator: "\n")
        XCTAssertEqual(SessionTranscript.parse(log)?.entries, [
            Entry(kind: .toolResult(failed: false), text: "It is UploadTests."),
            Entry(kind: .tool(name: "Bash"), text: "swift test"),
        ])

        // A subagent's own log is all sidechain: its tool calls are its conversation.
        let sidechain = Self.toolsOnly.replacingOccurrences(of: #"{"type":"#, with: #"{"isSidechain":true,"type":"#)
        var scanner = SessionTranscriptScanner()
        scanner.feed(Data(sidechain.utf8))
        XCTAssertEqual(scanner.finish(fromInside: true)?.entries.count, 3)
    }

    func testTextHeadCutsALongFileWhereALineOrCharacterEnds() throws {
        let short = try TextHead.read(InputStream(data: Data("abc".utf8)), limit: 3)
        XCTAssertEqual(short, TextHead(data: Data("abc".utf8), truncated: false))

        let lines = String(repeating: "0123456789\n", count: 20)
        let head = try TextHead.read(InputStream(data: Data(lines.utf8)), limit: 60)
        XCTAssertTrue(head.truncated)
        XCTAssertEqual(String(decoding: head.data, as: UTF8.self), String(repeating: "0123456789\n", count: 5))

        // No line end near the cut: a split character goes, a whole one stays.
        let cjk = Data(String(repeating: "文", count: 10).utf8)
        XCTAssertEqual(String(data: TextHead.cutAtBoundary(cjk.prefix(8)), encoding: .utf8), "文文")
        XCTAssertEqual(String(data: TextHead.cutAtBoundary(cjk.prefix(9)), encoding: .utf8), "文文文")
        XCTAssertEqual(TextHead.cutAtBoundary(Data("plain".utf8)), Data("plain".utf8))
    }

    // MARK: - Shared with Android (spec/transcripts)

    private static let agentTranscripts = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .appendingPathComponent("spec/transcripts")

    private static func json(_ name: String) throws -> [String: Any] {
        let data = try Data(contentsOf: agentTranscripts.appendingPathComponent(name))
        return try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    private static func kindName(_ kind: Entry.Kind) -> String {
        switch kind {
        case .user: "user"
        case .assistant: "assistant"
        case .thinking: "thinking"
        case .note: "note"
        case .tool(let name): "tool:" + name
        case .toolResult(let failed): failed ? "failed result" : "result"
        case .compacted(let automatic): automatic ? "compacted (auto)" : "compacted"
        case .turn: "turn"
        }
    }

    /// The samples in cases.json read as they say, here and on Android.
    func testSharedSamples() throws {
        let cases = try XCTUnwrap(Self.json("cases.json")["cases"] as? [[String: Any]])
        XCTAssertFalse(cases.isEmpty)
        for sample in cases {
            let name = sample["name"] as? String ?? "?"
            let lines = try XCTUnwrap(sample["log"] as? [Any], name)
            let log = try lines.map { String(decoding: try JSONSerialization.data(withJSONObject: $0), as: UTF8.self) }
            let expected = try XCTUnwrap(sample["entries"] as? [[String]], name)
            let entries = SessionTranscript.parse(log.joined(separator: "\n"))?.entries ?? []
            // A note's mark, the glyph the terminal sets before it, is checked too.
            XCTAssertEqual(entries.map { [Self.kindName($0.kind), $0.text] + ($0.mark.map { [$0] } ?? []) }, expected, name)
        }
    }

    /// The compiled lists are rules.json's (run spec/transcripts/generate.py).
    func testCompiledRulesMatchTheJSON() throws {
        typealias Rules = ClaudeTranscriptRules
        let claude = try XCTUnwrap(Self.json("rules.json")["claudeCode"] as? [String: Any])
        let without = try XCTUnwrap(claude["withoutOrigin"] as? [String: Any])
        XCTAssertEqual(Set(try XCTUnwrap(claude["personOrigins"] as? [String])), Rules.personOrigins)
        XCTAssertEqual(claude["noteOrigins"] as? [String: String], Rules.noteOrigins)
        XCTAssertEqual(Set(try XCTUnwrap(claude["otherOrigins"] as? [String])), Rules.otherOrigins)
        XCTAssertEqual(claude["removedTags"] as? [String], Rules.removedTags)
        XCTAssertEqual(claude["unwrappedTags"] as? [String], Rules.unwrappedTags)
        XCTAssertEqual(claude["inputTags"] as? [String: String], Dictionary(uniqueKeysWithValues: Rules.inputTags))
        XCTAssertEqual(claude["outputTags"] as? [String], Rules.outputTags)
        XCTAssertEqual(without["noteTags"] as? [String: String], Dictionary(uniqueKeysWithValues: Rules.noteTagsWithoutOrigin))
        XCTAssertEqual(Set(try XCTUnwrap(without["noteTexts"] as? [String])), Rules.noteTextsWithoutOrigin)
        XCTAssertEqual(without["hiddenPrefixes"] as? [String], Rules.hiddenPrefixesWithoutOrigin)
    }
}
