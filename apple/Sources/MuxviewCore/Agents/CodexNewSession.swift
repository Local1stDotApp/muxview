import Foundation
import MuxviewFFI

/// A running Codex moving on to a new conversation in the same process and
/// the same Herdr tab, as at the desk.
///
/// Codex 0.169 starts one with `/new` ("start a new chat during a
/// conversation"), `/clear` (the same, after clearing the terminal) and
/// `/fork` (a copy of this one), and with "Yes, clear context and implement"
/// ("Start a fresh thread") under a plan. Unlike Claude Code it writes the
/// new log only once the new conversation has its first message, and the
/// log names no conversation before it. Without Herdr's hook, Herdr goes on
/// reporting the old session for the pane.
public enum CodexNewSession {
    public static let commands: Set<String> = ["/new", "/clear", "/fork"]

    /// Whether a message is one of the commands: its first word.
    public static func starts(_ text: String) -> Bool {
        codexNewSessionStarts(text: text)
    }

    /// Whether answering `dialog` with `key` (a choice's number) starts a
    /// new conversation: "2. Yes, clear context and implement  Start a fresh
    /// thread" under Codex's plan. Codex words its choices in English.
    public static func startsFresh(dialog: String, key: String) -> Bool {
        codexNewSessionStartsFresh(dialog: dialog, key: key)
    }

    /// When a Codex thread began, from its id: Codex 0.16x names threads
    /// with UUIDv7, whose first 48 bits are the Unix time in milliseconds.
    /// Nil for an id of another kind.
    public static func startTime(ofThread id: String) -> TimeInterval? {
        let hex = id.lowercased().filter(\.isHexDigit)
        guard hex.count == 32, hex[hex.index(hex.startIndex, offsetBy: 12)] == "7",
              let millis = UInt64(hex.prefix(12), radix: 16)
        else { return nil }
        return TimeInterval(millis) / 1000
    }

    // MARK: - A message that went to another conversation

    /// A piece of `text` to look for in a log as Codex writes it (JSON, with
    /// `"` and `\` escaped): its first line up to either of those, at most 80
    /// characters. Nil when that leaves too little to tell one message from
    /// another.
    public static func needle(for text: String) -> String? {
        let firstLine = text.split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
        let cut = firstLine.prefix { $0 != "\"" && $0 != "\\" }
        let piece = String(cut.prefix(80)).trimmingCharacters(in: .whitespaces)
        return piece.count >= 12 ? piece : nil
    }

    /// `2026-11-15T04:03:31.123Z` in seconds.
    static func time(_ text: String) -> TimeInterval? {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = formatter.date(from: text) { return date.timeIntervalSince1970 }
        formatter.formatOptions = [.withInternetDateTime]
        return formatter.date(from: text)?.timeIntervalSince1970
    }
}
