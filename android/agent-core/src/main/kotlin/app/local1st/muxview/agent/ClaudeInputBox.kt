package app.local1st.muxview.agent

import app.local1st.muxview.ffi.inputBoxPlainText

/**
 * Claude Code's own input box, read off its screen; Codex's box is read into the
 * same shape ([CodexScreens.inputBox]) and emptied the same way. Mirrors `ClaudeInputBox`
 * on iOS.
 *
 * Herdr types a message after whatever the box already holds, and Claude
 * Code puts a message back in the box when it is stopped before it answers.
 * A message sent from the phone after a stop would go out with the stopped
 * one in front of it, so the box is read, and emptied, before each message.
 *
 * Claude Code 2.1.3xx draws the box as a `❯` line between two full-width
 * rules above its footer, with the lines after the first indented by two
 * spaces. An empty box may show a hint in dim text (`❯ Try "how does
 * <filepath> work?"`) or the next message Claude Code suggests, which the
 * ANSI read tells apart from typed text.
 */
data class ClaudeInputBox(
    /**
     * What the box holds, a line break between its screen lines. A line the
     * box wrapped reads as two, so this is close to what was typed, not it.
     */
    val text: String,
    /** Screen lines the text takes. */
    val lines: Int,
    /**
     * The next message Claude Code suggests, in dim text in the empty box,
     * which its Tab takes; null when the box holds nothing but a hint.
     */
    val suggestion: String? = null,
) {
    val isEmpty: Boolean get() = text.isEmpty()

    /** The box shows a paste or an image by a stand-in (`[Pasted text #2 +40 lines]`, `[Image #1]`), not by its text. */
    val hasStandIns: Boolean get() = STAND_IN.containsMatchIn(text)

    /**
     * Whether the box shows [typed], as far as a screen can: wrapping moves
     * line breaks and spaces, and a stand-in may hide any part.
     */
    fun shows(typed: String): Boolean {
        val wanted = squeezed(typed)
        if (wanted.isEmpty()) return isEmpty
        val standIns = STAND_IN.findAll(text).toList()
        if (standIns.isEmpty()) return squeezed(text) == wanted
        val head = squeezed(text.substring(0, standIns.first().range.first))
        val tail = squeezed(text.substring(standIns.last().range.last + 1))
        return wanted.length >= head.length + tail.length && wanted.startsWith(head) && wanted.endsWith(tail)
    }

    /**
     * Keys that empty the box: to the end of the line, then each line cut back
     * to its start and joined to the one above. Spare presses do nothing on an
     * empty box. (Ctrl+C would empty it at once, but it also arms "Press
     * Ctrl-C again to exit".)
     */
    val clearingKeys: List<String>
        get() = listOf("ctrl+e") + List(maxOf(lines, 1)) { listOf("ctrl+u", "backspace") }.flatten() + "ctrl+u"

    companion object {
        /**
         * What to type so the Enter after it sends [text]. While the cursor
         * sits on an `@` path to a file that exists, Claude Code offers to
         * complete it, and Enter takes the completion, so a message that ends
         * on a mention (an attached image's `@/tmp/…`) stayed in the box. A
         * space after it closes the offer; the log keeps the message without
         * the space.
         */
        fun submittable(text: String): String {
            val last = text.lastOrNull() ?: return text
            if (last.isWhitespace()) return text
            val word = text.split(Regex("\\s+")).last()
            return if (word.startsWith("@")) "$text " else text
        }

        // Codex shows a long paste as `[Pasted Content 1520 chars]`.
        private val STAND_IN = Regex("""\[(?:Pasted text #\d+(?: \+\d+ lines)?|Pasted text|Pasted Content \d+ chars|Image #\d+)]""")

        private fun squeezed(text: String): String = text.filterNot { it.isWhitespace() }

        /**
         * Dim text in an empty box that Claude Code offers as the next message
         * (2.1.337 calls it a prompt suggestion), or null for one of the hints
         * it shows there instead: the example a new session starts with
         * (`Try "refactor <filepath>"`), which its Tab doesn't take, and the
         * notes about queued messages, a message being taken back or a
         * teammate being viewed.
         */
        internal fun suggestion(dim: String): String? {
            val text = AgentText.trimSpaces(dim)
            if (text.isEmpty() || text.startsWith("Try \"")) return null
            if (HINTS.any { text.startsWith(it) }) return null
            return text
        }

        private val HINTS = listOf("Press up to edit queued messages", "Taking your message back", "Message @")

        /** A screen read with `--format ansi`, without its styling. */
        fun plainText(screen: String): String = inputBoxPlainText(screen)

        /**
         * The box on a screen read with `--format ansi`; null when the screen
         * shows no box (a dialog, a menu over it, another program).
         */
        fun parse(screen: String): ClaudeInputBox? {
            val rows = screen.split('\n').map(::StyledLine)
            val bottom = rows.indexOfLast { it.isRule }
            if (bottom < 0) return null
            val top = rows.subList(0, bottom).indexOfLast { it.isRule }
            if (top < 0 || bottom - top <= 1) return null
            val inside = rows.subList(top + 1, bottom)
            val first = inside.first()
            if (first.plain.firstOrNull() != '❯') return null

            // The prompt mark and the space after it (Claude Code draws a no-break space).
            val start = if (first.plain.length > 1 && (first.plain[1] == ' ' || first.plain[1] == ' ')) 2 else 1
            val texts = mutableListOf(first.text(start))
            for (row in inside.drop(1)) {
                // Every line after the first sits under the text, two columns in.
                if (row.plain.isNotEmpty() && !row.plain.take(2).all { it == ' ' || it == ' ' }) return null
                texts += row.text(2)
            }
            // An empty box shows a hint or a suggested message in dim text, over
            // more than one line when it is long.
            if (first.isDimOnly(start) && inside.drop(1).all { it.plain.isBlank() || it.isDimOnly(2) }) {
                val shown = (listOf(first.plain.substring(start)) + inside.drop(1).map { it.plain })
                    .map(AgentText::trimSpaces).filter { it.isNotEmpty() }.joinToString(" ")
                return ClaudeInputBox("", 1, suggestion(shown))
            }
            while (texts.isNotEmpty() && texts.last().isEmpty()) texts.removeAt(texts.size - 1)
            return ClaudeInputBox(texts.joinToString("\n"), inside.size)
        }
    }
}

/**
 * One screen line with its colours taken out, keeping which characters were
 * dim and which were in reverse video (Claude Code's cursor). Codex's screens
 * are read with it too ([CodexScreens.inputIsEmpty]).
 */
internal class StyledLine(raw: String) {
    val plain: String
    private val dim: BooleanArray
    private val inverse: BooleanArray

    /**
     * Drawn in the terminal's grey (bright black, `38;5;8` or `90`), as the
     * Antigravity CLI draws the hint in an empty box.
     */
    private val grey: BooleanArray

    init {
        val text = StringBuilder()
        val dimList = ArrayList<Boolean>()
        val inverseList = ArrayList<Boolean>()
        val greyList = ArrayList<Boolean>()
        var isDim = false
        var isInverse = false
        var isGrey = false
        var index = 0
        while (index < raw.length) {
            val char = raw[index]
            if (char != '\u001B') {
                if (char != '\r') {
                    text.append(char)
                    dimList += isDim
                    inverseList += isInverse
                    greyList += isGrey
                }
                index++
                continue
            }
            index++
            if (index >= raw.length) break
            when (raw[index]) {
                '[' -> {
                    index++
                    val parameters = StringBuilder()
                    var final: Char? = null
                    while (index < raw.length) {
                        val next = raw[index++]
                        if (next.code in 0x40..0x7E) {
                            final = next
                            break
                        }
                        parameters.append(next)
                    }
                    if (final != 'm') continue
                    val codes = parameters.split(';').map { it.toIntOrNull() ?: 0 }
                    var at = 0
                    while (at < codes.size) {
                        when (codes[at]) {
                            0 -> { isDim = false; isInverse = false; isGrey = false }
                            2 -> isDim = true
                            22 -> isDim = false
                            7 -> isInverse = true
                            27 -> isInverse = false
                            90 -> isGrey = true
                            in 30..37, 39, in 91..97 -> isGrey = false
                            38 -> {
                                isGrey = at + 2 < codes.size && codes[at + 1] == 5 && codes[at + 2] == 8
                                if (at + 1 < codes.size) at += when (codes[at + 1]) { 5 -> 2; 2 -> 4; else -> 0 }
                            }
                            // A colour; 5;n or 2;r;g;b follows.
                            48, 58 -> if (at + 1 < codes.size) {
                                at += when (codes[at + 1]) { 5 -> 2; 2 -> 4; else -> 0 }
                            }
                        }
                        at++
                    }
                }
                ']' -> {
                    // A title or a link, up to BEL or ESC \.
                    index++
                    while (index < raw.length) {
                        val next = raw[index++]
                        if (next == '\u0007') break
                        if (next == '\u001B') { index++; break }
                    }
                }
                else -> index++
            }
        }
        // The screen pads its lines; the padding is not text.
        var end = text.length
        while (end > 0 && (text[end - 1] == ' ' || text[end - 1] == ' ')) end--
        plain = text.substring(0, end)
        dim = dimList.subList(0, end).toBooleanArray()
        inverse = inverseList.subList(0, end).toBooleanArray()
        grey = greyList.subList(0, end).toBooleanArray()
    }

    val isRule: Boolean
        get() {
            val marks = plain.filter { it != ' ' }
            return marks.length >= 20 && marks.all { it == '─' }
        }

    fun text(start: Int): String = if (start >= plain.length) "" else plain.substring(start).replace(' ', ' ')

    /** The text from [start] on is dim or grey: a hint, not typed text. */
    fun isFaintOnly(start: Int): Boolean {
        var sawFaint = false
        for (index in start until plain.length) {
            if (plain[index].isWhitespace()) continue
            if (!(dim[index] || grey[index])) return false
            sawFaint = true
        }
        return sawFaint
    }

    /** The text from [start] on is dim, but for the cursor on its first character. */
    fun isDimOnly(start: Int): Boolean {
        var sawDim = false
        for (index in start until plain.length) {
            if (plain[index].isWhitespace()) continue
            if (dim[index]) sawDim = true else if (!(index == start && inverse[index])) return false
        }
        return sawDim
    }
}
