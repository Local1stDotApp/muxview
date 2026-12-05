package app.local1st.muxview.agent.transcript

/**
 * How a tool's output shows in an open run of tool calls. A short output
 * shows whole. A longer one folds to its first lines under a toggle that
 * says how many lines it has; open, it shows all of them, in rows of a
 * screenful or so, which a list draws and scrolls fast. Mirrors
 * `ToolOutput` on iOS: places are UTF-16 units there as here, and only
 * "\n" ends a line on both.
 */
object ToolOutput {
    /** Where a stretch of the output starts and ends, in UTF-16 units. */
    data class Span(val start: Int, val end: Int) {
        val length: Int get() = end - start
        operator fun contains(at: Int): Boolean = at in start until end
    }

    /** Lines a folded output shows; a failure shows a little more. */
    fun previewLines(failed: Boolean): Int = if (failed) 6 else 4

    /** Past this many characters an output folds even in a few lines: they would wrap past the preview on a phone. */
    const val PREVIEW_LENGTH = 200

    /** A row of an open output holds at most this many lines, and this many UTF-16 units. */
    const val PART_LINES = 40
    const val PART_LENGTH = 2_400

    /** Lines in the output; an empty one has none. */
    fun lineCount(text: String): Int = if (text.isEmpty()) 0 else text.count { it == '\n' } + 1

    /** Whether the output folds behind a toggle, or is short enough to show whole. */
    fun folds(text: String, failed: Boolean): Boolean =
        text.length > PREVIEW_LENGTH || lineCount(text) > previewLines(failed)

    /** The folded output's first lines, from the start, so Find's places in the whole output hold in it too. */
    fun preview(text: String, failed: Boolean): Span {
        var end = 0
        repeat(previewLines(failed)) { if (end < text.length) end = lineEnd(text, end) }
        // Without the line break that ends the last line shown.
        if (end > 0 && text[end - 1] == '\n') end--
        return Span(0, cut(text, minOf(end, PART_LENGTH), 0))
    }

    /**
     * The open output's rows, end to end. Each ends at a line end where it
     * can; a line longer than a row is cut between characters, never inside one.
     */
    fun parts(text: String): List<Span> {
        if (text.isEmpty()) return listOf(Span(0, 0))
        val parts = ArrayList<Span>()
        var start = 0
        while (start < text.length) {
            var end = start
            var lines = 0
            while (end < text.length && lines < PART_LINES) {
                val next = lineEnd(text, end)
                if (next - start > PART_LENGTH) {
                    // A row of lines ends before a line that does not fit; a line alone is cut.
                    if (end == start) end = start + maxOf(cut(text, PART_LENGTH, start), 1)
                    break
                }
                end = next
                lines++
            }
            // The line break between two rows belongs to neither.
            val shown = if (end > start && text[end - 1] == '\n') end - 1 else end
            parts += Span(start, shown)
            start = end
        }
        return parts
    }

    /**
     * Find's match number [occurrence] in the whole output, as a number among
     * the matches in [part], which a row finds in its own text; null when the
     * match is not in it. [starts] are where the matches start in the whole output.
     */
    fun occurrenceIn(part: Span, starts: List<Int>, occurrence: Int): Int? {
        val at = starts.getOrNull(occurrence) ?: return null
        if (at !in part) return null
        return starts.count { it >= part.start && it < at }
    }

    /** Just past the "\n" that ends the line at [start], or the text's end. */
    private fun lineEnd(text: String, start: Int): Int {
        val found = text.indexOf('\n', start)
        return if (found < 0) text.length else found + 1
    }

    /** [length] units from [start], one fewer when that would end between the halves of a character outside the BMP. */
    private fun cut(text: String, length: Int, start: Int): Int {
        val end = start + length
        if (length <= 0 || end >= text.length || !Character.isHighSurrogate(text[end - 1])) return length
        return length - 1
    }
}
