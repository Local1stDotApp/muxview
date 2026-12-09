import Foundation

/// Reads a stretch of a session log on the server and sends back only
/// whole lines, without what the transcript never shows.
///
/// A Claude Code log runs to hundreds of megabytes: pasted screenshots and
/// files Claude read sit in it as base64, and every request is logged in
/// full. Over SFTP a phone had to fetch all of it before the first message
/// showed. Here the server cuts the stretch at line breaks, drops the
/// request dumps, empties the base64 strings and (through
/// `AgentRemote.runPacked`) packs the rest with gzip: an 89 MB log came
/// down to 3.3 MB, its last 2 MB to about 200 KB.
///
/// Offsets are the log's own bytes, so a stretch read later joins the ones
/// before it exactly. Checked with BSD (macOS), GNU (Debian) and BusyBox
/// (Alpine) tools.
public enum AgentLogRange {
    /// Where a stretch starts: an offset, or this many bytes before its end.
    public enum Start: Equatable, Sendable {
        case offset(Int64)
        case tail(Int64)
    }

    /// Lines Claude Code writes for itself that the transcript skips
    /// (`SessionTranscriptScanner.consume` reads none of these types): the
    /// request dumps are a quarter of a long log. They begin with their type.
    static let droppedLineTypes = [
        "api-request", "file-history-", "last-prompt", "session-owner", "frame-link", "atis-latch", "cost-state", "mode\"",
    ]
    /// Keys whose long base64 values are emptied: pasted and read images,
    /// the signatures of thinking blocks, and Codex's encrypted reasoning.
    /// The transcript names images and never shows the others.
    static let base64Keys = ["data", "signature", "base64", "encrypted_content"]

    /// The script for `AgentRemote.runPacked`: a header line
    /// `xf-range <start> <end> <size>`, then the filtered lines between those
    /// offsets. `end` nil reads to the end of the file. A start inside a
    /// line moves to the next line; an end inside a line (the agent is
    /// writing it) moves back to the line's start. `xf-missing` when the
    /// file is not there.
    public static func script(path: String, start: Start, end: Int64?) -> [String] {
        let startValue: String
        switch start {
        case .offset(let offset): startValue = String(max(0, offset))
        case .tail(let bytes): startValue = "-" + String(max(0, bytes))
        }
        let dropped = droppedLineTypes.joined(separator: "|")
        let keys = base64Keys.joined(separator: "|")
        // Codex keeps an image as a data URL.
        let filter = #"LC_ALL=C grep -v -E '^\{"type":"(\#(dropped))' | LC_ALL=C sed -E -e 's/"(\#(keys))":"[A-Za-z0-9+\/=_-]{64,}"/"\1":""/g' -e 's/"image_url":"data:[^"]*"/"image_url":""/g'"#
        return [
            "f=\(AgentShell.quote(path)); s=\(startValue); e=\(end.map { String(max(0, $0)) } ?? "end")",
            #"size=$(wc -c < "$f" 2>/dev/null | tr -d ' ')"#,
            #"if [ -z "$size" ]; then echo xf-missing; else"#
                + #" { [ "$e" = end ] || [ "$e" -gt "$size" ]; } && e=$size;"#
                + #" case $s in -*) s=$((e + s)); [ "$s" -lt 0 ] && s=0;; esac;"#
                + #" [ "$s" -gt "$e" ] && s=$e;"#
                + #" s0=$s; [ "$s" -gt 0 ] && s0=$((s - 1)); n=$((e - s0));"#
                // `part <offset> <count>` prints those bytes of the log: dd seeks
                // to the first and reads it, head reads the rest. macOS's
                // `tail -c +N` copies a byte at a time, a second for every 4 MB
                // stretch read through it.
                + #" part() { { dd bs=1 skip=$1 count=1 2>/dev/null; [ "$2" -gt 1 ] && head -c $(($2 - 1)); } < "$f"; };"#
                // The byte before the start is read too: a line break there means
                // the start is a line's start, and only that byte is skipped.
                + #" skip=0; [ "$s" -gt 0 ] && [ "$n" -gt 0 ] && skip=$(part $s0 $n | head -n 1 | wc -c | tr -d ' ');"#
                + #" drop=0; [ "$n" -gt 0 ] && [ "$(part $((e - 1)) 1 | od -An -tx1 | tr -d ' \n')" != 0a ] && drop=$(part $s0 $n | tail -n 1 | wc -c | tr -d ' ');"#
                + #" keep=$((n - skip - drop)); [ "$keep" -lt 0 ] && keep=0;"#
                + #" echo "xf-range $((s0 + skip)) $((s0 + skip + keep)) $size";"#
                + #" [ "$keep" -gt 0 ] && part $((s0 + skip)) $keep | \#(filter);"#
                + " fi",
        ]
    }

    /// Where the newest line before `end` that holds `query` begins, for
    /// Find: `xf-at <offset>`, or `xf-none`. Only lines the transcript may
    /// show count (`AgentSessionSearch.shownLines`): a request dump repeats
    /// the whole conversation, a tool's output is cut short on screen. The text is looked for as the log
    /// spells it, without regard to the case of ASCII letters when it has
    /// some (`AgentSessionSearch`). awk counts the bytes: BusyBox grep has no
    /// `-b`. 2 s for 117 MB on BusyBox, 3.4 s for 89 MB with macOS's awk.
    public static func findScript(path: String, before end: Int64, query: String) -> [String] {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let literal = AgentSessionSearch.jsonEscaped(trimmed)
        let fold = AgentSessionSearch.ignoresCase(trimmed) ? "1" : "0"
        // A thought's signature and Codex's encrypted reasoning are base64,
        // which holds short words by chance; the match must be in the words.
        let program = #"BEGIN { pos = 0; q = ENVIRON["XFQ"]; if (fold) q = tolower(q) } { line = fold ? tolower($0) : $0 } "#
            + #"index(line, "\"signature\":\"") || index(line, "\"encrypted_content\":\"") { gsub(/"(signature|encrypted_content)":"[^"]*"/, "", line) } "#
            + #"index(line, q) && \#(AgentSessionSearch.shownLines) { at = pos } { pos += length($0) + 1 } "#
            + #"END { if (at != "") print "xf-at " at; else print "xf-none" }"#
        return [
            "f=\(AgentShell.quote(path)); XFQ=\(AgentShell.quote(literal)); export XFQ",
            #"LC_ALL=C head -c \#(max(0, end)) "$f" 2>/dev/null | LC_ALL=C awk -v fold=\#(fold) \#(AgentShell.quote(program))"#,
        ]
    }

    /// The offset `findScript` printed; nil for none. Throws on another reply.
    static func parseFind(_ output: Data) throws -> Int64? {
        let text = String(decoding: output, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        if text == "xf-none" { return nil }
        guard text.hasPrefix("xf-at "), let offset = Int64(text.dropFirst("xf-at ".count)) else {
            throw AgentLogReader.ReadError.badReply
        }
        return offset
    }

    public struct Stretch: Equatable, Sendable {
        public let start: Int64
        public let end: Int64
        /// The file's size when it was read.
        public let size: Int64
        /// Whole lines, each ending in a line break.
        public let lines: Data
    }

    public enum Reply: Equatable, Sendable {
        case missing
        case stretch(Stretch)
    }

    public static func parse(_ output: Data) -> Reply? {
        guard let newline = output.firstIndex(of: 0x0A) else {
            return String(decoding: output, as: UTF8.self).trimmingCharacters(in: .whitespaces) == "xf-missing" ? .missing : nil
        }
        let header = String(decoding: output[output.startIndex..<newline], as: UTF8.self)
        if header == "xf-missing" { return .missing }
        let fields = header.split(separator: " ")
        guard fields.count == 4, fields[0] == "xf-range",
              let start = Int64(fields[1]), let end = Int64(fields[2]), let size = Int64(fields[3]),
              start <= end
        else { return nil }
        var lines = Data(output[output.index(after: newline)...])
        // Every line the server kept ended in a break; one cut short in transit is not kept.
        if let last = lines.lastIndex(of: 0x0A) {
            lines = lines.prefix(through: last)
        } else {
            lines = Data()
        }
        return .stretch(Stretch(start: start, end: end, size: size, lines: lines))
    }
}

/// A session's conversation, read from its end: the newest stretch first,
/// what the agent appends as it comes, and earlier stretches when the
/// person scrolls up. Calls block; they take turns.
public final class AgentLogReader: @unchecked Sendable {
    /// Runs a script on the server and returns what it printed, unpacked.
    public typealias Runner = ([String]) throws -> Data

    public enum Outcome: Equatable, Sendable {
        /// The log is not there (yet).
        case missing
        case unchanged
        /// Something new was read; nil while the log holds no conversation.
        /// `version` grows with every reading, so one that arrives late can be told apart.
        case read(SessionTranscript?, version: Int)
    }

    public enum ReadError: Error, Equatable {
        case badReply
    }

    /// A reading that reaches further back than the one before it.
    public struct Earlier: Equatable, Sendable {
        public let transcript: SessionTranscript?
        public let version: Int
        /// Entries, and messages of the person's, in front of the ones read before.
        public let entries: Int
        public let userMessages: Int
    }

    /// The first look: enough for the last few turns of a busy session.
    public static let firstBytes: Int64 = 1 << 20
    /// Each earlier stretch; one that holds no line break (an image pasted
    /// as one long line) is asked for again, twice as long.
    public static let pageBytes: Int64 = 4 << 20
    /// How many earlier stretches the first look reads at most while what it
    /// read shows nothing: a log's end can be all bookkeeping, and "nothing
    /// recorded yet" is wrong for a session that has a conversation.
    static let lookBackPages = 8

    private let lock = NSLock()
    private let firstBytes: Int64
    private let pageBytes: Int64
    private var parts: [String] = []
    /// Where the read part of the log begins: a file of `parts` and an offset in it.
    private var startPart = 0
    private var startOffset: Int64 = 0
    /// How far the newest file has been read; nil before the first read.
    private var end: Int64?
    private var size: Int64 = 0
    /// The read lines, oldest first.
    private var chunks: [Data] = []
    private var scanner = SessionTranscriptScanner()
    private var version = 0
    /// How far Grok Build's updates file has been read, for the ends of
    /// its turns (`GrokTurnEnds`): its chat log keeps none.
    private var grokReading: GrokTurnEnds.Reading?

    public init(firstBytes: Int64 = AgentLogReader.firstBytes, pageBytes: Int64 = AgentLogReader.pageBytes) {
        self.firstBytes = max(1, firstBytes)
        self.pageBytes = max(1, pageBytes)
    }

    /// Whether the log goes back further than what was read.
    public var hasEarlier: Bool {
        lock.lock()
        defer { lock.unlock() }
        return end != nil && (startPart > 0 || startOffset > 0)
    }

    /// The bytes of the read part, as the server sent them after filtering.
    public var loadedBytes: Int {
        lock.lock()
        defer { lock.unlock() }
        return chunks.reduce(0) { $0 + $1.count }
    }

    /// Reads what the agent appended since the last call, through the
    /// session's files (oldest first, see `AgentSession.parts`). The first
    /// call reads the newest file's end.
    public func readMore(parts newParts: [String], run: Runner) throws -> Outcome {
        lock.lock()
        defer { lock.unlock() }
        guard let newest = newParts.last else { return .missing }
        if newParts != parts {
            if let end, !parts.isEmpty, newParts.count > parts.count, Array(newParts.prefix(parts.count)) == parts {
                // Codex began a new file for the thread: the old one is finished.
                let finished = try read(parts[parts.count - 1], start: .offset(end), end: nil, run: run)
                if case .stretch(let stretch) = finished, stretch.start == end { append(stretch.lines) }
                parts = newParts
                self.end = 0
                size = 0
            } else {
                reset(newParts)
            }
        }

        guard let end else { return try readFirst(newest, run: run) }
        guard case .stretch(let stretch) = try read(newest, start: .offset(end), end: nil, run: run) else {
            reset(newParts)
            return .missing
        }
        if stretch.size < end || stretch.start != end {
            // Rewritten or cut short: read again from its end.
            reset(newParts)
            return try readFirst(newest, run: run)
        }
        size = stretch.size
        // Grok writes a turn's end to its updates file after the turn's last line.
        let ended = readGrokEnds(newest, run: run)
        guard stretch.end > end || ended else { return .unchanged }
        if stretch.end > end {
            self.end = stretch.end
            append(stretch.lines)
        }
        version += 1
        return .read(transcript(), version: version)
    }

    /// Reads the stretch before what was read. Nil when the log begins there.
    public func readEarlier(run: Runner) throws -> Earlier? {
        lock.lock()
        defer { lock.unlock() }
        guard end != nil, startPart > 0 || startOffset > 0 else { return nil }
        try readPage(run: run)
        return rescanned()
    }

    /// For Find: reads back to the newest line before what was read that
    /// holds `query`, in one stretch, with a few lines before it. Nil when no
    /// earlier line holds it; nothing is read then. In a session kept in
    /// several files, the file before is read a stretch at a time until the
    /// search reaches it.
    public func readEarlier(run: Runner, matching query: String) throws -> Earlier? {
        lock.lock()
        defer { lock.unlock() }
        guard end != nil, startPart > 0 || startOffset > 0 else { return nil }
        if startOffset > 0 {
            let reply = try run(AgentLogRange.findScript(path: parts[startPart], before: startOffset, query: query))
            if let at = try AgentLogRange.parseFind(reply) {
                try prependStretch(from: max(0, at - Self.findContext), run: run)
                return rescanned()
            }
            guard startPart > 0 else { return nil }
            // Not in this file: the rest of it, then on into the one before.
            try prependStretch(from: 0, run: run)
            return rescanned()
        }
        try readPage(run: run)
        return rescanned()
    }

    /// Bytes read before a line Find reads back to: a few lines of what led to it.
    static let findContext: Int64 = 32 * 1024

    /// One stretch before what was read: `pageBytes`, or longer when no line begins in it.
    private func readPage(run: Runner) throws {
        var page = pageBytes
        while true {
            if startOffset > 0 {
                // The read part starts a line, so the stretch before it ends in a break.
                let from = max(0, startOffset - page)
                guard case .stretch(let stretch) = try read(parts[startPart], start: .offset(from), end: startOffset, run: run) else {
                    throw ReadError.badReply
                }
                if stretch.start == stretch.end, from > 0 {
                    // No line began in it.
                    page *= 2
                    continue
                }
                guard stretch.end == startOffset else { throw ReadError.badReply }
                startOffset = stretch.start
                prepend(stretch.lines)
            } else {
                // The file before, read from its end.
                let part = startPart - 1
                guard case .stretch(let stretch) = try read(parts[part], start: .tail(page), end: nil, run: run) else {
                    throw ReadError.badReply
                }
                if stretch.start == stretch.end, stretch.start > 0, page < stretch.size {
                    page *= 2
                    continue
                }
                startPart = part
                startOffset = stretch.start
                prepend(stretch.lines)
            }
            break
        }
    }

    /// The part of the log before `startOffset` in the same file, from `offset`.
    private func prependStretch(from offset: Int64, run: Runner) throws {
        guard case .stretch(let stretch) = try read(parts[startPart], start: .offset(offset), end: startOffset, run: run),
              stretch.end == startOffset
        else { throw ReadError.badReply }
        startOffset = stretch.start
        prepend(stretch.lines)
    }

    /// Reads the kept lines again from the start, with what came before.
    private func rescanned() -> Earlier {
        let before = transcript()
        rescan()
        let after = transcript()
        func users(_ transcript: SessionTranscript?) -> Int { transcript?.entries.filter { $0.kind == .user }.count ?? 0 }
        version += 1
        return Earlier(
            transcript: after,
            version: version,
            entries: max(0, (after?.entries.count ?? 0) - (before?.entries.count ?? 0)),
            userMessages: max(0, users(after) - users(before))
        )
    }

    // MARK: - Private

    private func rescan() {
        scanner = SessionTranscriptScanner()
        for chunk in chunks { scanner.feed(chunk) }
    }

    private func reset(_ newParts: [String]) {
        parts = newParts
        startPart = max(0, newParts.count - 1)
        startOffset = 0
        end = nil
        size = 0
        chunks = []
        scanner = SessionTranscriptScanner()
        grokReading = nil
    }

    /// Reads what Grok Build added to the session's updates file since the
    /// last time; true when another turn's end came. Only for Grok's chat
    /// log; a failed reading is tried again next time and keeps the log's.
    private func readGrokEnds(_ logPath: String, run: Runner) -> Bool {
        guard logPath.hasSuffix("/" + AgentKind.grok.sessionFileGlob) else { return false }
        let before = grokReading ?? GrokTurnEnds.Reading()
        guard let output = try? run(GrokTurnEnds.command(logPath: logPath, from: before.offset)),
              let after = GrokTurnEnds.read(output, continuing: before)
        else { return false }
        grokReading = after
        return after.ends != before.ends
    }

    private func readFirst(_ newest: String, run: Runner) throws -> Outcome {
        var bytes = firstBytes
        while true {
            let reply = try read(newest, start: .tail(bytes), end: nil, run: run)
            guard case .stretch(let stretch) = reply else { return .missing }
            // A last line longer than the stretch: look further back.
            if stretch.start == stretch.end, stretch.start > 0, bytes < stretch.size {
                bytes *= 4
                continue
            }
            startPart = parts.count - 1
            startOffset = stretch.start
            end = stretch.end
            size = stretch.size
            append(stretch.lines)
            _ = readGrokEnds(newest, run: run)
            // An end that shows nothing (bookkeeping, a command's output still
            // being written): the stretches before it, until something shows
            // or the log begins. A failed look is tried again whole.
            do {
                var pages = 0
                while transcript() == nil, startPart > 0 || startOffset > 0, pages < Self.lookBackPages {
                    try readPage(run: run)
                    rescan()
                    pages += 1
                }
            } catch {
                reset(parts)
                throw error
            }
            version += 1
            return .read(transcript(), version: version)
        }
    }

    private func read(_ path: String, start: AgentLogRange.Start, end: Int64?, run: Runner) throws -> AgentLogRange.Reply {
        guard let reply = AgentLogRange.parse(try run(AgentLogRange.script(path: path, start: start, end: end))) else {
            throw ReadError.badReply
        }
        return reply
    }

    private func prepend(_ lines: Data) {
        guard !lines.isEmpty else { return }
        chunks.insert(lines, at: 0)
    }

    private func append(_ lines: Data) {
        guard !lines.isEmpty else { return }
        chunks.append(lines)
        scanner.feed(lines)
    }

    /// The read part, from inside the log: what shows of it, a run of tool
    /// calls with nothing said too.
    private func transcript() -> SessionTranscript? {
        var copy = scanner
        return copy.finish(turnEnds: grokReading?.ends, fromInside: true)
    }
}

/// Output packed for the trip: a weak network carries a session log's text
/// four to six times faster gzipped. A server without `gzip` sends it as is.
public enum AgentPacked {
    public enum Failure: Error, Equatable {
        case noHeader
    }

    public static func command(_ lines: [String]) -> String {
        let script = lines.joined(separator: "; ")
        return AgentShell.posix([
            "if command -v gzip >/dev/null 2>&1; then echo xf-gz; { \(script); } | gzip -1; else echo xf-plain; { \(script); }; fi",
        ])
    }

    public static func unpack(_ output: Data) throws -> Data {
        guard let newline = output.firstIndex(of: 0x0A) else { throw Failure.noHeader }
        let header = String(decoding: output[output.startIndex..<newline], as: UTF8.self)
            .trimmingCharacters(in: CharacterSet(charactersIn: "\r "))
        let rest = output[output.index(after: newline)...]
        switch header {
        case "xf-gz": return rest.isEmpty ? Data() : try GzipData.decompress(Data(rest))
        case "xf-plain": return Data(rest)
        default: throw Failure.noHeader
        }
    }
}
