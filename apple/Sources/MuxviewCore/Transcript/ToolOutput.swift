import Foundation
import MuxviewFFI

/// How a tool's output shows in an open run of tool calls. A short output
/// shows whole. A longer one folds to its first lines under a toggle that
/// says how many lines it has; open, it shows all of them, in rows of a
/// screenful or so, which a table draws and scrolls fast. The measuring is
/// Muxview's Rust core (`ToolOutput`).
public enum ToolOutput {
    /// Lines a folded output shows; a failure shows a little more.
    public static func previewLines(failed: Bool) -> Int { Int(toolOutputPreviewLines(failed: failed)) }

    /// Lines in the output; an empty one has none.
    public static func lineCount(_ text: String) -> Int {
        Int(toolOutputLineCount(text: text))
    }

    /// Whether the output folds behind a toggle, or is short enough to show whole.
    public static func folds(_ text: String, failed: Bool) -> Bool {
        toolOutputFolds(text: text, failed: failed)
    }
}
