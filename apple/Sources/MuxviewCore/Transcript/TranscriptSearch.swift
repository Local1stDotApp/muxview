import Foundation

/// Find in a session's conversation: every place a word turns up, in the
/// title, the messages, the tool calls and their output, and the summaries
/// that replaced compacted parts. Matching ignores case, accents and
/// full/half width, as Find in Safari does.
public enum TranscriptSearch {
    /// Where a match is.
    public enum Place: Hashable, Sendable {
        case title
        /// `SessionTranscript.entries[index]`.
        case entry(Int)
        /// A message sent from here that the log does not have yet.
        case outgoing(Int)
    }

    public struct Match: Hashable, Sendable {
        public let place: Place
        /// The match's number within its place, from 0, in reading order.
        public let occurrence: Int

        /// The same match once `count` entries were read in before the ones it is in.
        public func shifted(by count: Int) -> Match {
            guard case .entry(let index) = place else { return self }
            return Match(place: .entry(index + count), occurrence: occurrence)
        }
    }

    public static let options: String.CompareOptions = [.caseInsensitive, .diacriticInsensitive, .widthInsensitive]

    /// The text a place is searched in, as the conversation shows it: a
    /// tool call by its name and argument.
    public static func text(of entry: SessionTranscript.Entry) -> String {
        if case .tool(let name) = entry.kind {
            return entry.text.isEmpty ? name : name + "  " + entry.text
        }
        return entry.text
    }

    /// Every match, in reading order. An empty or blank query finds nothing.
    public static func matches(of query: String, in transcript: SessionTranscript, outgoing: [String] = []) -> [Match] {
        let needle = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !needle.isEmpty else { return [] }
        var found: [Match] = []
        func add(_ place: Place, _ text: String) {
            for occurrence in 0..<count(of: needle, in: text) {
                found.append(Match(place: place, occurrence: occurrence))
            }
        }
        if let title = transcript.title { add(.title, title) }
        for (index, entry) in transcript.entries.enumerated() { add(.entry(index), text(of: entry)) }
        for (index, text) in outgoing.enumerated() { add(.outgoing(index), text) }
        return found
    }

    public static func count(of needle: String, in text: String) -> Int {
        ranges(of: needle, in: text as NSString).count
    }

    /// Where `needle` sits in `text`, for highlighting what a row shows.
    public static func ranges(of needle: String, in text: NSString) -> [NSRange] {
        let needle = plainSpaces(needle.trimmingCharacters(in: .whitespacesAndNewlines))
        guard !needle.isEmpty, text.length > 0 else { return [] }
        let text = plainSpaces(text as String) as NSString
        var found: [NSRange] = []
        var searchRange = NSRange(location: 0, length: text.length)
        while searchRange.length > 0 {
            let range = text.range(of: needle, options: options, range: searchRange)
            guard range.location != NSNotFound, range.length > 0 else { break }
            found.append(range)
            let next = NSMaxRange(range)
            searchRange = NSRange(location: next, length: text.length - next)
        }
        return found
    }

    /// The spaces that differ from the plain one only in width or in not
    /// breaking a line (no-break, thin, ideographic…), which Foundation's
    /// options keep apart from it.
    private static let otherSpaces = CharacterSet(charactersIn: "\u{00A0}\u{202F}\u{205F}\u{3000}")
        .union(CharacterSet(charactersIn: "\u{2000}"..."\u{200A}"))

    /// `text` with those spaces as the plain one, as Find on the other
    /// clients folds them. Each is one UTF-16 unit, so ranges stay put.
    private static func plainSpaces(_ text: String) -> String {
        guard text.rangeOfCharacter(from: otherSpaces) != nil else { return text }
        return String(String.UnicodeScalarView(text.unicodeScalars.map { otherSpaces.contains($0) ? " " : $0 }))
    }

    /// The match to show first: the last one at or before `place`, so Find
    /// opens near what the reader was looking at, or else the newest.
    public static func startIndex(in matches: [Match], near place: Place?) -> Int? {
        guard !matches.isEmpty else { return nil }
        guard let place else { return matches.count - 1 }
        return matches.lastIndex { order($0.place) <= order(place) } ?? 0
    }

    /// The match after (or before) `current`, wrapping around the ends.
    public static func step(_ current: Int, by delta: Int, count: Int) -> Int {
        guard count > 0 else { return 0 }
        return ((current + delta) % count + count) % count
    }

    private static func order(_ place: Place) -> Int {
        switch place {
        case .title: -1
        case .entry(let index): index
        case .outgoing(let index): 1_000_000_000 + index
        }
    }
}
