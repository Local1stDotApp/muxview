package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind

/**
 * A transcript's rows with each run of tool calls and their results folded
 * into one line, as Claude Code folds them; a tap opens a run, or the
 * summary a compaction left. Mirrors the
 * rows of `TranscriptView` and `SessionTranscript.toolsSummary` on iOS.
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

    fun rows(entries: List<SessionTranscript.Entry>, expanded: Set<Int>, openOutputs: Set<Int> = emptySet()): List<Row> {
        val rows = ArrayList<Row>()
        var index = 0
        while (index < entries.size) {
            val compacted = entries[index].kind as? Kind.Compacted
            if (compacted != null) {
                val summary = entries[index].text
                val open = index in expanded && summary.isNotEmpty()
                rows += Row.Compaction(index, compacted.automatic, summary, open)
                if (open) rows += Row.Summary(index, summary)
                index++
                continue
            }
            if (!isTool(entries[index])) {
                rows += Row.Message(index, entries[index])
                index++
                continue
            }
            var end = index
            while (end < entries.size && isTool(entries[end])) end++
            val run = entries.subList(index, end).toList()
            val open = index in expanded
            rows += Row.Tools(index, run, open)
            if (open) run.forEachIndexed { offset, entry -> rows += rows(entry, index + offset, openOutputs) }
            index = end
        }
        return rows
    }

    /**
     * A call or a short output in one row. A long output folds to its first
     * lines under a row that says how long it is; open, it runs over rows of
     * a screenful or so, as one block.
     */
    private fun rows(entry: SessionTranscript.Entry, index: Int, openOutputs: Set<Int>): List<Row> {
        val failed = (entry.kind as? Kind.ToolResult)?.failed ?: return listOf(Row.Message(index, entry))
        if (!ToolOutput.folds(entry.text, failed)) return listOf(Row.Message(index, entry))
        val open = index in openOutputs
        val head = Row.OutputHead(index, ToolOutput.lineCount(entry.text), failed, open)
        if (!open) return listOf(head, Row.Output(index, entry, ToolOutput.preview(entry.text, failed), folded = true, last = true))
        val parts = ToolOutput.parts(entry.text)
        return listOf(head) + parts.mapIndexed { at, part -> Row.Output(index, entry, part, folded = false, last = at == parts.lastIndex) }
    }

    /**
     * "Bash  git status" for one call; "Bash ×2 · Read ×3" for more, in the
     * order they first ran. Tool names are the agent's own words.
     */
    fun summary(run: List<SessionTranscript.Entry>): String {
        val counts = LinkedHashMap<String, Int>()
        var only = ""
        for (entry in run) {
            val kind = entry.kind as? Kind.Tool ?: continue
            counts[kind.name] = (counts[kind.name] ?: 0) + 1
            only = entry.text
        }
        if (counts.isEmpty()) return "…"
        if (counts.size == 1 && counts.values.first() == 1) {
            val name = counts.keys.first()
            return if (only.isEmpty()) name else "$name  ${SessionTranscriptScanner.oneLine(only)}"
        }
        return counts.entries.joinToString(" · ") { (name, count) -> if (count > 1) "$name ×$count" else name }
    }

    /** Results in the run that failed; a failure shows while the run is folded. */
    fun failedCount(run: List<SessionTranscript.Entry>): Int = run.count { (it.kind as? Kind.ToolResult)?.failed == true }

    private fun isTool(entry: SessionTranscript.Entry): Boolean = entry.kind is Kind.Tool || entry.kind is Kind.ToolResult
}
