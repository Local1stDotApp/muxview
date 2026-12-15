import XCTest
@testable import MuxviewCore

/// Rex (`rex` 1.0.1) as the clients read it, from what it printed on the
/// agent fixture (`install.sh --mux rex`).
final class RexTests: XCTestCase {
    /// The list script's reply: the stand-in `claude` started at the desk
    /// (a bash script, so Rex names only its interpreter; it reports
    /// itself), and a shell in a second window, whose empty record list
    /// comes back from Lua as `{}`.
    static let list = #"{"blocks":[{"block":"block:01a24b68-75cb-7185-9300-966b1d10554c","foreground":{"argv0":"/bin/bash","cwd":"/home/xfiles/code","name":"bash","path":"/bin/bash","pid":576,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":[{"app":"claude-code","effective_app":"claude-code","owner":{"name":"bash","pid":576},"state":"idle","updated_at":"2026-12-06T12:51:06.908562423Z"}]},"title":"","window":"window:01a24b68-75ce-75a9-be12-e47a03782a4f"},{"block":"block:01a24b68-762e-70cc-b61d-3365f50a67f0","foreground":{"argv0":"-bash","cwd":"/home/xfiles/notes","invoked_path":"/bin/bash","name":"bash","path":"/bin/bash","pid":601,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":{}},"title":"","window":"window:01a24b68-762f-7dbd-9c3a-675ad4e16a7f"}],"rex":1}"#
    static let desk = #"{"block":{"block":"block:01a24b68-75cb-7185-9300-966b1d10554c","foreground":{"argv0":"/bin/bash","cwd":"/home/xfiles/code","name":"bash","path":"/bin/bash","pid":576,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":[{"app":"claude-code","effective_app":"claude-code","owner":{"name":"bash","pid":576},"state":"idle","updated_at":"2026-12-06T12:51:06.908562423Z"}]},"title":"","window":"window:01a24b68-75ce-75a9-be12-e47a03782a4f"},"rex":1}"#
    static let shell = #"{"block":{"block":"block:01a24b68-762e-70cc-b61d-3365f50a67f0","foreground":{"argv0":"-bash","cwd":"/home/xfiles/notes","invoked_path":"/bin/bash","name":"bash","path":"/bin/bash","pid":601,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":{}},"title":"","window":"window:01a24b68-762f-7dbd-9c3a-675ad4e16a7f"},"rex":1}"#
    static let gone = #"xf-rex-error 3 Error: block target "block:01a24b68-0000-7000-8000-000000000000" not found: session scope: no open block has ID "block:01a24b68-0000-7000-8000-000000000000" "#
    static let noServer = "xf-rex-error 4 Error: no Rex server is running at /tmp/nowhere.sock, and REX_AUTOSTART=0 turns autostart off "

    func testWhichAgentATerminalRuns() {
        // A Claude Code is a file named for its version, started as `claude`.
        let native: [String: Any] = ["name": "2.1.337", "argv0": "claude", "path": "/home/x/.local/share/claude/versions/2.1.337", "pid": 9]
        XCTAssertEqual(Rex.kind(record: nil, foreground: native), .claude)
        XCTAssertEqual(Rex.kind(record: nil, foreground: ["name": "node", "argv0": "node", "script": "/usr/lib/node_modules/@openai/codex/bin/codex.js", "pid": 9]), .codex)
        XCTAssertEqual(Rex.kind(record: nil, foreground: ["name": "agy", "argv0": "agy", "pid": 9]), .agy)
        XCTAssertNil(Rex.kind(record: nil, foreground: ["name": "zsh", "argv0": "-zsh", "pid": 9]))
        // By its own record, where Rex names only an interpreter.
        let script: [String: Any] = ["name": "bash", "argv0": "/bin/bash", "pid": 41]
        let grok: [String: Any] = ["app": "grok", "state": "working", "owner": ["pid": 41, "name": "bash"]]
        XCTAssertEqual(Rex.kind(record: grok, foreground: script), .grok)
        // A record left by an agent that quit says nothing of the shell after it.
        let left: [String: Any] = ["app": "claude-code", "state": "done", "owner": ["pid": 40, "name": "2.1.337"]]
        XCTAssertNil(Rex.kind(record: left, foreground: script))
        XCTAssertNil(Rex.kind(record: ["app": "cargo", "state": "working", "owner": ["pid": 41]], foreground: script))
        // Its state from its own record; another program's says nothing.
        XCTAssertEqual(Rex.status(["app": "claude-code", "state": "blocked"], kind: .claude), .blocked)
        XCTAssertEqual(Rex.status(["state": "working"], kind: .codex), .working, "a record without app is the program's own")
        XCTAssertEqual(Rex.status(["app": "codex", "state": "done"], kind: .claude), .unknown)
        XCTAssertEqual(Rex.status(["app": "claude-code", "state": "error"], kind: .claude), .idle)
        XCTAssertEqual(Rex.status(nil, kind: .claude), .unknown)
        // A worker's record is not the program's own.
        let records: [String: Any] = ["records": [["id": "build", "state": "blocked"], ["state": "idle"]]]
        XCTAssertEqual(Rex.rootRecord(records)?["state"] as? String, "idle")
        XCTAssertNil(Rex.rootRecord(["records": [String: Any]()]))
    }

    func testTerminalStates() throws {
        let shell = try XCTUnwrap(Rex.terminalState(Self.shell))
        XCTAssertTrue(shell.shellOnly)
        XCTAssertFalse(shell.finished)
        let desk = try XCTUnwrap(Rex.terminalState(Self.desk))
        XCTAssertFalse(desk.shellOnly)
        XCTAssertNotNil(try Rex.agent(Self.desk))
        XCTAssertNil(try Rex.agent(Self.shell))
        let gone = try XCTUnwrap(Rex.terminalState(Self.gone), "its program ended and took the terminal along")
        XCTAssertTrue(gone.finished)
        XCTAssertThrowsError(try Rex.agent(Self.gone)) { error in
            XCTAssertEqual((error as? HerdrError)?.code, HerdrError.agentGone)
            XCTAssertTrue((error as? HerdrError)?.message.hasPrefix("block target") == true, "the CLI's own words, without its prefix")
        }
        XCTAssertNil(Rex.terminalState("garbage"))
    }

    func testReplies() throws {
        XCTAssertThrowsError(try Rex.check(#"{"error":{"kind":"blocked","message":"The agent is waiting at a dialog"}}"#)) { error in
            XCTAssertEqual((error as? HerdrError)?.code, HerdrError.agentBlocked)
        }
        XCTAssertThrowsError(try Rex.check("xf-no-rex")) { error in
            XCTAssertEqual((error as? HerdrError)?.code, HerdrError.noReply)
            XCTAssertEqual((error as? HerdrError)?.message, "Rex is not installed")
        }
        // A paste that went in, then an Enter that did not.
        XCTAssertThrowsError(try Rex.check(#"{"ok":true,"rex":1}"# + "\nxf-rex-error 1 Error: boom ")) { error in
            XCTAssertEqual((error as? HerdrError)?.message, "boom")
        }
        XCTAssertNoThrow(try Rex.check(#"{"ok":true,"rex":1}"#))
        let opened = try Rex.object(#"{"block":"block:1","existing":true,"rex":1,"session":"session:1","window":"window:1"}"#)
        XCTAssertEqual(opened["existing"] as? Bool, true)
    }

    func testScreens() throws {
        let vt = "\u{1B}[0m\u{1B}[2mTry it\u{1B}[0m\r\n\u{1B}[7m \u{1B}[0m\r\n"
        XCTAssertEqual(try Rex.screen(vt), "\u{1B}[0m\u{1B}[2mTry it\u{1B}[0m\n\u{1B}[7m \u{1B}[0m\n", "Rex's CR LF lines, as Herdr's")
        XCTAssertEqual(try Rex.screen(vt, ansi: false), "Try it\n\n")
        XCTAssertThrowsError(try Rex.screen(Self.gone + "\n")) { error in
            XCTAssertEqual((error as? HerdrError)?.code, HerdrError.agentGone)
        }
        XCTAssertThrowsError(try Rex.screen("xf-no-rex\n"))
        XCTAssertEqual(try Rex.screen("$ \n"), "$ \n")
    }

    /// The lines of the live command that ask Rex, byte for byte as the
    /// Kotlin client builds them (RexTest.LIST_LINES).
    func testListLines() {
        let resolve = ##"rx=; for c in "$(command -v rex 2>/dev/null)" "$HOME/.local/bin/rex" "/usr/local/bin/rex" "/usr/bin/rex" "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex" "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"; do [ -n "$c" ] && [ -x "$c" ] && [ "$(head -c 2 "$c" 2>/dev/null)" != "#!" ] && REX_AUTOSTART=0 "$c" version </dev/null 2>/dev/null | grep -q "^api: revision" && { rx=$c; break; }; done"##
        XCTAssertFalse(resolve.contains("'"), "XFiles' terminal check is one single-quoted argument")
        let call = #"xf_rex() { xo=$(REX_AUTOSTART=0 "$rx" "$@" </dev/null 2>&1); xs=$?; if [ $xs -eq 0 ]; then [ -z "$xo" ] || printf '%s\n' "$xo"; else printf 'xf-rex-error %s %s\n' "$xs" "$(printf '%s' "$xo" | tr '\n' ' ')"; fi; return $xs; }"#
        let script = #"local function xf_block(sid, b) local function m(name) return (rex.call("block.method", { session_id = sid, block_id = b.block_id, method = name })) end local p = m("process") or {} local t = m("title") or {} return { session = sid, block = b.block_id, label = b.label, window = b.window_id, foreground = p.foreground, status = m("program_status"), title = t.title } end local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local out = {} for _, s in ipairs(list.sessions or {}) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.creator_name == "com.superlogical.terminal" and b.block_id ~= nil and (host == nil or b.host_id == nil or b.host_id == host) then out[#out + 1] = xf_block(sid, b) end end rex.call("session.detach", { session_id = sid }) end end return { rex = 1, blocks = out }"#
        let list = #"if [ -z "$rx" ]; then echo xf-no-rex; else xl=$(xf_rex do -e '"# + script + #"'); if [ $? -eq 4 ]; then echo xf-rex-stopped; else echo xf-rex; printf '%s\n' "$xl"; fi; fi"#
        XCTAssertEqual(Rex.listLines, [resolve, call, list])
    }

}
