import Foundation
import MuxviewFFI

/// Finds the sessions that mention some text where the conversation shows
/// it. The server reads the logs where they are and sends back, for each
/// log that matches, its newest few matching lines among those the
/// transcript may show; the app reads them as the session screen does
/// (`verify`), so a session is listed only when opening it finds the words,
/// and the words shown with the row are the ones on screen. A tool's output,
/// a request dump or a note the CLI wrote for the model holds text the
/// conversation never shows. A title is in the log too (Claude Code's
/// `aiTitle`); Codex keeps its titles in its thread index, which the list
/// has already read.
///
/// Logs are searched newest first in batches (`batches`), so recent
/// sessions show while older ones are still being read: BSD grep, the one
/// macOS has, reads only about 40 MB a second without regard to case.
public enum AgentSessionSearch {
    public struct Hit: Equatable, Sendable {
        /// The log file that matched.
        public let path: String
        /// Its newest matching lines the transcript may show, oldest first:
        /// messages and titles, and apart from them tool calls and output, so
        /// a run of tools does not crowd out what was said.
        public var lines: [String]
        public var toolLines: [String]
        /// The words around the newest mention, as the person would read them;
        /// set by `verify`.
        public var snippet: String?

        public init(path: String, lines: [String] = [], toolLines: [String] = [], snippet: String? = nil) {
            self.path = path
            self.lines = lines
            self.toolLines = toolLines
            self.snippet = snippet
        }
    }

    /// An awk condition true for the log lines the transcript may show:
    /// not the lines `AgentLogRange` drops, nor notes for the model, a
    /// subagent's turns, queue bookkeeping, attachments other than a message
    /// sent mid-turn, or text from an origin that is not the person's
    /// (`ClaudeTranscriptRules`); for Codex, not its session records.
    /// Thinking and Codex's reasoning show, so they count. What is left is
    /// read by the app before it counts (`verify`): a tool's output shows
    /// only its start, for one.
    static var shownLines: String {
        let dropped = AgentLogRange.droppedLineTypes.joined(separator: "|")
        let hidden = ["queue-operation", "session_meta", "turn_context"].joined(separator: "|")
        let shownOrigins = (["human"] + ClaudeTranscriptRules.noteOrigins.keys.sorted()).joined(separator: "|")
        // Attachments the screen prints (a file read in, a task checked on), and queued messages.
        let attachments = (["queued_command"] + SessionTranscriptScanner.shownAttachmentTypes).joined(separator: "|")
        // A message from another session is a meta line the screen still shows.
        return #"!(/^\{"type":"(\#(dropped))/ || (/"isMeta":true/ && !/"origin":\{"kind":"peer"/) || /"isSidechain":true|"type":"(\#(hidden))"/"#
            + #" || (/"type":"attachment"/ && !/"type":"(\#(attachments))"/) || (/"origin":\{"kind":"/ && !/"origin":\{"kind":"(\#(shownOrigins))"/))"#
    }

    /// An awk condition true for a tool call or a tool's output.
    static let toolLine =
        #"/"tool_use_id":"|"type":"(tool_use|function_call|function_call_output|custom_tool_call|custom_tool_call_output|local_shell_call)"/"#

    /// Matching lines sent back per log, of each kind, newest last.
    static let linesPerHit = 3
    /// A longer line is not sent: a long paste or a report, past what a
    /// message shows (`SessionTranscriptScanner.messageLimit`) anyway.
    static let lineLimit = 256 * 1024

    /// Long enough to search for: two characters, or one that is not ASCII
    /// (a word in Chinese or Japanese can be one character).
    public static func isSearchable(_ query: String) -> Bool {
        sessionSearchIsSearchable(query: query)
    }

    /// Whether the session's own title, as the list shows it, holds the text.
    public static func titleMatches(_ session: AgentSession, query: String) -> Bool {
        sessionSearchTitleMatches(session: session.ffi, query: query)
    }

    /// The logs to search, newest first, a batch per server call. The first
    /// batch is small so the newest matches come back quickly.
    public static func batches(_ sessions: [AgentSession], sizes: [Int64] = [96 << 20, 384 << 20, 1 << 30], maxFiles: Int = 150) -> [[String]] {
        sessionSearchBatches(sessions: sessions.map(\.ffi), sizes: sizes, maxFiles: Int32(clamping: maxFiles))
    }

    /// Searches `paths` for `query`. Prints, for each log that matches, in
    /// the order given, `xf-hit <path>` and then its newest matching lines the
    /// transcript may show, as `xf-line <line>` for messages and titles and
    /// `xf-tool <line>` for tool calls and output (base64 emptied, as
    /// `AgentLogRange` does), then `xf-done`. A log whose matches are all in
    /// lines the transcript never shows is left out.
    ///
    /// GNU grep (`ggrep` on a Mac with Homebrew's) reads the logs where the
    /// server has it. BSD grep, the one macOS has, read 1.8 GB of logs in
    /// 45 s without regard to case; Perl, which macOS and most Linux
    /// systems have, took 1.9 s, so it stands in there. Plain grep is last.
    public static func script(query: String, paths: [String]) -> [String] {
        sessionSearchScript(query: query, paths: paths)
    }

    /// The awk program that picks the lines sent back: the newest few
    /// messages and, apart from them, the newest few tool lines.
    static var selection: String {
        let k = linesPerHit
        return #"\#(shownLines) && length($0) <= \#(lineLimit) { if (\#(toolLine)) t[nt++ % \#(k)] = $0; else m[nm++ % \#(k)] = $0 } "#
            + #"END { for (i = (nm > \#(k) ? nm - \#(k) : 0); i < nm; i++) print "xf-line " m[i % \#(k)]; "#
            + #"for (i = (nt > \#(k) ? nt - \#(k) : 0); i < nt; i++) print "xf-tool " t[i % \#(k)] }"#
    }

    /// The hits, and whether the server finished the batch.
    public static func parse(_ output: String) -> (hits: [Hit], complete: Bool) {
        let read = sessionSearchParse(output: output)
        return (read.hits.map { Hit(path: $0.path, lines: $0.lines, toolLines: $0.toolLines, snippet: $0.snippet) }, read.complete)
    }

    /// The words around the newest mention the conversation shows, read from
    /// the hit's lines as the session screen reads them, with the case and
    /// width rules of Find (`TranscriptSearch`). Nil when no line shows it:
    /// the words were in a part the screen leaves out (a note the CLI wrote
    /// for the model, a long message's cut end).
    public static func verify(_ hit: Hit, query: String) -> String? {
        sessionSearchVerify(
            hit: AgentSessionSearchHit(path: hit.path, lines: hit.lines, toolLines: hit.toolLines, snippet: hit.snippet),
            query: query
        )
    }

    /// A line on its own that makes no conversation but shows: the session's
    /// title (`ai-title`), or a compaction's summary, a tap away on screen.
    private static func partial(_ scanner: SessionTranscriptScanner) -> SessionTranscript? {
        guard scanner.title != nil || !scanner.entries.isEmpty else { return nil }
        return SessionTranscript(agent: scanner.agent ?? .claudeCode, title: scanner.title, entries: scanner.entries)
    }

    /// The text around the last occurrence of `needle`, white space folded.
    static func snippet(of needle: String, in text: String, before: Int = 40, after: Int = 90) -> String? {
        let ns = text as NSString
        guard let range = TranscriptSearch.ranges(of: needle, in: ns).last else { return nil }
        let start = max(0, range.location - before)
        let end = min(ns.length, NSMaxRange(range) + after)
        // Whole characters only: an emoji or a joined sequence is not cut in two.
        let piece = ns.rangeOfComposedCharacterSequences(for: NSRange(location: start, length: end - start))
        let words = ns.substring(with: piece)
        return words.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ")
    }

    /// Matching ignores case only where it can: `LC_ALL=C` folds ASCII letters.
    static func ignoresCase(_ query: String) -> Bool {
        query.unicodeScalars.contains { $0.isASCII && CharacterSet.letters.contains($0) }
    }

    /// The text as a log spells it inside a JSON string: agents write other
    /// scripts as they are, and escape quotes, backslashes and control characters.
    static func jsonEscaped(_ text: String) -> String {
        var out = ""
        for scalar in text.unicodeScalars {
            switch scalar {
            case "\"": out += "\\\""
            case "\\": out += "\\\\"
            case "\n": out += "\\n"
            case "\r": out += "\\r"
            case "\t": out += "\\t"
            default:
                if scalar.value < 0x20 {
                    out += String(format: "\\u%04x", scalar.value)
                } else {
                    out.unicodeScalars.append(scalar)
                }
            }
        }
        return out
    }
}
