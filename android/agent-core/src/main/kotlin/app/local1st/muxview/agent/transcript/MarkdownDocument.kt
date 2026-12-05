package app.local1st.muxview.agent.transcript

/**
 * Block structure of an agent's Markdown answer. Inline markup stays in the
 * block text; [MarkdownInline] splits it into styled runs. Mirrors
 * `MarkdownDocument` on iOS, which the transcript and the Markdown viewer share.
 */
sealed interface MarkdownBlock {
    sealed interface Marker {
        data object Bullet : Marker

        data class Ordered(val number: String) : Marker

        /** A GitHub task item; [line] is the zero-based source line. */
        data class Task(val checked: Boolean, val line: Int) : Marker
    }

    data class Heading(val level: Int, val text: String) : MarkdownBlock

    data class Paragraph(val text: String) : MarkdownBlock

    data class ListItem(val depth: Int, val marker: Marker, val text: String) : MarkdownBlock

    data class Code(val language: String?, val text: String) : MarkdownBlock

    data class Quote(val text: String) : MarkdownBlock

    data object Rule : MarkdownBlock

    data class Table(val header: List<String>, val rows: List<List<String>>) : MarkdownBlock
}

object MarkdownDocument {
    fun parse(source: String): List<MarkdownBlock> {
        val lines = splitLines(source)
        val blocks = ArrayList<MarkdownBlock>()
        val paragraph = ArrayList<String>()
        val quote = ArrayList<String>()

        fun flush() {
            if (paragraph.isNotEmpty()) {
                blocks += MarkdownBlock.Paragraph(paragraph.joinToString(" "))
                paragraph.clear()
            }
            if (quote.isNotEmpty()) {
                blocks += MarkdownBlock.Quote(quote.joinToString(" "))
                quote.clear()
            }
        }

        var index = 0
        while (index < lines.size) {
            val raw = lines[index]
            val trimmed = raw.trim(' ', '\t')

            val fence = fenceMarker(trimmed)
            if (fence != null) {
                flush()
                val language = trimmed.drop(fence.length).trim(' ', '\t')
                val body = ArrayList<String>()
                index++
                while (index < lines.size) {
                    val candidate = lines[index].trim(' ', '\t')
                    if (candidate.startsWith(fence) && candidate.all { it == fence[0] }) break
                    body += lines[index]
                    index++
                }
                blocks += MarkdownBlock.Code(language.ifEmpty { null }, body.joinToString("\n"))
                index++
                continue
            }

            if (trimmed.isEmpty()) {
                flush()
                index++
                continue
            }

            val heading = heading(trimmed)
            if (heading != null) {
                flush()
                blocks += heading
                index++
                continue
            }

            if (isRule(trimmed)) {
                flush()
                blocks += MarkdownBlock.Rule
                index++
                continue
            }

            if (trimmed.startsWith(">")) {
                if (paragraph.isNotEmpty()) flush()
                quote += trimmed.drop(1).trim(' ', '\t')
                index++
                continue
            }

            if (trimmed.startsWith("|") && index + 1 < lines.size && isTableDivider(lines[index + 1])) {
                flush()
                val header = tableCells(trimmed)
                val rows = ArrayList<List<String>>()
                index += 2
                while (index < lines.size) {
                    val row = lines[index].trim(' ', '\t')
                    if (!row.startsWith("|")) break
                    rows += tableCells(row)
                    index++
                }
                blocks += MarkdownBlock.Table(header, rows)
                continue
            }

            val item = listItem(raw, index)
            if (item != null) {
                flush()
                blocks += item
                index++
                continue
            }

            if (quote.isNotEmpty()) flush()
            // A wrapped line under a list item belongs to that item.
            val last = blocks.lastOrNull()
            if (paragraph.isEmpty() && (raw.startsWith(" ") || raw.startsWith("\t")) && last is MarkdownBlock.ListItem &&
                index > 0 && lines[index - 1].isNotBlank()
            ) {
                blocks[blocks.size - 1] = last.copy(text = last.text + " " + trimmed)
            } else {
                paragraph += trimmed
            }
            index++
        }
        flush()
        return blocks
    }

    private fun splitLines(source: String): List<String> = source.replace("\r\n", "\n").split("\n")

    private fun fenceMarker(trimmed: String): String? = listOf("```", "~~~").firstOrNull { trimmed.startsWith(it) }

    private fun heading(trimmed: String): MarkdownBlock.Heading? {
        val hashes = trimmed.takeWhile { it == '#' }.length
        if (hashes !in 1..6) return null
        val rest = trimmed.drop(hashes)
        if (rest.isNotEmpty() && rest[0] != ' ') return null
        // Closing hashes ("## Title ##") are decoration.
        val text = rest.trim(' ', '\t').trimEnd('#').trim(' ', '\t')
        return MarkdownBlock.Heading(hashes, text)
    }

    private fun isRule(trimmed: String): Boolean {
        val compact = trimmed.filter { it != ' ' }
        if (compact.length < 3 || compact[0] !in "-*_") return false
        return compact.all { it == compact[0] }
    }

    private fun isTableDivider(line: String): Boolean {
        val trimmed = line.trim(' ', '\t')
        if ('-' !in trimmed || '|' !in trimmed) return false
        return trimmed.all { it in "|-: " }
    }

    private fun tableCells(row: String): List<String> {
        var body = row
        if (body.startsWith("|")) body = body.drop(1)
        if (body.endsWith("|")) body = body.dropLast(1)
        return body.split("|").map { it.trim(' ', '\t') }
    }

    private fun listItem(raw: String, line: Int): MarkdownBlock.ListItem? {
        var columns = 0
        var start = 0
        while (start < raw.length && (raw[start] == ' ' || raw[start] == '\t')) {
            columns += if (raw[start] == '\t') 4 else 1
            start++
        }
        val rest = raw.substring(start)
        val depth = columns / 2
        if (rest.length >= 2 && rest[0] in "-*+" && rest[1] == ' ') {
            val text = rest.drop(2).trim(' ', '\t')
            for ((box, checked) in listOf("[ ]" to false, "[x]" to true, "[X]" to true)) {
                if (!text.startsWith(box)) continue
                val label = text.drop(box.length)
                if (label.isNotEmpty() && label[0] != ' ') continue
                return MarkdownBlock.ListItem(depth, MarkdownBlock.Marker.Task(checked, line), label.trim(' ', '\t'))
            }
            return MarkdownBlock.ListItem(depth, MarkdownBlock.Marker.Bullet, text)
        }
        val digits = rest.takeWhile { it.isDigit() }
        if (digits.isEmpty() || digits.length > 9) return null
        val after = rest.drop(digits.length)
        if (after.length < 2 || (after[0] != '.' && after[0] != ')') || after[1] != ' ') return null
        return MarkdownBlock.ListItem(depth, MarkdownBlock.Marker.Ordered("$digits."), after.drop(2).trim(' ', '\t'))
    }
}

/**
 * Bold, italic, code, strikethrough and links inside one block, as runs of
 * plain text with their styles. Covers what agents write: `**strong**`,
 * `__strong__`, `*em*`, `_em_` (not inside a word, so snake_case stays),
 * `~~struck~~`, `` `code` ``, `[text](url)`, `![alt](src)` (its alt text),
 * `<https://…>` and backslash escapes. Unclosed markers stay as written.
 */
object MarkdownInline {
    data class Run(
        val text: String,
        val strong: Boolean = false,
        val emphasis: Boolean = false,
        val code: Boolean = false,
        val strike: Boolean = false,
        /** The link's target; the screen makes only web and mail links tappable. */
        val link: String? = null,
    )

    private data class Style(
        val strong: Boolean = false,
        val emphasis: Boolean = false,
        val strike: Boolean = false,
        val link: String? = null,
    )

    fun runs(text: String): List<Run> {
        val out = ArrayList<Run>()
        parse(text, Style(), out)
        // Neighbours with the same style read as one run.
        val merged = ArrayList<Run>(out.size)
        for (run in out) {
            val last = merged.lastOrNull()
            if (last != null && last.copy(text = "") == run.copy(text = "")) {
                merged[merged.size - 1] = last.copy(text = last.text + run.text)
            } else if (run.text.isNotEmpty()) {
                merged += run
            }
        }
        return merged
    }

    /** True for a target the screen may open: a web page or a mail address. */
    fun isOpenable(link: String): Boolean {
        val scheme = link.substringBefore(':', "").lowercase()
        return scheme == "http" || scheme == "https" || scheme == "mailto"
    }

    private fun parse(text: String, style: Style, out: MutableList<Run>) {
        val plain = StringBuilder()
        fun emit(run: Run) {
            if (plain.isNotEmpty()) {
                out += Run(plain.toString(), style.strong, style.emphasis, strike = style.strike, link = style.link)
                plain.clear()
            }
            out += run
        }
        fun emitPlain() {
            if (plain.isNotEmpty()) {
                out += Run(plain.toString(), style.strong, style.emphasis, strike = style.strike, link = style.link)
                plain.clear()
            }
        }

        var i = 0
        while (i < text.length) {
            val c = text[i]
            // A backslash keeps the punctuation after it as written.
            if (c == '\\' && i + 1 < text.length && text[i + 1].isAsciiPunctuation()) {
                plain.append(text[i + 1])
                i += 2
                continue
            }
            if (c == '`') {
                val ticks = text.countRun(i, '`')
                val close = findTicks(text, i + ticks, ticks)
                if (close >= 0) {
                    var body = text.substring(i + ticks, close).replace('\n', ' ')
                    if (body.length >= 2 && body.startsWith(" ") && body.endsWith(" ") && body.isNotBlank()) {
                        body = body.substring(1, body.length - 1)
                    }
                    emit(Run(body, style.strong, style.emphasis, code = true, strike = style.strike, link = style.link))
                    i = close + ticks
                } else {
                    plain.append(text, i, i + ticks)
                    i += ticks
                }
                continue
            }
            if (c == '<' && style.link == null) {
                val end = text.indexOf('>', i + 1)
                if (end > 0) {
                    val target = text.substring(i + 1, end)
                    if (' ' !in target && isOpenable(target)) {
                        emit(Run(target, style.strong, style.emphasis, strike = style.strike, link = target))
                        i = end + 1
                        continue
                    }
                }
            }
            if ((c == '[' || (c == '!' && text.getOrNull(i + 1) == '[')) && style.link == null) {
                val open = if (c == '!') i + 1 else i
                val link = link(text, open)
                if (link != null) {
                    emitPlain()
                    if (c == '!') {
                        // An image reads as its alt text.
                        parse(link.label, style, out)
                    } else {
                        parse(link.label, style.copy(link = link.target), out)
                    }
                    i = link.end
                    continue
                }
            }
            if (c == '*' || c == '_' || c == '~') {
                val run = text.countRun(i, c)
                val span = emphasis(text, i, c, run)
                if (span != null) {
                    emitPlain()
                    val inner = text.substring(i + span.width, span.close)
                    val next = when {
                        c == '~' -> style.copy(strike = true)
                        span.width >= 3 -> style.copy(strong = true, emphasis = true)
                        span.width == 2 -> style.copy(strong = true)
                        else -> style.copy(emphasis = true)
                    }
                    parse(inner, next, out)
                    i = span.close + span.width
                    continue
                }
                plain.append(text, i, i + run)
                i += run
                continue
            }
            plain.append(c)
            i++
        }
        emitPlain()
    }

    private class Link(val label: String, val target: String, val end: Int)

    /** `[label](target "title")` starting at the `[`; null when it is not one. */
    private fun link(text: String, open: Int): Link? {
        var depth = 0
        var i = open
        var close = -1
        while (i < text.length) {
            when (text[i]) {
                '\\' -> i++
                '[' -> depth++
                ']' -> {
                    depth--
                    if (depth == 0) {
                        close = i
                        break
                    }
                }
            }
            i++
        }
        if (close < 0 || text.getOrNull(close + 1) != '(') return null
        var parens = 0
        var j = close + 2
        var end = -1
        while (j < text.length) {
            when (text[j]) {
                '\\' -> j++
                '(' -> parens++
                ')' -> {
                    if (parens == 0) {
                        end = j
                        break
                    }
                    parens--
                }
                '\n' -> return null
            }
            j++
        }
        if (end < 0) return null
        var target = text.substring(close + 2, end).trim()
        // An optional title after the target: `(url "title")`.
        val space = target.indexOf(' ')
        if (space > 0) target = target.substring(0, space)
        if (target.startsWith("<") && target.endsWith(">")) target = target.substring(1, target.length - 1)
        return Link(text.substring(open + 1, close), target, end + 1)
    }

    private class Span(val width: Int, val close: Int)

    /**
     * The closing run for the marker run of [count] [marker]s at [start].
     * `~` needs two; `_` never opens or closes inside a word.
     */
    private fun emphasis(text: String, start: Int, marker: Char, count: Int): Span? {
        val width = when {
            marker == '~' -> if (count == 2) 2 else return null
            else -> minOf(count, 3)
        }
        val after = text.getOrNull(start + count) ?: return null
        if (after.isWhitespace()) return null
        if (marker == '_' && text.getOrNull(start - 1)?.isLetterOrDigit() == true) return null
        var i = start + count
        while (i < text.length) {
            val c = text[i]
            if (c == '\\') {
                i += 2
                continue
            }
            if (c == '`') {
                // Markers inside a code span don't count.
                val ticks = text.countRun(i, '`')
                val close = findTicks(text, i + ticks, ticks)
                i = if (close >= 0) close + ticks else i + ticks
                continue
            }
            if (c == marker) {
                val run = text.countRun(i, marker)
                val before = text[i - 1]
                val next = text.getOrNull(i + run)
                // Only a run as long as the opening one closes it, so
                // `*a **b** c*` keeps its inner strong words.
                val closes = run == width && !before.isWhitespace() &&
                    !(marker == '_' && next?.isLetterOrDigit() == true)
                if (closes) return Span(width, i)
                i += run
                continue
            }
            i++
        }
        return null
    }

    private fun findTicks(text: String, from: Int, ticks: Int): Int {
        var i = from
        while (i < text.length) {
            if (text[i] == '`') {
                val run = text.countRun(i, '`')
                if (run == ticks) return i
                i += run
            } else {
                i++
            }
        }
        return -1
    }

    private fun String.countRun(start: Int, c: Char): Int {
        var i = start
        while (i < length && this[i] == c) i++
        return i - start
    }

    private fun Char.isAsciiPunctuation(): Boolean = this in "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"
}
