package app.local1st.muxview.ui

// A copy of XFiles' ui/components/Backdrop.kt, so the screens float and blur as the app's own do.
// Keep the two in step.

import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.blur.BlurRadiusSpec
import androidx.compose.ui.graphics.blur.BlurStop
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.GlobalPositionAwareModifierNode
import androidx.compose.ui.node.LayoutAwareModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.node.requireGraphicsContext
import androidx.compose.ui.node.requireLayoutCoordinates
import androidx.compose.ui.unit.dp
import kotlin.math.exp
import kotlin.math.ln

/**
 * A page's content as the floating bars over it see it, so they can show it under them through a
 * progressive blur, as iOS's bars do: sharp at the bar's inner edge, more and more blurred towards
 * the screen's edge. The page keeps what it draws in a graphics layer, and each bar draws that
 * layer again under itself through Compose's own progressive blur ([BlurRadiusSpec]). The bar
 * draws the very layer the page keeps drawing into, so its blur follows the content as it moves.
 * Only Android 13 and later can vary a blur's strength ([rememberBackdrop] gives null before), and
 * there the bars keep a fade only.
 */
internal class Backdrop internal constructor(internal val content: GraphicsLayer) {
    /** Where the content is laid out, while it is. */
    internal var source: LayoutCoordinates? = null
        set(value) {
            field = value
            bars.forEach { it.follow() }
        }

    /** The bars drawing the content, which redraw when it moves under them. */
    internal val bars = mutableSetOf<BackdropBlurNode>()
}

/** The page's [Backdrop], for the bars inside the page to read. */
internal val LocalBackdrop = staticCompositionLocalOf<Backdrop?> { null }

@Composable
internal fun rememberBackdrop(): Backdrop? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return null
    val content = rememberGraphicsLayer()
    return remember(content) { Backdrop(content) }
}

/**
 * On the page's content: keeps what it draws for the bars to blur. Give it the page's background
 * after this modifier, so the blur is of the page as seen and not of rows over nothing.
 */
internal fun Modifier.backdropSource(backdrop: Backdrop?): Modifier =
    if (backdrop == null) this else this then BackdropSourceElement(backdrop)

/** The blur at the screen's edge; it eases to none at the bar's inner edge (see [ramp]). */
private val EdgeBlur = 16.dp

/** How steeply [ramp] grows: higher keeps more of the bar near sharp. */
private const val RAMP_CURVE = 3f

/**
 * How much of [EdgeBlur] applies at [s], from 0 at the bar's inner edge to 1 at the screen's edge.
 * The blur's radius grows in proportion, and the eye reads blur by ratio: on a straight ramp text
 * is sharp for the first few pixels and an even smear from there, so the bar looks cut in two.
 * Growing it exponentially makes each step towards the edge look about as much more blurred as
 * the step before.
 */
private fun ramp(s: Float): Float = (exp(RAMP_CURVE * s) - 1f) / (exp(RAMP_CURVE) - 1f)

/** How far up a top bar, from its inner edge, its blur reaches [EdgeBlur]. */
private const val TOP_FULL_AT = 0.5f

/**
 * How much of [EdgeBlur] applies at [s] in a top bar, from 0 at its inner edge to 1 at the screen's
 * edge. [ramp] stays near sharp too far up for a bar with a title: the title sat over readable text.
 * This S-curve starts gently in the space under the bar's words ([TopBarFootPadding]), is past the
 * point where text stops reading by the subtitle, and levels off with no corner. Its steepest step
 * is still gentler than [ramp]'s was under the status bar, so nowhere does the blur visibly jump.
 */
private fun topRamp(s: Float): Float {
    val x = (s / TOP_FULL_AT).coerceIn(0f, 1f)
    return x * x * (3f - 2f * x)
}

/**
 * The points a blur's curve is drawn through. Compose takes at most 16 and runs straight between
 * them; spread over the part of the bar where the blur changes, the line stays within a tenth of a
 * dp of the curve.
 */
private const val STOPS = 16

/** Full from the top of the screen down to [TOP_FULL_AT], then along [topRamp] to none at the foot. */
private val BlurStrongAtTop = BlurRadiusSpec.verticalGradient(
    listOf(BlurStop(0f, EdgeBlur)) + List(STOPS - 1) { i ->
        // From the bar's inner edge (s = 0, at the foot) up to TOP_FULL_AT.
        val s = TOP_FULL_AT * i / (STOPS - 2)
        BlurStop(1f - s, EdgeBlur * topRamp(s))
    },
)

/**
 * How a top bar's blur runs, set by the bar as it moves: [strong] is how much of its rows are in
 * view (1 shown, 0 gone, the status bar's strip alone), and [reach] how far, in px, the blur
 * runs on below the bar's foot (or the strip's) over content passing under it.
 *
 * Strong blur is only for the bar's words: behind a title the content must not read. The status
 * bar's strip alone gets a light blur, and both ease in from none over a long run, mostly below
 * the bar, so nowhere does the content turn from sharp to blurred over a line or two.
 */
internal class TopBlur {
    var strong by mutableFloatStateOf(1f)
    var reach by mutableIntStateOf(0)
}

/** Behind the bar's words. */
private val TopBlurStrong = 16.dp

/** Behind the status bar's strip alone. */
private val TopBlurLight = 6.dp

/** How far up from the blur's foot it takes to reach its full strength. */
private val TopBlurRun = 56.dp

/** How far the blur runs on below the bar's foot while content passes under it. */
internal val TopBlurReach = 16.dp

/** Under this, a blur doesn't show: the ramp below grows by the ratio of the radius to this. */
private val BlurVisible = 1.dp

/** [TopBlurReach] in px. */
internal fun topReach(density: Float): Float = TopBlurReach.value * density

/**
 * A top bar's blur over [height] px: [shape]'s strength at the top, easing to none at the foot
 * along a curve that grows by ratio, as the eye reads blur, over [TopBlurRun] or the whole height
 * if that is less.
 */
private fun topBlurSpec(shape: TopBlur, height: Float, density: Float): BlurRadiusSpec {
    val most = TopBlurLight.value + (TopBlurStrong.value - TopBlurLight.value) * shape.strong.coerceIn(0f, 1f)
    val run = minOf(height, TopBlurRun.value * density)
    val k = ln(1f + most / BlurVisible.value)
    fun at(d: Float): Float = most * (exp(k * (d / run).coerceIn(0f, 1f)) - 1f) / (exp(k) - 1f)
    val stops = ArrayList<BlurStop>(STOPS)
    val points = if (run < height) STOPS - 1 else STOPS
    if (run < height) stops += BlurStop(0f, most.dp)
    for (i in points - 1 downTo 0) {
        val d = run * i / (points - 1)
        stops += BlurStop(1f - d / height, at(d).dp)
    }
    return BlurRadiusSpec.verticalGradient(stops)
}

/** None at the top, the bar's inner edge, growing along [ramp] to [EdgeBlur] at the foot. */
private val BlurStrongAtBottom = BlurRadiusSpec.verticalGradient(
    List(STOPS) { i ->
        val s = i / (STOPS - 1f)
        BlurStop(s, EdgeBlur * ramp(s))
    },
)

/**
 * Draws [backdrop]'s content under this element through a progressive blur: none at the inner
 * edge, strongest at the top edge ([strongAtTop]) or the bottom one. The element's own drawing
 * stays sharp on top. Draws nothing without one.
 */
internal fun Modifier.backdropBlur(backdrop: Backdrop?, strongAtTop: Boolean, top: TopBlur? = null): Modifier =
    if (backdrop == null) this else this then BackdropBlurElement(backdrop, strongAtTop, top)

private data class BackdropSourceElement(val backdrop: Backdrop) : ModifierNodeElement<BackdropSourceNode>() {
    override fun create() = BackdropSourceNode(backdrop)

    override fun update(node: BackdropSourceNode) {
        node.backdrop = backdrop
    }
}

private class BackdropSourceNode(backdrop: Backdrop) :
    Modifier.Node(), DrawModifierNode, LayoutAwareModifierNode, GlobalPositionAwareModifierNode {

    var backdrop = backdrop
        set(value) {
            if (value === field) return
            leave()
            field = value
            placed?.let { value.source = it }
        }

    private var placed: LayoutCoordinates? = null

    override fun onPlaced(coordinates: LayoutCoordinates) = place(coordinates)

    override fun onGloballyPositioned(coordinates: LayoutCoordinates) = place(coordinates)

    private fun place(coordinates: LayoutCoordinates) {
        placed = coordinates
        backdrop.source = coordinates
    }

    /** Off screen, the bars stop drawing what the content last drew. */
    private fun leave() {
        val placed = placed ?: return
        if (backdrop.source === placed) backdrop.source = null
    }

    override fun onDetach() {
        leave()
        placed = null
    }

    override fun ContentDrawScope.draw() {
        backdrop.content.record { this@draw.drawContent() }
        drawLayer(backdrop.content)
    }
}

private data class BackdropBlurElement(val backdrop: Backdrop, val strongAtTop: Boolean, val top: TopBlur?) :
    ModifierNodeElement<BackdropBlurNode>() {
    override fun create() = BackdropBlurNode(backdrop, strongAtTop, top)

    override fun update(node: BackdropBlurNode) = node.update(backdrop, strongAtTop, top)
}

internal class BackdropBlurNode(
    private var backdrop: Backdrop,
    private var strongAtTop: Boolean,
    private var top: TopBlur?,
) :
    Modifier.Node(), DrawModifierNode, LayoutAwareModifierNode, GlobalPositionAwareModifierNode {

    /** Holds the content as seen through the blur, which applies to the layer as a whole. */
    private var layer: GraphicsLayer? = null
    private var effectSize = Size.Unspecified
    private var effectDensity = 0f
    private var effectStrong = -1f
    private var placed: LayoutCoordinates? = null

    /** Where the content's corner was in this element when it last drew, or null if it drew none. */
    private var drawnShift: Offset? = null

    fun update(backdrop: Backdrop, strongAtTop: Boolean, top: TopBlur?) {
        if (top !== this.top) {
            this.top = top
            effectSize = Size.Unspecified
        }
        if (backdrop !== this.backdrop) {
            if (isAttached) {
                this.backdrop.bars -= this
                backdrop.bars += this
            }
            this.backdrop = backdrop
        }
        if (strongAtTop != this.strongAtTop) {
            this.strongAtTop = strongAtTop
            effectSize = Size.Unspecified
        }
    }

    override fun onAttach() {
        backdrop.bars += this
    }

    override fun onDetach() {
        backdrop.bars -= this
        layer?.let { requireGraphicsContext().releaseGraphicsLayer(it) }
        layer = null
        effectSize = Size.Unspecified
        placed = null
        drawnShift = null
    }

    override fun onPlaced(coordinates: LayoutCoordinates) {
        placed = coordinates
        follow()
    }

    override fun onGloballyPositioned(coordinates: LayoutCoordinates) {
        placed = coordinates
        follow()
    }

    /**
     * Redraws when the content has moved against this element, or come or gone, since it last
     * drew. A move of either one's layer alone, as a bar sliding with the keyboard, draws nothing
     * by itself.
     */
    fun follow() {
        if (isAttached && shift(placed) != drawnShift) invalidateDraw()
    }

    /** Where the content's corner is in this element. */
    private fun shift(here: LayoutCoordinates?): Offset? {
        val source = backdrop.source?.takeIf { it.isAttached } ?: return null
        if (here == null || !here.isAttached) return null
        return here.localPositionOf(source, Offset.Zero)
    }

    override fun ContentDrawScope.draw() {
        val shift = shift(requireLayoutCoordinates())
        drawnShift = shift
        if (shift != null && size.minDimension >= 1f) {
            val layer = layer ?: requireGraphicsContext().createGraphicsLayer().also {
                it.clip = true
                layer = it
            }
            val top = top
            // Read while drawing, so a change redraws.
            val strong = top?.strong ?: -1f
            if (size != effectSize || density != effectDensity || strong != effectStrong) {
                effectSize = size
                effectDensity = density
                effectStrong = strong
                val spec = when {
                    top != null -> topBlurSpec(top, size.height, density)
                    strongAtTop -> BlurStrongAtTop
                    else -> BlurStrongAtBottom
                }
                layer.renderEffect = spec.createRenderEffect(size, this, TileMode.Clamp)
            }
            layer.record { translate(shift.x, shift.y) { drawLayer(backdrop.content) } }
            drawLayer(layer)
        }
        drawContent()
    }
}
