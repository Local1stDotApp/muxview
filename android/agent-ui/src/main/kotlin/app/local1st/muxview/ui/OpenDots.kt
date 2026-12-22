package app.local1st.muxview.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp

/** The dots shown at once; a longer row shows the ones around the page in view. */
internal const val MOST_DOTS = 9

/** The first dot shown of [count], with [current] near the middle. */
internal fun firstDot(count: Int, current: Int, most: Int = MOST_DOTS): Int =
    if (count <= most) 0 else (current - most / 2).coerceIn(0, count - most)

private val DotSide = 7.dp
private val CurrentSide = 9.dp
private val DotGap = 8.dp

/** Room for the dots in a header, taller to the finger than to the eye. */
val OpenDotsHeight = 28.dp

/** "3 open, 1 waiting for you". */
@Composable
internal fun openCountWords(pages: List<OpenPage>, separator: String): String {
    val waiting = pages.count { it.tone == OpenTone.WAITING }
    val open = pluralStringResource(R.plurals.agent_open_count, pages.size, pages.size)
    return if (waiting == 0) open else open + separator + pluralStringResource(R.plurals.agent_open_waiting, waiting, waiting)
}

/**
 * The row of open pages as dots, for a page's header: circles for conversations, squares for
 * terminals, orange for one that waits, the accent for one at work. A tap shows everything open.
 * Nothing while the page is the only one. [dark]: on a terminal's black.
 */
@Composable
fun OpenDots(row: OpenRow, modifier: Modifier = Modifier, dark: Boolean = false) {
    val pages = row.pages
    if (pages.size < 2) return
    val current = pages.indexOfFirst { it === row.current }
    val first = firstDot(pages.size, current.coerceAtLeast(0))
    val shown = pages.subList(first, minOf(pages.size, first + MOST_DOTS)).toList()
    val label = stringResource(R.string.agent_open_show_all)
    val value = openCountWords(pages, ", ")
    val accent = MaterialTheme.colorScheme.primary
    val ink = if (dark) Color.White else MaterialTheme.colorScheme.onSurface
    val width = DotSide * shown.size + DotGap * (shown.size - 1)
    Box(
        modifier
            .width(maxOf(48.dp, width + 28.dp))
            .height(OpenDotsHeight)
            .clip(CircleShape)
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = ripple(color = ink),
                role = Role.Button,
                onClick = row::showOverview,
            )
            .semantics {
                contentDescription = label
                stateDescription = value
            }
            .testTag("xfiles_open_dots"),
    ) {
        Canvas(Modifier.fillMaxSize()) {
            val side = DotSide.toPx()
            val gap = DotGap.toPx()
            val span = shown.size * side + (shown.size - 1) * gap
            var x = (size.width - span) / 2 + side / 2
            for (page in if (layoutDirection == LayoutDirection.Rtl) shown.asReversed() else shown) {
                val isCurrent = page === row.current
                val color = when (page.tone) {
                    OpenTone.WAITING -> OpenColors.waiting
                    OpenTone.WORKING -> accent
                    OpenTone.IDLE -> if (isCurrent) ink else OpenColors.idle
                }
                dot(Offset(x, size.height / 2), if (isCurrent) CurrentSide.toPx() else side, page.isSession, color, ring = isCurrent)
                x += side + gap
            }
        }
    }
}

/** A circle for a conversation, a square for the rest; a [ring] marks the page in view, whatever its colour. */
internal fun DrawScope.dot(center: Offset, side: Float, round: Boolean, color: Color, ring: Boolean) {
    fun shape(side: Float, color: Color, stroke: Float?) {
        val style = stroke?.let { Stroke(it) } ?: androidx.compose.ui.graphics.drawscope.Fill
        if (round) {
            drawCircle(color, side / 2, center, style = style)
        } else {
            drawRoundRect(
                color, Offset(center.x - side / 2, center.y - side / 2), Size(side, side), CornerRadius(side * 0.24f), style = style,
            )
        }
    }
    shape(side, color, null)
    if (ring) shape(side + 5.dp.toPx(), color.copy(alpha = 0.45f), 1.2.dp.toPx())
}

/** The foot of a page's header: the dots of the row it is in, or only the space the header ends in. */
@Composable
internal fun OpenPageFoot() {
    val row = LocalOpenPlace.current.row
    if (row != null && row.pages.size > 1) {
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { OpenDots(row) }
    } else {
        Spacer(Modifier.height(TopBarFootPadding))
    }
}
