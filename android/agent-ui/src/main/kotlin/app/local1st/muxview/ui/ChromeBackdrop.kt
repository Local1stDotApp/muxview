package app.local1st.muxview.ui

// A copy of XFiles' ui/components/Backdrop.kt, so the screens float and blur as the app's own do.
// Keep the two in step.

import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.chrisbanes.haze.HazeInput
import dev.chrisbanes.haze.HazeProgressive
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState
import dev.chrisbanes.haze.blur.HazeBlurStyle
import dev.chrisbanes.haze.blur.hazeBlur
import kotlin.math.exp

/**
 * A page's content as the floating bars over it see it, so they can show it under them through a
 * progressive blur, as iOS's bars do: sharp at the bar's inner edge, more and more blurred towards
 * the screen's edge. Haze draws it, and redraws a bar's blur whenever the content under it draws.
 * Only Android 12 and later can blur ([rememberBackdrop] gives null before), and there the bars
 * keep a fade only.
 */
internal class Backdrop internal constructor(internal val haze: HazeState)

/** The page's [Backdrop], for the bars inside the page to read. */
internal val LocalBackdrop = staticCompositionLocalOf<Backdrop?> { null }

@Composable
internal fun rememberBackdrop(): Backdrop? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return null
    val haze = rememberHazeState()
    return remember(haze) { Backdrop(haze) }
}

/**
 * On the page's content: keeps what it draws for the bars to blur. Give it the page's background
 * after this modifier, so the blur is of the page as seen and not of rows over nothing.
 */
internal fun Modifier.backdropSource(backdrop: Backdrop?): Modifier =
    if (backdrop == null) this else hazeSource(backdrop.haze)

/** The blur at the screen's edge; it eases to none at the bar's inner edge (see [ramp]). */
private val EdgeBlur = 16.dp

/** How steeply [ramp] grows: higher keeps more of the bar near sharp. */
private const val RAMP_CURVE = 3f

/**
 * How much of [EdgeBlur] applies at [s], from 0 at the bar's inner edge to 1 at the screen's edge.
 * Haze turns this into a radius in proportion, and the eye reads blur by ratio: on a straight ramp
 * text is sharp for the first few pixels and an even smear from there, so the bar looks cut in two.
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

private val BlurStrongAtTop = HazeBlurStyle {
    blurRadius(EdgeBlur)
    noiseFactor(0f)
    // Haze runs the gradient from the top (0) down; the inner edge is at the bottom.
    progressive(HazeProgressive.verticalGradient(easing = { t -> 1f - topRamp(1f - t) }, startIntensity = 1f, endIntensity = 0f))
}

private val BlurStrongAtBottom = HazeBlurStyle {
    blurRadius(EdgeBlur)
    noiseFactor(0f)
    progressive(HazeProgressive.verticalGradient(easing = { t -> ramp(t) }, startIntensity = 0f, endIntensity = 1f))
}

/**
 * Draws [backdrop]'s content under this element through a progressive blur: none at the inner
 * edge, strongest at the top edge ([strongAtTop]) or the bottom one. Draws nothing without one.
 */
internal fun Modifier.backdropBlur(backdrop: Backdrop?, strongAtTop: Boolean): Modifier =
    if (backdrop == null) {
        this
    } else {
        hazeBlur(
            input = HazeInput.Sources(backdrop.haze),
            style = if (strongAtTop) BlurStrongAtTop else BlurStrongAtBottom,
        )
    }
