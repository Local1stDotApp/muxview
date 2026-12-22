package app.local1st.muxview.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.SwapHoriz
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/**
 * "Swipe the bar sideways to move between the 2 things you have open", just above the bar it is
 * about: once, when a second page is open.
 */
@Composable
internal fun OpenSwipeTip(row: OpenRow, tip: OpenTip) {
    var count by remember { mutableIntStateOf(0) }
    var up by remember { mutableStateOf(false) }
    val several = row.shown && row.pages.size > 1 && !row.overview
    LaunchedEffect(several, row.swiped) {
        if (!several || row.swiped) {
            up = false
            if (row.swiped) tip.isDue = false
            return@LaunchedEffect
        }
        if (!tip.isDue) return@LaunchedEffect
        // Once the page that came in has settled.
        delay(900)
        count = row.pages.size
        tip.isDue = false
        up = true
    }
    AnimatedVisibility(up && row.current != null, enter = fadeIn(), exit = fadeOut()) {
        Surface(
            onClick = { up = false },
            shape = RoundedCornerShape(18.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHighest,
            shadowElevation = 8.dp,
            modifier = Modifier
                .layout { measurable, constraints ->
                    val card = measurable.measure(constraints.copy(minWidth = 0, minHeight = 0))
                    layout(constraints.maxWidth, constraints.maxHeight) {
                        val bar = row.current?.barTop?.takeIf { it > 0f } ?: constraints.maxHeight.toFloat()
                        val origin = coordinates?.positionInRoot()?.y ?: 0f
                        card.place(
                            (constraints.maxWidth - card.width) / 2,
                            (bar - origin - card.height - 12.dp.toPx()).roundToInt().coerceAtLeast(0),
                        )
                    }
                }
                .padding(horizontal = 16.dp)
                .widthIn(max = 480.dp)
                .testTag("xfiles_open_tip"),
        ) {
            Row(
                Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Icon(Icons.Outlined.SwapHoriz, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                Text(stringResource(R.string.agent_open_swipe_tip, count), style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}
