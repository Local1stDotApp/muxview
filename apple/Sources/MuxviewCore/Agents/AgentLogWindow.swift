import Foundation
import MuxviewFFI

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
/// person scrolls up. Calls block; they take turns. The reading is
/// Muxview's Rust core (`AgentLogReader`); a reading crosses as a change to
/// the entries this already holds, so a long session's text crosses once.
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

    private static let constants = logReaderConstants()

    /// The first look: enough for the last few turns of a busy session.
    public static var firstBytes: Int64 { constants.firstBytes }

    /// Each earlier stretch; one that holds no line break (an image pasted
    /// as one long line) is asked for again, twice as long.
    public static var pageBytes: Int64 { constants.pageBytes }

    /// How many earlier stretches the first look reads at most while what it
    /// read shows nothing: a log's end can be all bookkeeping, and "nothing
    /// recorded yet" is wrong for a session that has a conversation.
    static var lookBackPages: Int { Int(constants.lookBackPages) }

    private let lock = NSLock()
    private let native: FfiLogReader

    /// The entries of the last reading, and its version: what the core sends changes to.
    private var held: [SessionTranscript.Entry] = []
    private var heldVersion: Int64?

    public init(firstBytes: Int64 = AgentLogReader.firstBytes, pageBytes: Int64 = AgentLogReader.pageBytes) {
        native = FfiLogReader(firstBytes: max(1, firstBytes), pageBytes: max(1, pageBytes))
    }

    /// Whether the log goes back further than what was read.
    public var hasEarlier: Bool { native.hasEarlier() }

    /// The bytes of the read part, as the server sent them after filtering.
    public var loadedBytes: Int { Int(native.loadedBytes()) }

    /// Reads what the agent appended since the last call, through the
    /// session's files (oldest first, see `AgentSession.parts`). The first
    /// call reads the newest file's end.
    public func readMore(parts newParts: [String], run: @escaping Runner) throws -> Outcome {
        lock.lock()
        defer { lock.unlock() }
        let host = Host(run)
        switch try host.failure.calling({ try native.readMore(parts: newParts, runner: host, have: heldVersion) }) {
        case .missing: return .missing
        case .unchanged: return .unchanged
        case .read(let change, let version): return .read(apply(change, version: version), version: Int(version))
        }
    }

    /// Reads the stretch before what was read. Nil when the log begins there.
    public func readEarlier(run: @escaping Runner) throws -> Earlier? {
        lock.lock()
        defer { lock.unlock() }
        let host = Host(run)
        return try host.failure.calling({ try native.readEarlier(runner: host, have: heldVersion) }).map(earlier)
    }

    /// For Find: reads back to the newest line before what was read that
    /// holds `query`, in one stretch, with a few lines before it. Nil when no
    /// earlier line holds it; nothing is read then. In a session kept in
    /// several files, the file before is read a stretch at a time until the
    /// search reaches it.
    public func readEarlier(run: @escaping Runner, matching query: String) throws -> Earlier? {
        lock.lock()
        defer { lock.unlock() }
        let host = Host(run)
        return try host.failure.calling({ try native.readEarlierMatching(runner: host, matching: query, have: heldVersion) })
            .map(earlier)
    }

    private func earlier(_ earlier: FfiLogEarlier) -> Earlier {
        Earlier(
            transcript: apply(earlier.change, version: earlier.version),
            version: Int(earlier.version),
            entries: Int(earlier.entries),
            userMessages: Int(earlier.userMessages)
        )
    }

    /// The conversation a change makes of what is held, held from now on.
    private func apply(_ change: FfiTranscriptChange?, version: Int64) -> SessionTranscript? {
        guard let change else {
            held = []
            heldVersion = nil
            return nil
        }
        let tail = change.transcript.entries.map(SessionTranscript.Entry.init)
        let entries = change.keep == 0 ? tail : Array(held.prefix(Int(change.keep))) + tail
        held = entries
        heldVersion = version
        return SessionTranscript(change.transcript, entries: entries)
    }

    /// The app's runner as the core calls it.
    private final class Host: FfiLogRunner, @unchecked Sendable {
        let failure = HostFailure()
        private let run: Runner

        init(_ run: @escaping Runner) {
            self.run = run
        }

        func run(lines: [String]) throws -> Data {
            try failure.hosting { try run(lines) }
        }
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
