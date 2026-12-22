package app.local1st.muxview.ui

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController

/**
 * The open pages in one row, one on screen at a time, as on a phone. A sideways drag on a page's
 * bar moves along it, the dots in the header are the row, and a tap on them shows all of it at
 * once. The row outlives the screens that show it: its pages stay open while the person is back in
 * a list. Mirrors `OpenRowViewController` in MuxviewUI on iOS.
 */
@Stable
class OpenRow {
    private val list = mutableStateListOf<OpenPage>()

    /** In their order along the row. */
    val pages: List<OpenPage> get() = list

    /** The page on screen, or the one that was last. */
    var current by mutableStateOf<OpenPage?>(null)
        private set

    /** The row is on screen, and not the list or the files it came from. */
    var shown by mutableStateOf(false)
        private set

    /** Everything open shows at a glance. */
    var overview by mutableStateOf(false)
        private set

    /** The person moved along the row by hand, which is what the tip is about. */
    internal var swiped by mutableStateOf(false)

    /** A page came to rest on screen. */
    var onSettled: (OpenPage) -> Unit = {}

    val slide = OpenSlide(
        neighbour = { step -> list.getOrNull(list.indexOfFirst { it === current } + step)?.takeIf { current != null }?.let(::OpenNeighbour) },
        onArrive = { neighbour, byHand ->
            if (byHand) swiped = true
            neighbour.page?.takeIf { it in list }?.let(::settle)
        },
    )

    private fun settle(page: OpenPage) {
        val old = current
        current = page
        if (shown && old !== page) onSettled(page)
    }

    /** Adds [page] right after [neighbour], or at the end. */
    fun insert(page: OpenPage, neighbour: OpenPage? = null) {
        if (page in list) return
        val index = list.indexOfFirst { it === neighbour }
        if (index >= 0) list.add(index + 1, page) else list.add(page)
    }

    /** Puts [page] on screen: at once while the row is out of sight, else as a step along it. */
    fun select(page: OpenPage) {
        if (page !in list) return
        slide.finish()
        val old = current
        if (!shown || overview || old == null || old === page) {
            settle(page)
            if (!shown) {
                shown = true
                onSettled(page)
            }
        } else {
            slide.go(page, forward = list.indexOf(page) > list.indexOf(old))
        }
        overview = false
    }

    /** Closes [page]; its neighbour takes its place. The row leaves the screen with its last page. */
    fun close(page: OpenPage) {
        slide.finish()
        val index = list.indexOf(page)
        if (index < 0) return
        list.removeAt(index)
        if (current === page) {
            current = list.getOrNull(index) ?: list.lastOrNull()
            if (shown) current?.let(onSettled)
        }
        if (list.isEmpty()) {
            shown = false
            overview = false
        }
        page.onClosed()
    }

    /** Leaves the screen; the pages stay open. [left]: the person went away from the page in view. */
    fun hide(left: Boolean = true) {
        slide.finish()
        overview = false
        if (!shown) return
        shown = false
        if (left) current?.onLeft?.invoke()
    }

    fun showOverview() {
        if (!shown || list.isEmpty()) return
        slide.finish()
        overview = true
    }

    fun closeOverview() {
        overview = false
    }

    /** What a key does here; false for one that finds nothing to do. */
    fun press(key: OpenKey): Boolean {
        val page = current ?: return false
        if (!shown) return false
        val next = when (key) {
            OpenKey.Action.NEXT -> list[(list.indexOf(page) + 1) % list.size]
            OpenKey.Action.PREVIOUS -> list[(list.indexOf(page) - 1 + list.size) % list.size]
            OpenKey.Action.WAITING -> OpenKeys.nextWaiting(list, page) ?: return true
            is OpenKey.Pick -> OpenKeys.place(key.number, list.size)?.let(list::get) ?: return true
            OpenKey.Action.OVERVIEW -> {
                if (overview) closeOverview() else showOverview()
                return true
            }
            else -> return false
        }
        if (next !== page) {
            select(next)
            next.takeFocus()
        }
        return true
    }
}

/** The tip about the swipe: whether it was shown before is kept with the app. */
class OpenTip(context: Context) {
    private val kept = context.applicationContext.getSharedPreferences("muxview_open_pages", Context.MODE_PRIVATE)
    var isDue: Boolean
        get() = !kept.getBoolean("swipe_tip_shown", false)
        set(value) = kept.edit().putBoolean("swipe_tip_shown", !value).apply()
}

/**
 * What a row shows over its pages, wherever those are composed: everything open at a glance, and
 * the tip about the swipe. Also what its pages need while they move, and the marks of the hidden
 * ones. [newItems]: what New offers there.
 */
@Composable
fun OpenRowChrome(row: OpenRow, newItems: () -> List<OpenNew>, onClose: (OpenPage) -> Unit) {
    OpenSlideHost(row.slide)
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(row.slide.isMoving) {
        if (!row.slide.isMoving) return@LaunchedEffect
        focus.clearFocus()
        keyboard?.hide()
        row.current?.takePicture()
    }
    OpenPagesFollower(active = row.shown) { row.pages.filter { it !== row.current || row.overview } }
    val context = LocalContext.current
    val tip = remember { OpenTip(context) }
    OpenSwipeTip(row, tip)
    OpenOverview(
        open = row.overview,
        pages = row.pages,
        current = row.current,
        newItems = newItems,
        onPick = row::select,
        onClose = onClose,
        onDone = row::closeOverview,
    )
}

/** The pages of [row], full screen, for an app that keeps nothing else beside them. */
@Composable
internal fun OpenRowHost(
    row: OpenRow,
    /** On screen, also on its way in and out. */
    visible: Boolean,
    /** Nothing lies over it. */
    shown: Boolean,
    newItems: () -> List<OpenNew>,
    onBack: (OpenPage) -> Unit,
    onClose: (OpenPage) -> Unit,
    modifier: Modifier = Modifier,
) {
    Box(modifier.fillMaxSize().onSizeChanged { row.slide.width = it.width.toFloat() }) {
        BackHandler(shown && row.shown) { row.current?.let(onBack) }
        // Always in the order they were made: moved among its siblings, a page would start over.
        for (page in row.pages.sortedBy(OpenPage::id)) {
            key(page.id) {
                val here = row.current === page
                OpenLayer(
                    visible = visible && (here || row.slide.incoming?.page === page),
                    place = OpenPlace(shown = shown && row.shown && here && !row.overview, row = row, slide = row.slide),
                    page = page,
                    offset = { if (here) row.slide.offsetOfCurrent() else row.slide.offsetOfIncoming() },
                    onPinch = row::showOverview,
                    content = page.content,
                )
            }
        }
        OpenRowChrome(row, newItems, onClose)
    }
}
