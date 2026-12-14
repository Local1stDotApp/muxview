package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.ffi.FfiFoldRow
import app.local1st.muxview.ffi.foldFailedCount
import app.local1st.muxview.ffi.foldRows
import app.local1st.muxview.ffi.foldRunUnderWay
import app.local1st.muxview.ffi.foldSummary

/**
 * A transcript's rows with each run of tool calls and their results folded
 * into one line, as Claude Code folds them; a tap opens a run, or the
 * summary a compaction left. The folding is Muxview's Rust core
 * (`TranscriptFold`); spec/fold/cases.json holds samples every client runs.
 */
object TranscriptFold {
    sealed interface Row {
        /** A message, or a call or result of an open run; [index] in the entries. */
        data class Message(val index: Int, val entry: SessionTranscript.Entry) : Row

        /** A run of tool calls between two messages; [start] stays put as the log grows. */
        data class Tools(val start: Int, val entries: List<SessionTranscript.Entry>, val expanded: Boolean) : Row

        /**
         * Where the conversation was compacted; a tap shows the [summary]
         * that replaced what is above it, in the row after it.
         */
        data class Compaction(val index: Int, val automatic: Boolean, val summary: String, val expanded: Boolean) : Row

        data class Summary(val index: Int, val text: String) : Row

        /** A long tool output's first row: how many lines it has; a tap opens it in full or folds it again. */
        data class OutputHead(val index: Int, val lines: Int, val failed: Boolean, val open: Boolean) : Row

        /**
         * Of a long tool output, its first lines while [folded], or one
         * stretch of it while open; [last] ends the block its rows make.
         */
        data class Output(
            val index: Int,
            val entry: SessionTranscript.Entry,
            val part: ToolOutput.Span,
            val folded: Boolean,
            val last: Boolean,
        ) : Row {
            val failed: Boolean get() = (entry.kind as? Kind.ToolResult)?.failed == true
            val text: String get() = entry.text.substring(part.start, part.end)
        }
    }

    /**
     * The rows for [entries]: each run of tool calls between two messages
     * folded, unless its start is in [expanded]; a compaction's summary
     * shown when its index is; a long output open in full when its index
     * is in [openOutputs].
     */
    fun rows(entries: List<SessionTranscript.Entry>, expanded: Set<Int>, openOutputs: Set<Int> = emptySet()): List<Row> =
        foldRows(entries.toFfi(), expanded.toList(), openOutputs.toList()).map { row ->
            when (row) {
                is FfiFoldRow.Message -> Row.Message(row.index, entries[row.index])
                is FfiFoldRow.Tools -> Row.Tools(row.start, entries.subList(row.start, row.start + row.count).toList(), row.expanded)
                is FfiFoldRow.Compaction -> Row.Compaction(row.index, row.automatic, entries[row.index].text, row.expanded)
                is FfiFoldRow.Summary -> Row.Summary(row.index, row.text)
                is FfiFoldRow.OutputHead -> Row.OutputHead(row.index, row.lines, row.failed, row.open)
                is FfiFoldRow.Output -> Row.Output(row.index, entries[row.index], ToolOutput.Span(row.part.start, row.part.end), row.folded, row.last)
            }
        }

    /**
     * A folded run of tool calls in one line, in the words of the agent's
     * own screen: Claude Code's "Read 3 files, ran 2 shell commands", worded
     * as under way while [running]; the other agents' own tool names.
     */
    fun summary(run: List<SessionTranscript.Entry>, agent: SessionTranscript.Agent, running: Boolean): String =
        foldSummary(run.toFfi(), agent.toFfi(), running)

    /**
     * Where the run of tool calls under way starts in [entries]: the run the
     * conversation ends in, while the agent is [working] and a call of that
     * run has no result yet ([openCalls] holds the calls without one).
     */
    fun runUnderWay(entries: List<SessionTranscript.Entry>, openCalls: Set<String>, working: Boolean): Int? =
        // Nothing is under way while the agent waits: no need to send the entries.
        if (!working || entries.isEmpty()) null else foldRunUnderWay(entries.toFfi(), openCalls.toList(), working)

    fun failedCount(run: List<SessionTranscript.Entry>): Int = foldFailedCount(run.toFfi())
}
