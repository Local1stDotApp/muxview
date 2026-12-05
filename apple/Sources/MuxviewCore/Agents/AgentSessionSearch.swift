import Foundation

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
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.count >= 2 || trimmed.unicodeScalars.contains { !$0.isASCII }
    }

    /// Whether the session's own title, as the list shows it, holds the text.
    public static func titleMatches(_ session: AgentSession, query: String) -> Bool {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return false }
        return [session.title, session.lastPrompt, session.firstPrompt, session.displayTitle].contains { text in
            text?.range(of: trimmed, options: [.caseInsensitive, .diacriticInsensitive]) != nil
        }
    }

    /// The logs to search, newest first, a batch per server call. The first
    /// batch is small so the newest matches come back quickly.
    public static func batches(_ sessions: [AgentSession], sizes: [Int64] = [96 << 20, 384 << 20, 1 << 30], maxFiles: Int = 150) -> [[String]] {
        var out: [[String]] = []
        var current: [String] = []
        var bytes: Int64 = 0
        func limit() -> Int64 { sizes[min(out.count, sizes.count - 1)] }
        for session in sessions {
            // A Codex thread kept in several files is searched in all of them.
            for path in session.parts.reversed() {
                current.append(path)
                // Earlier files' sizes are not listed; the newest one's stands in.
                bytes += max(session.size, 1)
                if bytes >= limit() || current.count >= maxFiles {
                    out.append(current)
                    current = []
                    bytes = 0
                }
            }
        }
        if !current.isEmpty { out.append(current) }
        return out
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
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let literal = jsonEscaped(trimmed)
        let folds = ignoresCase(trimmed)
        let ignore = folds ? " -i" : ""
        let files = paths.map(AgentShell.quote).joined(separator: " ")
        let regex = #"my $q = quotemeta $ENV{XFQ}; my $re = $ENV{XFI} ? qr/$q/i : qr/$q/; "#
        let find = regex
            + #"for my $f (@ARGV) { open(my $h, "<", $f) or next; while (my $l = <$h>) { if ($l =~ $re) { print "$f\n"; last } } close $h }"#
        let lines = regex + #"while (my $l = <STDIN>) { print $l if $l =~ $re }"#
        let keys = AgentLogRange.base64Keys.joined(separator: "|")
        let perl = #"XFQ="$q" XFI=\#(folds ? "1" : "") perl -e"#
        return [
            AgentShell.pathExport,
            "g=grep; command -v ggrep >/dev/null 2>&1 && g=ggrep",
            "q=\(AgentShell.quote(literal)); v=\(AgentShell.quote(selection))",
            #"if $g --version 2>/dev/null | head -n 1 | grep -q GNU || ! command -v perl >/dev/null 2>&1;"#
                + #" then xf_find() { LC_ALL=C $g -l -F\#(ignore) -e "$q" -- "$@" 2>/dev/null; }; xf_lines() { LC_ALL=C $g -F\#(ignore) -e "$q" < "$1" 2>/dev/null; };"#
                + #" else xf_find() { \#(perl) \#(AgentShell.quote(find)) -- "$@" 2>/dev/null; }; xf_lines() { \#(perl) \#(AgentShell.quote(lines)) < "$1" 2>/dev/null; }; fi"#,
            #"xf_find \#(files) | while IFS= read -r f; do"#
                + #" l=$(xf_lines "$f" | LC_ALL=C sed -E -e 's/"(\#(keys))":"[A-Za-z0-9+\/=_-]{64,}"/"\1":""/g' -e 's/"image_url":"data:[^"]*"/"image_url":""/g'"#
                // Still a match once the base64 is gone: a thought's signature is not one.
                + #" | LC_ALL=C $g -F\#(ignore) -e "$q" | LC_ALL=C awk "$v");"#
                + #" [ -n "$l" ] && printf 'xf-hit %s\n%s\n' "$f" "$l";"#
                + " done",
            "echo xf-done",
        ]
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
        var hits: [Hit] = []
        var complete = false
        for raw in output.split(separator: "\n", omittingEmptySubsequences: true) {
            let line = String(raw)
            if line == "xf-done" {
                complete = true
            } else if line.hasPrefix("xf-hit ") {
                hits.append(Hit(path: String(line.dropFirst("xf-hit ".count))))
            } else if line.hasPrefix("xf-line "), !hits.isEmpty {
                hits[hits.count - 1].lines.append(String(line.dropFirst("xf-line ".count)))
            } else if line.hasPrefix("xf-tool "), !hits.isEmpty {
                hits[hits.count - 1].toolLines.append(String(line.dropFirst("xf-tool ".count)))
            }
        }
        return (hits, complete)
    }

    /// The words around the newest mention the conversation shows, read from
    /// the hit's lines as the session screen reads them, with the case and
    /// width rules of Find (`TranscriptSearch`). Nil when no line shows it:
    /// the words were in a part the screen leaves out (a note the CLI wrote
    /// for the model, a long message's cut end).
    public static func verify(_ hit: Hit, query: String) -> String? {
        let needle = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !needle.isEmpty else { return nil }
        // What was said first, newest first; a tool's line when nothing said shows it.
        for line in hit.lines.reversed() + hit.toolLines.reversed() {
            var scanner = SessionTranscriptScanner()
            scanner.feed(Data((line + "\n").utf8))
            guard let transcript = scanner.finish() ?? partial(scanner) else { continue }
            let matches = TranscriptSearch.matches(of: needle, in: transcript)
            guard let match = matches.last else { continue }
            let text: String
            switch match.place {
            case .title: text = transcript.title ?? ""
            case .entry(let index): text = TranscriptSearch.text(of: transcript.entries[index])
            case .outgoing: continue
            }
            if let words = snippet(of: needle, in: text) { return words }
        }
        return nil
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
