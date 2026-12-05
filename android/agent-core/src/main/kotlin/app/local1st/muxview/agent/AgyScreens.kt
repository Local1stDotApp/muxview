package app.local1st.muxview.agent

/**
 * The Antigravity CLI's own screens (1.5.22), as `herdr agent read --source
 * visible` prints them. The Swift original is
 * `apple/Sources/MuxviewCore/Agents/AgyScreens.swift`.
 *
 * The input box is a `>` line between two full-width rules, over a footer
 * that says what the keys do and, on the right, the mode, the model and the
 * effort:
 *
 *     ──────────────────────────────────────────
 *     > what was typed
 *     ──────────────────────────────────────────
 *     ? for shortcuts            auto · Gemini 4 Neon · high
 *
 * An empty box may show a hint in grey ("Auto mode: edits & safe commands
 * auto-approved"). While the CLI works, a braille spinner and what it does
 * ("Generating...", "Running command...") sit over the box, a tip under them,
 * and the footer reads "esc to cancel". A permission request replaces the box
 * with numbered choices (`> 1. Yes, run command`) that a digit picks, as in
 * Claude Code; turns are set apart by shorter rules.
 */
object AgyScreens {
    /**
     * The box, from a screen read with `--format ansi`; null when it is not on
     * screen (a dialog replaced it).
     */
    fun inputBox(ansiScreen: String): ClaudeInputBox? {
        val rows = ansiScreen.split('\n').map(::StyledLine)
        val (top, bottom) = box(rows.map { it.plain }) ?: return null
        val inside = rows.subList(top + 1, bottom)
        val first = inside.firstOrNull() ?: return null
        if (first.plain.firstOrNull() != '>') return null
        val start = if (first.plain.length > 1 && first.plain[1] == ' ') 2 else 1
        val texts = arrayListOf(first.text(start))
        for (row in inside.drop(1)) texts += row.plain.trim()
        while (texts.isNotEmpty() && texts.last().isBlank()) texts.removeAt(texts.size - 1)
        if (texts.isEmpty() || (inside.size == 1 && first.isFaintOnly(start))) return ClaudeInputBox("", 1)
        return ClaudeInputBox(texts.joinToString("\n"), inside.size)
    }

    /**
     * The spinner's line over the box while the CLI works ("Generating...",
     * "Running command..."), with the tip under it as a note. Null when none
     * shows.
     */
    fun activity(screen: String): ClaudeScreens.Activity? {
        val lines = GrokScreens.plainLines(screen)
        val end = box(lines)?.first ?: lines.size
        for (index in (end - 1) downTo maxOf(0, end - 10)) {
            val trimmed = lines[index].trim()
            val mark = trimmed.firstOrNull() ?: continue
            if (!GrokScreens.isSpinner(mark)) continue
            val verb = trimmed.dropWhile { GrokScreens.isSpinner(it) }.trim()
            if (verb.isEmpty()) continue
            val notes = lines.subList(index + 1, end)
                .map { it.trim() }
                .filter { it.isNotEmpty() && !isRule(it) }
                .map { if (it.startsWith("└ ")) it.drop(2) else it }
            return ClaudeScreens.Activity(verb = verb, elapsed = null, details = emptyList(), notes = notes)
        }
        return null
    }

    /** The footer under the box. Null when the box is not on screen. */
    fun statusLines(screen: String): List<String>? {
        val lines = GrokScreens.plainLines(screen)
        val (_, bottom) = box(lines) ?: return null
        return lines.subList(bottom + 1, lines.size).map { it.trim() }.filter { it.isNotEmpty() }
    }

    /**
     * What the footer's right side says the session runs: "auto · Gemini 4
     * Neon · high". [mode] by Claude Code's names (`accept-edits` is
     * `acceptEdits`); the default mode shows none and reads `default`.
     */
    data class Footer(val mode: String, val model: String, val effort: String?)

    /** The footer's mode, model and effort; null when the box is not on screen (a picker or a dialog is up). */
    fun footer(screen: String): Footer? {
        val lines = GrokScreens.plainLines(screen)
        val (_, bottom) = box(lines) ?: return null
        val line = lines.subList(bottom + 1, lines.size).firstOrNull { it.isNotBlank() } ?: return null
        // The right side, set apart from the key hints by a run of spaces.
        val right = line.split("  ").map { it.trim() }.lastOrNull { it.isNotEmpty() } ?: return null
        if (!right.contains(" · ")) return null
        val parts = right.split(" · ")
        return when (parts.size) {
            3 -> Footer(mode(parts[0]), parts[1], parts[2].lowercase())
            2 -> Footer("default", parts[0], parts[1].lowercase())
            else -> null
        }
    }

    internal fun mode(shown: String): String = when (val lower = shown.lowercase()) {
        "accept-edits" -> "acceptEdits"
        else -> lower
    }

    /**
     * The `/model` picker ("Switch Model"): the models, the one under `>` the
     * cursor and the one marked "(current)", and under them the effort slider
     * for the model under the cursor.
     */
    data class ModelPicker(val rows: List<GrokScreens.Picker.Row>, val cursor: Int?, val slider: EffortSlider?)

    /** An effort slider (`◂ ●━━━◉───○ ▸` over "low medium high"): the levels, and the one under `◉`. */
    data class EffortSlider(val levels: List<String>, val selected: Int?)

    fun modelPicker(screen: String): ModelPicker? {
        val lines = GrokScreens.plainLines(screen)
        val title = lines.indexOfLast { it.trim() == "Switch Model" }
        if (title < 0) return null
        val rows = ArrayList<GrokScreens.Picker.Row>()
        var cursor: Int? = null
        for (line in lines.subList(title + 1, lines.size)) {
            val trimmed = line.trim()
            if (trimmed.isEmpty() || trimmed.startsWith("Search:") || isRule(line) || trimmed.all { it == '─' }) continue
            if (trimmed.startsWith("Effort") || trimmed.startsWith("Keyboard:")) break
            var label = trimmed
            if (label.startsWith("> ")) {
                cursor = rows.size
                label = label.drop(2)
            }
            val current = label.endsWith("(current)")
            if (current) label = label.dropLast("(current)".length)
            rows += GrokScreens.Picker.Row(label.trim(), if (current) "(current)" else null)
        }
        if (rows.isEmpty()) return null
        return ModelPicker(rows, cursor, slider(lines.subList(title, lines.size)))
    }

    /** The `/effort` slider ("Set Effort"). */
    fun effortSlider(screen: String): EffortSlider? {
        val lines = GrokScreens.plainLines(screen)
        val title = lines.indexOfLast { it.trim() == "Set Effort" }
        if (title < 0) return null
        return slider(lines.subList(title, lines.size))
    }

    internal fun slider(lines: List<String>): EffortSlider? {
        val at = lines.indexOfFirst { it.contains('◂') && it.contains('▸') }
        if (at < 0 || at + 1 >= lines.size) return null
        val marks = lines[at].filter { it == '●' || it == '◉' || it == '○' }
        val levels = lines[at + 1].split(' ').filter { it.isNotEmpty() }
        if (levels.isEmpty() || marks.length != levels.size) return null
        return EffortSlider(levels, marks.indexOf('◉').takeIf { it >= 0 })
    }

    /**
     * The box's two rules: the last full-width pair with the box's `>` line
     * between them and only the footer under them. A dialog's rule has the
     * dialog under it; the rules between turns are shorter.
     */
    internal fun box(lines: List<String>): Pair<Int, Int>? {
        val width = lines.maxOfOrNull { if (isRule(it)) it.trim().length else 0 } ?: 0
        if (width < 20) return null
        fun full(line: String): Boolean = isRule(line) && line.trim().length == width
        val bottom = lines.indexOfLast { full(it) }
        if (bottom < 0) return null
        val top = lines.subList(0, bottom).indexOfLast { full(it) }
        if (top < 0 || bottom - top <= 1) return null
        if (!lines[top + 1].trim().startsWith(">")) return null
        if (lines.subList(bottom + 1, lines.size).count { it.isNotBlank() } > 3) return null
        return top to bottom
    }

    internal fun isRule(line: String): Boolean {
        val marks = line.filter { it != ' ' }
        return marks.length >= 20 && marks.all { it == '─' }
    }
}

/**
 * The screens of every kind of agent, for the parts XFiles reads the same way
 * whichever agent draws them.
 */
object AgentScreens {
    /**
     * The input box, from a screen read with `--format ansi`. [plain]: the
     * screen came without its colours (herdr-core keeps none for a reader),
     * so a hint in an empty box reads like typed text; the agents' own hints
     * are known by their words.
     */
    fun inputBox(kind: AgentKind, ansiScreen: String, plain: Boolean = false): ClaudeInputBox? {
        val box = when (kind) {
            AgentKind.CLAUDE -> ClaudeInputBox.parse(ansiScreen)
            AgentKind.CODEX -> CodexScreens.inputBox(ansiScreen)
            AgentKind.GROK -> GrokScreens.inputBox(ansiScreen)
            AgentKind.AGY -> AgyScreens.inputBox(ansiScreen)
        }
        if (!plain || box == null || box.lines != 1 || !isHint(kind, box.text)) return box
        return ClaudeInputBox("", 1)
    }

    /**
     * What an agent shows in its empty box: Claude Code's suggestion
     * (`Try "how does <filepath> work?"`), Codex's "Ask Codex to do anything",
     * the Antigravity CLI's mode ("Auto mode: … (shift+tab to cycle)"). Grok
     * Build shows none.
     */
    fun isHint(kind: AgentKind, text: String): Boolean {
        val shown = text.trim()
        return when (kind) {
            AgentKind.CLAUDE -> shown.startsWith("Try \"") && shown.endsWith("\"")
            AgentKind.CODEX -> shown == "Ask Codex to do anything"
            AgentKind.AGY -> shown.endsWith("(shift+tab to cycle)") && shown.contains(" mode")
            AgentKind.GROK -> false
        }
    }

    /** The line the agent shows while it works, which its log never holds. */
    fun activity(kind: AgentKind, screen: String): ClaudeScreens.Activity? = when (kind) {
        AgentKind.CLAUDE -> ClaudeScreens.activity(screen)
        AgentKind.CODEX -> CodexScreens.activity(screen)
        AgentKind.GROK -> GrokScreens.activity(screen)
        AgentKind.AGY -> AgyScreens.activity(screen)
    }

    /** What the agent shows around its box besides what was typed. */
    fun statusLines(kind: AgentKind, screen: String): List<String>? = when (kind) {
        AgentKind.CLAUDE -> ClaudeScreens.statusLines(screen)
        AgentKind.CODEX -> CodexScreens.statusLines(screen)
        AgentKind.GROK -> GrokScreens.statusLines(screen)
        AgentKind.AGY -> AgyScreens.statusLines(screen)
    }

    /** The dialog a blocked agent waits at, as its terminal draws it. */
    fun dialog(kind: AgentKind, screen: String): String {
        if (kind == AgentKind.CODEX) {
            // Codex's question tool ("Question 1/1") opens at its question.
            val question = CodexScreens.dialog(screen)
            if (question != null && question.trimStart().startsWith("Question ")) return question
        }
        if (kind == AgentKind.GROK) GrokScreens.dialog(screen)?.let { return it }
        return AgentScreenText.dialog(screen)
    }

    /**
     * A dialog the agent shows while Herdr reads it as idle: Codex's pickers
     * and questions, Grok's trust question. A message typed then would answer
     * it. Null when none is up, and for agents whose every dialog Herdr reads
     * as blocked.
     */
    fun idleDialog(kind: AgentKind, screen: String): String? = when (kind) {
        AgentKind.CODEX -> CodexScreens.dialog(screen)
        AgentKind.GROK -> GrokScreens.dialog(screen)
        AgentKind.CLAUDE, AgentKind.AGY -> null
    }

    /** The keys that pick a dialog's choices. */
    fun choiceKeys(kind: AgentKind, dialog: String): List<String> =
        if (kind == AgentKind.GROK) GrokScreens.choiceKeys(dialog) else AgentScreenText.choiceKeys(dialog)

    /**
     * The keys a dialog's buttons send, labels first: its numbered choices,
     * then what moves between them and what answers. Grok Build's permission
     * prompt moves with Tab (its always-approve row has no number), takes
     * Enter, and cancels with Ctrl+c; its Esc only moves the focus to the
     * scrollback, so it gets no button. The others move with the arrows and
     * cancel with Esc.
     */
    fun dialogKeys(kind: AgentKind, dialog: String): List<Pair<String, String>> {
        val keys = choiceKeys(kind, dialog).map { it to it }.toMutableList()
        if (kind == AgentKind.GROK) {
            if (dialog.contains("Tab:")) keys += "tab" to "tab"
            keys += "⏎" to "enter"
            if (dialog.contains("Ctrl+c:cancel")) keys += "ctrl+c" to "ctrl+c"
            return keys
        }
        if (keys.isEmpty()) keys += listOf("↑" to "up", "↓" to "down")
        keys += "esc" to "esc"
        keys += "⏎" to "enter"
        return keys
    }

    /**
     * What a dialog's button sends: its key, except a numbered choice in a
     * Codex list that takes no digits ([CodexScreens.picksWithArrows]), where
     * the arrows move from the marked choice to it and Enter picks it, as at
     * the desk. A digit sent there did nothing.
     */
    fun keysPressed(key: String, kind: AgentKind, dialog: String): List<String> {
        val target = key.toIntOrNull()
        if (kind != AgentKind.CODEX || target == null || !CodexScreens.picksWithArrows(dialog)) return listOf(key)
        val marked = AgentScreenText.markedChoice(dialog) ?: return listOf(key)
        val steps = target - marked
        return List(kotlin.math.abs(steps)) { if (steps > 0) "down" else "up" } + "enter"
    }
}
