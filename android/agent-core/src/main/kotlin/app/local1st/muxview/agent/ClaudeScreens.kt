package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscriptScanner
import java.util.Locale

/**
 * Claude Code's own screens for changing a running session, read off its
 * terminal: the permission mode in its footer, the `/model` picker, the
 * `/effort` slider, and the question it may ask before a switch. Mirrors
 * `ClaudeScreens` on iOS.
 *
 * XFiles changes a running session the way a person does at the desk, with
 * Claude Code's own keys: Shift+Tab steps through the permission modes, and
 * the pickers' `s` key applies a model or an effort to this session only.
 * Neither writes a settings file. Enter would save the pick as the default
 * for new sessions, and a digit picks a row the same way; neither is sent.
 *
 * Checked against Claude Code 2.1.325 (2026-11-14).
 */
object ClaudeScreens {
    // ---- Permission mode ----

    /**
     * The modes Shift+Tab steps through, in its order. Bypass is in the
     * cycle only when Claude Code started with `--dangerously-skip-permissions`
     * or `--allow-dangerously-skip-permissions`.
     */
    val MODE_CYCLE = listOf("auto", "default", "acceptEdits", "plan", "bypassPermissions")

    /** The footer's words for each mode. Manual is `default` in settings and on the command line. */
    private val footerModes: List<Pair<String, String>> = listOf(
        "bypass permissions on" to "bypassPermissions",
        "accept edits on" to "acceptEdits",
        "plan mode on" to "plan",
        "auto mode on" to "auto",
        "manual mode on" to "default",
        "default mode on" to "default",
        "don't ask mode on" to "dontAsk",
        "don’t ask mode on" to "dontAsk",
    )

    /**
     * The mode the footer names, under the input box. Null when the screen
     * has no box (a menu or a dialog is up), or a footer that names none,
     * which is how versions before 2.1.3xx show Manual.
     */
    fun permissionMode(screen: String): String? {
        val lines = plainLines(screen)
        val bottomRule = lines.indexOfLast(::isRule)
        if (bottomRule < 0) return null
        for (line in lines.subList(bottomRule + 1, lines.size)) {
            val lowered = line.lowercase(Locale.ROOT)
            footerModes.firstOrNull { lowered.contains(it.first) }?.let { return it.second }
        }
        return null
    }

    /**
     * The effort Claude Code shows over its input box (`◉ xhigh · /effort`);
     * null when it shows none (automatic effort, or a model without one).
     */
    fun effortIndicator(screen: String): String? {
        val lines = plainLines(screen)
        val bottomRule = lines.indexOfLast(::isRule)
        if (bottomRule < 0) return null
        val topRule = lines.subList(0, bottomRule).indexOfLast(::isRule)
        if (topRule < 0) return null
        // On the line over the box, or the box's own top edge.
        for (index in topRule downTo maxOf(0, topRule - 2)) {
            val line = lines[index]
            val marker = line.indexOf(" · /effort")
            if (marker < 0) continue
            val word = words(line.substring(0, marker)).lastOrNull().orEmpty()
            if (word in AgentStartOptions.EFFORTS) return word
        }
        return null
    }

    // ---- Background work ----

    /**
     * What Claude Code runs in the background, as its footer and the list
     * under it show: `· 2 shells ·`, then `⏺ main` and a row per agent
     * (`◯ general-purpose  Run sleep 120      6s · ↓ 31.2k tokens`).
     */
    data class Background(val shells: Int, val agents: List<Agent>) {
        data class Agent(
            /** The agent's type, as Claude Code names it (`general-purpose`). */
            val name: String,
            /** What it is doing, in its own words; may be empty. */
            val activity: String,
            /** How long it has run (`6s`, `33m 25s`). */
            val elapsed: String?,
        )

        val count: Int get() = shells + agents.size

        companion object {
            val NONE = Background(0, emptyList())
        }
    }

    /** Null when the screen has no input box (a menu or a dialog is up). */
    fun background(screen: String): Background? {
        val lines = plainLines(screen)
        val bottomRule = lines.indexOfLast(::isRule)
        if (bottomRule < 0 || lines.subList(0, bottomRule).indexOfLast(::isRule) < 0) return null
        var shells = 0
        val agents = ArrayList<Background.Agent>()
        for (line in lines.subList(bottomRule + 1, lines.size)) {
            val trimmed = line.trim()
            val count = shellCount(trimmed)
            if (count != null) {
                shells = count
                continue
            }
            val first = trimmed.firstOrNull() ?: continue
            if (first !in agentMarks) continue
            // A mark drawn as an emoji carries a variation selector.
            val columns = trimmed.substring(1).trimStart('️').trim()
                .split("  ").map { it.trim() }.filter { it.isNotEmpty() }
            val name = columns.firstOrNull() ?: continue
            if (name == "main") continue
            val stats = when {
                columns.size > 2 -> columns.last()
                columns.size == 2 && isStats(columns[1]) -> columns[1]
                else -> null
            }
            val activity = when {
                columns.size > 2 -> columns[1]
                stats == null && columns.size == 2 -> columns[1]
                else -> ""
            }
            val elapsed = stats?.split(" · ")?.first()?.trim()
            agents += Background.Agent(name, activity, elapsed)
        }
        return Background(shells, agents)
    }

    private val agentMarks: Set<Char> = setOf('◯', '○', '◉', '●', '◐', '◑', '◒', '◓', '⏺', '✓', '✗')

    // ---- Working line ----

    /**
     * The line Claude Code draws over its input box while it works, which
     * its log never holds: `✽ Processing… (25m 7s · ↓ 105.6k tokens ·
     * thinking with xhigh effort)`, and the lines under it down to the box
     * (`⎿ Tip: …`, a notice).
     */
    data class Activity(
        /** `✽ Processing…`. */
        val verb: String,
        /** The time it shows, in seconds; null when it shows none. */
        val elapsed: Int?,
        /** The rest of the parentheses, in its order (`↓ 105.6k tokens`). */
        val details: List<String>,
        /** The lines under it, trimmed. */
        val notes: List<String>,
        /**
         * Codex's way: "1m 05s" and " • " in the parentheses
         * (`• Working (1m 05s • esc to interrupt)`), and words after them.
         */
        val codex: Boolean = false,
        val trailing: String? = null,
        /**
         * What the terminal draws under the call in progress, over the
         * working line: a subagent's latest steps ("+12 more tool uses"), a
         * command's output as it comes. Read off a screen without colours;
         * one with them gives [steps] instead.
         */
        val progress: List<String> = emptyList(),
        /**
         * The steps the terminal draws as under way over the working line,
         * top first, from a screen read with its colours ([activityFromAnsi]).
         */
        val steps: List<Step> = emptyList(),
    ) {
        /** The line as the terminal shows it, [seconds] later than it was read. */
        fun line(seconds: Int = 0): String = parenthetical(seconds)?.let { "$verb $it" } ?: verb

        /** `(25m 9s · ↓ 105.6k tokens)`, [seconds] later than it was read. */
        fun parenthetical(seconds: Int = 0): String? {
            val parts = ArrayList<String>()
            elapsed?.let {
                val shown = it + maxOf(0, seconds)
                parts += if (codex) CodexScreens.elapsed(shown) else SessionTranscriptScanner.duration((shown * 1000).toDouble())
            }
            parts += details
            if (parts.isEmpty()) return trailing
            return parts.joinToString(if (codex) " • " else " · ", prefix = "(", postfix = ")") + (trailing?.let { " · $it" } ?: "")
        }
    }

    private val spinnerMarks: Set<Char> = setOf('·', '✢', '✳', '✶', '✻', '✽', '*', '∗')

    /**
     * Null when the screen shows no working line (or no input box). A side
     * question's panel takes the box's place, and the working line stays
     * over it while the turn goes on.
     */
    fun activity(screen: String): Activity? {
        val lines = plainLines(screen)
        val found = workingLine(lines) ?: return null
        val index = found.index
        val trimmed = lines[index].trim()
        val ellipsis = trimmed.indexOf('…')
        val verb = trimmed.substring(0, ellipsis + 1)
        var elapsed: Int? = null
        val details = ArrayList<String>()
        val after = trimmed.substring(ellipsis + 1).trim()
        val close = after.lastIndexOf(')')
        if (after.startsWith("(") && close > 0) {
            for (part in after.substring(1, close).split(" · ").map { it.trim() }.filter { it.isNotEmpty() }) {
                val secs = if (elapsed == null && details.isEmpty()) seconds(part) else null
                if (secs != null) elapsed = secs else details += part
            }
        } else if (after.isNotEmpty()) {
            details += after
        }
        val notes = lines.subList(index + 1, found.top).map { it.trim() }.filter { it.isNotEmpty() }
        return Activity(verb, elapsed, details, notes, progress = progress(index, lines))
    }

    /**
     * The working line on a screen read with `--format ansi`, with the steps
     * under way over it, which only the colours tell from calls that have
     * ended. A screen without colours (herdr-core keeps none) keeps what the
     * plain reading finds under the nearest call ([Activity.progress]).
     */
    fun activityFromAnsi(ansiScreen: String): Activity? {
        val activity = activity(ClaudeInputBox.plainText(ansiScreen)) ?: return null
        if (!ansiScreen.contains("\u001B[")) return activity
        return activity.copy(steps = steps(ansiScreen), progress = emptyList())
    }

    /** Where the working line stands, and the top of the box (or of a side question's panel) under it. */
    private class WorkingLine(val index: Int, val top: Int)

    private fun workingLine(lines: List<String>): WorkingLine? {
        val top = sidePanelEdge(lines) ?: run {
            val bottomRule = lines.indexOfLast(::isRule)
            if (bottomRule < 0) return null
            lines.subList(0, bottomRule).indexOfLast(::isRule).takeIf { it >= 0 } ?: return null
        }
        // Close over the box; the answer's own lines are further up.
        for (index in (top - 1) downTo maxOf(0, top - 8)) {
            val trimmed = lines[index].trim()
            val mark = trimmed.firstOrNull() ?: continue
            val ellipsis = trimmed.indexOf('…')
            if (mark !in spinnerMarks || ellipsis < 0 || ellipsis >= 60) continue
            return WorkingLine(index, top)
        }
        return null
    }

    // ---- Steps under way ----

    /**
     * A step Claude Code draws as under way over its working line: what a
     * call is doing, and the call under it.
     *
     * ```
     * ● Downloading four screenshots · 6s
     *   ⎿  $ curl -sO https://example.com/a.png (7s)
     *      (ctrl+b to run in background)
     *
     * ✽ Processing… (2m 5s · ↓ 9.2k tokens)
     * ```
     *
     * The screen is the only place sure to have it while the call runs:
     * Claude Code 2.1.333 writes a call to its log when the call ends, with
     * its result, 2.1.334 writes some calls as they start and others later,
     * and 2.1.335 wrote a web-fetch agent and a shell command made together a
     * second or two after both had started. The step stays drawn after its
     * call has ended, its dot still grey, until words or another step follow
     * it. As the Feishu bridge reads it (`claude_screens::Step`).
     */
    data class Step(
        /** The step's own line, as the terminal words it, its line breaks undone. */
        val title: String,
        /** The lines under it, each as the terminal words it, from its `⎿` on. */
        val under: List<String>,
    )

    /**
     * A word this long that fills its line to the edge was cut by the
     * terminal (a path, a URL), not moved to the next line.
     */
    private const val CUT_WORD = 20

    /**
     * The steps under way on a screen read with `--format ansi`, top first:
     * calls made together run side by side, and Claude Code draws each one it
     * doesn't fold on a line of its own (a fetch beside a shell command),
     * each block over the working line behind a dot of its own. Their colours
     * tell them from the rest. Claude Code draws the dot before a step under
     * way grey, and blinks it (a grey dot, then grey spaces in its place); a
     * finished call's dot is green or red, the model's words have a dot in
     * the text's colour, and a folded run of finished calls starts with
     * spaces of no colour. Empty when the last thing over the working line is
     * none of that, or the screen shows no working line. Every step and every
     * line under one shows, as many as the screen has room for (the bridge
     * caps them for its card's sake).
     */
    fun steps(screen: String): List<Step> {
        val raw = screenLines(screen)
        val lines = plainLines(ClaudeInputBox.plainText(screen))
        if (lines.size != raw.size) return emptyList()
        val found = workingLine(lines) ?: return emptyList()
        val columns = displayWidth(lines[found.top].trimEnd(' '))
        val steps = ArrayList<Step>()
        var below = found.index
        while (true) {
            val last = lines.subList(0, below).indexOfLast { !isBlank(it) }
            if (last < 0) break
            val end = last + 1
            val start = lines.subList(0, end).indexOfLast(::isBlank) + 1
            below = start
            // A message typed while the turn runs waits between the steps and
            // the working line ("❯ …", "⎿ Queued · ctrl+enter to send now").
            val queued = lines[start].startsWith("❯") &&
                lines.subList(start, end).any { it.trim().startsWith("⎿") && it.contains("Queued") }
            if (queued && steps.isEmpty()) continue
            if (!startsUnderWay(raw[start])) break
            steps += blockStep(lines.subList(start, end), columns) ?: break
        }
        return steps.asReversed().toList()
    }

    /** A step under way, from the block of lines the screen draws it in. */
    private fun blockStep(block: List<String>, columns: Int): Step? {
        val firstUnder = block.indexOfFirst { it.trim().startsWith("⎿") }.let { if (it < 0) block.size else it }
        val title = rejoined(
            block.subList(0, firstUnder).mapIndexed { n, line ->
                // The dot and its space, or the two columns a later line is in.
                val cut = if (n == 0) minOf(2, line.length) else minOf(2, line.takeWhile { it == ' ' }.length)
                line.substring(cut) to cut
            },
            columns,
        ).joinToString(" ").trim()
        if (title.isEmpty()) return null
        val under = rejoined(
            block.subList(firstUnder, block.size).map { line ->
                val indent = line.takeWhile { it == ' ' }.length
                line.substring(indent) to indent
            },
            columns,
        ).map { line ->
            if (line.startsWith("⎿")) "⎿ " + line.substring(1).trim() else line
        }
        return Step(title, under)
    }

    /**
     * Lines the terminal broke put back together: a line runs on into the
     * next when the next one's first word would not have fit after it. They
     * join with a space, but for a long word cut at the screen's edge, which
     * goes on with none. A line that starts a new `⎿` is its own. Each line
     * comes with the columns left of it.
     */
    private fun rejoined(lines: List<Pair<String, Int>>, columns: Int): List<String> {
        val out = ArrayList<String>()
        var previousWidth = 0
        for ((text, indent) in lines) {
            val line = text.trimEnd(' ')
            val width = indent + displayWidth(line)
            val wordWidth = displayWidth(line.split(' ').first())
            val ranOn = out.isNotEmpty() && !line.startsWith("⎿") && previousWidth + 1 + wordWidth >= columns
            if (ranOn) {
                val last = out.last()
                val cut = previousWidth >= columns && displayWidth(last.split(' ').last()) >= CUT_WORD
                out[out.size - 1] = last + (if (cut) "" else " ") + line
            } else {
                out += line
            }
            previousWidth = width
        }
        return out
    }

    /**
     * Whether a raw screen line starts with the mark of a step under way: a
     * dot (`●`, or `⏺` where Claude Code runs on macOS), or the spaces a
     * blinking dot leaves, in grey.
     */
    private fun startsUnderWay(raw: String): Boolean {
        var grey = false
        var at = 0
        while (at < raw.length) {
            val c = raw[at++]
            if (c != '\u001B') return grey && (c == '●' || c == '⏺' || c == ' ')
            if (at >= raw.length || raw[at++] != '[') return false
            val start = at
            var final: Char? = null
            while (at < raw.length) {
                val next = raw[at++]
                if (next.code in 0x40..0x7E) {
                    final = next
                    break
                }
            }
            if (final != 'm') continue
            val codes = raw.substring(start, at - 1).split(';').map { it.toIntOrNull() ?: 0 }
            var index = 0
            while (index < codes.size) {
                when (codes[index]) {
                    0, 39, 22 -> grey = false
                    // Dim, or bright black.
                    2, 90 -> grey = true
                    38 -> if (codes.size - index >= 5 && codes[index + 1] == 2) {
                        val (r, g, b) = codes.subList(index + 2, index + 5)
                        // Neither the text's own white or black.
                        grey = r == g && g == b && r in 40..215
                        index += 4
                    } else if (codes.size - index >= 3 && codes[index + 1] == 5) {
                        val n = codes[index + 2]
                        grey = n == 8 || n in 236..251
                        index += 2
                    }
                    in 30..37, in 91..97 -> grey = false
                }
                index++
            }
        }
        return false
    }

    /**
     * The steps whose call the log does not hold with its result yet. Claude Code keeps a call
     * that has come back drawn as a step, its dot still grey, until words or another step follow
     * it, and the clients show it there as long as the terminal does; this is for a reader that
     * wants only what still runs. A step the log holds without its result is still under way and
     * stays, with what the screen draws under it. Unsure, a step stays: a repeat sooner than a
     * loss. As the Feishu bridge's `is_last_call` and `is_logged_fetch`.
     */
    fun unlogged(steps: List<Step>, beside: SessionTranscript?): List<Step> {
        if (beside == null || steps.isEmpty()) return steps
        val lastUser = beside.entries.indexOfLast { it.kind == SessionTranscript.Entry.Kind.User }
        val turn = beside.entries.subList(lastUser + 1, beside.entries.size)
        return steps.filter { step ->
            val calls = loggedCalls(step, turn)
            calls.isEmpty() || calls.any { call -> call.call?.let { it in beside.openCalls } ?: true }
        }
    }

    /**
     * The calls in the turn's log a step stands for. A fetch is found by its
     * address ("Fetch(https://…)"). Any other step is the turn's last call
     * that is no fetch, when the turn ends in a call or its result (a thought
     * or a note after the call is printed after it on the screen too, so a
     * step under those is a later one) and the step shows the start or the
     * end of what that call was given.
     */
    internal fun loggedCalls(step: Step, turn: List<SessionTranscript.Entry>): List<SessionTranscript.Entry> {
        val fetch = SessionTranscriptScanner.WEB_FETCH_NAME
        val shown = squeezed(step.title)
        if (shown.startsWith("$fetch(")) {
            val address = shown.substring(fetch.length + 1)
            return turn.filter { entry ->
                val kind = entry.kind
                if (kind !is SessionTranscript.Entry.Kind.Tool || kind.name != fetch) return@filter false
                val url = squeezed(titleInput(kind.name, entry.text))
                url.isNotEmpty() && address.startsWith("$url)")
            }
        }
        val endsInCall = turn.lastOrNull()?.kind.let {
            it is SessionTranscript.Entry.Kind.Tool || it is SessionTranscript.Entry.Kind.ToolResult
        }
        if (!endsInCall) return emptyList()
        val call = turn.lastOrNull { val kind = it.kind; kind is SessionTranscript.Entry.Kind.Tool && kind.name != fetch }
            ?: return emptyList()
        val given = squeezed(titleInput((call.kind as SessionTranscript.Entry.Kind.Tool).name, call.text))
        if (given.isEmpty()) return emptyList()
        val seen = squeezed(step.title + " " + step.under.joinToString(" "))
        return if (showsGiven(seen, given)) listOf(call) else emptyList()
    }

    /**
     * Whether a step shows the call that was [given] (both squeezed): its first or last 24
     * characters are there, and from them the screen goes on as the call does until the call's
     * input ends, the screen cuts it short (`…`), the step ends, or the screen closes what it
     * shows of it (`)`, ` · `). Calls often start alike, as with a `cd` into the same folder, and
     * Claude Code writes a call to the log only once it has ended: a step that only starts like
     * the log's last call is a later one still running.
     */
    private fun showsGiven(seen: String, given: String): Boolean {
        val head = given.take(24)
        val footStart = given.length - minOf(given.length, 24)
        val foot = given.substring(footStart)
        var start = seen.indexOf(head)
        while (start >= 0) {
            var agree = 0
            while (start + agree < seen.length && agree < given.length && seen[start + agree] == given[agree]) agree++
            val next = seen.getOrNull(start + agree)
            if (agree == given.length || next == null || next in "…)·") return true
            start = seen.indexOf(head, start + 1)
        }
        start = seen.indexOf(foot)
        while (start >= 0) {
            var agree = 0
            while (agree < start && agree < footStart && seen[start - agree - 1] == given[footStart - agree - 1]) agree++
            val before = seen.getOrNull(start - agree - 1)
            if (agree == footStart || before == null || before in "…($") return true
            start = seen.indexOf(foot, start + 1)
        }
        return false
    }

    /** What a call's line shows of its input: an agent's or a fetch's first line, any other call's whole input. */
    private fun titleInput(name: String, text: String): String =
        if (name in setOf("WebFetch", "Agent", "Task", SessionTranscriptScanner.WEB_FETCH_NAME)) {
            text.takeWhile { it != '\n' && it != '\r' }
        } else {
            text
        }

    private fun squeezed(text: String): String = text.filter { !it.isWhitespace() }

    /** The screen's lines as read, styling and all. */
    private fun screenLines(screen: String): List<String> = screen.split('\n').map { it.removeSuffix("\r") }

    /**
     * The indented lines under the call nearest over the working line
     * (`● Agent(Check the docs)` then `⎿  Bash(ls)` …); none when the block
     * over it is not a call.
     */
    private fun progress(above: Int, lines: List<String>): List<String> {
        val found = ArrayList<String>()
        var at = above - 1
        while (at >= 0 && lines[at].trim().isEmpty()) at--
        while (at >= 0 && found.size < 40) {
            val line = lines[at]
            val trimmed = line.trim()
            val mark = trimmed.firstOrNull()
            if (mark == '●' || mark == '⏺') {
                // The call itself shows in the conversation; only what is under it is new.
                return if (trimmed.contains("(") && found.isNotEmpty()) found.asReversed().toList() else emptyList()
            }
            if (!line.startsWith(" ") || trimmed.isEmpty()) return emptyList()
            found += trimmed
            at--
        }
        return emptyList()
    }

    /**
     * What Claude Code shows around its input box besides the box: the
     * notices over it on the right ("Update available · …", the effort),
     * and everything under it (a status line, the footer, the agents in the
     * background). Null when the box is not on screen.
     */
    fun statusLines(screen: String): List<String>? {
        val lines = plainLines(screen)
        val bottomRule = lines.indexOfLast(::isRule)
        if (bottomRule < 0) return null
        val topRule = lines.subList(0, bottomRule).indexOfLast(::isRule)
        if (topRule < 0) return null
        val over = ArrayList<String>()
        var at = topRule - 1
        while (at >= 0) {
            val line = lines[at]
            val indent = line.takeWhile { it == ' ' }.length
            if (indent < 20 || line.trim().isEmpty()) break
            over.add(0, line.trim())
            at--
        }
        val under = lines.subList(bottomRule + 1, lines.size).map { it.trimEnd(' ') }.filter { it.trim().isNotEmpty() }
        return over + under
    }

    /** `25m 7s`, `1h 2m 5s`, `45s` → seconds; null for anything else. */
    internal fun seconds(text: String): Int? {
        val units = mapOf('d' to 86_400, 'h' to 3600, 'm' to 60, 's' to 1)
        val words = words(text)
        if (words.isEmpty()) return null
        var total = 0
        for (word in words) {
            val scale = units[word.last()] ?: return null
            val value = word.dropLast(1).toIntOrNull() ?: return null
            total += value * scale
        }
        return total
    }

    /** `· 2 shells ·` or `1 active shell` in the footer. */
    private fun shellCount(line: String): Int? {
        for (part in line.split('·')) {
            val words = words(part.trim())
            if (words.size < 2) continue
            val number = words[0].toIntOrNull() ?: continue
            val noun = if (words.size >= 3 && words[1] == "active") words[2] else words[1]
            if (noun == "shell" || noun == "shells") return number
        }
        return null
    }

    /** `6s · ↓ 31.2k tokens`: how long, and how much. */
    private fun isStats(text: String): Boolean = text.contains("tokens") || Regex("^\\d+[hms]").containsMatchIn(text)

    // ---- Model picker ----

    /** The `/model` picker: "Select model", numbered rows, a `❯` on the row the cursor is on, a `✔` on the session's model. */
    data class ModelPicker(
        val rows: List<Row>,
        /** Index into [rows]; null when the cursor is elsewhere ("More models"). */
        val cursor: Int?,
        /** The footer offers "s to use this session only". */
        val offersSessionOnly: Boolean,
        /**
         * The effort the row under the cursor would run at
         * (`◐ Medium effort (default) ←/→ to adjust`); null for automatic.
         */
        val effort: String?,
    ) {
        data class Row(
            val number: Int,
            /** The name column ("Opus 5.5", "Default (recommended)"). */
            val label: String,
            val isCurrent: Boolean,
        )

        /**
         * The row for a `--model` alias (`opus`, `sonnet`…): the one whose
         * name starts with the family, not "Default", which names its model
         * only in the description.
         */
        fun indexOfModel(alias: String): Int? {
            val family = alias.lowercase(Locale.ROOT)
            return rows.indexOfFirst { it.label.lowercase(Locale.ROOT).startsWith(family) }.takeIf { it >= 0 }
        }
    }

    fun modelPicker(screen: String): ModelPicker? {
        val lines = plainLines(screen)
        val title = lines.indexOfLast { it.trim() == "Select model" }
        if (title < 0) return null
        val rows = ArrayList<ModelPicker.Row>()
        var cursor: Int? = null
        var sessionOnly = false
        var effort: String? = null
        for (line in lines.subList(title + 1, lines.size)) {
            if (line.contains("this session only")) sessionOnly = true
            val marker = line.indexOf(" effort")
            if (marker >= 0 && line.contains("←/→")) {
                val word = words(line.substring(0, marker)).lastOrNull()?.lowercase(Locale.ROOT).orEmpty()
                if (word in AgentStartOptions.EFFORTS) effort = word
            }
            val choice = numberedChoice(line) ?: continue
            var label = choice.text
            val gap = label.indexOf("  ")
            if (gap >= 0) label = label.substring(0, gap)
            val isCurrent = label.contains("✔")
            label = label.replace("✔", "").trim()
            if (choice.hasCursor) cursor = rows.size
            rows += ModelPicker.Row(choice.number, label, isCurrent)
        }
        if (rows.isEmpty()) return null
        return ModelPicker(rows, cursor, sessionOnly, effort)
    }

    // ---- Effort slider ----

    /** The `/effort` slider: the levels in a row, with `▲` above the chosen one. */
    data class EffortSlider(
        val levels: List<String>,
        /** Index into [levels]; null while the effort is automatic (no `▲`). */
        val selected: Int?,
        val offersSessionOnly: Boolean,
    )

    fun effortSlider(screen: String): EffortSlider? {
        val lines = plainLines(screen)
        val labelsIndex = lines.indexOfLast(::isEffortLabels)
        if (labelsIndex < 0) return null
        val labels = lines[labelsIndex]
        // Each level and the column it starts at.
        val levels = ArrayList<Pair<String, Int>>()
        var column = 0
        while (column < labels.length) {
            if (labels[column] == ' ') {
                column++
                continue
            }
            val start = column
            while (column < labels.length && labels[column] != ' ') column++
            val word = labels.substring(start, column)
            if (word !in AgentStartOptions.EFFORTS) break
            levels += word to start
        }
        var selected: Int? = null
        val mark = if (labelsIndex > 0) lines[labelsIndex - 1].indexOf('▲') else -1
        if (mark >= 0) {
            // The level whose middle is nearest the mark.
            selected = levels.indices.minByOrNull { index ->
                val (name, start) = levels[index]
                kotlin.math.abs(start + (name.length - 1) / 2.0 - mark)
            }
        }
        val sessionOnly = lines.subList(labelsIndex, lines.size).any { it.contains("this session only") }
        return EffortSlider(levels.map { it.first }, selected, sessionOnly)
    }

    /** `low     medium     high     xhigh      max      Tab to toggle`: the levels first, then the Ultracode hint. */
    private fun isEffortLabels(line: String): Boolean {
        val levels = words(line).takeWhile { it in AgentStartOptions.EFFORTS }
        return levels.size >= 3 && levels.first() == "low" && "high" in levels
    }

    // ---- Confirmation ----

    /** A question Claude Code asks before it switches ("Switch model? … full history gets re-read"), with its numbered answers. */
    data class Question(val title: String, val message: String, val choices: List<Choice>) {
        data class Choice(
            /** The digit that picks it. */
            val key: String,
            val label: String,
        )
    }

    /**
     * The question at the bottom of the screen: a line ending in "?" under
     * the panel's top edge, what it says, then two or more numbered answers.
     */
    fun question(screen: String): Question? {
        val lines = plainLines(screen)
        // A side question ends in "?" too, and its answer may number things.
        if (sidePanelEdge(lines) != null) return null
        val edge = lines.indexOfLast { isRule(it) || isPanelEdge(it) }
        if (edge < 0) return null
        val body = lines.subList(edge + 1, lines.size).map { it.trim() }
        val titleIndex = body.indexOfFirst { it.isNotEmpty() }
        if (titleIndex < 0) return null
        val title = body[titleIndex]
        if (!title.endsWith("?")) return null
        val message = ArrayList<String>()
        val choices = ArrayList<Question.Choice>()
        for (line in body.subList(titleIndex + 1, body.size)) {
            val choice = numberedChoice(line)
            if (choice != null) {
                choices += Question.Choice(choice.number.toString(), choice.text)
            } else if (choices.isEmpty()) {
                message += line
            }
        }
        if (choices.size < 2) return null
        val text = message.joinToString("\n").replace(Regex("\n{3,}"), "\n\n").trim()
        return Question(title, text, choices)
    }

    // ---- Side question ----

    /**
     * Claude Code's `/btw` panel. It takes the input box's place until Esc
     * (or Enter, or Space) closes it: the side questions asked so far, the
     * answer to the one shown, and a footer of keys. Claude Code asks with
     * `skipTranscript`, so none of it reaches the log; the screen is the only
     * place it shows. While it is up, the panel takes every key, and a message
     * typed then is lost: Esc goes first (`AgentRemote.prompt`).
     *
     * Port of the Swift `ClaudeScreens.SideQuestion`; checked against Claude
     * Code 2.1.329 (2026-11-20).
     */
    data class SideQuestion(
        /** The panel as the card shows it: the questions, the answer with the terminal's own line breaks undone, and the footer. */
        val text: String,
        /** The question shown: the last `/btw` line. */
        val question: String,
        /** The answer the panel shows; empty while it is being worked out. */
        val answer: String,
        /** The answer runs on past what the panel shows (`↑/↓ to scroll`). */
        val scrolls: Boolean,
        /** The keys the footer offers, in its order. */
        val keys: List<Key>,
    ) {
        /** [label] reads on the phone, [key] is what Herdr sends ([COPY_KEY] is done on the phone), [action] the footer's words. */
        data class Key(val label: String, val key: String, val action: String)

        companion object {
            /** The phone's copy key: Claude Code's `c` copies to the clipboard of the computer Herdr runs on. */
            const val COPY_KEY = "copy"
        }
    }

    /** `/btw why?`: a message that opens the panel instead of a turn. */
    fun isSideQuestion(text: String): Boolean {
        val trimmed = text.trim()
        return trimmed == "/btw" || trimmed.startsWith("/btw ") || trimmed.startsWith("/btw\n")
    }

    fun sideQuestion(screen: String): SideQuestion? {
        val lines = plainLines(screen)
        val edge = sidePanelEdge(lines) ?: return null
        val columns = lines[edge].length
        val body = lines.subList(edge + 1, lines.size).toMutableList()
        while (body.isNotEmpty() && isBlank(body.last())) body.removeAt(body.size - 1)
        while (body.isNotEmpty() && isBlank(body.first())) body.removeAt(0)
        if (body.isEmpty()) return null

        val heads = ArrayList<String>()
        var index = 0
        while (index < body.size) {
            val trimmed = body[index].trim()
            if (!trimmed.startsWith("/btw") && !isEarlierCount(trimmed)) break
            heads += trimmed
            index++
        }
        val question = heads.lastOrNull { it.startsWith("/btw") } ?: return null

        val rest = body.subList(index, body.size).toMutableList()
        var footer: String? = null
        if (rest.isNotEmpty() && isSideFooter(rest.last())) footer = rest.removeAt(rest.size - 1).trim()
        val answerLines = rest.map(::withoutScrollMark).toMutableList()
        while (answerLines.isNotEmpty() && isBlank(answerLines.first())) answerLines.removeAt(0)
        while (answerLines.isNotEmpty() && isBlank(answerLines.last())) answerLines.removeAt(answerLines.size - 1)
        val indent = answerLines.filter { !isBlank(it) }.minOfOrNull { line -> line.takeWhile { it == ' ' }.length } ?: 0
        val answerText = unwrapped(answerLines, columns, indent)
        val answering = answerLines.size == 1 && isWorking(answerLines[0])

        // Claude Code adds "· " and a notice after the hints; only hints name keys.
        val hints = footer?.split(" · ")?.map { it.trim() }?.filter { it.contains(" to ") }.orEmpty()
        val scrolls = hints.any { it.endsWith(" to scroll") }
        val keys = ArrayList<SideQuestion.Key>()
        for (hint in hints) {
            val at = hint.indexOf(" to ")
            if (at < 0) continue
            val chord = hint.substring(0, at)
            val action = hint.substring(at + 4)
            when (chord.lowercase()) {
                "↑/↓" -> {
                    keys += SideQuestion.Key("↑", "up", action)
                    keys += SideQuestion.Key("↓", "down", action)
                }
                "⇧←/→", "shift+←/→", "shift+left/right" -> {
                    keys += SideQuestion.Key("⇧←", "shift+left", action)
                    keys += SideQuestion.Key("⇧→", "shift+right", action)
                }
                // Only an answer read whole is copied from here.
                "c" -> if (!scrolls && !answering) keys += SideQuestion.Key("c", SideQuestion.COPY_KEY, action)
                "f", "x" -> keys += SideQuestion.Key(chord.lowercase(), chord.lowercase(), action)
                "esc" -> keys += SideQuestion.Key("esc", "esc", action)
            }
        }
        // Esc always closes it, whatever the footer shows meanwhile ("Forking…").
        if (keys.none { it.key == "esc" }) keys += SideQuestion.Key("esc", "esc", "close")

        val shown = ArrayList(heads)
        if (answerText.isNotEmpty()) shown += listOf("", answerText)
        if (footer != null) shown += listOf("", footer)
        return SideQuestion(
            text = shown.joinToString("\n"),
            question = question.substring(4).trim(),
            answer = if (answering) "" else answerText,
            scrolls = scrolls,
            keys = keys,
        )
    }

    /** The panel's top edge: a `▔` line with a `/btw` line (or the count of earlier ones) as the first thing under it. */
    private fun sidePanelEdge(lines: List<String>): Int? {
        val edge = lines.indexOfLast(::isPanelEdge)
        if (edge < 0) return null
        val next = lines.subList(edge + 1, lines.size).firstOrNull { !isBlank(it) }?.trim() ?: return null
        return edge.takeIf { next.startsWith("/btw ") || next == "/btw" || isEarlierCount(next) }
    }

    /** `(+3 earlier /btw)`. */
    private fun isEarlierCount(line: String): Boolean = line.startsWith("(+") && line.endsWith(" earlier /btw)")

    private fun isSideFooter(line: String): Boolean {
        val lowered = line.lowercase()
        return lowered.contains("esc to close") || lowered.contains("forking…")
    }

    /** `✳ Answering…`, a spinner mark and a word. */
    private fun isWorking(line: String): Boolean {
        val trimmed = line.trim()
        val mark = trimmed.firstOrNull() ?: return false
        return mark in spinnerMarks && trimmed.contains('…')
    }

    /** The `↑` or `↓` the answer's box draws at its right edge when it scrolls. */
    private fun withoutScrollMark(line: String): String {
        val last = line.lastOrNull() ?: return line
        if (last != '↑' && last != '↓') return line
        val before = line.dropLast(1)
        if (!before.endsWith("  ") && !before.all { it == ' ' }) return line
        return before.trimEnd(' ')
    }

    /**
     * The answer's lines, [indent] columns in, as one text: a line the
     * terminal broke because the next word did not fit runs on, so a phone
     * wraps it to its own width. Lists, tables and code keep their lines.
     */
    internal fun unwrapped(lines: List<String>, columns: Int, indent: Int): String {
        // The box leaves the panel's margins and a column for its scroll marks.
        val width = columns - indent - 1
        val out = ArrayList<String>()
        var previousWidth = 0
        for (raw in lines) {
            val line = raw.drop(minOf(indent, raw.takeWhile { it == ' ' }.length))
            val trimmedEnd = line.trimEnd(' ')
            val last = out.lastOrNull()
            val word = firstUnit(trimmedEnd)
            if (last != null && !isBlank(last) && trimmedEnd.isNotEmpty() && !startsOwnLine(trimmedEnd) &&
                !last.contains('│') && !trimmedEnd.startsWith(" ") && word != null &&
                previousWidth + (if (displayWidth(word) > 1 && word.codePointCount(0, word.length) == 1) 0 else 1) + displayWidth(word) > width
            ) {
                // Wide text breaks between characters, with no space to put back.
                val wide = (last.isNotEmpty() && displayWidth(last.substring(last.offsetByCodePoints(last.length, -1))) > 1) ||
                    displayWidth(trimmedEnd.substring(0, trimmedEnd.offsetByCodePoints(0, 1))) > 1
                out[out.size - 1] = last + (if (wide) "" else " ") + trimmedEnd
                previousWidth = displayWidth(trimmedEnd)
                continue
            }
            out += trimmedEnd
            previousWidth = displayWidth(trimmedEnd)
        }
        return out.joinToString("\n")
    }

    /** What the terminal could not fit on the line before: the first word, or the first character of wide text, which breaks anywhere. */
    private fun firstUnit(line: String): String? {
        if (line.isEmpty()) return null
        val first = line.substring(0, line.offsetByCodePoints(0, 1))
        if (displayWidth(first) > 1) return first
        return line.split(' ').firstOrNull { it.isNotEmpty() }
    }

    /** A list item, a heading, a table row or a fence: a line of its own. */
    private fun startsOwnLine(line: String): Boolean {
        val trimmed = line.trim()
        if (listOf("- ", "* ", "• ", "# ", "> ", "```", "│", "┌", "├", "└", "|").any { trimmed.startsWith(it) }) return true
        val digits = trimmed.takeWhile { it in '0'..'9' }
        if (digits.isEmpty()) return false
        val after = trimmed.substring(digits.length)
        return after.startsWith(". ") || after.startsWith(") ")
    }

    /** Terminal columns: East Asian wide characters and emoji take two. */
    internal fun displayWidth(text: String): Int {
        var total = 0
        var at = 0
        while (at < text.length) {
            val value = text.codePointAt(at)
            at += Character.charCount(value)
            if (Character.getType(value) == Character.NON_SPACING_MARK.toInt() || value == 0x200D || value in 0xFE00..0xFE0F) continue
            val wide = value in 0x1100..0x115F || value in 0x2E80..0x303E || value in 0x3041..0x33FF ||
                value in 0x3400..0x4DBF || value in 0x4E00..0x9FFF || value in 0xA000..0xA4CF ||
                value in 0xAC00..0xD7A3 || value in 0xF900..0xFAFF || value in 0xFE30..0xFE4F ||
                value in 0xFF00..0xFF60 || value in 0xFFE0..0xFFE6 || value in 0x1F300..0x1F64F ||
                value in 0x1F900..0x1F9FF || value in 0x20000..0x3FFFD
            total += if (wide) 2 else 1
        }
        return total
    }

    private fun isBlank(line: String): Boolean = line.all { it == ' ' }

    // ---- Keys ----

    /** Presses that move a cursor from [from] to [to]. */
    fun moves(from: Int, to: Int, back: String, forward: String): List<String> =
        if (to >= from) List(to - from) { forward } else List(from - to) { back }

    // ---- Lines ----

    private fun plainLines(screen: String): List<String> =
        screen.split('\n').map { it.removeSuffix("\r").replace(' ', ' ') }

    /** Swift's `split(separator: " ")`: the words, without the empty ones between spaces. */
    private fun words(line: String): List<String> = line.split(' ').filter { it.isNotEmpty() }

    private class NumberedChoice(val number: Int, val text: String, val hasCursor: Boolean)

    /** `❯ 2.  Opus 5.5 ✔   For complex work` → (2, "Opus 5.5 ✔   For complex work", cursor). */
    private fun numberedChoice(raw: String): NumberedChoice? {
        var line = raw.trim()
        var hasCursor = false
        if (line.startsWith("❯") || line.startsWith(">")) {
            hasCursor = true
            line = line.substring(1).trim()
        }
        val digits = line.takeWhile { it in '0'..'9' }
        if (digits.isEmpty() || line.getOrNull(digits.length) != '.') return null
        val number = digits.toIntOrNull() ?: return null
        return NumberedChoice(number, line.substring(digits.length + 1).trim(), hasCursor)
    }

    private fun isRule(line: String): Boolean {
        val marks = line.filter { it != ' ' }
        return marks.length >= 20 && marks.all { it == '─' }
    }

    /** The top edge Claude Code draws over a picker or a question. */
    private fun isPanelEdge(line: String): Boolean {
        val marks = line.filter { it != ' ' }
        return marks.length >= 20 && marks.count { it == '▔' } >= 20
    }
}
