import Foundation
import MuxviewFFI

/// A transcript's rows with each run of tool calls and their results folded
/// into one line, as Claude Code folds them; a tap opens a run, or the
/// summary a compaction left. The folding is Muxview's Rust core
/// (`TranscriptFold`); spec/fold/cases.json holds samples every client runs.
/// Rows name entries by their index.
public enum TranscriptFold {
    public enum Row: Equatable, Sendable {
        /// A message, or a call or result of an open run.
        case message(index: Int)
        /// A run of `count` tool calls from `start`, between two messages;
        /// `start` stays put as the log grows.
        case tools(start: Int, count: Int, expanded: Bool)
        /// Where the conversation was compacted; a tap shows the summary
        /// (the entry's text) that replaced what is above it, in the row after it.
        case compaction(index: Int, automatic: Bool, expanded: Bool)
        case summary(index: Int, text: String)
        /// A long tool output's first row: how many lines it has; a tap
        /// opens it in full or folds it again.
        case outputHead(index: Int, lines: Int, failed: Bool, open: Bool)
        /// Of a long tool output, its first lines while `folded`, or one
        /// stretch of it while open (`part`, in UTF-16 units of its text);
        /// `last` ends the block its rows make.
        case output(index: Int, part: NSRange, folded: Bool, last: Bool)
    }

    /// The rows for `entries`: each run of tool calls between two messages
    /// folded, unless its start is in `expanded`; a compaction's summary
    /// shown when its index is; a long output open in full when its index is
    /// in `openOutputs`.
    public static func rows(_ entries: [SessionTranscript.Entry], expanded: Set<Int>, openOutputs: Set<Int> = []) -> [Row] {
        foldRows(
            entries: entries.ffi,
            expanded: expanded.map { Int32(clamping: $0) },
            openOutputs: openOutputs.map { Int32(clamping: $0) }
        ).map { row in
            switch row {
            case .message(let index):
                .message(index: Int(index))
            case .tools(let start, let count, let expanded):
                .tools(start: Int(start), count: Int(count), expanded: expanded)
            case .compaction(let index, let automatic, let expanded):
                .compaction(index: Int(index), automatic: automatic, expanded: expanded)
            case .summary(let index, let text):
                .summary(index: Int(index), text: text)
            case .outputHead(let index, let lines, let failed, let open):
                .outputHead(index: Int(index), lines: Int(lines), failed: failed, open: open)
            case .output(let index, let part, let folded, let last):
                .output(index: Int(index), part: NSRange(location: Int(part.start), length: Int(part.end - part.start)), folded: folded, last: last)
            }
        }
    }
}
