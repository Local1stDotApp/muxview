package app.local1st.muxview.ui

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.sign
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** What lies next door; [page] is null for the files a pane shows under its tabs. */
class OpenNeighbour(val page: OpenPage?)

/** How far a drag got, in the numbers that decide where it ends. */
internal object OpenSlideRules {
    /** With nothing next door the page gives a little and comes back. */
    const val RESISTANCE = 0.25f

    /** A flick, and one thrown back against the drag, in dp a second. */
    const val FLICK = 450f
    const val THROWN_BACK = -300f

    /** Whether a drag of [along], of a page [width] wide, let go at [speed] (dp a second), both toward the next page, moves on to it. */
    fun arrives(along: Float, width: Float, speed: Float): Boolean =
        (along > width / 3 || speed > FLICK) && speed > THROWN_BACK && along > 0

    /** A drag is sideways once it clearly leaves the way up and down. */
    fun isSideways(x: Float, y: Float): Boolean = abs(x) > abs(y) * 1.2f
}

/**
 * Pages side by side, one in view. A sideways drag on a page's bar moves the whole page and brings
 * in the next one, the way a browser's address bar moves between tabs. A phone's row has one, and
 * so has each pane with tabs.
 */
@Stable
class OpenSlide(
    /** What lies one step along from the page in view, 1 for the next and -1 for the one before; null at an end. */
    private val neighbour: (step: Int) -> OpenNeighbour?,
    /** The page that came in is the one in view now. [byHand]: on a drag. */
    private val onArrive: (OpenNeighbour, byHand: Boolean) -> Unit,
    /** A page starts to move. */
    private val onStart: () -> Unit = {},
) {
    /** Coming in beside the page in view. */
    var incoming by mutableStateOf<OpenNeighbour?>(null)
        private set

    /** Something moves. */
    var isMoving by mutableStateOf(false)
        private set
    private var step by mutableFloatStateOf(0f)

    /** How far the page in view has moved out, in px, toward the next page. */
    private var along by mutableFloatStateOf(0f)

    /** The width of a page, set by its host as it is laid out. */
    var width by mutableFloatStateOf(0f)

    internal var scope: CoroutineScope? = null
    internal var density = Density(1f)
    internal var toStart = -1f
    internal var haptic: () -> Unit = {}
    private var settling: Job? = null
    private var lands = false

    private val stride: Float get() = width + with(density) { Gap.toPx() }

    /** Where the page in view is, from its place, in px to the right. */
    fun offsetOfCurrent(): Float = toStart * along

    /** Where [incoming] is. */
    fun offsetOfIncoming(): Float = toStart * (along - step * stride)

    internal fun start() {
        finish()
        isMoving = true
        onStart()
    }

    internal var pulled = 0f
        private set

    /** [delta] px toward the next page. */
    internal fun drag(delta: Float) {
        pulled += delta
        val towards = sign(pulled)
        if (towards != step || incoming == null) {
            step = towards
            incoming = if (towards == 0f) null else neighbour(towards.toInt())
        }
        along = if (incoming == null) pulled * OpenSlideRules.RESISTANCE else pulled.coerceIn(-stride, stride)
    }

    /** Let go at [speed] px a second toward the next page; null: taken away by the system. */
    internal fun release(speed: Float?) {
        val dp = density.density
        val arrives = incoming != null && speed != null &&
            OpenSlideRules.arrives(along * step / dp, width / dp, speed * step / dp)
        settle(arrives, speed ?: 0f, byHand = true)
    }

    /** Moves on to [page], which lies [forward] of the page in view. */
    fun go(page: OpenPage?, forward: Boolean) {
        start()
        if (width <= 0f || scope == null) {
            isMoving = false
            onArrive(OpenNeighbour(page), false)
            return
        }
        step = if (forward) 1f else -1f
        incoming = OpenNeighbour(page)
        settle(arrives = true, speed = 0f, byHand = false)
    }

    private fun settle(arrives: Boolean, speed: Float, byHand: Boolean) {
        lands = arrives
        if (arrives && byHand) haptic()
        val target = if (arrives) step * stride else 0f
        val scope = scope ?: return land(byHand)
        settling = scope.launch {
            animate(along, target, initialVelocity = speed, animationSpec = spring(dampingRatio = 1f, stiffness = 380f)) { value, _ ->
                along = value
            }
            settling = null
            land(byHand)
        }
    }

    private fun land(byHand: Boolean) {
        val arrived = incoming.takeIf { lands }
        incoming = null
        step = 0f
        along = 0f
        pulled = 0f
        lands = false
        isMoving = false
        if (arrived != null) onArrive(arrived, byHand)
    }

    /** Brings a move under way to its end at once. */
    fun finish() {
        settling?.cancel()
        settling = null
        if (isMoving) land(byHand = false)
    }

    internal companion object {
        /** Between two pages while they move. */
        val Gap = 12.dp
    }
}

/** Gives [slide] what it needs from the screen it moves on. */
@Composable
fun OpenSlideHost(slide: OpenSlide) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val haptics = LocalHapticFeedback.current
    val toStart = if (LocalLayoutDirection.current == LayoutDirection.Rtl) 1f else -1f
    LaunchedEffect(slide, scope, density, haptics, toStart) {
        slide.scope = scope
        slide.density = density
        slide.toStart = toStart
        slide.haptic = { haptics.performHapticFeedback(HapticFeedbackType.SegmentTick) }
    }
}

/**
 * On a bar of a page: a sideways drag moves [slide]. Taps, and drags up and down, stay with what is
 * under the finger. [enabled] is asked as the finger comes down.
 */
fun Modifier.openSwipe(slide: OpenSlide?, enabled: () -> Boolean = { true }): Modifier = if (slide == null) {
    this
} else {
    this.pointerInput(slide) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            if (!enabled()) return@awaitEachGesture
            // The way to the next page: from the end to the start, as one reads.
            val toNext = slide.toStart
            val taken = awaitSideways(down.id, viewConfiguration.touchSlop) ?: return@awaitEachGesture
            slide.start()
            val speed = VelocityTracker()
            var moved = 0f
            var ended: Float? = null
            // What it took to tell the drag from a tap isn't part of the move.
            var last = taken
            try {
                while (true) {
                    val change = awaitPointerEvent(PointerEventPass.Initial).changes.firstOrNull { it.id == last } ?: break
                    last = change.id
                    // Taken away by the system, for its own gesture.
                    if (!change.pressed && change.isConsumed) break
                    val delta = change.positionChange().x
                    change.consume()
                    moved += delta
                    speed.addPosition(change.uptimeMillis, Offset(moved, 0f))
                    if (delta != 0f) slide.drag(delta * toNext)
                    if (!change.pressed) {
                        ended = speed.calculateVelocity().x * toNext
                        break
                    }
                }
            } finally {
                slide.release(ended)
            }
        }
    }
}

/** Waits until the finger moves clearly sideways; null once it goes another way, lifts, or gets company. */
private suspend fun AwaitPointerEventScope.awaitSideways(id: PointerId, slop: Float): PointerId? {
    var x = 0f
    var y = 0f
    while (true) {
        val event = awaitPointerEvent(PointerEventPass.Initial)
        val change = event.changes.firstOrNull { it.id == id } ?: return null
        if (!change.pressed || event.changes.size > 1) return null
        x += change.positionChange().x
        y += change.positionChange().y
        if (abs(x) > slop && OpenSlideRules.isSideways(x, y)) {
            change.consume()
            return id
        }
        if (abs(y) > slop) return null
    }
}
