import Compression
import XCTest
@testable import MuxviewCore

/// The session screen reads a log from its end, a stretch at a time. The
/// server's side is `AgentLogRange.script`, checked by hand on BSD, GNU and
/// BusyBox tools; `FakeServer` does what it does, without the filtering.
final class AgentLogWindowTests: XCTestCase {
    /// Files by path, as the server has them.
    private final class FakeServer {
        var files: [String: Data] = [:]
        var calls: [(path: String, start: String, end: String)] = []
        /// The read (counted from 1) that fails, as a dropped connection would.
        var failing: Int?

        var finds = 0

        func run(_ lines: [String]) throws -> Data {
            if lines[0].contains("XFQ=") { return find(lines) }
            // The first line names the file and the stretch: f='…'; s=…; e=…
            let first = lines[0]
            let fields = first.components(separatedBy: "; ")
            let path = String(fields[0].dropFirst("f='".count).dropLast())
            let startText = String(fields[1].dropFirst(2))
            let endText = String(fields[2].dropFirst(2))
            calls.append((path, startText, endText))
            if calls.count == failing { throw URLError(.networkConnectionLost) }
            guard let data = files[path] else { return Data("xf-missing\n".utf8) }
            let bytes = [UInt8](data)
            let size = Int64(bytes.count)
            var e = endText == "end" ? size : min(Int64(endText)!, size)
            e = max(0, e)
            var s = Int64(startText)!
            if s < 0 { s = max(0, e + s) }
            if s > e { s = e }
            let s0 = s > 0 ? s - 1 : 0
            let n = e - s0
            let raw = Array(bytes[Int(s0)..<Int(e)])
            var skip: Int64 = 0
            if s > 0, n > 0 {
                skip = raw.firstIndex(of: 0x0A).map { Int64($0) + 1 } ?? n
            }
            var drop: Int64 = 0
            if n > 0, raw.last != 0x0A {
                drop = raw.lastIndex(of: 0x0A).map { n - Int64($0) - 1 } ?? n
            }
            let keep = max(0, n - skip - drop)
            var out = Data("xf-range \(s0 + skip) \(s0 + skip + keep) \(size)\n".utf8)
            if keep > 0 { out.append(contentsOf: raw[Int(skip)..<Int(skip + keep)]) }
            return out
        }

        /// `findScript`: the newest line before the end that holds the text, as awk counts it.
        func find(_ lines: [String]) -> Data {
            finds += 1
            let first = lines[0].components(separatedBy: "; ")
            let path = String(first[0].dropFirst("f='".count).dropLast())
            let query = String(first[1].dropFirst("XFQ='".count).dropLast())
            let fold = lines[1].contains("-v fold=1")
            let end = Int(lines[1].components(separatedBy: "head -c ")[1].split(separator: " ")[0])!
            guard let data = files[path] else { return Data("xf-none\n".utf8) }
            let text = String(decoding: data.prefix(end), as: UTF8.self)
            var position = 0
            var at: Int?
            for line in text.split(separator: "\n", omittingEmptySubsequences: false) {
                let haystack = fold ? line.lowercased() : String(line)
                if haystack.contains(fold ? query.lowercased() : query), !line.hasPrefix(#"{"type":"api-request"#) { at = position }
                position += line.utf8.count + 1
            }
            return Data((at.map { "xf-at \($0)" } ?? "xf-none").utf8)
        }
    }

    private static func user(_ text: String) -> String {
        #"{"type":"user","message":{"role":"user","content":"\#(text)"}}"#
    }

    private static func assistant(_ text: String) -> String {
        #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"\#(text)"}]}}"#
    }

    private static func log(turns: Range<Int>) -> String {
        turns.map { user("question \($0)") + "\n" + assistant("answer \($0)") + "\n" }.joined()
    }

    /// A run of tool calls with nothing said, as a research run writes it:
    /// a thought, a call and its output, `count` times.
    private static func toolRun(_ count: Int, output: Int = 400) -> String {
        (0..<count).map { i in
            #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Step \#(i): read the next source","signature":"s"}]}}"#
                + "\n" + #"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t\#(i)","name":"Bash","input":{"command":"fetch source \#(i)"}}]}}"#
                + "\n" + #"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t\#(i)","content":"\#(String(repeating: "x", count: output))"}]}}"#
                + "\n"
        }.joined()
    }

    /// Lines Claude Code writes for itself, which show nothing.
    private static func bookkeeping(_ count: Int) -> String {
        (0..<count).map { #"{"type":"data-flow-records","records":[\#($0)],"pad":"\#(String(repeating: "p", count: 80))"}"# + "\n" }.joined()
    }

    private static func texts(_ transcript: SessionTranscript?) -> [String] {
        transcript?.entries.map(\.text) ?? []
    }

    private func transcript(_ outcome: AgentLogReader.Outcome) throws -> SessionTranscript {
        guard case .read(let transcript?, _) = outcome else {
            XCTFail("nothing read: \(outcome)")
            throw AgentLogReader.ReadError.badReply
        }
        return transcript
    }

    func testTheFirstReadTakesOnlyTheEndAndEarlierStretchesJoinUpExactly() throws {
        let server = FakeServer()
        let full = Self.log(turns: 0..<200)
        server.files["/l.jsonl"] = Data(full.utf8)
        let reader = AgentLogReader(firstBytes: 1000, pageBytes: 3000)
        let first = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(server.calls.first?.start, "-1000")
        XCTAssertLessThan(first.entries.count, 20)
        XCTAssertEqual(Self.texts(first).last, "answer 199")
        XCTAssertTrue(reader.hasEarlier)

        var last = first
        var pages = 0
        while let earlier = try reader.readEarlier(run: server.run) {
            let before = last.entries.count
            last = try XCTUnwrap(earlier.transcript)
            XCTAssertEqual(earlier.entries, last.entries.count - before)
            XCTAssertLessThanOrEqual(earlier.userMessages, earlier.entries)
            pages += 1
            XCTAssertLessThan(pages, 100)
        }
        XCTAssertFalse(reader.hasEarlier)
        XCTAssertEqual(last, SessionTranscript.parse(full))
        XCTAssertEqual(Self.texts(last).first, "question 0")
    }

    /// A research session: compacted, then ten
    /// minutes of tool calls with nothing said. Its last megabyte held no
    /// message, and the screen said nothing was recorded yet.
    func testALongRunOfToolCallsAtTheEndShowsAsItIs() throws {
        let server = FakeServer()
        let full = Self.log(turns: 0..<3) + Self.user("research the harness") + "\n" + Self.toolRun(40)
        server.files["/l.jsonl"] = Data(full.utf8)
        let reader = AgentLogReader(firstBytes: 4000, pageBytes: 8000)
        let first = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(server.calls.count, 1, "what the end shows, at once")
        XCTAssertFalse(first.entries.contains { $0.kind == .user || $0.kind == .assistant })
        XCTAssertEqual(first.entries.last, SessionTranscript.Entry(kind: .toolResult(failed: false), text: String(repeating: "x", count: 400)))
        XCTAssertTrue(first.entries.contains(SessionTranscript.Entry(kind: .tool(name: "Bash"), text: "fetch source 39")))
        XCTAssertTrue(first.entries.contains(SessionTranscript.Entry(kind: .thinking, text: "Step 39: read the next source")))
        XCTAssertTrue(reader.hasEarlier)

        var last = first
        while let earlier = try reader.readEarlier(run: server.run) { last = try XCTUnwrap(earlier.transcript) }
        XCTAssertEqual(last, SessionTranscript.parse(full))
    }

    func testAnEndThatShowsNothingReadsBackUntilSomethingDoes() throws {
        let server = FakeServer()
        server.files["/l.jsonl"] = Data((Self.log(turns: 0..<50) + Self.bookkeeping(200)).utf8)
        let reader = AgentLogReader(firstBytes: 1000, pageBytes: 4000)
        let first = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(Self.texts(first).last, "answer 49")
        XCTAssertGreaterThan(server.calls.count, 2)
        XCTAssertLessThanOrEqual(server.calls.count, 1 + AgentLogReader.lookBackPages)
        XCTAssertTrue(reader.hasEarlier)
        // What comes next is read from the end, as before.
        server.files["/l.jsonl"]!.append(Data(Self.log(turns: 50..<51).utf8))
        let next = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(Self.texts(next).suffix(3), ["answer 49", "question 50", "answer 50"])
    }

    func testALogWithNothingToShowStaysEmptyAndTheLookBackStops() throws {
        let server = FakeServer()
        server.files["/l.jsonl"] = Data(Self.bookkeeping(2000).utf8)
        let reader = AgentLogReader(firstBytes: 1000, pageBytes: 1000)
        XCTAssertEqual(try reader.readMore(parts: ["/l.jsonl"], run: server.run), .read(nil, version: 1))
        XCTAssertEqual(server.calls.count, 1 + AgentLogReader.lookBackPages)

        // A short one is read to its start.
        let short = FakeServer()
        short.files["/s.jsonl"] = Data(Self.bookkeeping(30).utf8)
        let whole = AgentLogReader(firstBytes: 1000, pageBytes: 1000)
        XCTAssertEqual(try whole.readMore(parts: ["/s.jsonl"], run: short.run), .read(nil, version: 1))
        XCTAssertFalse(whole.hasEarlier)
    }

    func testAFailedLookBackIsTriedAgainWhole() throws {
        let server = FakeServer()
        server.files["/l.jsonl"] = Data((Self.log(turns: 0..<5) + Self.bookkeeping(100)).utf8)
        server.failing = 2
        let reader = AgentLogReader(firstBytes: 1000, pageBytes: 4000)
        XCTAssertThrowsError(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertFalse(reader.hasEarlier)
        let again = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(server.calls[2].start, "-1000", "the first look starts over at the end")
        XCTAssertEqual(Self.texts(again).last, "answer 4")
    }

    func testWhatTheAgentAppendsIsReadAsItComesAndAHalfLineWaits() throws {
        let server = FakeServer()
        server.files["/l.jsonl"] = Data(Self.log(turns: 0..<3).utf8)
        let reader = AgentLogReader()
        _ = try reader.readMore(parts: ["/l.jsonl"], run: server.run)
        XCTAssertEqual(try reader.readMore(parts: ["/l.jsonl"], run: server.run), .unchanged)

        let next = Self.user("question 3") + "\n"
        let half = Self.assistant("answer 3")
        server.files["/l.jsonl"]!.append(Data((next + half.prefix(30)).utf8))
        let partial = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(Self.texts(partial).suffix(2), ["answer 2", "question 3"])
        // The offset asked for next is the start of the half line.
        XCTAssertEqual(server.calls.last?.start, String(Self.log(turns: 0..<3).utf8.count))

        server.files["/l.jsonl"]!.append(Data((half.dropFirst(30) + "\n").utf8))
        let whole = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(Self.texts(whole).suffix(2), ["question 3", "answer 3"])
        XCTAssertEqual(whole, SessionTranscript.parse(Self.log(turns: 0..<4)))
    }

    func testALineLongerThanAStretchMakesTheReadLookFurther() throws {
        let server = FakeServer()
        let image = #"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"see image"},{"type":"image","source":{"type":"base64","data":"\#(String(repeating: "A", count: 9000))"}}]}}"#
        let text = Self.log(turns: 0..<5) + image + "\n" + Self.log(turns: 5..<6)
        server.files["/l.jsonl"] = Data(text.utf8)
        let reader = AgentLogReader(firstBytes: 100, pageBytes: 500)
        let first = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(Self.texts(first).last, "answer 5")
        var last = first
        while let earlier = try reader.readEarlier(run: server.run) { last = try XCTUnwrap(earlier.transcript) }
        XCTAssertEqual(last, SessionTranscript.parse(text))
        XCTAssertTrue(Self.texts(last).contains("see image"))
    }

    func testCodexFilesAreReadNewestFirstAndANewFileFinishesTheOldOne() throws {
        let server = FakeServer()
        server.files["/a.jsonl"] = Data(Self.log(turns: 0..<4).utf8)
        server.files["/b.jsonl"] = Data(Self.log(turns: 4..<6).utf8)
        let reader = AgentLogReader(firstBytes: 10_000, pageBytes: 10_000)
        let first = try transcript(try reader.readMore(parts: ["/a.jsonl", "/b.jsonl"], run: server.run))
        XCTAssertEqual(Self.texts(first).first, "question 4")
        XCTAssertTrue(reader.hasEarlier)
        let both = try XCTUnwrap(try reader.readEarlier(run: server.run)?.transcript)
        XCTAssertEqual(Self.texts(both).first, "question 0")
        XCTAssertNil(try reader.readEarlier(run: server.run))

        // The thread was opened again: b gets its last turn, c begins.
        server.files["/b.jsonl"]!.append(Data(Self.log(turns: 6..<7).utf8))
        server.files["/c.jsonl"] = Data(Self.log(turns: 7..<8).utf8)
        let later = try transcript(try reader.readMore(parts: ["/a.jsonl", "/b.jsonl", "/c.jsonl"], run: server.run))
        XCTAssertEqual(later, SessionTranscript.parse(Self.log(turns: 0..<8)))
    }

    func testARewrittenLogIsReadAgainFromItsEnd() throws {
        let server = FakeServer()
        server.files["/l.jsonl"] = Data(Self.log(turns: 0..<10).utf8)
        let reader = AgentLogReader()
        _ = try reader.readMore(parts: ["/l.jsonl"], run: server.run)
        server.files["/l.jsonl"] = Data(Self.log(turns: 20..<21).utf8)
        let again = try transcript(try reader.readMore(parts: ["/l.jsonl"], run: server.run))
        XCTAssertEqual(Self.texts(again), ["question 20", "answer 20"])
    }

    func testAMissingLogSaysSo() throws {
        let server = FakeServer()
        let reader = AgentLogReader()
        XCTAssertEqual(try reader.readMore(parts: ["/nowhere.jsonl"], run: server.run), .missing)
        XCTAssertFalse(reader.hasEarlier)
        server.files["/nowhere.jsonl"] = Data(Self.log(turns: 0..<1).utf8)
        XCTAssertEqual(Self.texts(try transcript(try reader.readMore(parts: ["/nowhere.jsonl"], run: server.run))), ["question 0", "answer 0"])
    }

    func testFindReadsBackToTheNewestEarlierMatchInOneStretch() throws {
        let server = FakeServer()
        var text = Self.log(turns: 0..<3)
        text += Self.user("where is the Lighthouse Keeper") + "\n"
        // A request dump repeats the conversation; it does not count.
        text += #"{"type":"api-request-blob","message":{"content":"lighthouse keeper again"}}"# + "\n"
        text += Self.log(turns: 3..<300)
        server.files["/l.jsonl"] = Data(text.utf8)
        let reader = AgentLogReader(firstBytes: 2000, pageBytes: 2000)
        _ = try reader.readMore(parts: ["/l.jsonl"], run: server.run)
        let calls = server.calls.count
        let found = try XCTUnwrap(try reader.readEarlier(run: server.run, matching: "lighthouse keeper"))
        // One look for the line, one read from just before it to what was read.
        XCTAssertEqual(server.finds, 1)
        XCTAssertEqual(server.calls.count, calls + 1)
        let texts = Self.texts(found.transcript)
        XCTAssertTrue(texts.contains("where is the Lighthouse Keeper"))
        XCTAssertEqual(texts.last, "answer 299")
        XCTAssertGreaterThan(found.entries, 500)

        // Nothing before holds it: nothing is read.
        let before = server.calls.count
        XCTAssertNil(try reader.readEarlier(run: server.run, matching: "zebra crossing"))
        XCTAssertEqual(server.calls.count, before)
    }

    func testFindGoesOnIntoAnEarlierFileOnceThisOneHasNoMatch() throws {
        let server = FakeServer()
        server.files["/a.jsonl"] = Data((Self.log(turns: 0..<2) + Self.user("the old plan") + "\n").utf8)
        server.files["/b.jsonl"] = Data(Self.log(turns: 2..<200).utf8)
        let reader = AgentLogReader(firstBytes: 1500, pageBytes: 1500)
        _ = try reader.readMore(parts: ["/a.jsonl", "/b.jsonl"], run: server.run)
        var last: SessionTranscript?
        for _ in 0..<5 {
            guard let step = try reader.readEarlier(run: server.run, matching: "old plan") else { break }
            last = step.transcript
            if Self.texts(last).contains("the old plan") { break }
        }
        XCTAssertTrue(Self.texts(last).contains("the old plan"))
        // Every line between it and the end is there, in order.
        XCTAssertEqual(Self.texts(last).suffix(396), Self.texts(SessionTranscript.parse(Self.log(turns: 2..<200))).suffix(396))
    }

    func testTheReplyIsReadOnlyWithItsHeaderAndWholeLines() {
        XCTAssertNil(AgentLogRange.parse(Data("oops\n{}\n".utf8)))
        XCTAssertNil(AgentLogRange.parse(Data("xf-range 5 2 9\n".utf8)))
        XCTAssertEqual(AgentLogRange.parse(Data("xf-missing\n".utf8)), .missing)
        XCTAssertEqual(
            AgentLogRange.parse(Data("xf-range 0 10 20\n{\"a\":1}\n{\"b\"".utf8)),
            .stretch(.init(start: 0, end: 10, size: 20, lines: Data("{\"a\":1}\n".utf8)))
        )
    }

    func testTheScriptQuotesThePathAndDropsOnlyLinesTheTranscriptSkips() {
        let script = AgentLogRange.script(path: "/home/o'brien/.claude/x.jsonl", start: .tail(1024), end: nil)
        XCTAssertEqual(script[0], #"f='/home/o'\''brien/.claude/x.jsonl'; s=-1024; e=end"#)
        XCTAssertEqual(AgentLogRange.script(path: "/x", start: .offset(7), end: 99)[0], "f='/x'; s=7; e=99")
        // The scanner reads these line types; none may be dropped.
        let read = ["user", "assistant", "system", "attachment", "queue-operation", "ai-title", "summary",
                    "permission-mode", "turn_context", "response_item", "event_msg", "message"]
        for type in read {
            let line = #"{"type":"\#(type)""#
            XCTAssertFalse(AgentLogRange.droppedLineTypes.contains { line.hasPrefix(#"{"type":""# + $0) }, type)
        }
    }

    #if os(macOS)
    /// The script itself, run by this Mac's shell on a log (BSD tools; the
    /// Kotlin and Rust tests run it on GNU ones): each stretch holds whole
    /// lines, starts where the stretch before it ended, and leaves out what
    /// the transcript never shows.
    func testTheScriptRunByTheShellReadsWholeLines() throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("xf log's range-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let file = dir.appendingPathComponent("a log.jsonl")
        let base64 = String(repeating: "QUJD", count: 20)
        let lines: [String] = (0..<48).map { i in
            switch i % 6 {
            case 2: return #"{"type":"api-request","n":\#(i)}"#
            case 4: return #"{"type":"user","n":\#(i),"data":"\#(base64)"}"#
            case 5: return #"{"type":"assistant","n":\#(i),"text":"\#(String(repeating: "long words ", count: i * 30))"}"#
            default: return #"{"type":"user","n":\#(i),"text":"line \#(i)"}"#
            }
        }
        let whole = Int64(lines.reduce(0) { $0 + $1.utf8.count + 1 })
        // A last line the agent is still writing.
        try Data((lines.map { $0 + "\n" }.joined() + #"{"type":"assistant","n":48,"te"#).utf8).write(to: file)
        let size = Int64(try XCTUnwrap(FileManager.default.attributesOfItem(atPath: file.path)[.size] as? Int))
        // Where each line starts, and the end of the last whole one.
        var starts: [Int64] = [0]
        for line in lines { starts.append(starts[starts.count - 1] + Int64(line.utf8.count) + 1) }

        // What the server sends of the lines between two line starts.
        func shown(_ from: Int64, _ to: Int64) -> String {
            zip(lines, starts)
                .filter { line, at in at >= from && at < to && !line.hasPrefix(#"{"type":"api-request""#) }
                .map { line, _ in line.replacingOccurrences(of: base64, with: "") + "\n" }
                .joined()
        }
        func run(_ start: AgentLogRange.Start, _ end: Int64?) throws -> AgentLogRange.Stretch {
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/bin/sh")
            process.arguments = ["-c", AgentLogRange.script(path: file.path, start: start, end: end).joined(separator: "\n")]
            let pipe = Pipe()
            process.standardOutput = pipe
            try process.run()
            let out = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            guard case .stretch(let stretch)? = AgentLogRange.parse(out) else {
                throw NSError(domain: "range", code: 1, userInfo: [NSLocalizedDescriptionKey: "\(start) \(String(describing: end))"])
            }
            return stretch
        }
        // The first line start at or after an offset.
        func lineAt(_ offset: Int64) -> Int64 { starts.first { $0 >= offset } ?? whole }

        let all = try run(.tail(1 << 20), nil)
        XCTAssertEqual([all.start, all.end, all.size], [0, whole, size], "the line still being written waits")
        XCTAssertEqual(String(decoding: all.lines, as: UTF8.self), shown(0, whole))

        var offsets: [Int64] = [0, 1, 2, size / 3, size / 2, whole - 1, whole, whole + 3, size]
        offsets += starts.enumerated().filter { $0.offset % 5 == 0 }.map(\.element)
        offsets += starts.dropFirst().enumerated().filter { $0.offset % 7 == 0 }.map { $0.element - 1 }
        for from in offsets {
            for end in [nil, 0, lineAt(from), lineAt(from + 900), from + 333, size + 9] as [Int64?] {
                let stretch = try run(.offset(from), end)
                let last = end.map { min($0, size) } ?? size
                // From the first line that starts in the stretch to the start
                // of the last one, which may not be whole; an empty stretch at
                // its end when no line starts in it.
                let begin = starts.first { $0 >= from && $0 <= last } ?? last
                let stop = max(starts.last { $0 <= last } ?? 0, begin)
                XCTAssertEqual([stretch.start, stretch.end, stretch.size], [begin, stop, size], "\(from) \(String(describing: end))")
                XCTAssertEqual(String(decoding: stretch.lines, as: UTF8.self), shown(begin, stop), "\(from) \(String(describing: end))")
            }
        }

        // Page by page from the end, as a reader scrolling up asks, twice as
        // long when no line starts in one: the pages join, and together they
        // are the whole log.
        let first = try run(.tail(2000), nil)
        XCTAssertEqual(first.end, whole)
        var at = first.start
        var pages = [String(decoding: first.lines, as: UTF8.self)]
        var bytes: Int64 = 3000
        while at > 0 {
            let page = try run(.offset(max(0, at - bytes)), at)
            XCTAssertEqual(page.end, at)
            if page.start == at {
                bytes *= 2
                continue
            }
            at = page.start
            pages.append(String(decoding: page.lines, as: UTF8.self))
        }
        XCTAssertEqual(pages.reversed().joined(), shown(0, whole))
    }
    #endif

    // MARK: - gzip

    func testGzipFromTheServerUnpacks() throws {
        let packed = try XCTUnwrap(Data(base64Encoded: "H4sIACmh+WoEA8tIzcnJ5yrPL8pJ4QIA/13FxAwAAAA="))
        XCTAssertEqual(String(decoding: try GzipData.decompress(packed), as: UTF8.self), "hello\nworld\n")
        XCTAssertThrowsError(try GzipData.decompress(Data("plain".utf8)))
        XCTAssertThrowsError(try GzipData.decompress(packed.prefix(14)))
    }

    func testLargeGzipUnpacks() throws {
        let text = Data((0..<40_000).map { "line \($0) of the log, with some text\n" }.joined().utf8)
        XCTAssertEqual(try GzipData.decompress(try Self.gzip(text)), text)
    }

    /// A gzip member around Apple's raw deflate; the CRC is not checked on reading.
    private static func gzip(_ data: Data) throws -> Data {
        let capacity = data.count + 1024
        var out = Data([0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 3])
        let buffer = UnsafeMutablePointer<UInt8>.allocate(capacity: capacity)
        defer { buffer.deallocate() }
        let written = data.withUnsafeBytes { raw in
            compression_encode_buffer(buffer, capacity, raw.bindMemory(to: UInt8.self).baseAddress!, data.count, nil, COMPRESSION_ZLIB)
        }
        XCTAssertGreaterThan(written, 0)
        out.append(buffer, count: written)
        out.append(contentsOf: [0, 0, 0, 0])
        let size = UInt32(truncatingIfNeeded: data.count)
        out.append(contentsOf: [UInt8(size & 0xFF), UInt8(size >> 8 & 0xFF), UInt8(size >> 16 & 0xFF), UInt8(size >> 24)])
        return out
    }
}
