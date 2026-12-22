package app.local1st.muxview.ui

import android.content.ClipData
import android.content.ClipDescription
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.DragAndDropSourceModifierNode
import androidx.compose.ui.draganddrop.DragAndDropTransferData
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.SuspendingPointerInputModifierNode
import androidx.compose.ui.node.DelegatingNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.requireGraphicsContext
import androidx.compose.ui.platform.InspectorInfo
import androidx.compose.ui.unit.toSize

/**
 * A long press lifts [page], or a mouse that drags it, to be dropped on a pane. Compose's own
 * `dragAndDropSource` waits for a press nothing else took, and a tab or a card takes its own for
 * the tap.
 */
@Composable
fun Modifier.openPageDragSource(page: OpenPage): Modifier =
    this then LiftPageElement(page, MaterialTheme.colorScheme.surfaceContainerHighest)

private data class LiftPageElement(val page: OpenPage, val ground: Color) : ModifierNodeElement<LiftPageNode>() {
    override fun create() = LiftPageNode(page, ground)
    override fun update(node: LiftPageNode) {
        node.page = page
        node.ground = ground
    }
    override fun InspectorInfo.inspectableProperties() {
        name = "openPageDragSource"
    }
}

private class LiftPageNode(var page: OpenPage, var ground: Color) : DelegatingNode(), DrawModifierNode {
    /** What it looks like, for under the finger. */
    private var looks: GraphicsLayer? = null

    private val source = delegate(
        DragAndDropSourceModifierNode {
            val lifted = looks ?: return@DragAndDropSourceModifierNode
            startDragAndDropTransfer(
                DragAndDropTransferData(
                    ClipData(ClipDescription(page.title, arrayOf(OPEN_PAGE_MIME)), ClipData.Item(page.id.toString())),
                    localState = page,
                ),
                decorationSize = lifted.size.toSize().takeIf { it.minDimension > 0f } ?: Size(1f, 1f),
            ) {
                // A tab has no colour of its own, and may be held over a dark terminal.
                drawRoundRect(ground, cornerRadius = CornerRadius(minOf(size.height / 2, CardCorner.toPx() * 1.5f)))
                drawLayer(lifted)
            }
        },
    )

    init {
        delegate(
            SuspendingPointerInputModifierNode {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val lifted = if (down.type == PointerType.Mouse) {
                        awaitTouchSlopOrCancellation(down.id) { change, _ -> change.consume() }
                    } else {
                        awaitLongPressOrCancellation(down.id)
                    }
                    if (lifted != null) source.requestDragAndDropTransfer(lifted.position)
                }
            },
        )
    }

    override fun onAttach() {
        looks = requireGraphicsContext().createGraphicsLayer()
    }

    override fun onDetach() {
        looks?.let { requireGraphicsContext().releaseGraphicsLayer(it) }
        looks = null
    }

    override fun ContentDrawScope.draw() {
        val layer = looks ?: return drawContent()
        layer.record { this@draw.drawContent() }
        drawLayer(layer)
    }
}
