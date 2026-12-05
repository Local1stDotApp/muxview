import XCTest
@testable import MuxviewCore

final class AgentSessionSearchTests: XCTestCase {
    private func session(_ id: String, size: Int64, title: String? = nil, earlier: [String] = []) -> AgentSession {
        var session = AgentSession(id: id, agent: .claude, path: "/h/\(id).jsonl", mtime: Date(), size: size, title: title)
        session.earlierParts = earlier
        return session
    }

    func testTheTextIsLookedForAsTheLogSpellsIt() {
        XCTAssertEqual(AgentSessionSearch.jsonEscaped(#"say "hi" \ now"#), #"say \"hi\" \\ now"#)
        XCTAssertEqual(AgentSessionSearch.jsonEscaped("a\tb\nc"), #"a\tb\nc"#)
        XCTAssertEqual(AgentSessionSearch.jsonEscaped("分页加载"), "分页加载")
        XCTAssertTrue(AgentSessionSearch.ignoresCase("Herdr"))
        XCTAssertFalse(AgentSessionSearch.ignoresCase("分页 2"))
    }

    func testShortQueriesWaitExceptOneCharacterOfChinese() {
        XCTAssertFalse(AgentSessionSearch.isSearchable(" a "))
        XCTAssertTrue(AgentSessionSearch.isSearchable("ab"))
        XCTAssertTrue(AgentSessionSearch.isSearchable("页"))
    }

    func testTheScriptQuotesTheTextAndTheFiles() {
        let script = AgentSessionSearch.script(query: " it's ", paths: ["/h/a b.jsonl", "/h/c.jsonl"])
        XCTAssertTrue(script[2].hasPrefix(#"q='it'\''s'; v='!(/^\{"type":"(api-request"#), script[2])
        XCTAssertTrue(script[3].contains(#"-l -F -i -e "$q" -- "$@""#), script[3])
        XCTAssertTrue(script[3].contains("XFI=1 perl"), script[3])
        XCTAssertTrue(script[4].hasPrefix("xf_find '/h/a b.jsonl' '/h/c.jsonl' | while"), script[4])
        XCTAssertTrue(script[4].contains(#"awk "$v");"#), script[4])
        // Once the base64 is gone the line must still match: a thought's signature is no match.
        XCTAssertTrue(script[4].contains(#"/"image_url":""/g' | LC_ALL=C $g -F -i -e "$q" | LC_ALL=C awk "$v");"#), script[4])
        XCTAssertTrue(script[2].contains(#"print "xf-tool " t[i % 3]"#), script[2])
        XCTAssertEqual(script.last, "echo xf-done")
        XCTAssertFalse(AgentSessionSearch.script(query: "分页", paths: ["/x"])[3].contains(" -i"))
        XCTAssertTrue(AgentSessionSearch.script(query: "分页", paths: ["/x"])[3].contains("XFI= perl"))
    }

    func testHitsAndTheirLinesAreRead() {
        let output = """
        xf-hit /h/a.jsonl
        xf-line {"type":"user","n":1}
        xf-line {"type":"user","n":2}
        xf-tool {"type":"user","tool_use_id":"t"}
        xf-hit /h/b c.jsonl
        xf-line {"type":"assistant"}
        xf-done
        """
        let parsed = AgentSessionSearch.parse(output)
        XCTAssertTrue(parsed.complete)
        XCTAssertEqual(parsed.hits, [
            .init(path: "/h/a.jsonl", lines: [#"{"type":"user","n":1}"#, #"{"type":"user","n":2}"#], toolLines: [#"{"type":"user","tool_use_id":"t"}"#]),
            .init(path: "/h/b c.jsonl", lines: [#"{"type":"assistant"}"#]),
        ])
        XCTAssertFalse(AgentSessionSearch.parse("xf-hit /h/a.jsonl\n").complete)
    }

    /// A search for 危险 opened a session whose only mention was in
    /// a tool's output, cut short on screen: Find said no matches (11-15).
    /// The output now opens in full, so Find lands there (11-16).
    func testOnlyWordsTheConversationShowsCount() {
        let typed = #"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧"}}"#
        let answer = #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Writing to their files is **dangerous**, so it asks first."}]}}"#
        let reminder = #"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Go on<system-reminder>危险 hidden note</system-reminder>"}}"#
        let peer = #"{"type":"user","origin":{"kind":"peer"},"message":{"role":"user","content":"<cross-session-message>危险</cross-session-message>"}}"#
        let title = #"{"type":"ai-title","aiTitle":"危险删除确认","sessionId":"s"}"#
        let summary = #"{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"Summary: the user said deleting is 危险"}}"#

        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", lines: [typed]), query: "危险"), "迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧")
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", lines: [answer]), query: "DANGEROUS"), "Writing to their files is **dangerous**, so it asks first.")
        XCTAssertNil(AgentSessionSearch.verify(.init(path: "/a", lines: [reminder]), query: "危险"))
        // Another session's message shows, as the screen labels it, even marked meta.
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", lines: [peer]), query: "危险"), "危险")
        let metaPeer = peer.replacingOccurrences(of: #"{"type":"user","#, with: #"{"type":"user","isMeta":true,"#)
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", lines: [metaPeer]), query: "危险"), "危险")
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", lines: [title]), query: "危险"), "危险删除确认")
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", lines: [summary]), query: "危险"), "the user said deleting is 危险")
        // A tool's output counts all through: the screen opens it in full at the match.
        let shortOutput = #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"error: 危险 path refused"}]}}"#
        let longOutput = #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":""# + String(repeating: "line of output\\n", count: 200) + #"危险"}]}}"#
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", toolLines: [shortOutput]), query: "危险"), "error: 危险 path refused")
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", toolLines: [longOutput]), query: "危险"), "of output line of output line of output 危险")
        // A request dump is still not the conversation.
        let dump = #"{"type":"api-request","body":"危险"}"#
        XCTAssertNil(AgentSessionSearch.verify(.init(path: "/a", toolLines: [dump]), query: "危险"))
        // What was said comes before a tool's line.
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", lines: [typed], toolLines: [shortOutput]), query: "危险"), "迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧")
        // The newest line that shows it gives the words.
        XCTAssertEqual(AgentSessionSearch.verify(.init(path: "/a", lines: [typed, reminder]), query: "危险"), "迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧")
    }

    func testTheWordsAroundAMatchKeepWholeCharacters() {
        let text = String(repeating: "😀", count: 60) + " the match " + String(repeating: "中", count: 120)
        let words = AgentSessionSearch.snippet(of: "MATCH", in: text)
        XCTAssertNotNil(words)
        XCTAssertTrue(words!.contains("the match"))
        XCTAssertFalse(words!.unicodeScalars.contains("\u{FFFD}"))
        XCTAssertLessThan(words!.count, 150)
    }

    /// The server leaves out the lines the transcript never shows.
    func testTheServerKeepsOnlyLinesTheTranscriptMayShow() {
        let program = AgentSessionSearch.shownLines
        for hidden in ["queue-operation", "session_meta", "turn_context"] {
            XCTAssertTrue(program.contains(hidden), hidden)
        }
        // Thinking and Codex's reasoning show on the session screen, so Find counts them.
        XCTAssertFalse(program.contains("thinking"), program)
        XCTAssertFalse(program.contains("reasoning"), program)
        XCTAssertFalse(program.contains("tool_use"), "tool lines are the app's to judge")
        XCTAssertTrue(AgentSessionSearch.toolLine.contains(#""tool_use_id":""#))
        XCTAssertTrue(program.contains(#""isMeta":true"#))
        XCTAssertTrue(program.contains("(human|peer|task-notification)"), program)
        // A file read in shows as "Read …"; reminders for the model do not.
        XCTAssertTrue(program.contains("|file|"), program)
        XCTAssertFalse(program.contains("total_tokens_reminder"), program)
    }

    func testBatchesGoNewestFirstAndStartSmall() {
        let sessions = (0..<10).map { session("s\($0)", size: 40 << 20) }
        let batches = AgentSessionSearch.batches(sessions, sizes: [100 << 20, 200 << 20], maxFiles: 150)
        XCTAssertEqual(batches.map(\.count), [3, 5, 2])
        XCTAssertEqual(batches.first?.first, "/h/s0.jsonl")
        let codex = session("t", size: 1, earlier: ["/h/t-1.jsonl"])
        XCTAssertEqual(AgentSessionSearch.batches([codex]), [["/h/t.jsonl", "/h/t-1.jsonl"]])
    }

    func testTitlesMatchWithoutRegardToCase() {
        XCTAssertTrue(AgentSessionSearch.titleMatches(session("a", size: 1, title: "Paged session list"), query: "paged"))
        XCTAssertFalse(AgentSessionSearch.titleMatches(session("a", size: 1, title: "Paged"), query: "search"))
    }
}
