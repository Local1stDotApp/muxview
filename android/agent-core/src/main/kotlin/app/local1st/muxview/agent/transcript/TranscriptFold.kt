package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind

/**
 * A transcript's rows with each run of tool calls and their results folded
 * into one line, as Claude Code folds them; a tap opens a run, or the
 * summary a compaction left. Mirrors the rows of `TranscriptView` and
 * `SessionTranscript.toolsSummary` on iOS, and `TranscriptFold` in the Rust
 * core; spec/fold/cases.json holds samples all three run.
 */
object TranscriptFold {
    sealed interface Row {
        /** A message, or a call or result of an open run; [index] in the entries. */
        data class Message(val index: Int, val entry: SessionTranscript.Entry) : Row

        /** A run of tool calls between two messages; [start] stays put as the log grows. */
        data class Tools(val start: Int, val entries: List<SessionTranscript.Entry>, val expanded: Boolean) : Row

        /**
         * Where the conversation was compacted; a tap shows the [summary]
         * that replaced what is above it, in the row after it.
         */
        data class Compaction(val index: Int, val automatic: Boolean, val summary: String, val expanded: Boolean) : Row

        data class Summary(val index: Int, val text: String) : Row

        /** A long tool output's first row: how many lines it has; a tap opens it in full or folds it again. */
        data class OutputHead(val index: Int, val lines: Int, val failed: Boolean, val open: Boolean) : Row

        /**
         * Of a long tool output, its first lines while [folded], or one
         * stretch of it while open; [last] ends the block its rows make.
         */
        data class Output(
            val index: Int,
            val entry: SessionTranscript.Entry,
            val part: ToolOutput.Span,
            val folded: Boolean,
            val last: Boolean,
        ) : Row {
            val failed: Boolean get() = (entry.kind as? Kind.ToolResult)?.failed == true
            val text: String get() = entry.text.substring(part.start, part.end)
        }
    }

    fun rows(entries: List<SessionTranscript.Entry>, expanded: Set<Int>, openOutputs: Set<Int> = emptySet()): List<Row> {
        val rows = ArrayList<Row>()
        var index = 0
        while (index < entries.size) {
            val compacted = entries[index].kind as? Kind.Compacted
            if (compacted != null) {
                val summary = entries[index].text
                val open = index in expanded && summary.isNotEmpty()
                rows += Row.Compaction(index, compacted.automatic, summary, open)
                if (open) rows += Row.Summary(index, summary)
                index++
                continue
            }
            if (!isTool(entries[index])) {
                rows += Row.Message(index, entries[index])
                index++
                continue
            }
            var end = index
            while (end < entries.size && isTool(entries[end])) end++
            val run = entries.subList(index, end).toList()
            val open = index in expanded
            rows += Row.Tools(index, run, open)
            if (open) run.forEachIndexed { offset, entry -> rows += rows(entry, index + offset, openOutputs) }
            index = end
        }
        return rows
    }

    /**
     * A call or a short output in one row. A long output folds to its first
     * lines under a row that says how long it is; open, it runs over rows of
     * a screenful or so, as one block.
     */
    private fun rows(entry: SessionTranscript.Entry, index: Int, openOutputs: Set<Int>): List<Row> {
        val failed = (entry.kind as? Kind.ToolResult)?.failed ?: return listOf(Row.Message(index, entry))
        if (!ToolOutput.folds(entry.text, failed)) return listOf(Row.Message(index, entry))
        val open = index in openOutputs
        val head = Row.OutputHead(index, ToolOutput.lineCount(entry.text), failed, open)
        if (!open) return listOf(head, Row.Output(index, entry, ToolOutput.preview(entry.text, failed), folded = true, last = true))
        val parts = ToolOutput.parts(entry.text)
        return listOf(head) + parts.mapIndexed { at, part -> Row.Output(index, entry, part, folded = false, last = at == parts.lastIndex) }
    }

    /**
     * A folded run of tool calls in one line, in the words of the agent's
     * own screen. Claude Code's main view folds a run as "Read 3 files, ran
     * 2 shell commands" (2.1.327), and words it as under way while
     * [running] ("Running 1 shell command…"). The other agents' screens
     * fold nothing: they head each call on a line of its own
     * ([SessionTranscript.stepHeadings]), so their runs are summed up in
     * their own tool names, "Ran  git status" for one call and "Ran ×2 ·
     * read_file" for more, whether running or not. Claude Code's words
     * would count those names only as "called 3 tools".
     */
    fun summary(run: List<SessionTranscript.Entry>, agent: SessionTranscript.Agent, running: Boolean): String =
        when (agent) {
            SessionTranscript.Agent.CLAUDE_CODE -> claudeCodeSummary(run, running)
            SessionTranscript.Agent.CODEX, SessionTranscript.Agent.GROK, SessionTranscript.Agent.ANTIGRAVITY -> tally(run)
        }

    /**
     * Where the run of tool calls under way starts in [entries]: the run the
     * conversation ends in, while the agent is [working] and a call of that
     * run has no result yet. Claude Code writes most calls with their
     * result, as they end (2.1.333), and some as they start (2.1.334); a
     * call without its result is one whose id the transcript's [openCalls]
     * still holds. Calls made together end in any order, so any of them
     * counts. A call the log gave no id is under way while it ends the run.
     */
    fun runUnderWay(entries: List<SessionTranscript.Entry>, openCalls: Set<String>, working: Boolean): Int? {
        if (!working || entries.isEmpty() || !isTool(entries.last())) return null
        val start = entries.indexOfLast { !isTool(it) } + 1
        val out = (start until entries.size).any { index ->
            val entry = entries[index]
            if (entry.kind !is Kind.Tool) return@any false
            val id = entry.call
            if (id != null) id in openCalls else index == entries.lastIndex
        }
        return if (out) start else null
    }

    /**
     * A Claude Code run as its main view folds it (2.1.327): what the calls
     * did, in Claude Code's order, the first part capitalised and the rest
     * joined by commas ("Edited 2 files +5 -1, read 1 file, ran 2 shell
     * commands"). Edits count the files changed and the lines added and
     * removed, a tool server goes by its name ("called tracker 2 times"), a
     * lone agent by its description. While [running] the verbs are the ones
     * for work under way and the line ends in "…". Its detailed view
     * (ctrl+o) shows the calls themselves.
     */
    private fun claudeCodeSummary(run: List<SessionTranscript.Entry>, running: Boolean): String {
        fun verb(done: String, doing: String) = if (running) doing else done
        fun count(n: Int, noun: String, nouns: String) = "$n ${if (n == 1) noun else nouns}"
        val calls = run.mapNotNull { entry -> (entry.kind as? Kind.Tool)?.let { it.name to entry.text } }
        if (calls.isEmpty()) return "…"
        fun of(names: List<String>) = calls.count { (name, _) -> name in names }
        val parts = ArrayList<String>()

        // Edits: the files changed, and the lines added and removed.
        val edited = calls.filter { (name, _) -> name in EDIT_TOOLS }.map { (_, input) -> firstLine(input) }.toSet()
        if (edited.isNotEmpty()) {
            val (added, removed) = changedLines(run)
            var part = "${verb("edited", "editing")} ${count(edited.size, "file", "files")}"
            if (added > 0) part += " +$added"
            if (removed > 0) part += " -$removed"
            parts += part
        }
        val searches = of(SEARCH_TOOLS)
        if (searches > 0) parts += "${verb("searched for", "searching for")} ${count(searches, "pattern", "patterns")}"
        val reads = of(listOf("Read"))
        if (reads > 0) parts += "${verb("read", "reading")} ${count(reads, "file", "files")}"
        val lists = of(listOf("LS"))
        if (lists > 0) parts += "${verb("listed", "listing")} ${count(lists, "directory", "directories")}"
        // Tool servers, by name: "called tracker 2 times".
        val servers = calls.mapNotNull { (name, _) -> if (name.startsWith("mcp__")) name.removePrefix("mcp__").substringBefore("__") else null }
        if (servers.isNotEmpty()) {
            var part = "${verb("called", "calling")} ${servers.distinct().joinToString(", ")}"
            if (servers.size > 1) part += " ${count(servers.size, "time", "times")}"
            parts += part
        }
        val agents = calls.filter { (name, _) -> name in AGENT_TOOLS }.map { (_, input) -> firstLine(input) }
        when {
            agents.isEmpty() -> {}
            agents.size == 1 && agents[0].isNotEmpty() -> parts += "${verb("ran", "running")} agent · ${agents[0]}"
            else -> parts += "${verb("ran", "running")} ${count(agents.size, "agent", "agents")}"
        }
        val other = calls.count { (name, _) -> name !in NAMED_TOOLS && !name.startsWith("mcp__") }
        if (other > 0) parts += "${verb("called", "calling")} ${count(other, "tool", "tools")}"
        val shell = of(listOf("Bash"))
        if (shell > 0) parts += "${verb("ran", "running")} ${count(shell, "shell command", "shell commands")}"
        val joined = parts.joinToString(", ")
        val summary = joined.take(1).uppercase() + joined.drop(1)
        return if (running) "$summary…" else summary
    }

    /** Edits, counted by the files they changed. */
    private val EDIT_TOOLS = listOf("Edit", "MultiEdit", "Write", "NotebookEdit")

    /** Searches, counted as patterns. */
    private val SEARCH_TOOLS = listOf("Grep", "Glob")

    /** Agents, named by their description when there is one. */
    private val AGENT_TOOLS = listOf("Task", "Agent")

    /**
     * The tools Claude Code's line names by what they did; a call to any
     * other, but for a tool server's, counts as one of "called N tools".
     */
    private val NAMED_TOOLS = listOf("Edit", "MultiEdit", "Write", "NotebookEdit", "Grep", "Glob", "Read", "LS", "Task", "Agent", "Bash")

    /**
     * The lines a run's edits added and removed, from what their results say
     * first ("Added 2 lines, removed 1 line", "Wrote 3 lines to …"). Only a
     * count of lines counts: a shell command's output ("added 3 packages,
     * removed 1 package") says nothing of the edits.
     */
    private fun changedLines(run: List<SessionTranscript.Entry>): Pair<Long, Long> {
        var added = 0L
        var removed = 0L
        for (entry in run) {
            if (entry.kind != Kind.ToolResult(false)) continue
            val parts = firstLine(entry.text).split(", ")
            fun count(word: String): Int = parts.firstOrNull { it.startsWith(word) }?.let { lineCount(it.removePrefix(word)) } ?: 0
            added += count("Added ") + count("Wrote ")
            removed += count("removed ") + count("Removed ")
        }
        return added to removed
    }

    /** The text before its first line feed, without a carriage return before that. */
    private fun firstLine(text: String): String {
        val end = text.indexOf('\n')
        return if (end < 0) text else text.substring(0, end).removeSuffix("\r")
    }

    /** The number of lines in what follows "Added " ("2 lines"), or 0 when what follows is not a count of lines. */
    private fun lineCount(rest: String): Int {
        val words = rest.split(' ')
        if (words.size < 2 || (words[1] != "line" && words[1] != "lines")) return 0
        val number = words[0]
        if (number.isEmpty() || number.length > 9 || !number.all { it in '0'..'9' }) return 0
        return number.toInt()
    }

    /**
     * A run in the agent's own tool names, for the agents whose screens head
     * each step: "Ran  git status" for one call; "Ran ×2 · read_file" for
     * more, in the order they first ran.
     */
    private fun tally(run: List<SessionTranscript.Entry>): String {
        val counts = LinkedHashMap<String, Int>()
        var only = ""
        for (entry in run) {
            val kind = entry.kind as? Kind.Tool ?: continue
            counts[kind.name] = (counts[kind.name] ?: 0) + 1
            only = entry.text
        }
        if (counts.isEmpty()) return "…"
        if (counts.size == 1 && counts.values.first() == 1) {
            val name = counts.keys.first()
            return if (only.isEmpty()) name else "$name  ${SessionTranscriptScanner.oneLine(only)}"
        }
        return counts.entries.joinToString(" · ") { (name, count) -> if (count > 1) "$name ×$count" else name }
    }

    /** Results in the run that failed; a failure shows while the run is folded. */
    fun failedCount(run: List<SessionTranscript.Entry>): Int = run.count { (it.kind as? Kind.ToolResult)?.failed == true }

    private fun isTool(entry: SessionTranscript.Entry): Boolean = entry.kind is Kind.Tool || entry.kind is Kind.ToolResult
}
