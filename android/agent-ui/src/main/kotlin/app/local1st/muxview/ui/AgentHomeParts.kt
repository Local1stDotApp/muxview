package app.local1st.muxview.ui

import android.os.SystemClock
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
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
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FloatingToolbarDefaults
import androidx.compose.material3.HorizontalFloatingToolbar
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicatorDefaults
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.Text
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.graphics.shapes.RoundedPolygon
import app.local1st.muxview.agent.AgentDisplay
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.HerdrAgentStatus
import kotlinx.coroutines.delay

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
        // The tab shown opens into a pill with its name, the others are icons. The open pill is as
        // wide as the longest name needs, whichever tab it is, so each switch only trades width
        // between two tabs: the toolbar keeps its size and New session stays put. A toolbar that
        // grew and shrank with the name shown slid sideways under the finger at each tap.
        val style = MaterialTheme.typography.labelLarge
        val measurer = rememberTextMeasurer()
        val names = HomeTab.entries.map { tabLook(it).label }
        val open = with(LocalDensity.current) { names.maxOf { measurer.measure(it, style).size.width }.toDp() } + TabOpenPadding
        val tabs: @Composable RowScope.() -> Unit = {
            Row(Modifier.width(open + TabClosed * (HomeTab.entries.size - 1))) {
                for (each in HomeTab.entries) ToolbarTab(each, selected = each == tab, open) { onTab(each) }
            }
        }
        if (onNewSession != null) {
            HorizontalFloatingToolbar(
                expanded = true,
                modifier = Modifier.trimToBar(),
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

/**
 * With a button beside it, Material's toolbar is as tall as the button's large size, for when it
 * folds, and centres its 64 dp bar in that: 8 dp under the bar was empty, so its edge sat that much
 * more than one safe area above the screen's foot. This lays it out as tall as the bar.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
private fun Modifier.trimToBar(): Modifier = layout { measurable, constraints ->
    val placeable = measurable.measure(constraints)
    val bar = FloatingToolbarDefaults.ContainerSize.roundToPx().coerceAtMost(placeable.height)
    layout(placeable.width, bar) { placeable.place(0, -(placeable.height - bar) / 2) }
}

private data class TabLook(val label: String, val icon: ImageVector, val tag: String)

@Composable
private fun tabLook(tab: HomeTab): TabLook = when (tab) {
    HomeTab.SESSIONS -> TabLook(stringResource(R.string.agent_sessions), Icons.Outlined.ChatBubbleOutline, "xfiles_agent_tab_sessions")
    HomeTab.PROJECTS -> TabLook(stringResource(R.string.agent_projects), Icons.Outlined.Folder, "xfiles_agent_tab_projects")
    HomeTab.SETUP -> TabLook(stringResource(R.string.agent_setup), Icons.Outlined.Tune, "xfiles_agent_tab_setup")
}

/** A tab that isn't shown: its icon alone. */
private val TabClosed = 48.dp

/** Around the name in the open pill: the icon and its padding, the gap, the end padding. */
private val TabOpenPadding = 16.dp + 24.dp + 8.dp + 20.dp

/**
 * A tab: a pill with its icon and name while shown, its icon alone otherwise, naming itself on a
 * long press. One element in both states that grows and shrinks, so a switch never draws two.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun RowScope.ToolbarTab(tab: HomeTab, selected: Boolean, open: Dp, onClick: () -> Unit) {
    val look = tabLook(tab)
    val motion = MaterialTheme.motionScheme
    val colors = MaterialTheme.colorScheme
    val shown by animateFloatAsState(if (selected) 1f else 0f, motion.defaultSpatialSpec(), label = "tab $tab")
    val container by animateColorAsState(if (selected) colors.primary else Color.Transparent, motion.defaultEffectsSpec(), label = "tab $tab colour")
    val content by animateColorAsState(if (selected) colors.onPrimary else colors.onSurfaceVariant, motion.defaultEffectsSpec(), label = "tab $tab words")
    // Weighted by how far it has opened: the row keeps its width, the two tabs trading share.
    Box(Modifier.weight((TabClosed + (open - TabClosed) * shown).value.coerceAtLeast(1f))) {
        TooltipBox(
            positionProvider = TooltipDefaults.rememberPlainTooltipPositionProvider(),
            tooltip = { PlainTooltip { Text(look.label) } },
            state = rememberTooltipState(),
            enableUserInput = !selected,
        ) {
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(48.dp)
                    .clip(CircleShape)
                    .background(container)
                    .selectable(selected = selected, role = Role.Tab, onClick = onClick)
                    .testTag(look.tag),
                contentAlignment = Alignment.CenterStart,
            ) {
                Row(
                    Modifier
                        .wrapContentWidth(Alignment.Start, unbounded = true)
                        .padding(start = 12.dp + 4.dp * shown),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(look.icon, contentDescription = null, tint = content)
                    Text(
                        look.label,
                        style = MaterialTheme.typography.labelLarge,
                        color = content,
                        maxLines = 1,
                        modifier = Modifier.graphicsLayer { alpha = shown },
                    )
                }
            }
        }
    }
}

/** How often the working badge moves. */
private const val WorkingTickMillis = 50L

/** One round through the badge's shapes, at Material's pace of one shape each 650 ms. */
private const val WorkingRoundMillis = 650L * 7

/** Material's shapes for a loading indicator, back to the first, so each round ends where it began. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
private val WorkingShapes = LoadingIndicatorDefaults.IndeterminateIndicatorPolygons.let { it + it.first() }

/**
 * Material's loading indicator, moved 20 times a second instead of every frame, the way the CLI's
 * own spinner steps. Any animation on screen makes the whole window draw again: Material's runs at
 * the display's rate for as long as a session works, and on a 90 Hz phone with a large screen that
 * kept the render thread busy enough to warm the phone. Every badge steps on the same ticks of the
 * clock, so several working rows draw in the same frames, and none steps while nothing draws, as in
 * the background.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun WorkingBadge(modifier: Modifier, moves: Boolean) {
    var round by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(moves) {
        while (moves) {
            withFrameMillis { }
            val now = SystemClock.uptimeMillis()
            round = (now % WorkingRoundMillis) / WorkingRoundMillis.toFloat()
            delay(WorkingTickMillis - now % WorkingTickMillis)
        }
    }
    // Material's own runs clockwise; this one, driven by its progress, counterclockwise.
    // Decoration: the row's words say it works.
    Box(Modifier.clearAndSetSemantics { }) {
        ContainedLoadingIndicator(
            progress = { round },
            modifier = modifier.graphicsLayer { scaleX = -1f },
            polygons = WorkingShapes,
        )
    }
}

/**
 * What a running session is doing, ahead of its words: Material's loading indicator while it
 * works, a clover while it waits for an answer, a check once its turn is done, a keyboard while it
 * waits at its prompt. The row's words say the same, so this reads as decoration. [modifier]
 * carries the size. [moves]: false out of sight.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AgentStateBadge(status: HerdrAgentStatus, modifier: Modifier = Modifier.size(BadgeSize), moves: Boolean = LocalOpenPlace.current.shown) {
    val colors = MaterialTheme.colorScheme
    when (status) {
        HerdrAgentStatus.WORKING -> WorkingBadge(modifier, moves)
        HerdrAgentStatus.BLOCKED ->
            ShapedBadge(Icons.Outlined.QuestionMark, MaterialShapes.Clover4Leaf, colors.tertiaryContainer, colors.onTertiaryContainer, modifier)
        HerdrAgentStatus.DONE ->
            ShapedBadge(Icons.Outlined.Check, MaterialShapes.Circle, colors.surfaceContainerHighest, colors.onSurfaceVariant, modifier)
        HerdrAgentStatus.IDLE, HerdrAgentStatus.UNKNOWN ->
            ShapedBadge(Icons.Outlined.Keyboard, MaterialShapes.Circle, colors.surfaceContainerHighest, colors.onSurfaceVariant, modifier)
    }
}

/** A project's folder, in a cookie shape. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun FolderBadge() {
    val colors = MaterialTheme.colorScheme
    ShapedBadge(Icons.Outlined.Folder, MaterialShapes.Cookie6Sided, colors.secondaryContainer, colors.onSecondaryContainer)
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

/** [icon] at half the badge's size. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ShapedBadge(icon: ImageVector, shape: RoundedPolygon, color: Color, tint: Color, modifier: Modifier = Modifier.size(BadgeSize)) {
    Box(modifier.clip(shape.toShape()).background(color), contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.fillMaxSize(0.5f))
    }
}
