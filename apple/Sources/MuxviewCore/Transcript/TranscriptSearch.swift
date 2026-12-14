import Foundation
import MuxviewFFI

/// Find in a session's conversation: every place a word turns up, in the
/// title, the messages, the tool calls and their output, and the summaries
/// that replaced compacted parts. Matching ignores case, accents and
/// full/half width, as Find in Safari does, and takes whole characters:
/// spec/find/cases.json has the rules. The matching is Muxview's Rust core
/// (`TranscriptSearch`).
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

    /// The text a place is searched in, as the conversation shows it: a
    /// tool call by its name and argument.
    public static func text(of entry: SessionTranscript.Entry) -> String {
        searchText(entry: entry.ffi)
    }

    /// Every match, in reading order. An empty or blank query finds nothing.
    public static func matches(of query: String, in transcript: SessionTranscript, outgoing: [String] = []) -> [Match] {
        guard !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return [] }
        return searchMatches(query: query, title: transcript.title, entries: transcript.entries.ffi, outgoing: outgoing)
            .map { Match(place: Place($0.place), occurrence: Int($0.occurrence)) }
    }

    public static func count(of needle: String, in text: String) -> Int {
        Int(searchCount(needle: needle, text: text))
    }

    /// Where `needle` sits in `text`, for highlighting what a row shows.
    public static func ranges(of needle: String, in text: NSString) -> [NSRange] {
        guard !needle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, text.length > 0 else { return [] }
        return searchRanges(needle: needle, text: text as String)
            .map { NSRange(location: Int($0.start), length: Int($0.end - $0.start)) }
    }

    /// The match to show first: the last one at or before `place`, so Find
    /// opens near what the reader was looking at, or else the newest.
    public static func startIndex(in matches: [Match], near place: Place?) -> Int? {
        searchStartIndex(
            matches: matches.map { FfiSearchMatch(place: $0.place.ffi, occurrence: Int32(clamping: $0.occurrence)) },
            near: place?.ffi
        ).map(Int.init)
    }

    /// The match after (or before) `current`, wrapping around the ends.
    public static func step(_ current: Int, by delta: Int, count: Int) -> Int {
        Int(searchStep(current: Int32(clamping: current), delta: Int32(clamping: delta), count: Int32(clamping: count)))
    }
}

extension TranscriptSearch.Place {
    init(_ place: FfiSearchPlace) {
        switch place {
        case .title: self = .title
        case .entry(let index): self = .entry(Int(index))
        case .outgoing(let index): self = .outgoing(Int(index))
        }
    }

    var ffi: FfiSearchPlace {
        switch self {
        case .title: .title
        case .entry(let index): .entry(index: Int32(clamping: index))
        case .outgoing(let index): .outgoing(index: Int32(clamping: index))
        }
    }
}
