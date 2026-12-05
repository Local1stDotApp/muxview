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

    companion object {
        // ---- Reading Claude Code's screen ----

        /** The layout of the dialog on a blocked Claude Code's screen; null when it doesn't sort cleanly. */
        fun claude(screen: String): AgentDialogLayout? {
            val region = AgentScreenText.dialogRegion(screen)
            return claude(region.lines, AgentScreenText.ruleWidth(screen), topShown = region.afterRule)
        }

        /**
         * [topShown]: the dialog starts under its rule, so its title is on the
         * screen; without it, the top scrolled off.
         */
        internal fun claude(lines: List<String>, width: Int?, topShown: Boolean): AgentDialogLayout? {
            // A rule inside the list ("Chat about this" sits under one) sets a
            // choice apart, as a blank line does.
            val shown = lines.map { if (AgentScreenText.isRuleLine(it)) "" else it }
            val starts = shown.indices.mapNotNull { index -> choiceStart(shown[index])?.let { index to it } }
            val first = starts.firstOrNull() ?: return null
            if (first.second.number != 1) return null
            for ((offset, start) in starts.withIndex()) if (start.second.number != offset + 1) return null
            if (starts.count { it.second.marked } > 1) return null

            // The choices, each with the lines under it.
            val choices = ArrayList<Choice>()
            var current: OpenChoice? = null
            var apart = false
            var end = shown.size
            fun close() {
                val open = current ?: return
                choices += makeChoice(open.start, open.lines, width, setApart = open.start.apart, position = choices.size)
                current = null
            }
            var index = first.first
            scan@ while (index < shown.size) {
                val line = shown[index]
                val start = choiceStart(line)
                if (start != null) {
                    close()
                    current = OpenChoice(start.copy(apart = apart))
                    apart = false
                } else if (AgentText.trimSpaces(line).isEmpty() || AgentScreenText.isSeparatorLine(line)) {
                    // A gap: the list goes on only if a choice comes next.
                    val next = (index + 1 until shown.size).firstOrNull { AgentText.trimSpaces(shown[it]).isNotEmpty() }
                    if (next == null || choiceStart(shown[next]) == null) {
                        end = index
                        break@scan
                    }
                    apart = true
                } else {
                    val open = current
                    if (open != null) {
                        val indent = indentation(line)
                        if (indent >= open.start.labelColumn) {
                            open.lines += line
                        } else if (open.start.checked != null && indent > open.start.indent) {
                            // A multi-select list's "Next": under the boxes, not under a label.
                            close()
                            var label = AgentText.trimSpaces(line)
                            val markEnd = AgentText.prefixEnd(label, "❯")
                            val marked = markEnd >= 0
                            if (marked) label = AgentText.trimSpaces(label.substring(markEnd))
                            current = OpenChoice(
                                ChoiceStart(
                                    number = null, marked = marked, indent = indent,
                                    labelColumn = indent + 1, label = label, checked = null, apart = apart,
                                ),
                            )
                            apart = false
                        } else {
                            end = index
                            break@scan
                        }
                    }
                }
                index += 1
            }
            close()
            if (choices.isEmpty()) return null

            val footerLines = shown.subList(end, shown.size).map(AgentText::trimSpaces)
                .filter { it.isNotEmpty() && !AgentScreenText.isSeparatorLine(it) }
            val footer = if (footerLines.isEmpty()) null else join(footerLines, width, prose = false)

            val parts = headParts(shown.subList(0, first.first), width, topShown)
            return AgentDialogLayout(parts, choices, footer)
        }

        // ---- The head: title, code, question ----

        private fun headParts(head: List<String>, width: Int?, topShown: Boolean): List<Part> {
            var lines = trimBlank(head)
            val parts = ArrayList<Part>()
            val firstLine = lines.firstOrNull()
            if (firstLine != null && isTabs(firstLine)) {
                parts += Part.Tabs(AgentText.trimSpaces(firstLine))
                lines = lines.drop(1)
            }
            val dashed = lines.indices.filter { isDashed(lines[it]) }
            var before: List<String> = emptyList()
            var code: List<String> = emptyList()
            val after: List<String>
            val open = dashed.firstOrNull()
            val shut = dashed.lastOrNull()
            if (open != null && shut != null && open != shut) {
                // Claude Code puts what it asks about between two dashed lines.
                before = lines.subList(0, open)
                code = lines.subList(open + 1, shut).map { if (isDashed(it)) "" else it }
                after = lines.subList(shut + 1, lines.size)
            } else {
                // Older versions draw one dashed line under it, or none; their
                // code is the run of numbered (diff) or gutter (│) lines. With
                // one dashed line whose top scrolled off, all above it is code.
                val upper = if (open != null) lines.subList(0, open) else lines
                val lower = if (open != null) lines.subList(open + 1, lines.size) else emptyList()
                // With the top scrolled off, only a gutter tells code from the
                // words under it: a command's line may well start with a digit.
                val topKnown = topShown || dashed.isEmpty()
                val first: Int
                val last: Int
                if (topKnown) {
                    first = upper.indexOfFirst(::isCodeLine)
                    last = upper.indexOfLast(::isCodeLine)
                } else {
                    first = upper.indexOfFirst { !isBlank(it) }
                    last = upper.indexOfLast(::isGutterLine)
                }
                if (first >= 0 && last >= 0 && first <= last &&
                    !(dashed.isEmpty() && upper.subList(last + 1, upper.size).all(::isBlank))
                ) {
                    before = upper.subList(0, first)
                    code = upper.subList(first, last + 1)
                    // The dashed line ends a block, as a blank line does.
                    after = upper.subList(last + 1, upper.size) + (if (dashed.isEmpty()) emptyList() else listOf("")) + lower
                } else if (dashed.isNotEmpty()) {
                    code = upper
                    after = lower
                } else {
                    // A gutter right above the choices marks the question, not code.
                    after = lines
                }
            }

            // Above the code: the title, then lines that say what it is.
            for ((number, block) in blocks(before).map(::ungutter).withIndex()) {
                if (number == 0) {
                    parts += title(block[0])
                    if (block.size > 1) parts += Part.Text(join(block.drop(1), width, prose = true))
                } else {
                    parts += Part.Text(join(block, width, prose = true))
                }
            }
            val trimmedCode = ungutter(trimBlank(code))
            if (trimmedCode.isNotEmpty()) parts += Part.Code(codeLines(trimmedCode))

            // Below it: words, and the question right above the choices.
            val rest = blocks(after).map(::ungutter).toMutableList()
            val question = rest.removeLastOrNull()
            if (dashed.isEmpty() && before.isEmpty() && rest.isNotEmpty() && rest[0].size == 1 && isHeading(rest[0][0])) {
                // "Review your answers", "Accessing workspace:": a heading over the rest.
                parts += title(rest[0][0])
                rest.removeAt(0)
            }
            for (block in rest) parts += Part.Text(join(block, width, prose = true))
            if (question != null) {
                if (question.any(::isListLine)) {
                    // A list ("● Which platforms…? → Android") keeps its lines.
                    parts += Part.Text(question.joinToString("\n") { AgentText.trimSpaces(it) })
                } else {
                    parts += Part.Question(join(question, width, prose = true))
                }
            }
            return parts
        }

        // ---- Choices ----

        private data class ChoiceStart(
            val number: Int?,
            val marked: Boolean,
            /** Where the line's marker or digit stands. */
            val indent: Int,
            /** Where its label starts: lines indented this far belong to it. */
            val labelColumn: Int,
            val label: String,
            val checked: Boolean?,
            val apart: Boolean,
        )

        /** A choice being read, with the lines under it so far. */
        private class OpenChoice(val start: ChoiceStart) {
            val lines = ArrayList<String>()
        }

        private val BOXES = listOf("[ ] " to false, "[✔] " to true, "[✓] " to true, "[x] " to true, "[X] " to true)

        /** `❯ 1. Yes`, `  2. [✔] Android`. */
        private fun choiceStart(line: String): ChoiceStart? {
            val characters = AgentText.characters(line)
            var index = 0
            while (index < characters.size && characters[index] == " ") index += 1
            val indent = index
            var marked = false
            if (index < characters.size && characters[index] == "❯") {
                marked = true
                index += 1
                while (index < characters.size && characters[index] == " ") index += 1
            }
            val digitsStart = index
            while (index < characters.size && characters[index].length == 1 && characters[index][0] in '0'..'9') index += 1
            if (index == digitsStart || index - digitsStart > 2 ||
                index + 1 >= characters.size || characters[index] != "." || characters[index + 1] != " "
            ) {
                return null
            }
            val number = characters.subList(digitsStart, index).joinToString("").toInt()
            index += 2
            var label = characters.subList(index, characters.size).joinToString("")
            var checked: Boolean? = null
            for ((box, value) in BOXES) {
                val after = AgentText.prefixEnd(label, box)
                if (after < 0) continue
                checked = value
                label = label.substring(after)
                index += AgentText.characters(box).size
                break
            }
            return ChoiceStart(number, marked, indent, labelColumn = index, label = label, checked = checked, apart = false)
        }

        private val HINT = Regex(""" \(((?:shift|ctrl|alt|option|cmd|meta)\+[a-z0-9]+|esc|tab|enter|space)\)$""")

        private fun makeChoice(start: ChoiceStart, continuation: List<String>, width: Int?, setApart: Boolean, position: Int): Choice {
            // A label the terminal wrapped goes on under itself; anything after
            // that is the option's description.
            val labelLines = arrayListOf(start.label)
            var lastFull = isFull(" ".repeat(start.labelColumn) + start.label, continuation.firstOrNull(), width)
            val detailLines = ArrayList<String>()
            for ((offset, line) in continuation.withIndex()) {
                if (detailLines.isEmpty() && lastFull) {
                    labelLines += AgentText.trimSpaces(line)
                    lastFull = isFull(line, continuation.getOrNull(offset + 1), width)
                } else {
                    detailLines += line
                }
            }
            var label = labelLines.joinToString(" ")
            var hint: String? = null
            HINT.find(label)?.let { match ->
                hint = match.value.substring(2, match.value.length - 1)
                label = label.removeRange(match.range)
            }
            var note: String? = null
            val dot = AgentText.indexOf(label, " · ")
            if (dot >= 0) {
                note = label.substring(dot + " · ".length)
                label = label.substring(0, dot)
            }
            val detail = if (detailLines.isEmpty()) null else join(detailLines, width, prose = true)
            return Choice(
                key = start.number?.toString(), label = label, note = note, hint = hint, detail = detail,
                marked = start.marked, checked = start.checked, setApart = setApart, position = position,
            )
        }

        // ---- Lines ----

        private val TITLE_GAP = Regex(" {3,}")

        private fun title(line: String): Part {
            // Claude Code puts a hint at the far end of some titles
            // ("Fetch · from the web-fetch agent      ctrl+x r to report unwanted prompt").
            val trimmed = AgentText.trimSpaces(line)
            val gap = TITLE_GAP.find(trimmed) ?: return Part.Title(trimmed, null)
            return Part.Title(trimmed.substring(0, gap.range.first), trimmed.substring(gap.range.last + 1))
        }

        private fun codeLines(lines: List<String>): List<CodeLine> {
            val indent = lines.filter { AgentText.trimSpaces(it).isNotEmpty() }.minOfOrNull(::indentation) ?: 0
            return lines.map { line ->
                // The indent is spaces that stand alone, one character each; a blank
                // line is spaces and tabs only. Either way a unit is a character here.
                val text = if (line.length >= indent) line.substring(indent) else AgentText.trimSpaces(line)
                // A diff line: its number, then - or +.
                when (diffMark(line)) {
                    '-' -> CodeLine.Removed(text)
                    '+' -> CodeLine.Added(text)
                    else -> CodeLine.Plain(text)
                }
            }
        }

        /**
         * The mark after a diff line's number: `-` or `+` where the line reads
         * `^\s*\d+ -` or `^\s*\d+ \+`, with ICU's `\s` and `\d`; otherwise null.
         */
        private fun diffMark(line: String): Char? {
            var index = 0
            while (index < line.length && isPatternSpace(line[index])) index += 1
            val digits = index
            while (index < line.length && Character.isDigit(line[index])) index += 1
            if (index == digits || index + 1 >= line.length || line[index] != ' ') return null
            return line[index + 1].takeIf { it == '-' || it == '+' }
        }

        /** ICU's `\s`: `[\t\n\f\r\p{Z}]`. */
        private fun isPatternSpace(ch: Char): Boolean =
            ch == '\t' || ch == '\n' || ch == '\u000C' || ch == '\r' || Character.isSpaceChar(ch)

        /**
         * Lines joined again where the terminal wrapped them. Prose joins every
         * line of a block except one that starts a list item; a key hint line
         * joins only lines the terminal filled.
         */
        private fun join(lines: List<String>, width: Int?, prose: Boolean): String {
            val out = StringBuilder()
            for ((index, raw) in lines.withIndex()) {
                val line = AgentText.trimSpaces(raw)
                if (index == 0) {
                    out.append(line)
                    continue
                }
                val wrapped = if (prose) !isListLine(raw) else isFull(lines[index - 1], raw, width)
                out.append(if (wrapped) " " else "\n").append(line)
            }
            return out.toString()
        }

        /**
         * Whether the terminal moved to a new line because this one was full:
         * the next line's first word would not have fitted.
         */
        private fun isFull(line: String, next: String?, width: Int?): Boolean {
            if (width == null || next == null) return false
            val word = AgentText.trimSpaces(next).takeWhile { !AgentText.isWhitespace(it) }
            if (word.isEmpty()) return false
            return count(line) + 1 + count(word) > width
        }

        private fun blocks(lines: List<String>): List<List<String>> {
            val out = ArrayList<List<String>>()
            var block = ArrayList<String>()
            for (line in lines) {
                if (AgentText.trimSpaces(line).isEmpty()) {
                    if (block.isNotEmpty()) out += block
                    block = ArrayList()
                } else {
                    block += line
                }
            }
            if (block.isNotEmpty()) out += block
            return out
        }

        private fun trimBlank(lines: List<String>): List<String> =
            lines.dropLastWhile { AgentText.trimSpaces(it).isEmpty() }.dropWhile { AgentText.trimSpaces(it).isEmpty() }

        /** How many spaces start the line, each a character of its own. */
        private fun indentation(line: String): Int {
            var count = 0
            while (count < line.length && line[count] == ' ' && AgentText.isBoundary(line, count + 1)) count += 1
            return count
        }

        /** Characters, as Swift counts them. */
        private fun count(text: String): Int = AgentText.characters(text).size

        private fun isBlank(line: String): Boolean = AgentText.trimSpaces(line).isEmpty()

        /**
         * A line of what a dialog asks about, as older versions draw it: a
         * diff's numbered line (`  12 -  let …`, `  1 hi`) or a gutter line
         * (`│ …`). Swift's `^\s*(\d+( |$)|│)`, with ICU's `\s` and `\d`.
         */
        private fun isCodeLine(line: String): Boolean {
            var index = 0
            while (index < line.length && isPatternSpace(line[index])) index += 1
            if (index < line.length && line[index] == '│') return true
            val digits = index
            while (index < line.length && Character.isDigit(line[index])) index += 1
            return index > digits && (index == line.length || line[index] == ' ')
        }

        private fun isGutterLine(line: String): Boolean = AgentText.hasPrefix(AgentText.trimSpaces(line), "│")

        /**
         * The lines without the gutter (`│ `) the terminal draws down their
         * left side, when every line has it; the native card draws a block instead.
         */
        private fun ungutter(lines: List<String>): List<String> {
            val filled = lines.filter { !isBlank(it) }
            if (filled.isEmpty() || !filled.all(::isGutterLine)) return lines
            return lines.map { line ->
                val bar = AgentText.firstIndex(line, '│')
                if (bar < 0) return@map line
                var rest = line.substring(bar + 1)
                if (rest.startsWith(" ") && AgentText.isBoundary(rest, 1)) rest = rest.substring(1)
                line.substring(0, bar) + rest
            }
        }

        private fun isDashed(line: String): Boolean =
            AgentScreenText.isSeparatorLine(line) && !AgentScreenText.isRuleLine(line)

        private fun isTabs(line: String): Boolean =
            AgentText.contains(line, "☐") || AgentText.contains(line, "☒") || AgentText.contains(line, "✔ Submit")

        private val LIST_MARKS = listOf("●", "•", "→", "⚠", "- ", "* ", "↳")

        private fun isListLine(line: String): Boolean {
            val trimmed = AgentText.trimSpaces(line)
            return LIST_MARKS.any { AgentText.hasPrefix(trimmed, it) }
        }

        /** A short line that heads what follows: "Review your answers". */
        private fun isHeading(line: String): Boolean {
            val trimmed = AgentText.trimSpaces(line)
            val words = AgentText.split(trimmed, ' ')
            if (words.isEmpty() || words.size > 6) return false
            val last = AgentText.last(trimmed)
            return last.isNotEmpty() && last != "." && last != "?" && last != "!"
        }
    }
}

/**
 * A blocked agent's dialog: its text as the terminal card shows it, and its
 * native layout when it has one.
 */
data class AgentDialogRead(val text: String, val layout: AgentDialogLayout?)
