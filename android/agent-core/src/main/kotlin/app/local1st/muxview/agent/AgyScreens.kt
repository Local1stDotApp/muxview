package app.local1st.muxview.agent

import app.local1st.muxview.ffi.screensDialogKeys
import app.local1st.muxview.ffi.screensKeysPressed
import app.local1st.muxview.ffi.screensStatusLines

/**
 * The screens of every kind of agent, for the parts XFiles reads the same way
 * whichever agent draws them.
 */
object AgentScreens {

    /** What the agent shows around its box besides what was typed. */
    fun statusLines(kind: AgentKind, screen: String): List<String>? = screensStatusLines(kind.toFfi(), screen)

    /**
     * The keys a dialog's buttons send, labels first: its numbered choices,
     * then what moves between them and what answers. Grok Build's permission
     * prompt moves with Tab (its always-approve row has no number), takes
     * Enter, and cancels with Ctrl+c; its Esc only moves the focus to the
     * scrollback, so it gets no button. The others move with the arrows and
     * cancel with Esc.
     */
    fun dialogKeys(kind: AgentKind, dialog: String): List<Pair<String, String>> =
        screensDialogKeys(kind.toFfi(), dialog).map { it.label to it.key }

    /**
     * What a dialog's button sends: its key, except a numbered choice in a
     * Codex list that takes no digits ([CodexScreens.picksWithArrows]), where
     * the arrows move from the marked choice to it and Enter picks it, as at
     * the desk. A digit sent there did nothing.
     */
    fun keysPressed(key: String, kind: AgentKind, dialog: String): List<String> = screensKeysPressed(key, kind.toFfi(), dialog)
}
