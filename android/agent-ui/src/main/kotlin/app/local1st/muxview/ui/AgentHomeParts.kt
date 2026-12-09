package app.local1st.muxview.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ChatBubbleOutline
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.Keyboard
import androidx.compose.material.icons.outlined.QuestionMark
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.ContainedLoadingIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FloatingToolbarDefaults
import androidx.compose.material3.HorizontalFloatingToolbar
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.graphics.shapes.RoundedPolygon
import app.local1st.muxview.agent.AgentDisplay
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.HerdrAgentStatus

// The home's lists are Material 3 Expressive's segmented lists: each group's rows sit on their
// own tone with a hair of space between them, the group rounded at its ends, like Android's own
// Settings. The three tabs are a floating toolbar at the foot of the screen, beside New Session.

/** Where a row sits in its group, which sets its corners. */
internal data class Segment(val index: Int, val count: Int) {
    val first: Boolean get() = index == 0
    val last: Boolean get() = index == count - 1
}

/** A group's distance from the screen's edges. */
internal val GroupInset = 16.dp

/** The group's own corners at its ends, and the small ones where two of its rows meet. */
private val OuterCorner = 20.dp
private val InnerCorner = 4.dp

/** The space between two rows of a group. */
private val SegmentGap = 2.dp

internal fun segmentShape(segment: Segment) = RoundedCornerShape(
    topStart = if (segment.first) OuterCorner else InnerCorner,
    topEnd = if (segment.first) OuterCorner else InnerCorner,
    bottomStart = if (segment.last) OuterCorner else InnerCorner,
    bottomEnd = if (segment.last) OuterCorner else InnerCorner,
)

/**
 * A row of a group on [color] (the group's tone, `surfaceContainer`), in from the screen's edges,
 * so a press shows inside the row's own shape. Pad its content after this.
 */
internal fun Modifier.segmentRow(
    segment: Segment,
    color: Color,
    enabled: Boolean = true,
    onClick: (() -> Unit)? = null,
): Modifier = fillMaxWidth()
    .padding(start = GroupInset, end = GroupInset, bottom = if (segment.last) 0.dp else SegmentGap)
    .clip(segmentShape(segment))
    .background(color)
    .then(if (onClick != null) Modifier.clickable(enabled = enabled, onClick = onClick) else Modifier)

/** A group's heading, in the accent colour, lined up with its rows' words. */
@Composable
internal fun GroupHeader(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = modifier
            .padding(start = GroupInset + 16.dp, end = GroupInset + 16.dp, top = 20.dp, bottom = 8.dp)
            .semantics { heading() },
    )
}

/** The app's large title: the agent's own mark, its name, and where its folder is. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentTitle(kind: AgentKind, hostName: String) {
    Column(
        Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 8.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            AgentMarkIcon(AgentMark.of(kind), MaterialTheme.colorScheme.onSurface, Modifier.size(36.dp))
            Text(
                kind.displayName,
                style = MaterialTheme.typography.headlineMediumEmphasized,
                modifier = Modifier.testTag("xfiles_agent_title").semantics { heading() },
            )
        }
        Text(
            "$hostName · ${AgentDisplay.path("~/${kind.folderName}")}",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** The home's three tabs. */
internal enum class HomeTab { SESSIONS, PROJECTS, SETUP }

/**
 * The tabs in a floating toolbar at the foot of the screen, New Session beside them when the
 * server can start one ([onNewSession]). The list runs under them, blurred and faded as under the
 * top bar. They step aside while the keyboard is up for the search.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
@Composable
internal fun HomeToolbar(tab: HomeTab, onTab: (HomeTab) -> Unit, onNewSession: (() -> Unit)?) {
    if (WindowInsets.isImeVisible) return
    // One safe area above the screen's foot, or a gap of its own where there is none.
    val gap = maxOf(WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding(), 12.dp)
    Box(
        Modifier
            .fillMaxWidth()
            .then(rememberBarBackdrop(MaterialTheme.colorScheme.surface, atTop = false))
            .padding(top = 16.dp, bottom = gap),
        contentAlignment = Alignment.Center,
    ) {
        // Every tab keeps its name and the width of the widest, so switching moves nothing:
        // a bar that resized with the tab shown slid sideways under the finger at each tap.
        val tabs: @Composable RowScope.() -> Unit = {
            Row(Modifier.width(IntrinsicSize.Max)) {
                for (each in HomeTab.entries) {
                    ToolbarTab(each, selected = each == tab, Modifier.weight(1f)) { onTab(each) }
                }
            }
        }
        if (onNewSession != null) {
            HorizontalFloatingToolbar(
                expanded = true,
                floatingActionButton = {
                    FloatingToolbarDefaults.StandardFloatingActionButton(
                        onClick = onNewSession,
                        modifier = Modifier.testTag("xfiles_agent_new"),
                    ) {
                        Icon(Icons.Outlined.Edit, contentDescription = stringResource(R.string.agent_new_session))
                    }
                },
                // No shadow: the blur behind it sets it apart, as the app's own toolbar.
                expandedShadowElevation = 0.dp,
                collapsedShadowElevation = 0.dp,
                content = tabs,
            )
        } else {
            HorizontalFloatingToolbar(
                expanded = true,
                expandedShadowElevation = 0.dp,
                collapsedShadowElevation = 0.dp,
                content = tabs,
            )
        }
    }
}

/** A tab: its icon over its name, the one shown marked by a pill behind the icon, as Material's navigation bar does. */
@Composable
private fun ToolbarTab(tab: HomeTab, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val (label, icon, tag) = when (tab) {
        HomeTab.SESSIONS -> Triple(stringResource(R.string.agent_sessions), Icons.Outlined.ChatBubbleOutline, "xfiles_agent_tab_sessions")
        HomeTab.PROJECTS -> Triple(stringResource(R.string.agent_projects), Icons.Outlined.Folder, "xfiles_agent_tab_projects")
        HomeTab.SETUP -> Triple(stringResource(R.string.agent_setup), Icons.Outlined.Tune, "xfiles_agent_tab_setup")
    }
    val colors = MaterialTheme.colorScheme
    val pill by animateColorAsState(
        if (selected) colors.secondaryContainer else Color.Transparent,
        MaterialTheme.motionScheme.defaultEffectsSpec(),
        label = "tab $tab",
    )
    Column(
        modifier
            .clip(RoundedCornerShape(16.dp))
            .selectable(selected = selected, role = Role.Tab, onClick = onClick)
            .testTag(tag)
            .padding(horizontal = 8.dp, vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Box(
            Modifier.size(width = 52.dp, height = 30.dp).clip(CircleShape).background(pill),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = if (selected) colors.onSecondaryContainer else colors.onSurfaceVariant)
        }
        Text(
            label,
            style = MaterialTheme.typography.labelMedium,
            color = if (selected) colors.onSurface else colors.onSurfaceVariant,
            fontWeight = if (selected) FontWeight.SemiBold else null,
            maxLines = 1,
        )
    }
}

/**
 * What a running session is doing, ahead of its words: Material's loading indicator while it
 * works, a clover while it waits for an answer, a check once its turn is done, a keyboard while it
 * waits at its prompt. The row's words say the same, so this reads as decoration.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun StateBadge(status: HerdrAgentStatus) {
    val colors = MaterialTheme.colorScheme
    when (status) {
        HerdrAgentStatus.WORKING -> ContainedLoadingIndicator(Modifier.size(BadgeSize))
        HerdrAgentStatus.BLOCKED -> ShapedBadge(MaterialShapes.Clover4Leaf, colors.tertiaryContainer) {
            Icon(Icons.Outlined.QuestionMark, contentDescription = null, tint = colors.onTertiaryContainer, modifier = Modifier.size(20.dp))
        }
        HerdrAgentStatus.DONE -> ShapedBadge(MaterialShapes.Circle, colors.surfaceContainerHighest) {
            Icon(Icons.Outlined.Check, contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(20.dp))
        }
        HerdrAgentStatus.IDLE, HerdrAgentStatus.UNKNOWN -> ShapedBadge(MaterialShapes.Circle, colors.surfaceContainerHighest) {
            Icon(Icons.Outlined.Keyboard, contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(20.dp))
        }
    }
}

/** A project's folder, in a cookie shape. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun FolderBadge() {
    ShapedBadge(MaterialShapes.Cookie6Sided, MaterialTheme.colorScheme.secondaryContainer) {
        Icon(Icons.Outlined.Folder, contentDescription = null, tint = MaterialTheme.colorScheme.onSecondaryContainer, modifier = Modifier.size(20.dp))
    }
}

/** A Setup row's icon, in a circle. */
@Composable
internal fun IconBadge(icon: ImageVector, destructive: Boolean = false) {
    val colors = MaterialTheme.colorScheme
    Box(
        Modifier.size(BadgeSize).clip(CircleShape).background(if (destructive) colors.errorContainer else colors.secondaryContainer),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = if (destructive) colors.onErrorContainer else colors.onSecondaryContainer, modifier = Modifier.size(20.dp))
    }
}

private val BadgeSize = 40.dp

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ShapedBadge(shape: RoundedPolygon, color: Color, content: @Composable () -> Unit) {
    Box(Modifier.size(BadgeSize).clip(shape.toShape()).background(color), contentAlignment = Alignment.Center) { content() }
}
