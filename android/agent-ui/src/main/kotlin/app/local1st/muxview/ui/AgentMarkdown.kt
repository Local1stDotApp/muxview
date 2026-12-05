package app.local1st.muxview.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.outlined.RadioButtonUnchecked
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.isSpecified
import androidx.compose.ui.unit.sp
import app.local1st.muxview.agent.transcript.MarkdownBlock
import app.local1st.muxview.agent.transcript.MarkdownDocument
import app.local1st.muxview.agent.transcript.MarkdownInline
import app.local1st.muxview.agent.transcript.TranscriptSearch

/**
 * An agent's Markdown answer the way iOS's `MarkdownRenderer` shows it:
 * headings, lists with their markers, code on a fill, quotes with a bar,
 * rules, tables (columns when they fit, else one "Header  value" line per
 * cell), and bold, italic, code, struck words and links inside each. Only web
 * and mail links open; a file path keeps its words. Find marks every block,
 * the match shown counted across them in reading order.
 */
@Composable
internal fun MarkdownText(
    text: String,
    find: RowFind?,
    style: TextStyle,
    modifier: Modifier = Modifier,
    /** The fill behind inline and block code: a tone above what the text sits on. */
    codeFill: Color = MaterialTheme.colorScheme.surfaceContainerHigh,
) {
    val accent = MaterialTheme.colorScheme.primary
    val pieces = remember(text, accent, codeFill) { pieces(MarkdownDocument.parse(text), accent, codeFill) }
    if (pieces.any { it is Piece.Table }) {
        // A table lays out by the width it has.
        BoxWithConstraints(modifier) { Pieces(pieces, find, style, constraints.maxWidth, codeFill, Modifier) }
    } else {
        Pieces(pieces, find, style, null, codeFill, modifier)
    }
}

private sealed interface Piece {
    /** Space above, added to the space below the piece before. */
    val before: Dp

    /** Space below, when another piece follows. */
    val after: Dp

    class Heading(val level: Int, val text: AnnotatedString, override val before: Dp) : Piece {
        override val after = 8.dp
    }

    class Paragraph(val text: AnnotatedString) : Piece {
        override val before = 0.dp
        override val after = 12.dp
    }

    class Item(val depth: Int, val marker: MarkdownBlock.Marker, val text: AnnotatedString, last: Boolean) : Piece {
        private val task = marker is MarkdownBlock.Marker.Task
        override val before = if (task) 4.dp else 0.dp
        override val after = if (last) 12.dp else if (task) 10.dp else 5.dp
    }

    class Code(val text: AnnotatedString) : Piece {
        override val before = 4.dp
        override val after = 14.dp
    }

    class Quote(val text: AnnotatedString) : Piece {
        override val before = 0.dp
        override val after = 12.dp
    }

    data object Rule : Piece {
        override val before = 0.dp
        override val after = 8.dp
    }

    class Table(val header: List<AnnotatedString>, val rows: List<List<AnnotatedString>>) : Piece {
        val columns = maxOf(header.size, rows.maxOfOrNull { it.size } ?: 0)
        override val before = 0.dp
        override val after = 12.dp

        fun cell(row: List<AnnotatedString>, column: Int) = row.getOrNull(column) ?: AnnotatedString("")
    }
}

private fun pieces(blocks: List<MarkdownBlock>, accent: Color, codeFill: Color): List<Piece> = blocks.mapIndexed { index, block ->
    when (block) {
        is MarkdownBlock.Heading -> Piece.Heading(
            block.level,
            inline(block.text, accent, codeFill),
            if (index == 0) 0.dp else if (block.level <= 2) 18.dp else 12.dp,
        )
        is MarkdownBlock.Paragraph -> Piece.Paragraph(inline(block.text, accent, codeFill))
        is MarkdownBlock.ListItem -> Piece.Item(
            block.depth,
            block.marker,
            inline(block.text, accent, codeFill),
            last = blocks.getOrNull(index + 1) !is MarkdownBlock.ListItem,
        )
        // Code keeps its own characters: no inline styles.
        is MarkdownBlock.Code -> Piece.Code(AnnotatedString(block.text.ifEmpty { " " }))
        is MarkdownBlock.Quote -> Piece.Quote(inline(block.text, accent, codeFill))
        MarkdownBlock.Rule -> Piece.Rule
        is MarkdownBlock.Table -> Piece.Table(
            block.header.map { inline(it, accent, codeFill) },
            block.rows.map { row -> row.map { inline(it, accent, codeFill) } },
        )
    }
}

/** Bold, italic, code, strikethrough and links inside one block. */
private fun inline(text: String, accent: Color, codeFill: Color): AnnotatedString = buildAnnotatedString {
    for (run in MarkdownInline.runs(text)) {
        val span = SpanStyle(
            fontWeight = if (run.strong) FontWeight.Bold else null,
            fontStyle = if (run.emphasis) FontStyle.Italic else null,
            fontFamily = if (run.code) FontFamily.Monospace else null,
            fontSize = if (run.code) 0.9.em else TextUnit.Unspecified,
            background = if (run.code) codeFill else Color.Unspecified,
            textDecoration = if (run.strike) TextDecoration.LineThrough else null,
        )
        val link = run.link?.takeIf(MarkdownInline::isOpenable)
        if (link != null) {
            withLink(LinkAnnotation.Url(link, TextLinkStyles(SpanStyle(color = accent)))) {
                withStyle(span) { append(run.text) }
            }
        } else {
            withStyle(span) { append(run.text) }
        }
    }
}

/** How a table lays out at the width there is. */
private class TableLayout(
    /** Column widths when they fit side by side; null for one line per cell. */
    val widths: List<Dp>?,
)

@Composable
private fun Pieces(pieces: List<Piece>, find: RowFind?, style: TextStyle, widthPx: Int?, codeFill: Color, modifier: Modifier) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val accent = MaterialTheme.colorScheme.primary
    val base = if (style.fontSize.isSpecified) style.fontSize else 16.sp
    val cellStyle = style.copy(fontSize = base * 0.9f, lineHeight = base * 0.9f * 1.35f)
    val headSpan = SpanStyle(fontSize = base * 0.78f, fontWeight = FontWeight.SemiBold, color = meta)
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val gap = 16.dp
    val tables = remember(pieces, widthPx, style, density) {
        pieces.mapIndexedNotNull { index, piece ->
            if (piece !is Piece.Table || piece.columns == 0) return@mapIndexedNotNull null
            val widths = IntArray(piece.columns)
            for ((row, cells) in (listOf(piece.header) + piece.rows).withIndex()) {
                for (column in 0 until piece.columns) {
                    val cell = piece.cell(cells, column)
                    val shown = if (row == 0) AnnotatedString(cell.text, listOf(AnnotatedString.Range(headSpan, 0, cell.length))) else cell
                    val width = measurer.measure(shown, cellStyle, softWrap = false, maxLines = 1).size.width
                    widths[column] = maxOf(widths[column], width + 1)
                }
            }
            val total = widths.sum() + with(density) { gap.roundToPx() } * (piece.columns - 1)
            val fits = widthPx != null && total <= widthPx
            index to TableLayout(if (fits) widths.map { with(density) { it.toDp() } } else null)
        }.toMap()
    }

    // Find's units in reading order: one per block, one per table cell or line.
    fun lines(table: Piece.Table): List<AnnotatedString> = table.rows.flatMap { row ->
        (0 until table.columns).mapNotNull { column ->
            val value = table.cell(row, column)
            if (value.isEmpty()) return@mapNotNull null
            buildAnnotatedString {
                val head = table.cell(table.header, column)
                withStyle(headSpan) { append(head) }
                if (head.isNotEmpty()) append("  ")
                append(value)
            }
        }
    }
    val units = pieces.flatMapIndexed { index, piece ->
        when (piece) {
            is Piece.Heading -> listOf(piece.text.text)
            is Piece.Paragraph -> listOf(piece.text.text)
            is Piece.Item -> listOf(piece.text.text)
            is Piece.Code -> listOf(piece.text.text)
            is Piece.Quote -> listOf(piece.text.text)
            Piece.Rule -> emptyList()
            is Piece.Table -> when {
                tables[index] == null -> emptyList()
                tables[index]?.widths != null ->
                    (listOf(piece.header) + piece.rows).flatMap { row -> (0 until piece.columns).map { piece.cell(row, it).text } }
                else -> lines(piece).map { it.text }
            }
        }
    }
    val finds = splitFind(find, units)
    var unit = 0
    fun next(): RowFind? = finds.getOrNull(unit++)

    Column(modifier.fillMaxWidth()) {
        pieces.forEachIndexed { index, piece ->
            val top = if (index == 0) 0.dp else pieces[index - 1].after + piece.before
            val place = Modifier.padding(top = top)
            when (piece) {
                is Piece.Heading -> {
                    val (scale, weight) = when (piece.level) {
                        1 -> 1.6f to FontWeight.Bold
                        2 -> 1.3f to FontWeight.SemiBold
                        3 -> 1.15f to FontWeight.SemiBold
                        else -> 1f to FontWeight.SemiBold
                    }
                    FoundText(
                        piece.text,
                        next(),
                        style = style.copy(fontSize = base * scale, lineHeight = base * scale * 1.25f, fontWeight = weight),
                        modifier = place,
                    )
                }
                is Piece.Paragraph -> FoundText(piece.text, next(), style = style, modifier = place)
                is Piece.Item -> Row(place.padding(start = (minOf(piece.depth, 8) * 22).dp)) {
                    when (val marker = piece.marker) {
                        MarkdownBlock.Marker.Bullet -> Text("•", style = style, color = meta, modifier = Modifier.width(20.dp))
                        is MarkdownBlock.Marker.Ordered -> Text(
                            marker.number,
                            style = style.copy(fontFeatureSettings = "tnum"),
                            color = meta,
                            modifier = Modifier.widthIn(min = 26.dp).padding(end = 8.dp),
                        )
                        is MarkdownBlock.Marker.Task -> {
                            val line = with(density) { (if (style.lineHeight.isSpecified) style.lineHeight else base * 1.4f).toDp() }
                            Box(Modifier.width(32.dp).height(line), contentAlignment = Alignment.CenterStart) {
                                Icon(
                                    if (marker.checked) Icons.Filled.CheckCircle else Icons.Outlined.RadioButtonUnchecked,
                                    contentDescription = null,
                                    tint = if (marker.checked) accent else meta.copy(alpha = 0.6f),
                                    modifier = Modifier.size(with(density) { (base * 1.15f).toDp() }),
                                )
                            }
                        }
                    }
                    val checked = (piece.marker as? MarkdownBlock.Marker.Task)?.checked == true
                    FoundText(
                        piece.text,
                        next(),
                        style = style,
                        color = if (checked) meta else Color.Unspecified,
                        modifier = Modifier.weight(1f),
                    )
                }
                is Piece.Code -> FoundText(
                    piece.text,
                    next(),
                    style = style.copy(
                        fontFamily = FontFamily.Monospace,
                        fontSize = base * 0.8f,
                        lineHeight = base * 0.8f * 1.4f,
                    ),
                    modifier = place
                        .fillMaxWidth()
                        .background(codeFill, RoundedCornerShape(12.dp))
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                )
                is Piece.Quote -> Row(place.height(IntrinsicSize.Min)) {
                    Box(
                        Modifier
                            .width(3.dp)
                            .fillMaxHeight()
                            .background(meta.copy(alpha = 0.35f), RoundedCornerShape(2.dp)),
                    )
                    Spacer(Modifier.width(11.dp))
                    FoundText(piece.text, next(), style = style, color = meta, modifier = Modifier.weight(1f))
                }
                Piece.Rule -> HorizontalDivider(place.padding(vertical = 6.dp), color = meta.copy(alpha = 0.3f))
                is Piece.Table -> {
                    val layout = tables[index] ?: return@forEachIndexed
                    val widths = layout.widths
                    if (widths != null) {
                        Column(place) {
                            (listOf(piece.header) + piece.rows).forEachIndexed { row, cells ->
                                Row(Modifier.padding(vertical = 8.dp)) {
                                    for (column in 0 until piece.columns) {
                                        if (column > 0) Spacer(Modifier.width(gap))
                                        val cell = piece.cell(cells, column)
                                        FoundText(
                                            if (row == 0) AnnotatedString(cell.text, listOf(AnnotatedString.Range(headSpan, 0, cell.length))) else cell,
                                            next(),
                                            style = cellStyle,
                                            modifier = Modifier.width(widths[column]),
                                        )
                                    }
                                }
                                HorizontalDivider(color = meta.copy(alpha = 0.2f))
                            }
                        }
                    } else {
                        // Too wide for columns: one "Header  value" line per cell, a row at a time.
                        Column(place) {
                            val tableLines = lines(piece)
                            var shown = 0
                            for (row in piece.rows) {
                                val cells = (0 until piece.columns).count { piece.cell(row, it).isNotEmpty() }
                                var done = 0
                                for (column in 0 until piece.columns) {
                                    if (piece.cell(row, column).isEmpty()) continue
                                    done++
                                    val line = tableLines[shown++]
                                    FoundText(
                                        line,
                                        next(),
                                        style = cellStyle,
                                        modifier = Modifier.padding(bottom = if (done == cells) 10.dp else 2.dp),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * Find's marks for each unit of a row. The match shown is counted across the
 * units in reading order; the unit that holds it gets the way to scroll to it.
 * The count comes from the message as written, so a match only the Markdown
 * markers held lands on the last one, as on iOS.
 */
internal fun splitFind(find: RowFind?, units: List<String>): List<RowFind?> {
    if (find == null) return units.map { null }
    val quiet = RowFind(find.query, null)
    val current = find.current ?: return units.map { quiet }
    val counts = units.map { TranscriptSearch.ranges(find.query, it).size }
    val total = counts.sum()
    // Nothing to mark: the first unit still takes the row into view.
    if (total == 0) return units.mapIndexed { index, _ -> if (index == 0) find else quiet }
    val target = minOf(current, total - 1)
    var offset = 0
    return units.mapIndexed { index, _ ->
        val local = target - offset
        offset += counts[index]
        if (local in 0 until counts[index]) find.copy(current = local) else quiet
    }
}
