package app.local1st.muxview.agent

/**
 * Codex CLI's own screens (0.169), as `herdr agent read --source visible`
 * prints them: the footer under its input box, and the pickers `/model` and
 * `/permissions` open. XFiles reads them to change a running session with the
 * keys a person uses at the desk. Mirrors `CodexScreens` on iOS.
 *
 * The footer reads `GPT-6-Luna high · ~ · thread name`, with "Plan mode
 * (⇧tab to cycle)" at the end of the line under it while Plan mode is on. A
 * picker is a numbered list over a line of keys (`enter select · esc back`);
 * `›` marks the row the cursor is on, `(current)` the session's value and
 * `(default)` the one its settings name. Codex draws some (the Full Access
 * question) over the conversation, from a column to the right, so rows are
 * read from the column of that keys line.
 */
object CodexScreens {
    data class Footer(
        /** The model as Codex names it ("GPT-6-Luna"). */
        val model: String,
        /** `model_reasoning_effort`; null where Codex shows "default". */
        val effort: String?,
        val plan: Boolean,
    )

    /**
     * The footer under Codex's input box; null when the box is not free: a
     * picker is up, or a question Codex draws over the conversation with the
     * box still under it.
     */
    fun footer(screen: String): Footer? {
        val lines = plainLines(screen)
        if (lines.any(::isKeysLine)) return null
        val at = footerIndex(lines) ?: return null
        val first = lines[at].split(" · ")[0].trim()
        val words = first.split(' ').filter { it.isNotEmpty() }.toMutableList()
        var effort: String? = null
        val last = words.lastOrNull()
        if (last != null && last.lowercase() in EFFORT_WORDS) {
            words.removeAt(words.size - 1)
            effort = if (last.lowercase() == "default") null else last.lowercase()
        }
        if (words.isEmpty()) return null
        // Under it: the rest of a wrapped thread name, then the key hints,
        // Plan mode at their end (not a thread name that says "Plan mode").
        val plan = lines.drop(at + 1).any { isShortcutsLine(it) && it.contains("Plan mode") }
        return Footer(model = words.joinToString(" "), effort = effort, plan = plan)
    }

    /** Whether Codex's input box holds nothing typed, from a screen read with `--format ansi`. Null when the box is not on screen. */
    fun inputIsEmpty(ansiScreen: String): Boolean? = inputBox(ansiScreen)?.isEmpty

    /**
     * Codex's input box, from a screen read with `--format ansi`; null when the
     * box is not free (a picker or a question is up).
     *
     * Herdr types a message after whatever the box holds, as with Claude Code,
     * so the box is read and emptied before each message. Codex draws it as a
     * `›` line over its footer, the lines after the first two columns in, on a
     * shaded band with a blank line under it. An empty box shows a hint in dim
     * text ("Ask Codex to do anything").
     */
    fun inputBox(ansiScreen: String): ClaudeInputBox? {
        val rows = ansiScreen.split('\n').map(::StyledLine)
        val lines = rows.map { it.plain.replace('\u00A0', ' ') }
        if (lines.any(::isKeysLine)) return null
        val at = footerIndex(lines) ?: return null
        val box = boxIndex(lines, at) ?: return null
        val first = rows[box]
        // The prompt mark and the space after it.
        val start = minOf(2, first.plain.length)
        val texts = mutableListOf(first.text(start))
        for (row in rows.subList(box + 1, at)) texts += if (row.plain.isEmpty()) "" else row.text(minOf(2, row.plain.length))
        while (texts.isNotEmpty() && texts.last().isBlank()) texts.removeAt(texts.size - 1)
        // Nothing, or the hint an empty box shows.
        if (texts.isEmpty() || (texts.size == 1 && first.isDimOnly(start))) return ClaudeInputBox("", 1)
        return ClaudeInputBox(texts.joinToString("\n"), texts.size)
    }

    // ---- Background terminals ----

    /**
     * How many commands Codex keeps running in the background, as the line over
     * its box says: `1 background terminal running · /ps to view · /stop to
     * close`. Herdr reads such a Codex as idle. Null when the box is not on
     * screen (a picker or a question is up).
     */
    fun backgroundTerminals(screen: String): Int? {
        val lines = plainLines(screen)
        if (lines.any(::isKeysLine)) return null
        val at = footerIndex(lines) ?: return null
        val box = boxIndex(lines, at) ?: return null
        for (index in (box - 1) downTo maxOf(0, box - 4)) {
            val words = lines[index].trim().split(' ').filter { it.isNotEmpty() }
            if (words.size < 3) continue
            val count = words[0].toIntOrNull() ?: continue
            if (words[1] == "background" && words[2].startsWith("terminal")) return count
        }
        return 0
    }

    /**
     * The conversation over Codex's input box, from a read of its screen (with
     * scrollback): the lines above the box, without the blank lines and the
     * background line right over it. Null when the box is not on screen (a
     * picker, a question or a full-screen view is up).
     */
    fun conversation(screen: String): List<String>? {
        val lines = plainLines(screen)
        if (lines.any(::isKeysLine)) return null
        val at = footerIndex(lines) ?: return null
        val box = boxIndex(lines, at) ?: return null
        var end = box
        while (end > 0) {
            val line = lines[end - 1].trim()
            val words = line.split(' ').filter { it.isNotEmpty() }
            val isBackground = words.size >= 3 && words[0].toIntOrNull() != null && words[1] == "background" && words[2].startsWith("terminal")
            if (!(line.isEmpty() || isBackground)) break
            end--
        }
        return lines.subList(0, end).map { it.trimEnd(' ') }
    }

    /** Codex is in a turn: its status line (`• Working (3s • esc to interrupt)`) sits over the box. */
    fun isWorking(screen: String): Boolean = plainLines(screen).takeLast(12).any { it.contains("esc to interrupt") }

    /**
     * The status line over the box while Codex works, which its log never
     * holds: `• Working (1m 05s • esc to interrupt)`, "Working" giving way
     * to what it is thinking about. Null when none shows.
     */
    fun activity(screen: String): ClaudeScreens.Activity? {
        for (line in plainLines(screen).takeLast(14).asReversed()) {
            val trimmed = line.trim()
            val open = trimmed.indexOf(" (")
            if (open < 0) continue
            val close = trimmed.indexOf(')', open + 2)
            if (close < 0) continue
            val inside = trimmed.substring(open + 2, close)
            if (!inside.contains("to interrupt")) continue
            var elapsed: Int? = null
            val details = ArrayList<String>()
            for (part in inside.split(" • ")) {
                val seconds = if (elapsed == null && details.isEmpty()) ClaudeScreens.seconds(part) else null
                if (seconds != null) elapsed = seconds else details += part
            }
            var after = trimmed.substring(close + 1).trim()
            if (after.startsWith("·")) after = after.drop(1).trim()
            return ClaudeScreens.Activity(
                verb = trimmed.substring(0, open), elapsed = elapsed, details = details, notes = emptyList(),
                codex = true, trailing = after.ifEmpty { null },
            )
        }
        return null
    }

    /**
     * What Codex shows under its input box: its footer (the model, the
     * context left, the goal, Plan mode). Null when the box is not free.
     */
    fun statusLines(screen: String): List<String>? {
        val lines = plainLines(screen)
        if (lines.any(::isKeysLine)) return null
        val at = footerIndex(lines) ?: return null
        return lines.subList(at, lines.size).map { it.trimEnd(' ').trim() }.filter { it.isNotEmpty() }
    }

    /** "59s", "1m 05s", "2h 03m 09s", as Codex's status line counts. */
    fun elapsed(seconds: Int): String {
        if (seconds < 60) return "${seconds}s"
        if (seconds < 3600) return "${seconds / 60}m " + String.format(java.util.Locale.ROOT, "%02ds", seconds % 60)
        return "${seconds / 3600}h " + String.format(java.util.Locale.ROOT, "%02dm %02ds", (seconds % 3600) / 60, seconds % 60)
    }

    // ---- One look ----

    /** What one read of a resting Codex's screen says. */
    data class Look(
        /** The picker or question it waits at (see [dialog]). */
        val dialog: String?,
        /** Commands it keeps running; null while the box is not on screen. */
        val background: Int?,
        val footer: Footer?,
    )

    fun look(screen: String): Look = Look(dialog(screen), backgroundTerminals(screen), footer(screen))

    // ---- Waiting at a picker ----

    /**
     * The picker or question Codex waits at, as a dialog to show and answer:
     * from its question down to its line of keys. Codex draws some of them
     * ("Implement this plan?" after a plan) while Herdr reads it as idle, so a
     * turn that ended on one would otherwise look finished, and a message typed
     * then would land in the picker. Null when none is up.
     */
    fun dialog(screen: String): String? {
        val lines = plainLines(screen).map { it.trimEnd() }
        val keysAt = lines.indexOfLast(::isAnyKeysLine)
        if (keysAt < 0) return null
        val firstChoice = lines.subList(0, keysAt).indexOfLast { choiceNumber(it) == 1 }
        if (firstChoice < 0) return null
        // The question: the lines right over the choices, up to a blank one.
        var start = firstChoice
        var index = firstChoice - 1
        while (index >= 0 && lines[index].isBlank()) index--
        while (index >= 0 && lines[index].isNotBlank()) {
            start = index
            index--
        }
        val kept = mutableListOf<String>()
        for (line in lines.subList(start, keysAt + 1)) {
            if (line.isEmpty() && (kept.lastOrNull()?.isEmpty() ?: true)) continue
            kept += line
        }
        return kept.joinToString("\n")
    }

    /** The choice number on a picker row: `› 1. Yes`, `  2. No`. */
    private fun choiceNumber(raw: String): Int? {
        var line = raw.trim()
        if (line.startsWith("›")) line = line.substring(1).trim()
        val digits = line.takeWhile { it in '0'..'9' }
        if (digits.isEmpty() || !line.substring(digits.length).startsWith(". ")) return null
        return digits.toIntOrNull()
    }

    /** A picker's keys (`enter select · esc back`) or a question's (`tab to add notes | enter to submit answer | esc to interrupt`). */
    private fun isAnyKeysLine(line: String): Boolean {
        if (isKeysLine(line)) return true
        val words = line.trim()
        return words.contains("enter to ") && words.contains("esc to ")
    }

    // ---- Pickers ----

    data class Picker(
        /** The lines above the rows: "Select Reasoning Level for GPT-6-Luna". */
        val title: String,
        val rows: List<Row>,
        /** Index into [rows] of the row the cursor is on. */
        val cursor: Int?,
        /** The keys line offers `s`: the pick holds for this session only. */
        val offersSessionOnly: Boolean,
        /**
         * The keys line says `enter default`: Enter would also save the pick
         * as the default in `config.toml`.
         */
        val enterSavesDefault: Boolean,
    ) {
        data class Row(
            val number: Int,
            /** "Extra high", without the "(current)" mark. */
            val label: String,
            /** The words after it, wrapped lines joined. */
            val detail: String,
            val isCurrent: Boolean,
            val isDefault: Boolean,
        )

        val current: Int? get() = rows.indexOfFirst { it.isCurrent }.takeIf { it >= 0 }

        fun indexOf(label: String): Int? = rows.indexOfFirst { it.label.equals(label, ignoreCase = true) }.takeIf { it >= 0 }

        /** `/model`'s first step: the models. */
        val isModelList: Boolean get() = title.contains("model and effort", ignoreCase = true)

        /** A model's reasoning levels; "More reasoning…" opens the higher ones. */
        val isReasoning: Boolean
            get() = title.contains("reasoning level", ignoreCase = true) || title.contains("advanced reasoning", ignoreCase = true)

        val isPermissions: Boolean get() = title.contains("permissions", ignoreCase = true)

        /** The model whose levels a reasoning step lists ("… for GPT-6-Luna"). */
        val reasoningModel: String?
            get() {
                val at = title.indexOf(" for ", ignoreCase = true)
                if (at < 0) return null
                return title.substring(at + " for ".length).trim().ifEmpty { null }
            }

        /** The row that opens the higher levels ("More reasoning…"). */
        val moreRow: Int? get() = rows.indexOfFirst { it.label.startsWith("More reasoning") }.takeIf { it >= 0 }

        /** Each level row's `model_reasoning_effort` value, by row index. */
        val levels: Map<Int, String>
            get() = rows.withIndex().mapNotNull { (index, row) -> effortValue(row.label)?.let { index to it } }.toMap()
    }

    /** The picker or question on screen; null when there is none. */
    fun picker(screen: String): Picker? {
        val lines = plainLines(screen)
        // The keys line closes the picker: `enter select · esc back`.
        val keysAt = lines.indexOfLast(::isKeysLine)
        if (keysAt < 0) return null
        val keys = lines[keysAt]
        val column = AgentText.characters(keys).takeWhile { it == " " }.size
        var index = keysAt - 1
        var pending = mutableListOf<String>()
        // Rows read bottom up: a row's wrapped description lines come under it.
        val reversed = mutableListOf<Pair<Picker.Row, Boolean>>()
        while (index >= 0) {
            val line = slice(lines[index], column - 2)
            val choice = numberedRow(line)
            if (choice != null) {
                val detail = (listOf(choice.detail) + pending.reversed()).filter { it.isNotEmpty() }.joinToString(" ")
                reversed += Picker.Row(choice.number, choice.label, detail, choice.isCurrent, choice.isDefault) to choice.hasCursor
                pending = mutableListOf()
            } else if (reversed.isNotEmpty() && line.trim().isEmpty() && pending.isEmpty()) {
                // The blank line over the first row: the title is above it.
                index -= 1
                break
            } else if (line.trim().isNotEmpty()) {
                pending += line.trim()
            } else if (reversed.isEmpty()) {
                pending = mutableListOf()
            }
            index -= 1
        }
        if (reversed.isEmpty()) return null
        val rows = mutableListOf<Picker.Row>()
        var cursor: Int? = null
        for ((offset, item) in reversed.reversed().withIndex()) {
            rows += item.first
            if (item.second) cursor = offset
        }
        // Rows are numbered from 1 without a gap.
        if (!rows.withIndex().all { (offset, row) -> row.number == offset + 1 }) return null
        // The title: the lines over the rows up to a blank one (or the top).
        val titleLines = mutableListOf<String>()
        while (index >= 0) {
            val line = slice(lines[index], column).trim()
            if (line.isEmpty()) {
                if (titleLines.isNotEmpty()) break
            } else {
                titleLines.add(0, line)
            }
            index -= 1
        }
        return Picker(
            title = titleLines.joinToString(" "),
            rows = rows,
            cursor = cursor,
            offersSessionOnly = keys.contains("s session"),
            enterSavesDefault = keys.contains("enter default"),
        )
    }

    /** `model_reasoning_effort` for a level's name in `/model`. */
    fun effortValue(label: String): String? = when (label.lowercase()) {
        "none" -> "none"
        "minimal" -> "minimal"
        "low" -> "low"
        "medium" -> "medium"
        "high" -> "high"
        "extra high" -> "xhigh"
        "max" -> "max"
        "ultra" -> "ultra"
        else -> null
    }

    /** The keys that move a picker's cursor from row [from] to row [to]. */
    fun moves(from: Int, to: Int): List<String> =
        if (to >= from) List(to - from) { "down" } else List(from - to) { "up" }

    // ---- Lines ----

    /** The words the footer may end its model on. */
    private val EFFORT_WORDS = (CodexModelCatalog.EFFORT_ORDER + "default").toSet()

    private fun plainLines(screen: String): List<String> =
        screen.split('\n').map { it.replace(' ', ' ').replace("\r", "") }

    /**
     * The footer line: two spaces in, ` · ` between its parts, under the input
     * box's `›` line (a blank line may sit between them), and at the bottom of
     * the screen: the shortcuts line may follow it, nothing else.
     */
    private fun footerIndex(lines: List<String>): Int? {
        val last = lines.indexOfLast { it.isNotBlank() }
        if (last < 0) return null
        // Up from the bottom, past the shortcuts line under the footer (`←
        // for agents · ? for shortcuts`, the same shape) and the end of a
        // thread name that wrapped onto the next line (Codex 0.173), to the
        // line right under the blank one beneath the box. While Codex shows a
        // new effort big in the footer's place (`M A X`), there is none.
        for (index in last downTo maxOf(1, last - 4)) {
            val line = lines[index]
            if (!line.startsWith("  ") || line.startsWith("   ") || !line.contains(" · ") || isShortcutsLine(line)) continue
            if (lines[index - 1].isNotBlank()) continue
            if (boxIndex(lines, index) != null) return index
        }
        return null
    }

    /** The key hints under the footer (`← for agents · ? for shortcuts`, Plan mode at their end while it is on). */
    private fun isShortcutsLine(line: String): Boolean = AgentText.trimSpaces(line).startsWith("←")

    /**
     * A box with more lines than this is read as no box: the walk up from the
     * footer must not reach a message in the conversation.
     */
    private const val BOX_LINES = 14

    /**
     * The `›` line of the input box over the footer: up from the footer, the
     * blank line under the box, then the lines a message of several lines takes
     * (two columns in), to its `›` line.
     */
    private fun boxIndex(lines: List<String>, footer: Int): Int? {
        var index = footer - 1
        while (index >= maxOf(0, footer - BOX_LINES)) {
            val line = lines[index]
            if (line.startsWith("›")) return if (numberedRow(line) == null) index else null
            if (line.isNotEmpty() && !line.startsWith("  ")) return null
            index--
        }
        return null
    }

    /**
     * A Codex list whose numbered choices take no digits: 0.17x's folder
     * trust question ("Folder access … Trust this folder?") ignores them, and
     * its keys line offers only `enter continue · esc back`; the arrows move
     * between its choices. Its plan picker (`enter select`), approvals and
     * questions do take digits. Mirrors iOS.
     */
    fun picksWithArrows(dialog: String): Boolean = AgentText.lines(dialog).any { line ->
        val words = AgentText.trimSpaces(line)
        words.startsWith("enter continue") && words.contains("esc")
    }

    private fun isKeysLine(line: String): Boolean {
        val words = line.trim()
        return words.startsWith("enter ") && words.contains("esc")
    }

    /** The line from [column] on, counted in characters; a shorter line reads as empty. */
    private fun slice(line: String, column: Int): String {
        val characters = AgentText.characters(line)
        val start = maxOf(0, column)
        if (start >= characters.size) return ""
        return characters.subList(start, characters.size).joinToString("")
    }

    private class NumberedRow(
        val number: Int,
        val label: String,
        val detail: String,
        val hasCursor: Boolean,
        val isCurrent: Boolean,
        val isDefault: Boolean,
    )

    /** `› 3. High (current)    Greater reasoning depth` → its parts. */
    private fun numberedRow(raw: String): NumberedRow? {
        var line = raw
        var hasCursor = false
        when {
            line.startsWith("› ") -> {
                hasCursor = true
                line = line.substring(2)
            }
            line.startsWith("  ") -> line = line.substring(2)
            else -> return null
        }
        val digits = line.takeWhile { it in '0'..'9' }
        if (digits.isEmpty()) return null
        val number = digits.toIntOrNull() ?: return null
        if (!line.substring(digits.length).startsWith(". ")) return null
        val rest = line.substring(digits.length + 2)
        // The label ends where two spaces start the description.
        val parts = rest.split("  ")
        var label = parts[0].trim()
        val detail = parts.drop(1).joinToString("  ").trim()
        var isCurrent = false
        var isDefault = false
        // Both marks: "Medium (default) (current)" in either order.
        repeat(2) {
            if (label.endsWith(" (current)")) {
                label = label.dropLast(" (current)".length)
                isCurrent = true
            }
            if (label.endsWith(" (default)")) {
                label = label.dropLast(" (default)".length)
                isDefault = true
            }
        }
        if (label.isEmpty()) return null
        return NumberedRow(number, label, detail, hasCursor, isCurrent, isDefault)
    }
}
