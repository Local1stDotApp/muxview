package app.local1st.muxview.ui

import android.content.Context
import android.view.KeyEvent
import android.view.KeyboardShortcutInfo

/** What a key does among the open pages. */
sealed interface OpenKey {
    enum class Action : OpenKey { NEXT, PREVIOUS, WAITING, OVERVIEW, CLOSE, NEW_TERMINAL, NEW_SESSION }

    /** The page at a place, from 1; 9 is the last one, as in browsers. */
    data class Pick(val number: Int) : OpenKey
}

/**
 * The keys that move between what is open, the same in a phone's row and in an app's tabs.
 * Ctrl+Tab and Ctrl with a number work everywhere. The letters take Ctrl, and Ctrl+Shift too: in a
 * terminal only the latter, since Ctrl+W and the like are the shell's.
 */
object OpenKeys {
    private val letters = mapOf(
        KeyEvent.KEYCODE_J to OpenKey.Action.WAITING,
        KeyEvent.KEYCODE_BACKSLASH to OpenKey.Action.OVERVIEW,
        KeyEvent.KEYCODE_W to OpenKey.Action.CLOSE,
        KeyEvent.KEYCODE_T to OpenKey.Action.NEW_TERMINAL,
        KeyEvent.KEYCODE_N to OpenKey.Action.NEW_SESSION,
    )

    /** What the key does; null for one that isn't about the open pages. */
    fun of(keyCode: Int, ctrl: Boolean, shift: Boolean, alt: Boolean, meta: Boolean, inTerminal: Boolean): OpenKey? {
        if (!ctrl || alt || meta) return null
        if (keyCode == KeyEvent.KEYCODE_TAB) return if (shift) OpenKey.Action.PREVIOUS else OpenKey.Action.NEXT
        if (!shift && keyCode in KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9) return OpenKey.Pick(keyCode - KeyEvent.KEYCODE_0)
        return letters[keyCode].takeIf { shift || !inTerminal }
    }

    fun of(event: KeyEvent, inTerminal: Boolean): OpenKey? =
        of(event.keyCode, event.isCtrlPressed, event.isShiftPressed, event.isAltPressed, event.isMetaPressed, inTerminal)

    /** The place [number] picks among [count]; null when there is none. */
    fun place(number: Int, count: Int): Int? = (if (number == 9) count - 1 else number - 1).takeIf { it in 0 until count }

    /** The next page after [page] whose agent waits for the person, around the end. */
    fun nextWaiting(all: List<OpenPage>, page: OpenPage?): OpenPage? {
        val start = all.indexOfFirst { it === page }
        return (1..all.size).map { all[(start + it + all.size) % all.size] }.firstOrNull { it.tone == OpenTone.WAITING && it !== page }
    }

    /** For the system's list of shortcuts (Meta+/). [offersNew]: the app opens terminals and sessions with keys. */
    fun shortcuts(context: Context, offersNew: Boolean): List<KeyboardShortcutInfo> {
        fun info(title: Int, keyCode: Int, modifiers: Int) = KeyboardShortcutInfo(context.getString(title), keyCode, modifiers)
        val ctrl = KeyEvent.META_CTRL_ON
        val both = ctrl or KeyEvent.META_SHIFT_ON
        return buildList {
            add(info(R.string.agent_open_key_next, KeyEvent.KEYCODE_TAB, ctrl))
            add(info(R.string.agent_open_key_previous, KeyEvent.KEYCODE_TAB, both))
            add(info(R.string.agent_open_key_waiting, KeyEvent.KEYCODE_J, both))
            add(info(R.string.agent_open_show_all, KeyEvent.KEYCODE_BACKSLASH, both))
            add(info(R.string.agent_close, KeyEvent.KEYCODE_W, both))
            if (offersNew) {
                add(info(R.string.agent_open_terminal, KeyEvent.KEYCODE_T, both))
                add(info(R.string.agent_new_session, KeyEvent.KEYCODE_N, both))
            }
        }
    }
}
