package app.local1st.muxview.ui

import android.content.ClipData
import android.content.ClipDescription
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.draganddrop.dragAndDropSource
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.DragAndDropEvent
import androidx.compose.ui.draganddrop.DragAndDropTarget
import androidx.compose.ui.draganddrop.DragAndDropTransferData
import androidx.compose.ui.draganddrop.mimeTypes
import androidx.compose.ui.draganddrop.toAndroidDragEvent
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** Something New starts: done at once when there is one [choices], else picked from a menu. */
class OpenNew(val title: String, val icon: ImageVector, val choices: List<Choice>) {
    /** [group]: the server it is on, over the choices there. */
    class Choice(val title: String, val group: String? = null, val mark: OpenMark? = null, val run: () -> Unit)
}

/** What a dragged card or tab carries, inside the app only. */
private const val OPEN_PAGE_MIME = "application/x-muxview-open-page"

/** A long press lifts [page], to be dropped on a pane. */
fun Modifier.openPageDragSource(page: OpenPage): Modifier = dragAndDropSource { _: Offset ->
    DragAndDropTransferData(
        ClipData(ClipDescription(page.title, arrayOf(OPEN_PAGE_MIME)), ClipData.Item(page.id.toString())),
        localState = page,
    )
}

/**
 * Takes a dragged page. [onOver] is told where the finger is, from the window's start edge in px,
 * and null once it left; [onDrop] returns whether it took the page.
 */
@Composable
fun Modifier.openPageDropTarget(onOver: (OpenPage, x: Float?) -> Unit, onDrop: (OpenPage, x: Float) -> Boolean): Modifier {
    val over by rememberUpdatedState(onOver)
    val drop by rememberUpdatedState(onDrop)
    val target = remember {
        object : DragAndDropTarget {
            private fun page(event: DragAndDropEvent) = event.toAndroidDragEvent().localState as? OpenPage
            override fun onEntered(event: DragAndDropEvent) = onMoved(event)
            override fun onMoved(event: DragAndDropEvent) {
                page(event)?.let { over(it, event.toAndroidDragEvent().x) }
            }
            override fun onExited(event: DragAndDropEvent) {
                page(event)?.let { over(it, null) }
            }
            override fun onEnded(event: DragAndDropEvent) = onExited(event)
            override fun onDrop(event: DragAndDropEvent): Boolean {
                val page = page(event) ?: return false
                over(page, null)
                return drop(page, event.toAndroidDragEvent().x)
            }
        }
    }
    return dragAndDropTarget(shouldStartDragAndDrop = { OPEN_PAGE_MIME in it.mimeTypes() }, target = target)
}

/** From here on the cards are larger, grouped by server, and can be dragged onto a half. */
private val WideFrom = 700.dp

/** The height under which a window has no room for a card as tall as it is wide. */
private val LowBelow = 500.dp
private val CardCorner = 16.dp

/**
 * Everything open at a glance, a card for each: a tap goes there, × closes it. The page in view
 * shrinks into its card, and the one picked grows out of it. With [onDrop], a card dragged onto a
 * half of the window opens in that pane. Mirrors `OpenOverviewViewController` in MuxviewUI on iOS.
 */
@Composable
fun OpenOverview(
    open: Boolean,
    pages: List<OpenPage>,
    /** The page in view under it, or the one it goes back to. */
    current: OpenPage?,
    newItems: () -> List<OpenNew>,
    onPick: (OpenPage) -> Unit,
    onClose: (OpenPage) -> Unit,
    onDone: () -> Unit,
    onDrop: ((OpenPage, onLeftHalf: Boolean) -> Unit)? = null,
    /** Where a page is in the window; null: all over it. */
    frameOf: (OpenPage) -> Rect? = { null },
) {
    var up by remember { mutableStateOf(false) }
    val progress = remember { Animatable(0f) }
    val cards = remember { mutableStateMapOf<Long, Rect>() }
    // The page that flies between its place and its card.
    var flying by remember { mutableStateOf<OpenPage?>(null) }
    LaunchedEffect(open) {
        if (open) {
            val from = current
            from?.takePicture()
            up = true
            if (from?.picture != null) {
                // Its card is laid out a frame after the overview is.
                withTimeoutOrNull(300) { snapshotFlow { cards[from.id] }.first { it != null } }
                flying = from
            }
            progress.animateTo(1f, spring(dampingRatio = 0.92f, stiffness = 300f))
            flying = null
        } else if (up) {
            flying = current?.takeIf { it.picture != null && cards[it.id] != null }
            progress.animateTo(0f, spring(dampingRatio = 1f, stiffness = 380f))
            flying = null
            up = false
            cards.clear()
        }
    }
    if (!up) return
    BackHandler(open, onDone)
    var origin by remember { mutableStateOf(Offset.Zero) }
    val page = MaterialTheme.colorScheme.surfaceContainerLow
    BoxWithConstraints(
        Modifier
            .fillMaxSize()
            .onGloballyPositioned { origin = it.positionInRoot() }
            .semantics { testTagsAsResourceId = true }
            .testTag("xfiles_open_overview"),
    ) {
        val wide = maxWidth >= WideFrom
        val low = maxHeight < LowBelow
        val whole = Rect(0f, 0f, constraints.maxWidth.toFloat(), constraints.maxHeight.toFloat())
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = progress.value.coerceIn(0f, 1f) }.background(page).clickable(false) { }) {
            OverviewBody(
                wide = wide,
                low = low,
                pages = pages,
                current = current,
                hidden = flying,
                page = page,
                newItems = newItems,
                onPick = { if (open) onPick(it) },
                onClose = onClose,
                onDone = onDone,
                onDrop = onDrop,
                onPlaced = { id, at -> cards[id] = at },
            )
        }
        flying?.let { moving ->
            val picture = moving.picture ?: return@let
            Canvas(Modifier.fillMaxSize()) {
                val card = cards[moving.id]?.translate(-origin) ?: return@Canvas
                val start = frameOf(moving)?.translate(-origin) ?: whole
                val at = progress.value.coerceIn(0f, 1f)
                clipPath(Path().apply { addRoundRect(RoundRect(lerp(start, card, at), CornerRadius(CardCorner.toPx() * at))) }) {
                    drawPicture(picture, lerp(start, card, at))
                }
            }
        }
    }
}

/** [picture] as wide as [box], from the page's end: the last words matter most. A short one keeps to the top. */
private fun DrawScope.drawPicture(picture: ImageBitmap, box: Rect) {
    val height = picture.height * box.width / picture.width
    val top = box.top + minOf(0f, box.height - height)
    drawImage(
        picture,
        dstOffset = IntOffset(box.left.roundToInt(), top.roundToInt()),
        dstSize = IntSize(box.width.roundToInt(), height.roundToInt()),
    )
}

@Composable
private fun OverviewBody(
    wide: Boolean,
    /** A phone on its side: the cards are flat, as its pages are, so that a row of them fits. */
    low: Boolean,
    pages: List<OpenPage>,
    current: OpenPage?,
    hidden: OpenPage?,
    page: Color,
    newItems: () -> List<OpenNew>,
    onPick: (OpenPage) -> Unit,
    onClose: (OpenPage) -> Unit,
    onDone: () -> Unit,
    onDrop: ((OpenPage, Boolean) -> Unit)?,
    onPlaced: (Long, Rect) -> Unit,
) {
    val items = remember(pages.size) { newItems() }
    // Grouped by server once there is more than one and room for the names.
    val groups = if (wide && pages.map(OpenPage::server).toSet().size > 1) {
        pages.groupBy(OpenPage::server).toList()
    } else {
        listOf(null to pages)
    }
    val edge = if (wide) 40.dp else 16.dp
    val spacing = if (wide) 20.dp else 12.dp
    val backdrop = rememberBackdrop()
    val foot = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val side = WindowInsets.safeDrawing.asPaddingValues()
    var half by remember { mutableStateOf<Int?>(null) }
    var width by remember { mutableStateOf(0) }
    val grid = rememberLazyGridState(
        initialFirstVisibleItemIndex = remember { startIndex(groups, current, columns = if (low) 3 else if (wide) 1 else 2) },
    )
    // It lies on no surface that would say what colour goes on it.
    CompositionLocalProvider(LocalBackdrop provides backdrop, LocalContentColor provides MaterialTheme.colorScheme.onSurface) {
        Box(
            Modifier
                .fillMaxSize()
                .onGloballyPositioned { width = it.size.width }
                .then(
                    if (onDrop == null) {
                        Modifier
                    } else {
                        Modifier.openPageDropTarget(
                            onOver = { _, x -> half = x?.let { if (it < width / 2f) 0 else 1 } },
                            onDrop = { dropped, x -> onDrop(dropped, x < width / 2f); true },
                        )
                    },
                ),
        ) {
            LazyVerticalGrid(
                columns = if (low) GridCells.Adaptive(180.dp) else if (wide) GridCells.Adaptive(290.dp) else TwoOrThree,
                state = grid,
                contentPadding = PaddingValues(
                    start = edge, end = edge,
                    top = side.calculateTopPadding() + if (wide) 92.dp else 84.dp,
                    bottom = foot + if (items.isEmpty() || wide) 48.dp else 104.dp,
                ),
                horizontalArrangement = Arrangement.spacedBy(spacing),
                verticalArrangement = Arrangement.spacedBy(spacing),
                modifier = Modifier.fillMaxSize().backdropSource(backdrop).background(page).testTag("xfiles_open_cards"),
            ) {
                groups.forEach { (server, there) ->
                    if (server != null) {
                        item(key = "server-$server", span = { GridItemSpan(maxLineSpan) }) {
                            Text(
                                server,
                                style = MaterialTheme.typography.titleMedium,
                                modifier = Modifier.padding(top = 8.dp).semantics { heading() },
                            )
                        }
                    }
                    items(there, key = OpenPage::id) { each ->
                        OpenCard(
                            page = each,
                            current = each === current,
                            pictureHidden = each === hidden,
                            draggable = onDrop != null,
                            onOpen = { onPick(each) },
                            onClose = { onClose(each) },
                            onPlaced = { onPlaced(each.id, it) },
                            modifier = Modifier.animateItem().aspectRatio(if (low) 1 / 0.8f else if (wide) 1 / 1.1f else 1 / 1.14f),
                        )
                    }
                }
            }
            BlurredTopBar(page = page, windowInsets = WindowInsets.safeDrawing) {
                OverviewHeader(pages, wide, edge, items, onDone)
            }
            Column(
                Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .then(rememberBarBackdrop(page, atTop = false))
                    .padding(top = 16.dp, bottom = maxOf(foot, 12.dp)),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (onDrop != null) {
                    Text(
                        stringResource(R.string.agent_open_drag_hint),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.padding(horizontal = 24.dp),
                    )
                }
                if (!wide && items.isNotEmpty()) NewBar(items)
            }
            half?.let { lit ->
                // The half a card would open in, under the finger.
                Row(Modifier.fillMaxSize().padding(12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    for (each in 0..1) {
                        val on = each == lit
                        val accent = MaterialTheme.colorScheme.primary
                        Spacer(
                            Modifier
                                .weight(1f)
                                .fillMaxHeight()
                                .then(
                                    if (on) {
                                        Modifier.background(accent.copy(alpha = 0.14f), RoundedCornerShape(24.dp))
                                            .border(2.dp, accent, RoundedCornerShape(24.dp))
                                    } else {
                                        Modifier
                                    },
                                ),
                        )
                    }
                }
            }
        }
    }
}

/** Two cards side by side, three where a phone lies on its side. */
private val TwoOrThree = object : GridCells {
    override fun androidx.compose.ui.unit.Density.calculateCrossAxisCellSizes(availableSize: Int, spacing: Int): List<Int> {
        val count = if (availableSize > 570.dp.roundToPx()) 3 else 2
        val room = availableSize - spacing * (count - 1)
        return List(count) { room / count + if (it < room % count) 1 else 0 }
    }
}

/** The row of cards the current one is in, so its card is there for the page to shrink into. */
private fun startIndex(groups: List<Pair<String?, List<OpenPage>>>, current: OpenPage?, columns: Int): Int {
    var index = 0
    for ((server, pages) in groups) {
        if (server != null) index++
        val at = pages.indexOfFirst { it === current }
        if (at >= 0) return if (index + at < 4 * columns) 0 else index + at
        index += pages.size
    }
    return 0
}

@Composable
private fun OverviewHeader(
    pages: List<OpenPage>,
    wide: Boolean,
    edge: androidx.compose.ui.unit.Dp,
    items: List<OpenNew>,
    onDone: () -> Unit,
) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val waiting = pages.count { it.tone == OpenTone.WAITING }
    Row(
        Modifier
            .fillMaxWidth()
            .padding(WindowInsets.safeDrawing.asPaddingValues().let { PaddingValues(top = it.calculateTopPadding()) })
            .padding(start = edge, end = edge, top = 8.dp, bottom = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                stringResource(R.string.agent_open_title),
                fontSize = if (wide) 34.sp else 28.sp,
                lineHeight = if (wide) 40.sp else 34.sp,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                buildAnnotatedString {
                    val count = androidx.compose.ui.res.pluralStringResource(R.plurals.agent_open_count, pages.size, pages.size)
                    append(count)
                    if (waiting > 0) {
                        append(" · ")
                        withStyle(SpanStyle(color = OpenColors.waiting, fontWeight = FontWeight.SemiBold)) {
                            append(androidx.compose.ui.res.pluralStringResource(R.plurals.agent_open_waiting, waiting, waiting))
                        }
                    }
                },
                style = MaterialTheme.typography.bodyMedium,
                color = meta,
                modifier = Modifier.testTag("xfiles_open_count"),
            )
        }
        if (wide && items.isNotEmpty()) {
            NewMenuButton(items) { onClick ->
                TooltipIconButton(
                    items.joinToString(", ") { it.title }, Icons.Outlined.Add,
                    modifier = Modifier.padding(end = 8.dp).testTag("xfiles_open_new"), onClick = onClick,
                )
            }
        }
        FilledTonalButton(onClick = onDone, modifier = Modifier.testTag("xfiles_open_done")) {
            Text(stringResource(R.string.agent_done))
        }
    }
}

/** New Session and Terminal, floating at the foot in reach of a thumb. */
@Composable
private fun NewBar(items: List<OpenNew>) {
    Surface(
        shape = CircleShape,
        color = MaterialTheme.colorScheme.surfaceContainerHighest,
        modifier = Modifier.padding(horizontal = 16.dp),
    ) {
        Row(Modifier.height(56.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            items.forEachIndexed { index, item ->
                var menu by remember { mutableStateOf(false) }
                Box {
                    TextButton(
                        onClick = { if (item.choices.size == 1) item.choices[0].run() else menu = true },
                        modifier = Modifier.widthIn(min = 150.dp).testTag("xfiles_open_new_$index"),
                    ) {
                        Icon(item.icon, contentDescription = null, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(item.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    DropdownMenu(menu, onDismissRequest = { menu = false }) {
                        OpenNewItems(listOf(item), named = false) { menu = false }
                    }
                }
            }
        }
    }
}

/** A button with everything New offers in one menu. */
@Composable
fun NewMenuButton(items: List<OpenNew>, button: @Composable (onClick: () -> Unit) -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Box {
        button { menu = true }
        DropdownMenu(menu, onDismissRequest = { menu = false }) { OpenNewItems(items, named = true) { menu = false } }
    }
}

/** What New offers as menu items: under the thing's name when [named], and under each server's. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OpenNewItems(items: List<OpenNew>, named: Boolean, onPicked: () -> Unit) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val tags = Modifier.semantics { testTagsAsResourceId = true }
    items.forEachIndexed { index, item ->
        val single = named && item.choices.size == 1
        if (named && !single) {
            Text(
                item.title, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
            )
        }
        var group: String? = null
        item.choices.forEachIndexed { place, choice ->
            if (choice.group != null && choice.group != group && item.choices.map { it.group }.toSet().size > 1) {
                Text(
                    choice.group, style = MaterialTheme.typography.labelMedium, color = meta,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                )
            }
            group = choice.group
            DropdownMenuItem(
                text = {
                    Column {
                        Text(if (single) item.title else choice.title)
                        if (single) Text(choice.title, style = MaterialTheme.typography.bodySmall, color = meta)
                    }
                },
                leadingIcon = {
                    val mark = choice.mark
                    if (mark != null && !single) OpenMarkIcon(mark, Modifier.size(20.dp)) else Icon(item.icon, contentDescription = null)
                },
                onClick = { onPicked(); choice.run() },
                modifier = tags.testTag("xfiles_open_new_${index}_$place"),
            )
        }
    }
}

/** One open page: how it last looked, what it is, what it does, and ×. */
@Composable
private fun OpenCard(
    page: OpenPage,
    current: Boolean,
    pictureHidden: Boolean,
    draggable: Boolean,
    onOpen: () -> Unit,
    onClose: () -> Unit,
    onPlaced: (Rect) -> Unit,
    modifier: Modifier = Modifier,
) {
    val name = openPageName(page)
    val shape = RoundedCornerShape(CardCorner)
    val colors = MaterialTheme.colorScheme
    val border = when {
        page.tone == OpenTone.WAITING -> OpenColors.waiting
        current -> colors.primary
        else -> colors.outlineVariant
    }
    Column(modifier) {
        Box(Modifier.weight(1f).fillMaxWidth().onGloballyPositioned { at: LayoutCoordinates -> onPlaced(at.boundsInRoot()) }) {
            Box(
                Modifier
                    .fillMaxSize()
                    .clip(shape)
                    .background(if (page.isDark) Color.Black else colors.surface)
                    .border(if (page.tone == OpenTone.WAITING || current) 2.5.dp else 1.dp, border, shape)
                    .then(if (draggable) Modifier.openPageDragSource(page) else Modifier)
                    .clickable(role = Role.Button, onClick = onOpen)
                    .semantics {
                        contentDescription = if (page.detail.isEmpty()) name else name + ", " + page.detail
                        selected = current
                    }
                    .testTag("xfiles_open_card"),
                contentAlignment = Alignment.Center,
            ) {
                val picture = page.picture
                if (picture == null) {
                    OpenMarkIcon(page.mark, Modifier.size(40.dp), colors.onSurfaceVariant)
                } else if (!pictureHidden) {
                    Canvas(Modifier.fillMaxSize()) { drawPicture(picture, Rect(Offset.Zero, size)) }
                }
            }
            val close = stringResource(R.string.agent_close) + ", " + page.title
            // The mark is small; the finger gets 48 dp around it.
            Box(
                Modifier
                    .align(Alignment.TopEnd)
                    .size(48.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onClose)
                    .semantics { contentDescription = close }
                    .testTag("xfiles_open_card_close"),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    Icons.Outlined.Close, contentDescription = null, tint = colors.onSurface,
                    modifier = Modifier.background(colors.surfaceContainerHighest.copy(alpha = 0.9f), CircleShape).padding(6.dp).size(16.dp),
                )
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 6.dp).clearAndSetSemantics { },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            OpenMarkIcon(page.mark, Modifier.size(18.dp), colors.onSurface)
            Column {
                Text(page.title, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    listOfNotNull(page.status, page.detail.takeIf(String::isNotEmpty)).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = if (page.tone == OpenTone.WAITING) OpenColors.waiting else colors.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
