import Foundation

/// Claude Code's own input box, read off its screen. Codex's box is read
/// into the same shape (`CodexScreens.inputBox`) and emptied the same way.
///
/// Herdr types a message after whatever the box already holds, and Claude
/// Code puts a message back in the box when it is stopped before it answers.
/// A message sent from the phone after a stop would go out with the stopped
/// one in front of it, so the box is read, and emptied, before each message.
///
/// Claude Code 2.1.3xx draws the box as a `❯` line between two full-width
/// rules above its footer, with the lines after the first indented by two
/// spaces. An empty box may show a hint in dim text (`❯ Try "how does
/// <filepath> work?"`) or the next message Claude Code suggests, which the
/// ANSI read tells apart from typed text.
public struct ClaudeInputBox: Equatable, Sendable {
    /// What the box holds, a line break between its screen lines. A line the
    /// box wrapped reads as two, so this is close to what was typed, not it.
    public let text: String
    /// Screen lines the text takes.
    public let lines: Int
    /// The next message Claude Code suggests, in dim text in the empty box,
    /// which its Tab takes; nil when the box holds nothing but a hint.
    public let suggestion: String?

    public init(text: String, lines: Int, suggestion: String? = nil) {
        self.text = text
        self.lines = lines
        self.suggestion = suggestion
    }

    public var isEmpty: Bool { text.isEmpty }

    /// The box shows a paste or an image by a stand-in
    /// (`[Pasted text #2 +40 lines]`, `[Image #1]`), not by its text.
    public var hasStandIns: Bool { !Self.standIns(in: text).isEmpty }

    /// Whether the box shows `typed`, as far as a screen can: wrapping moves
    /// line breaks and spaces, and a stand-in may hide any part.
    public func shows(_ typed: String) -> Bool {
        let wanted = Self.squeezed(typed)
        guard !wanted.isEmpty else { return isEmpty }
        let standIns = Self.standIns(in: text)
        guard let first = standIns.first, let last = standIns.last else { return Self.squeezed(text) == wanted }
        let head = Self.squeezed(text[..<first.lowerBound])
        let tail = Self.squeezed(text[last.upperBound...])
        return wanted.count >= head.count + tail.count && wanted.hasPrefix(head) && wanted.hasSuffix(tail)
    }

    /// Keys that empty the box: to the end of the line, then each line cut
    /// back to its start and joined to the one above. Spare presses do
    /// nothing on an empty box. (Ctrl+C would empty it at once, but it also
    /// arms "Press Ctrl-C again to exit".)
    public var clearingKeys: [String] {
        ["ctrl+e"] + Array(repeating: ["ctrl+u", "backspace"], count: max(lines, 1)).flatMap { $0 } + ["ctrl+u"]
    }

    /// What to type so the Enter after it sends `text`. While the cursor sits
    /// on an `@` path to a file that exists, Claude Code offers to complete it,
    /// and Enter takes the completion, so a message that ends on a mention
    /// (an attached image's `@/tmp/…`) stayed in the box. A space after it
    /// closes the offer; the log keeps the message without the space.
    public static func submittable(_ text: String) -> String {
        guard let last = text.last, !last.isWhitespace,
              let word = text.split(whereSeparator: \.isWhitespace).last, word.hasPrefix("@")
        else { return text }
        return text + " "
    }

    /// A screen read with `--format ansi`, without its styling.
    public static func plainText(screen: String) -> String {
        screen
            .split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map { String(StyledLine(String($0)).plain) }
            .joined(separator: "\n")
    }

    /// The box on a screen read with `--format ansi`; nil when the screen
    /// shows no box (a dialog, a menu over it, another program).
    public static func parse(screen: String) -> ClaudeInputBox? {
        let rows = screen
            .split(omittingEmptySubsequences: false, whereSeparator: { $0 == "\n" || $0 == "\r\n" })
            .map { StyledLine(String($0)) }
        guard let bottom = rows.lastIndex(where: \.isRule),
              let top = rows[..<bottom].lastIndex(where: \.isRule),
              bottom - top > 1
        else { return nil }
        let inside = rows[(top + 1)..<bottom]
        guard let first = inside.first, first.plain.first == "❯" else { return nil }

        // The prompt mark and the space after it (Claude Code draws a no-break space).
        var start = 1
        if first.plain.count > 1, first.plain[1] == " " || first.plain[1] == "\u{00A0}" { start = 2 }
        var texts = [first.text(from: start)]
        for row in inside.dropFirst() {
            // Every line after the first sits under the text, two columns in.
            guard row.plain.isEmpty || row.plain.prefix(2).allSatisfy({ $0 == " " || $0 == "\u{00A0}" }) else { return nil }
            texts.append(row.text(from: 2))
        }
        // An empty box shows a hint or a suggested message in dim text, over
        // more than one line when it is long.
        if first.isDimOnly(from: start),
           inside.dropFirst().allSatisfy({ row in row.plain.allSatisfy(\.isWhitespace) || row.isDimOnly(from: 2) }) {
            let shown = ([String(first.plain.dropFirst(start))] + inside.dropFirst().map { String($0.plain) })
                .map { $0.trimmingCharacters(in: .whitespaces) }
                .filter { !$0.isEmpty }
                .joined(separator: " ")
            return ClaudeInputBox(text: "", lines: 1, suggestion: suggestion(dim: shown))
        }
        while let last = texts.last, last.isEmpty { texts.removeLast() }
        return ClaudeInputBox(text: texts.joined(separator: "\n"), lines: inside.count)
    }

    /// Dim text in an empty box that Claude Code offers as the next message
    /// (2.1.337 calls it a prompt suggestion), or nil for one of the hints
    /// it shows there instead: the example a new session starts with
    /// (`Try "refactor <filepath>"`), which its Tab doesn't take, and the
    /// notes about queued messages, a message being taken back or a
    /// teammate being viewed.
    static func suggestion(dim: String) -> String? {
        let text = dim.trimmingCharacters(in: .whitespaces)
        if text.isEmpty || text.hasPrefix("Try \"") { return nil }
        if hints.contains(where: { text.hasPrefix($0) }) { return nil }
        return text
    }

    private static let hints = ["Press up to edit queued messages", "Taking your message back", "Message @"]

    // MARK: - Text

    private static func squeezed<S: StringProtocol>(_ text: S) -> String {
        var kept = String.UnicodeScalarView()
        kept.append(contentsOf: text.unicodeScalars.lazy.filter { !CharacterSet.whitespacesAndNewlines.contains($0) })
        return String(kept)
    }

    private static let standInPattern = try! NSRegularExpression(
        // Codex shows a long paste as `[Pasted Content 1520 chars]`.
        pattern: #"\[(?:Pasted text #\d+(?: \+\d+ lines)?|Pasted text|Pasted Content \d+ chars|Image #\d+)\]"#
    )

    private static func standIns(in text: String) -> [Range<String.Index>] {
        standInPattern
            .matches(in: text, range: NSRange(text.startIndex..., in: text))
            .compactMap { Range($0.range, in: text) }
    }
}

/// One screen line with its colours taken out, keeping which characters
/// were dim and which were in reverse video (Claude Code's cursor). Codex's
/// screens are read with it too.
struct StyledLine {
    let plain: [Character]
    private let dim: [Bool]
    private let inverse: [Bool]
    /// Drawn in the terminal's grey (bright black, `38;5;8` or `90`), as the
    /// Antigravity CLI draws the hint in an empty box.
    private let grey: [Bool]

    init(_ raw: String) {
        var plain: [Character] = []
        var dim: [Bool] = []
        var inverse: [Bool] = []
        var grey: [Bool] = []
        var isDim = false
        var isInverse = false
        var isGrey = false
        var pending = String.UnicodeScalarView()
        func flush() {
            for character in String(pending) {
                plain.append(character)
                dim.append(isDim)
                inverse.append(isInverse)
                grey.append(isGrey)
            }
            pending = String.UnicodeScalarView()
        }
        var scalars = Array(raw.unicodeScalars)[...]
        while let scalar = scalars.popFirst() {
            guard scalar == "\u{1B}" else {
                if scalar != "\r" { pending.append(scalar) }
                continue
            }
            flush()
            guard let kind = scalars.popFirst() else { break }
            switch kind {
            case "[":
                var parameters = ""
                var final: Unicode.Scalar?
                while let next = scalars.popFirst() {
                    if (0x40...0x7E).contains(next.value) { final = next; break }
                    parameters.unicodeScalars.append(next)
                }
                guard final == "m" else { continue }
                let codes = parameters.split(separator: ";", omittingEmptySubsequences: false).map { Int($0) ?? 0 }
                var index = 0
                while index < codes.count {
                    switch codes[index] {
                    case 0: isDim = false; isInverse = false; isGrey = false
                    case 2: isDim = true
                    case 22: isDim = false
                    case 7: isInverse = true
                    case 27: isInverse = false
                    case 90: isGrey = true
                    case 30...37, 39, 91...97: isGrey = false
                    case 38:
                        isGrey = index + 2 < codes.count && codes[index + 1] == 5 && codes[index + 2] == 8
                        if index + 1 < codes.count { index += codes[index + 1] == 5 ? 2 : codes[index + 1] == 2 ? 4 : 0 }
                    case 48, 58:
                        // A colour; 5;n or 2;r;g;b follows.
                        if index + 1 < codes.count { index += codes[index + 1] == 5 ? 2 : codes[index + 1] == 2 ? 4 : 0 }
                    default: break
                    }
                    index += 1
                }
            case "]":
                // A title or a link, up to BEL or ESC \.
                while let next = scalars.popFirst() {
                    if next == "\u{07}" { break }
                    if next == "\u{1B}" { _ = scalars.popFirst(); break }
                }
            default:
                continue
            }
        }
        flush()
        // The screen pads its lines; the padding is not text.
        while let last = plain.last, last == " " || last == "\u{00A0}" {
            plain.removeLast()
            dim.removeLast()
            inverse.removeLast()
            grey.removeLast()
        }
        self.plain = plain
        self.dim = dim
        self.inverse = inverse
        self.grey = grey
    }

    var isRule: Bool {
        let marks = plain.filter { $0 != " " }
        return marks.count >= 20 && marks.allSatisfy { $0 == "─" }
    }

    func text(from start: Int) -> String {
        guard start < plain.count else { return "" }
        return String(plain[start...]).replacingOccurrences(of: "\u{00A0}", with: " ")
    }

    /// The text from `start` on is dim or grey: a hint, not typed text.
    func isFaintOnly(from start: Int) -> Bool {
        var sawFaint = false
        for index in start..<max(start, plain.count) where !plain[index].isWhitespace {
            guard dim[index] || grey[index] else { return false }
            sawFaint = true
        }
        return sawFaint
    }

    /// The text from `start` on is dim, but for the cursor on its first character.
    func isDimOnly(from start: Int) -> Bool {
        var sawDim = false
        for index in start..<max(start, plain.count) where !plain[index].isWhitespace {
            if dim[index] {
                sawDim = true
            } else if !(index == start && inverse[index]) {
                return false
            }
        }
        return sawDim
    }
}
