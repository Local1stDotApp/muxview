package app.local1st.muxview.ui

// A copy of XFiles' ui/components/TooltipIconButton.kt, so the screens float and blur as the app's own do.
// Keep the two in step.

import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Text
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector

/**
 * An icon-only button that reveals its [label] on long-press (and on hover), so every
 * icon is self-explanatory. The label doubles as the accessibility description.
 *
 * Pass [selected] for a button that toggles something on and off and has no second icon to say so:
 * it takes the accent colour while the thing is on. The [label] still names what a tap would do.
 * Pass [filled] for the one button that carries the screen's main action, such as Send.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TooltipIconButton(
    label: String,
    icon: ImageVector,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    selected: Boolean = false,
    filled: Boolean = false,
    onClick: () -> Unit,
) {
    TooltipBox(
        positionProvider = TooltipDefaults.rememberPlainTooltipPositionProvider(),
        tooltip = { PlainTooltip { Text(label) } },
        state = rememberTooltipState(),
    ) {
        if (filled) {
            FilledIconButton(onClick = onClick, enabled = enabled, modifier = modifier) {
                Icon(icon, contentDescription = label)
            }
        } else {
            IconButton(
                onClick = onClick,
                enabled = enabled,
                modifier = modifier,
                colors = if (selected) {
                    IconButtonDefaults.iconButtonColors(contentColor = MaterialTheme.colorScheme.primary)
                } else {
                    IconButtonDefaults.iconButtonColors()
                },
            ) {
                Icon(icon, contentDescription = label)
            }
        }
    }
}
