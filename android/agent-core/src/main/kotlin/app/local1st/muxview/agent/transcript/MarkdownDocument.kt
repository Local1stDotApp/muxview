package app.local1st.muxview.agent.transcript

import app.local1st.muxview.ffi.FfiMarkdownBlock
import app.local1st.muxview.ffi.FfiMarkdownMarker
import app.local1st.muxview.ffi.markdownInlineRuns
import app.local1st.muxview.ffi.markdownIsOpenable
import app.local1st.muxview.ffi.markdownParse

/**
 * Block structure of an agent's Markdown answer. Inline markup stays in the
 * block text; [MarkdownInline] splits it into styled runs. The parsing is
 * Muxview's Rust core (`MarkdownDocument`), which the transcript and the
 * Markdown viewer share.
 */
sealed interface MarkdownBlock {
    sealed interface Marker {
        data object Bullet : Marker

        data class Ordered(val number: String) : Marker

        /** A GitHub task item; [line] is the zero-based source line. */
        data class Task(val checked: Boolean, val line: Int) : Marker
    }

    data class Heading(val level: Int, val text: String) : MarkdownBlock

    data class Paragraph(val text: String) : MarkdownBlock

    data class ListItem(val depth: Int, val marker: Marker, val text: String) : MarkdownBlock

    data class Code(val language: String?, val text: String) : MarkdownBlock

    data class Quote(val text: String) : MarkdownBlock

    data object Rule : MarkdownBlock

    data class Table(val header: List<String>, val rows: List<List<String>>) : MarkdownBlock
}

object MarkdownDocument {
    fun parse(source: String): List<MarkdownBlock> = markdownParse(source).map { block ->
        when (block) {
            is FfiMarkdownBlock.Heading -> MarkdownBlock.Heading(block.level, block.text)
            is FfiMarkdownBlock.Paragraph -> MarkdownBlock.Paragraph(block.text)
            is FfiMarkdownBlock.ListItem -> MarkdownBlock.ListItem(
                block.depth,
                when (val marker = block.marker) {
                    FfiMarkdownMarker.Bullet -> MarkdownBlock.Marker.Bullet
                    is FfiMarkdownMarker.Ordered -> MarkdownBlock.Marker.Ordered(marker.number)
                    is FfiMarkdownMarker.Task -> MarkdownBlock.Marker.Task(marker.checked, marker.line)
                },
                block.text,
            )
            is FfiMarkdownBlock.Code -> MarkdownBlock.Code(block.language, block.text)
            is FfiMarkdownBlock.Quote -> MarkdownBlock.Quote(block.text)
            FfiMarkdownBlock.Rule -> MarkdownBlock.Rule
            is FfiMarkdownBlock.Table -> MarkdownBlock.Table(block.header, block.rows)
        }
    }
}

/**
 * Bold, italic, code, strikethrough and links inside one block, as runs of
 * plain text with their styles. Covers what agents write: `**strong**`,
 * `__strong__`, `*em*`, `_em_` (not inside a word, so snake_case stays),
 * `~~struck~~`, `` `code` ``, `[text](url)`, `![alt](src)` (its alt text),
 * `<https://…>` and backslash escapes. Unclosed markers stay as written.
 */
object MarkdownInline {
    data class Run(
        val text: String,
        val strong: Boolean = false,
        val emphasis: Boolean = false,
        val code: Boolean = false,
        val strike: Boolean = false,
        /** The link's target; the screen makes only web and mail links tappable. */
        val link: String? = null,
    )

    fun runs(text: String): List<Run> =
        markdownInlineRuns(text).map { Run(it.text, it.strong, it.emphasis, it.code, it.strike, it.link) }

    /** True for a target the screen may open: a web page or a mail address. */
    fun isOpenable(link: String): Boolean = markdownIsOpenable(link)
}
