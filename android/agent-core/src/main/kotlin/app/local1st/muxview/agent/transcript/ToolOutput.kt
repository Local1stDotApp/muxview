package app.local1st.muxview.agent.transcript

import app.local1st.muxview.ffi.FfiSpan
import app.local1st.muxview.ffi.toolOutputConstants
import app.local1st.muxview.ffi.toolOutputFolds
import app.local1st.muxview.ffi.toolOutputLineCount
import app.local1st.muxview.ffi.toolOutputOccurrenceIn
import app.local1st.muxview.ffi.toolOutputParts
import app.local1st.muxview.ffi.toolOutputPreview
import app.local1st.muxview.ffi.toolOutputPreviewLines

/**
 * How a tool's output shows in an open run of tool calls. A short output
 * shows whole. A longer one folds to its first lines under a toggle that
 * says how many lines it has; open, it shows all of them, in rows of a
 * screenful or so, which a list draws and scrolls fast. Places are UTF-16
 * units, and only "\n" ends a line. The measuring is Muxview's Rust core
 * (`ToolOutput`).
 */
object ToolOutput {
    /** Where a stretch of the output starts and ends, in UTF-16 units. */
    data class Span(val start: Int, val end: Int) {
        val length: Int get() = end - start
        operator fun contains(at: Int): Boolean = at in start until end
    }

    private val constants by lazy { toolOutputConstants() }

    /** Past this many characters an output folds even in a few lines: they would wrap past the preview on a phone. */
    val PREVIEW_LENGTH: Int get() = constants.previewLength

    /** A row of an open output holds at most this many lines, and this many UTF-16 units. */
    val PART_LINES: Int get() = constants.partLines
    val PART_LENGTH: Int get() = constants.partLength

    /** Lines a folded output shows; a failure shows a little more. */
    fun previewLines(failed: Boolean): Int = toolOutputPreviewLines(failed)

    /** Lines in the output; an empty one has none. */
    fun lineCount(text: String): Int = toolOutputLineCount(text)

    /** Whether the output folds behind a toggle, or is short enough to show whole. */
    fun folds(text: String, failed: Boolean): Boolean = toolOutputFolds(text, failed)

    /** The folded output's first lines, from the start, so Find's places in the whole output hold in it too. */
    fun preview(text: String, failed: Boolean): Span = toolOutputPreview(text, failed).let { Span(it.start, it.end) }

    /**
     * The open output's rows, end to end. Each ends at a line end where it
     * can; a line longer than a row is cut between characters, never inside one.
     */
    fun parts(text: String): List<Span> = toolOutputParts(text).map { Span(it.start, it.end) }

    /**
     * Find's match number [occurrence] in the whole output, as a number among
     * the matches in [part], which a row finds in its own text; null when the
     * match is not in it. [starts] are where the matches start in the whole output.
     */
    fun occurrenceIn(part: Span, starts: List<Int>, occurrence: Int): Int? =
        toolOutputOccurrenceIn(FfiSpan(part.start, part.end), starts, occurrence)
}
