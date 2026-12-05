package app.local1st.muxview.agent

/**
 * Grok Build's own screens (1.0.92), as `herdr agent read --source visible`
 * prints them. The Swift original is `apple/Sources/MuxviewCore/Agents/GrokScreens.swift`.
 *
 * The input box is a rounded frame over a line of key hints, with the model
 * and the permission mode set into its bottom edge:
 *
 *     ╭──────────────────────────────╮
 *     │ ❯ what was typed             │
 *     ╰──── Grok 4.7 (high) · always-approve ─╯
 *     Shift+Tab:mode  │  Ctrl+x:shortcuts
 *
 * While Grok works, a line over the box shows what it does, with a braille
 * spinner and a `[stop]` chip at its end. A permission request or a question
 * replaces the box with a list of choices in a `┃` gutter, each with the key
 * that picks it (`2 (●) Yes, proceed`). The first run in a folder asks
 * whether to trust it (`Yes, proceed  y`), which Herdr reads as idle: a
 * message typed then would answer it, and one starting with `n` would quit
 * Grok.
 */
object GrokScreens {
    /**
     * The box, from a screen read with `--format ansi`; null when it is not on
     * screen (a dialog replaced it).
     */
    fun inputBox(ansiScreen: String): ClaudeInputBox? {
        val rows = ansiScreen.split('\n').map(::StyledLine)
        val lines = rows.map { it.plain }
        if (dialog(lines) != null) return null
        val (top, bottom) = box(lines) ?: return null
        val inside = rows.subList(top + 1, bottom)
        val first = inside.firstOrNull() ?: return null
        val mark = first.plain.indexOf('❯')
        if (mark < 0) return null
        var start = mark + 1
        if (start < first.plain.length && first.plain[start] == ' ') start++
        val texts = ArrayList<String>()
        for (row in inside) {
            var characters = row.plain
            val open = characters.indexOf('│')
            if (open < 0) return null
            val close = characters.lastIndexOf('│')
            if (close > open) characters = characters.substring(0, close)
            val from = maxOf(open + 1, start)
            texts += trimmingTrailing(if (from < characters.length) characters.substring(from) else "")
        }
        while (texts.isNotEmpty() && texts.last().isBlank()) texts.removeAt(texts.size - 1)
        if (texts.isEmpty() || (texts.size == 1 && first.isFaintOnly(start))) return ClaudeInputBox("", 1)
        return ClaudeInputBox(texts.joinToString("\n"), texts.size)
    }

    /**
     * The line over the box while Grok works, without its spinner and its
     * chips: "Waiting for response… 2.5s", then the turn's time and tokens
     * ("2.5s ⇣1.33k"). A question or a permission request shows `◆` in the
     * spinner's place. Null when none shows.
     */
    fun activity(screen: String): ClaudeScreens.Activity? {
        val lines = plainLines(screen)
        // Over the box, or over the choices that replaced it.
        val end = box(lines)?.first ?: lines.indexOfFirst(::isGutter).takeIf { it >= 0 } ?: lines.size
        for (index in (end - 1) downTo maxOf(0, end - 12)) {
            var trimmed = lines[index].trim()
            val mark = trimmed.firstOrNull() ?: continue
            if (!(isSpinner(mark) || mark == '◆') || !trimmed.endsWith("[stop]")) continue
            trimmed = trimmed.drop(1).trim()
            // The chips at the end: `[↓]`, `[stop]`.
            while (trimmed.endsWith("]")) {
                val open = trimmed.lastIndexOf('[')
                if (open < 0) break
                trimmed = trimmed.substring(0, open).trim()
            }
            val parts = trimmed.split("   ").map { it.trim() }.filter { it.isNotEmpty() }
            val verb = parts.firstOrNull() ?: continue
            val rest = parts.drop(1).joinToString(" ")
            return ClaudeScreens.Activity(
                verb = verb,
                elapsed = null,
                details = emptyList(),
                notes = emptyList(),
                trailing = rest.ifEmpty { null },
            )
        }
        return null
    }

    /**
     * What Grok shows with its box besides what was typed: the model and the
     * mode on the box's edge, and the key hints under it. Null when the box is
     * not on screen.
     */
    fun statusLines(screen: String): List<String>? {
        val lines = plainLines(screen)
        if (dialog(lines) != null) return null
        val (_, bottom) = box(lines) ?: return null
        val shown = ArrayList<String>()
        val edge = lines[bottom].trim { it == ' ' || it == '╰' || it == '╯' || it == '─' }
        if (edge.isNotEmpty()) shown += edge
        shown += lines.subList(bottom + 1, lines.size).map { it.trim() }.filter { it.isNotEmpty() }
        return shown
    }

    /**
     * What the box's bottom edge says the session runs: "Grok 4.7 (high) ·
     * always-approve". [mode] by `--permission-mode`'s names: Grok's Normal (no
     * mode on the edge) is `default`, Auto-review `auto`, Always-Approve
     * `bypassPermissions`.
     */
    data class Look(val model: String, val effort: String?, val mode: String)

    /** The edge's model, effort and mode; null when the box is not on screen. */
    fun look(screen: String): Look? {
        val lines = plainLines(screen)
        if (dialog(lines) != null) return null
        val (_, bottom) = box(lines) ?: return null
        val edge = lines[bottom].trim { it == ' ' || it == '╰' || it == '╯' || it == '─' }
        val parts = edge.split(" · ")
        val first = parts.firstOrNull()?.takeIf { it.isNotEmpty() } ?: return null
        var model = first
        var effort: String? = null
        val open = first.lastIndexOf('(')
        if (first.endsWith(")") && open >= 0) {
            model = first.substring(0, open).trim()
            effort = first.substring(open + 1, first.length - 1).lowercase()
        }
        return Look(model, effort, mode(parts.drop(1).joinToString(" · ").lowercase()))
    }

    /** A mode as the edge names it, by `--permission-mode`'s names. */
    internal fun mode(shown: String): String = when (shown) {
        "" -> "default"
        "always-approve" -> AgentStartOptions.BYPASS_MODE
        "auto-review" -> "auto"
        "accept-edits" -> "acceptEdits"
        else -> shown
    }

    /**
     * One of Grok's lists over its box, what `/model` and `/effort` open: its
     * rows between two rules (the first ends in their count), the one under
     * `❯` the cursor, the current one marked "(current)" or "(active)".
     * [command] is what the box holds meanwhile ("/model <model> [window]
     * [effort]", then "/model Grok 4.6" once a model is picked).
     */
    data class Picker(val command: String, val rows: List<Row>, val cursor: Int?) {
        /** [mark]: the agent's word for the current row, "(current)" or "(active)". */
        data class Row(val label: String, val mark: String? = null) {
            val isCurrent: Boolean get() = mark != null
        }

        /** What the rows are: context windows ("256k", "500k"), efforts, or models. */
        val choice: AgentLiveChoice
            get() {
                if (command.startsWith("/effort")) return AgentLiveChoice.EFFORT
                val parts = command.split(' ').filter { it.isNotEmpty() }
                if (parts.firstOrNull() != "/model" || parts.size <= 1 || command.contains('<')) return AgentLiveChoice.MODEL
                val windows = rows.all { row ->
                    val first = row.label.split(' ').firstOrNull { it.isNotEmpty() } ?: return@all false
                    first.length > 1 && first.last() in "kKmM" && first.dropLast(1).all { it.isDigit() || it == '.' }
                }
                return if (windows) AgentLiveChoice.WINDOW else AgentLiveChoice.EFFORT
            }
    }

    fun picker(screen: String): Picker? {
        val lines = plainLines(screen)
        val (top, _) = box(lines) ?: return null
        if (top < 2) return null
        val inside = lines[top + 1].trim()
        if (!inside.startsWith("│")) return null
        var command = inside.drop(1).trim()
        if (command.endsWith("│")) command = command.dropLast(1).trim()
        if (command.startsWith("❯")) command = command.drop(1).trim()
        if (!command.startsWith("/")) return null
        // The closing rule right over the box, the opening one (ending in the count) above the rows.
        if (!isRule(lines[top - 1])) return null
        var start = top - 2
        while (start >= 0 && !isRule(lines[start])) start--
        if (start < 0 || start >= top - 2) return null
        val rows = lines.subList(start + 1, top - 1)
        val cursorLine = rows.indexOfFirst { it.trim().startsWith("❯") }
        if (cursorLine < 0) return null
        val mark = rows[cursorLine].indexOf('❯')
        val texts = rows.map { line -> if (mark + 2 < line.length) trimmingTrailing(line.substring(mark + 2)) else "" }
        // The labels are padded to one width, so a row's description starts
        // where the others' do, even after a mark that leaves one space.
        val column = descriptionColumn(texts)
        val parsed = texts.map { text ->
            var label = text
            if (column != null && text.length > column && text[column - 1] == ' ') label = text.substring(0, column)
            label = label.trim()
            var found: String? = null
            for (word in listOf("(current)", "(active)")) {
                if (label.endsWith(word)) {
                    found = word
                    label = label.dropLast(word.length).trim()
                }
            }
            Picker.Row(label, found)
        }
        if (parsed.isEmpty() || parsed.any { it.label.isEmpty() }) return null
        return Picker(command, parsed, cursorLine)
    }

    /**
     * Where the rows' descriptions start: the first word after a gap of two
     * spaces or more, the same in most rows (the leftmost on a tie).
     */
    internal fun descriptionColumn(texts: List<String>): Int? {
        val columns = HashMap<Int, Int>()
        for (text in texts) {
            for (index in 2 until text.length) {
                if (text[index] != ' ' && text[index - 1] == ' ' && text[index - 2] == ' ') {
                    columns[index] = (columns[index] ?: 0) + 1
                    break
                }
            }
        }
        return columns.entries.maxWithOrNull(compareBy<Map.Entry<Int, Int>> { it.value }.thenByDescending { it.key })?.key
    }

    internal fun isRule(line: String): Boolean {
        val marks = line.filter { it != ' ' }
        // The opening rule ends in the count of rows: "────4─".
        return marks.length >= 20 && marks.first() == '─' && marks.all { it == '─' || it.isDigit() }
    }

    /**
     * The question Grok waits at, as its terminal draws it: the trust question
     * of a first run in a folder, or the choices in their gutter, with the key
     * hints under them. Null when none is up.
     */
    fun dialog(screen: String): String? = dialog(plainLines(screen))

    internal fun dialog(lines: List<String>): String? {
        val ask = lines.indexOfLast { it.contains(TRUST_QUESTION) }
        if (ask >= 0) {
            var end = ask
            for (index in ask until lines.size) {
                if (lines[index].isBlank()) continue
                end = index
                if (trustKey(lines[index]) == "n") break
            }
            // Centred on the screen; the lines keep their own spacing.
            return tidy(lines.subList(ask, end + 1).map { it.trim() })
        }
        val last = lines.indexOfLast(::isGutter)
        if (last < 0) return null
        var first = last
        while (first > 0 && isGutter(lines[first - 1])) first--
        val block = lines.subList(first, last + 1).map { line ->
            val text = line.trim().drop(1)
            if (text.startsWith("  ")) text.drop(2) else text.trim()
        }.toMutableList()
        if (block.none { choiceKey(it) != null }) return null
        // The key hints under the choices ("2/4:select  │  Tab:next option").
        val hints = lines.subList(last + 1, lines.size).firstOrNull { it.isNotBlank() }
        if (hints != null && (hints.contains(":select") || hints.contains(":dismiss") || hints.contains(":cancel"))) {
            block += ""
            block += hints.trim()
        }
        return tidy(block)
    }

    /**
     * The keys that pick a dialog's choices, in its order: the digit or letter
     * before a choice (`2 (●) Yes, proceed`), or the letter after one in the
     * trust question (`Yes, proceed  y`).
     */
    fun choiceKeys(dialog: String): List<String> {
        val keys = ArrayList<String>()
        val trust = dialog.contains(TRUST_QUESTION)
        for (line in AgentText.lines(dialog)) {
            val key = (if (trust) trustKey(line) else choiceKey(line)) ?: continue
            if (key !in keys) keys += key
        }
        return keys
    }

    internal const val TRUST_QUESTION = "Do you trust the contents of this directory?"

    /** `y` in "Yes, proceed                 y". */
    internal fun trustKey(line: String): String? {
        val trimmed = line.trim()
        val key = trimmed.lastOrNull() ?: return null
        if (!key.isLetter() || !key.isLowerCase() || !trimmed.dropLast(1).endsWith("  ")) return null
        return key.toString()
    }

    /** `2` in "2 (●) Yes, proceed"; null for a choice without a key. */
    internal fun choiceKey(line: String): String? {
        val words = line.trim().split(' ').filter { it.isNotEmpty() }
        if (words.size < 2 || words[0].length != 1) return null
        val key = words[0][0]
        if (!(key.isDigit() || key.isLowerCase()) || (words[1] != "(●)" && words[1] != "(○)")) return null
        return key.toString()
    }

    private fun isGutter(line: String): Boolean = line.trim().startsWith("┃")

    /** The box's top and bottom edges, the last ones on the screen. */
    internal fun box(lines: List<String>): Pair<Int, Int>? {
        val bottom = lines.indexOfLast { it.trim().startsWith("╰─") }
        if (bottom < 0) return null
        val top = lines.subList(0, bottom).indexOfLast { it.trim().startsWith("╭─") }
        if (top < 0 || bottom - top <= 1) return null
        if (!lines.subList(top + 1, bottom).all { it.trim().startsWith("│") }) return null
        return top to bottom
    }

    internal fun isSpinner(char: Char): Boolean = char.code in 0x2801..0x28FF

    private fun tidy(lines: List<String>): String {
        val kept = ArrayList<String>()
        for (line in lines.map(::trimmingTrailing)) {
            if (line.isEmpty() && (kept.lastOrNull()?.isEmpty() ?: true)) continue
            kept += line
        }
        while (kept.lastOrNull()?.isEmpty() == true) kept.removeAt(kept.size - 1)
        return kept.joinToString("\n")
    }

    internal fun plainLines(screen: String): List<String> =
        screen.split('\n').map { StyledLine(it).plain.replace(' ', ' ') }

    internal fun trimmingTrailing(text: String): String = text.trimEnd(' ')
}
