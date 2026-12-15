package app.local1st.muxview.agent

import kotlin.math.abs

/**
 * A Claude Code dialog sorted into what a native card draws: a title, the
 * code or diff it asks about, its question, its choices and its key hints.
 * It is read from the same screen as the terminal card, and every line of
 * the dialog lands in one part, so the card shows all the terminal does.
 * A dialog that doesn't sort cleanly (no numbered choices, say) has no
 * layout and keeps the terminal card.
 *
 * Port of `apple/Sources/Core/Agents/AgentDialogLayout.swift`. Widths count
 * characters as Swift does, not UTF-16 units.
 */
data class AgentDialogLayout(
    val parts: List<Part>,
    val choices: List<Choice>,
    val footer: String?,
) {
    data class Choice(
        /**
         * The digit that picks it; null for an entry without one (a
         * multi-select question's "Next"), which the arrows reach.
         */
        val key: String?,
        val label: String,
        /** What follows " · " in its line ("auto mode handles these prompts for you"). */
        val note: String? = null,
        /** The key its line names last: "shift+tab" for "(shift+tab)". */
        val hint: String? = null,
        /** The lines under it: an option's description. */
        val detail: String? = null,
        /** The terminal's marker (❯) is on it: Enter picks it. */
        val marked: Boolean = false,
        /** A multi-select box: false for `[ ]`, true for `[✔]`; null without one. */
        val checked: Boolean? = null,
        /** A rule sets it apart from the choices above ("Chat about this"). */
        val setApart: Boolean = false,
        /** Its place in the list, entries without a digit included. */
        val position: Int,
    )

    sealed interface CodeLine {
        val text: String

        data class Plain(override val text: String) : CodeLine
        data class Added(override val text: String) : CodeLine
        data class Removed(override val text: String) : CodeLine
    }

    sealed interface Part {
        /** AskUserQuestion's tabs: "☐ Cache size", "←  ☒ Platforms  ☐ Eviction  ✔ Submit  →". */
        data class Tabs(val text: String) : Part

        /** "Edit file"; the note is what the line puts at its far end. */
        data class Title(val text: String, val note: String?) : Part

        /** Words, wrapped lines joined again. */
        data class Text(val text: String) : Part

        /** Lines as the terminal shows them: a diff, a command. */
        data class Code(val lines: List<CodeLine>) : Part

        /** What the choices answer, right above them. */
        data class Question(val text: String) : Part
    }

    /**
     * The keys a choice's button sends: its digit, or the arrows from the
     * marked choice to it and Enter, as at the desk.
     */
    fun keys(choice: Choice): List<String> {
        choice.key?.let { return listOf(it) }
        val marked = choices.firstOrNull { it.marked } ?: return emptyList()
        val steps = choice.position - marked.position
        return List(abs(steps)) { if (steps > 0) "down" else "up" } + "enter"
    }

}

/**
 * A blocked agent's dialog: its text as the terminal card shows it, and its
 * native layout when it has one.
 */
data class AgentDialogRead(val text: String, val layout: AgentDialogLayout?)
