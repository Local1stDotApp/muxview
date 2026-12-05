import Foundation

/// How a tool's output shows in an open run of tool calls. A short output
/// shows whole. A longer one folds to its first lines under a toggle that
/// says how many lines it has; open, it shows all of them, in rows of a
/// screenful or so, which a table draws and scrolls fast. Mirrored by
/// `ToolOutput` on Android.
public enum ToolOutput {
    /// Lines a folded output shows; a failure shows a little more.
    public static func previewLines(failed: Bool) -> Int { failed ? 6 : 4 }

    /// Past this many characters an output folds even in a few lines:
    /// they would wrap past the preview on a phone.
    public static let previewLength = 200

    /// A row of an open output holds at most this many lines, and this many
    /// UTF-16 units: one row as tall as a long output could not be drawn.
    public static let partLines = 40
    public static let partLength = 2_400

    /// Lines in the output; an empty one has none.
    public static func lineCount(_ text: String) -> Int {
        guard !text.isEmpty else { return 0 }
        var count = 1
        for unit in text.utf16 where unit == 0x0A { count += 1 }
        return count
    }

    /// Whether the output folds behind a toggle, or is short enough to show whole.
    public static func folds(_ text: String, failed: Bool) -> Bool {
        text.utf16.count > previewLength || lineCount(text) > previewLines(failed: failed)
    }

    /// The folded output's first lines, in UTF-16 units from the start, so
    /// Find's places in the whole output hold in the preview too.
    public static func preview(of text: String, failed: Bool) -> NSRange {
        let string = text as NSString
        var end = 0
        for _ in 0..<previewLines(failed: failed) where end < string.length {
            end = lineEnd(string, from: end)
        }
        // Without the line break that ends the last line shown.
        if end > 0, string.character(at: end - 1) == 0x0A { end -= 1 }
        return NSRange(location: 0, length: cut(string, at: min(end, partLength)))
    }

    /// The open output's rows, in UTF-16 units of `text`, end to end. Each
    /// ends at a line end where it can; a line longer than a row is cut
    /// between characters, never inside one.
    public static func parts(of text: String) -> [NSRange] {
        let string = text as NSString
        guard string.length > 0 else { return [NSRange(location: 0, length: 0)] }
        var parts: [NSRange] = []
        var start = 0
        while start < string.length {
            var end = start
            var lines = 0
            while end < string.length, lines < partLines {
                let next = lineEnd(string, from: end)
                if next - start > partLength {
                    // A row of lines ends before a line that does not fit;
                    // a line alone is cut.
                    if end == start { end = start + max(cut(string, at: partLength, from: start), 1) }
                    break
                }
                end = next
                lines += 1
            }
            // The line break between two rows belongs to neither.
            var shown = end - start
            if shown > 0, string.character(at: end - 1) == 0x0A { shown -= 1 }
            parts.append(NSRange(location: start, length: shown))
            start = end
        }
        return parts
    }

    /// Just past the "\n" that ends the line at `start`, or the text's end.
    /// Only "\n" ends a line, on both platforms.
    private static func lineEnd(_ string: NSString, from start: Int) -> Int {
        let found = string.range(of: "\n", options: .literal, range: NSRange(location: start, length: string.length - start))
        return found.location == NSNotFound ? string.length : NSMaxRange(found)
    }

    /// `length` units from `start`, one fewer when that would end between
    /// the two halves of a character outside the BMP (an emoji).
    private static func cut(_ string: NSString, at length: Int, from start: Int = 0) -> Int {
        let end = start + length
        guard length > 0, end < string.length, UTF16.isLeadSurrogate(string.character(at: end - 1)) else { return length }
        return length - 1
    }
}
