import Foundation

/// What a slash command sent to Codex printed. Codex CLI (0.169) handles
/// `/status`, `/ps`, `/mcp`, `/diff` and the like itself and writes nothing
/// of them to its log, so XFiles reads them off Codex's screen, the way
/// the person would read them at the desk:
///
/// - Most print a block into the conversation over the input box (`/ps`:
///   "Background terminals" and a line per command). What is new since the
///   read before the command is the output.
/// - `/diff` opens a full-screen view: a spaced title (`/ D I F F / / …`),
///   the text, a rule ending in how far down it is (`── 31% ─`), and its
///   keys (`↑/↓ to scroll · pgup/pgdn to page · home/end to jump`, `q close`).
///
/// Commands that open a picker (`/model`) are left to the screen's own
/// handling, and ones that start a turn (`/review`) to the log.
public enum CodexCommandOutput {
    /// Output past this is cut: a phone screen of a huge diff helps no one.
    public static let lineLimit = 2000

    /// A slash command for Codex itself, typed on one line (`/status`,
    /// `/mcp verbose`). `/new`, `/clear` and `/fork` start another
    /// conversation, which XFiles follows instead.
    public static func isCommand(_ text: String) -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix("/"), !trimmed.contains("\n") else { return false }
        let word = trimmed.dropFirst().prefix { !$0.isWhitespace }
        guard let first = word.first, first.isASCII, first.isLetter,
              word.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") })
        else { return false }
        return !CodexNewSession.starts(trimmed)
    }

    /// What came into the conversation between two reads of it
    /// (`CodexScreens.conversation`), without the command's own echo.
    /// The conversation only grows at its end, while a read of its last
    /// lines starts further down each time: `after` is `before` less some
    /// lines at the top, plus what is new. Nil when the reads do not line
    /// up that way or nothing is new.
    public static func printed(before: [String], after: [String], command: String) -> String? {
        if let start = newLinesStart(before: before, after: after) {
            return cleaned(Array(after[start...]), command: command)
        }
        // The end of the conversation changed too (a line Codex redrew):
        // what follows the command's echo, where Codex writes one.
        let typed = command.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let echo = after.lastIndex(where: { $0.trimmingCharacters(in: .whitespaces) == typed }) else { return nil }
        return cleaned(Array(after[(echo + 1)...]), command: command)
    }

    static func newLinesStart(before: [String], after: [String]) -> Int? {
        // Blank lines at the end of `before` may fill up later; compare without them.
        var old = before[...]
        while old.last?.isEmpty == true { old = old.dropLast() }
        guard !old.isEmpty else { return nil }
        for dropped in 0..<old.count {
            let kept = old.dropFirst(dropped)
            guard kept.count <= after.count else { continue }
            if after.starts(with: kept) { return kept.count }
        }
        return nil
    }

    /// The lines as the output to show: no blank lines around it, no echo
    /// of the command, no indent they all share.
    static func cleaned(_ raw: [String], command: String) -> String? {
        var lines = raw[...]
        func trimBlanks() {
            while lines.first?.trimmingCharacters(in: .whitespaces).isEmpty == true { lines = lines.dropFirst() }
            while lines.last?.trimmingCharacters(in: .whitespaces).isEmpty == true { lines = lines.dropLast() }
        }
        trimBlanks()
        let typed = command.trimmingCharacters(in: .whitespacesAndNewlines)
        if let first = lines.first?.trimmingCharacters(in: .whitespaces), first == typed || first == "› " + typed {
            lines = lines.dropFirst()
            trimBlanks()
        }
        guard !lines.isEmpty else { return nil }
        let indent = lines.filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
            .map { $0.prefix { $0 == " " }.count }.min() ?? 0
        var out = lines.map { String($0.dropFirst(min(indent, $0.prefix { $0 == " " }.count))) }
        if out.count > lineLimit {
            out = Array(out.prefix(lineLimit)) + ["…"]
        }
        return out.joined(separator: "\n")
    }

    /// The commands `/ps` lists ("Background terminals", then `• sleep 240`
    /// per command); empty when none run, nil for other output.
    public static func backgroundCommands(_ output: String) -> [String]? {
        let lines = output.components(separatedBy: "\n").map { $0.trimmingCharacters(in: .whitespaces) }
        guard lines.first == "Background terminals" else { return nil }
        return lines.dropFirst().compactMap { line in
            guard line.hasPrefix("• ") else { return nil }
            let command = String(line.dropFirst(2))
            return command.hasPrefix("No background terminals") ? nil : command
        }
    }

    // MARK: - Full-screen views

    /// One screen of a full-screen view such as `/diff`'s.
    public struct Page: Equatable, Sendable {
        /// "DIFF", from the spaced title.
        public let title: String
        /// The text lines on screen, without the `~` under its end.
        public let lines: [String]
        /// How far down the view is; 100 at its end.
        public let percent: Int
    }

    /// The full-screen view on screen; nil when there is none.
    public static func page(screen: String) -> Page? {
        let lines = screen.components(separatedBy: "\n").map { line in
            var trimmed = line.replacingOccurrences(of: "\r", with: "")
            while trimmed.last == " " { trimmed.removeLast() }
            return trimmed
        }
        guard let last = lines.lastIndex(where: { !$0.isEmpty }),
              lines[last].trimmingCharacters(in: .whitespaces) == "q close",
              last >= 2, lines[last - 1].contains("to scroll")
        else { return nil }
        let rule = last - 2
        guard let percent = Self.percent(lines[rule]) else { return nil }
        guard let top = lines[..<rule].firstIndex(where: isSpacedTitle) else { return nil }
        var body = Array(lines[(top + 1)..<rule])
        while let tail = body.last, tail == "~" || tail.isEmpty { body.removeLast() }
        let title = lines[top].split(separator: "/").map { $0.replacingOccurrences(of: " ", with: "") }.first { !$0.isEmpty } ?? ""
        return Page(title: title, lines: body, percent: percent)
    }

    /// `/ D I F F / / / …`
    private static func isSpacedTitle(_ line: String) -> Bool {
        guard line.hasPrefix("/ ") else { return false }
        let letters = line.split(separator: "/").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        guard let word = letters.first else { return false }
        return word.split(separator: " ").allSatisfy { $0.count == 1 }
    }

    /// `──── 31% ─` → 31.
    private static func percent(_ line: String) -> Int? {
        guard line.hasPrefix("─"), line.hasSuffix("─"), let sign = line.lastIndex(of: "%") else { return nil }
        let digits = line[..<sign].reversed().prefix { $0.isNumber }
        return Int(String(digits.reversed()))
    }

    /// The pages read so far with the next one after them: a page scrolled
    /// down by fewer lines than it shows starts with lines already read.
    public static func appending(_ page: [String], to read: [String]) -> [String] {
        let most = min(read.count, page.count)
        guard most > 0 else { return read + page }
        for overlap in stride(from: most, through: 1, by: -1) where Array(read.suffix(overlap)) == Array(page.prefix(overlap)) {
            return read + page.dropFirst(overlap)
        }
        return read + page
    }

    /// The text of a whole view, as read page by page.
    public static func viewText(_ lines: [String]) -> String? {
        cleaned(lines, command: "")
    }
}
