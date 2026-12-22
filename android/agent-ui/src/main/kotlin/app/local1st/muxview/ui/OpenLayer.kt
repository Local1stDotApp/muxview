package app.local1st.muxview.ui

import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.navigationevent.NavigationEventDispatcherOwner
import androidx.navigationevent.compose.LocalNavigationEventDispatcherOwner
import androidx.navigationevent.compose.rememberNavigationEventDispatcherOwner
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/**
 * One screen among others that all stay composed, so that a list keeps its place and a terminal
 * its shell. While [visible] it is in its place, moved by [offset]; it takes touches, keys, Back
 * and TalkBack only while [OpenPlace.shown], and out of sight it isn't laid out at all.
 *
 * [page]: the open page it is, which gets a way to have its picture taken.
 */
@Composable
fun OpenLayer(
    visible: Boolean,
    place: OpenPlace,
    modifier: Modifier = Modifier,
    page: OpenPage? = null,
    /** In px, to the right. */
    offset: () -> Float = { 0f },
    /** Rounds it off while it moves over the whole screen. */
    corner: () -> Dp = { 0.dp },
    /** Back is its own; false for a page beside the one in use. */
    takesBack: Boolean = true,
    /** Its own touch, whatever takes it. */
    onTouched: (() -> Unit)? = null,
    /** Two fingers drawn together on it. */
    onPinch: (() -> Unit)? = null,
    content: @Composable () -> Unit,
) {
    val shown = place.shown && visible
    val back = rememberNavigationEventDispatcherOwner(enabled = shown && takesBack)
    var hasFocus by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    // A hidden page lets go of the keyboard.
    LaunchedEffect(shown, hasFocus) {
        if (!shown && hasFocus) focus.clearFocus(force = true)
    }
    // A child that isn't placed gets no touches. A modifier that left its own node out of the
    // layout would still get them where it was last, and the files under it would get none.
    Layout(
        modifier = modifier,
        content = {
            Layer(page, place, visible, shown, offset, corner, onTouched, onPinch.takeIf { shown }, onFocus = { hasFocus = it }, back, content)
        },
    ) { measurables, constraints ->
        if (visible) {
            val placeable = measurables.single().measure(constraints)
            layout(placeable.width, placeable.height) { placeable.place(0, 0) }
        } else {
            layout(constraints.maxWidth, constraints.maxHeight) {}
        }
    }
}

@Composable
private fun Layer(
    page: OpenPage?,
    place: OpenPlace,
    visible: Boolean,
    shown: Boolean,
    offset: () -> Float,
    corner: () -> Dp,
    onTouched: (() -> Unit)?,
    onPinch: (() -> Unit)?,
    onFocus: (Boolean) -> Unit,
    back: NavigationEventDispatcherOwner,
    content: @Composable () -> Unit,
) {
    val ground = MaterialTheme.colorScheme.surfaceContainerHighest
    Box(
        Modifier
            .then(if (shown) Modifier else Modifier.clearAndSetSemantics { })
            .graphicsLayer {
                translationX = offset()
                val round = corner()
                clip = round > 0.dp
                shape = if (round > 0.dp) RoundedCornerShape(round) else RectangleShape
            }
            // The gap to the page beside it is plain while the two move, not what lies under them.
            .drawBehind {
                if (place.slide?.isMoving != true) return@drawBehind
                val gap = Size(OpenSlide.Gap.toPx(), size.height)
                drawRect(ground, Offset(-gap.width, 0f), gap)
                drawRect(ground, Offset(size.width, 0f), gap)
            }
            // What lies under it takes no touches through its gaps.
            .pointerInput(onTouched) {
                awaitPointerEventScope {
                    while (true) {
                        val pressed = awaitPointerEvent(PointerEventPass.Initial).changes.any { it.pressed && !it.previousPressed }
                        if (pressed) onTouched?.invoke()
                    }
                }
            }
            .openPinch(onPinch)
            .onFocusChanged { onFocus(it.hasFocus) }
            .focusGroup()
            .then(if (page != null && page.takesPicture) rememberCamera(page, shown) else Modifier),
    ) {
        CompositionLocalProvider(
            LocalNavigationEventDispatcherOwner provides back,
            LocalOpenPlace provides if (place.shown == shown) place else place.copy(shown = shown),
            LocalOpenPage provides page,
            content = content,
        )
        if (visible && !place.shown) {
            // On its way in or out it takes no taps: they were meant for another screen.
            Box(
                Modifier.fillMaxSize().pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { if (!it.previousPressed) it.consume() }
                    }
                },
            )
        }
    }
}

/** Two fingers drawn together: [onPinch], once. While there are two, nothing under them scrolls or is tapped. */
@Composable
private fun Modifier.openPinch(onPinch: (() -> Unit)?): Modifier {
    if (onPinch == null) return this
    val pinched by rememberUpdatedState(onPinch)
    return pointerInput(Unit) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            var from = 0f
            var done = false
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val down = event.changes.filter { it.pressed }
                if (down.isEmpty()) break
                if (down.size == 2 && !done) {
                    val apart = (down[0].position - down[1].position).getDistance()
                    if (from == 0f) from = apart
                    if (apart < from * PINCHED) {
                        done = true
                        pinched()
                    }
                }
                if (from > 0f) event.changes.forEach { it.consume() }
            }
        }
    }
}

/** How close the fingers of a pinch come, of how far apart they were. */
private const val PINCHED = 0.8f

/** Keeps what the page draws at hand, for its picture. */
@Composable
private fun rememberCamera(page: OpenPage, shown: Boolean): Modifier {
    val whole = rememberGraphicsLayer()
    val small = rememberGraphicsLayer()
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    DisposableEffect(page, whole, small, density, direction) {
        val camera: suspend () -> ImageBitmap? = { take(whole, small, density, direction) }
        page.camera = camera
        onDispose { if (page.camera === camera) page.camera = null }
    }
    // Something to show for a page that leaves in one frame, as a tab does.
    LaunchedEffect(page, shown) {
        if (!shown) return@LaunchedEffect
        delay(1_500)
        page.takePicture()
    }
    return remember(whole) {
        Modifier.drawWithContent {
            whole.record { this@drawWithContent.drawContent() }
            drawLayer(whole)
        }
    }
}

/** As wide as the largest card shows it. */
private const val PICTURE_WIDTH = 640f

private suspend fun take(whole: GraphicsLayer, small: GraphicsLayer, density: Density, direction: LayoutDirection): ImageBitmap? {
    val size = whole.size
    if (size.width <= 0 || size.height <= 0 || whole.isReleased || small.isReleased) return null
    val scale = min(1f, PICTURE_WIDTH / size.width)
    small.record(density, direction, IntSize((size.width * scale).roundToInt(), (size.height * scale).roundToInt())) {
        scale(scale, scale, pivot = Offset.Zero) { drawLayer(whole) }
    }
    return small.toImageBitmap()
}
