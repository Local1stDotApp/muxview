import Foundation
import MuxviewFFI

/// How a tool's output shows in an open run of tool calls. A short output
/// shows whole. A longer one folds to its first lines under a toggle that
/// says how many lines it has; open, it shows all of them, in rows of a
/// screenful or so, which a table draws and scrolls fast. The measuring is
/// Muxview's Rust core (`ToolOutput`).
public enum ToolOutput {
    private static let constants = toolOutputConstants()

    /// Lines a folded output shows; a failure shows a little more.
    public static func previewLines(failed: Bool) -> Int { Int(toolOutputPreviewLines(failed: failed)) }

    /// Past this many characters an output folds even in a few lines:
    /// they would wrap past the preview on a phone.
    public static var previewLength: Int { Int(constants.previewLength) }

    /// A row of an open output holds at most this many lines, and this many
    /// UTF-16 units: one row as tall as a long output could not be drawn.
    public static var partLines: Int { Int(constants.partLines) }
    public static var partLength: Int { Int(constants.partLength) }

    /// Lines in the output; an empty one has none.
    public static func lineCount(_ text: String) -> Int {
        Int(toolOutputLineCount(text: text))
    }

    /// Whether the output folds behind a toggle, or is short enough to show whole.
    public static func folds(_ text: String, failed: Bool) -> Bool {
        toolOutputFolds(text: text, failed: failed)
    }

    /// The folded output's first lines, in UTF-16 units from the start, so
    /// Find's places in the whole output hold in the preview too.
    public static func preview(of text: String, failed: Bool) -> NSRange {
        range(toolOutputPreview(text: text, failed: failed))
    }

    /// The open output's rows, in UTF-16 units of `text`, end to end. Each
    /// ends at a line end where it can; a line longer than a row is cut
    /// between characters, never inside one.
    public static func parts(of text: String) -> [NSRange] {
        toolOutputParts(text: text).map(range)
    }

    private static func range(_ span: FfiSpan) -> NSRange {
        NSRange(location: Int(span.start), length: Int(span.end - span.start))
    }
}
