package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.AgentText
import app.local1st.muxview.agent.GrokTurnEnds
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.InterruptedIOException
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.CodingErrorAction

/**
 * A coding agent's session log (Claude Code, Codex) read as a conversation.
 * These are JSON Lines files, often tens of megabytes, where most bytes are
 * bookkeeping; only the turns are kept, with tool output cut short.
 *
 * Kotlin port of `apple/Sources/MuxviewCore/Transcript/SessionTranscript.swift`; keep the
 * two in step.
 */
data class SessionTranscript(
    val agent: Agent,
    val title: String?,
    val entries: List<Entry>,
    /** What the log says about the run itself, as of its last line. */
    val run: Run = Run(),
    /**
     * Messages sent while the agent was busy that it holds for later, oldest
     * first. Claude Code logs them as they arrive and writes them into the
     * conversation once it reads them.
     */
    val queued: List<String> = emptyList(),
    /**
     * The person's messages Claude Code took back so far (stopped before an
     * answer, or rewound), which are no longer in [entries]. A message that
     * replaces one sits where the taken-back one was.
     */
    val takenBackMessages: Int = 0,
    /**
     * Background work started and not yet reported back, oldest first. The
     * log cannot tell a task that died with an earlier process from one that
     * runs; Claude Code's screen can (`ClaudeScreens.background`).
     */
    val background: List<BackgroundTask> = emptyList(),
    /**
     * The calls the log holds without their result, by id: under way, or cut
     * off with the process that made them. Claude Code writes most calls when
     * they end, with their result (2.1.333), and some as they start
     * (2.1.334); what its screen draws as under way is told from a call that
     * has come back by this (`ClaudeScreens.unlogged`).
     */
    val openCalls: Set<String> = emptySet(),
) {
    enum class Agent {
        CLAUDE_CODE,
        CODEX,
        GROK,
        ANTIGRAVITY,
        ;

        /**
         * Its screen heads each tool call on a line of its own (Codex's "• Ran git status", Grok
         * Build's "◈ Ran …", the Antigravity CLI's "● Ran (ls -la)"), where Claude Code folds a run
         * into one line.
         */
        val headsEachStep: Boolean get() = this != CLAUDE_CODE

        /** The app's kind of agent that writes such logs. */
        val kind: AgentKind
            get() = when (this) {
                CLAUDE_CODE -> AgentKind.CLAUDE
                CODEX -> AgentKind.CODEX
                GROK -> AgentKind.GROK
                ANTIGRAVITY -> AgentKind.AGY
            }

        companion object {
            fun of(kind: AgentKind): Agent = when (kind) {
                AgentKind.CLAUDE -> CLAUDE_CODE
                AgentKind.CODEX -> CODEX
                AgentKind.GROK -> GROK
                AgentKind.AGY -> ANTIGRAVITY
            }
        }
    }

    /** Work Claude Code started in the background (a shell command, an agent) that has not reported back yet. */
    data class BackgroundTask(
        val id: String,
        val kind: Kind,
        /** The call's own description ("Run the full test suite"); may be empty. */
        val title: String,
    ) {
        enum class Kind { SHELL, AGENT }
    }

    data class Run(
        /** The model of the latest answer, as the API names it (`claude-opus-5-5`). */
        val model: String? = null,
        /** The effort the latest answer ran at (`low` … `max`). */
        val effort: String? = null,
        /** Claude Code's permission mode (`default`, `bypassPermissions`…). */
        val permissionMode: String? = null,
        /** When the latest message was typed, in ms since 1970: the start of the turn in progress. */
        val promptAtMillis: Long? = null,
    )

    data class Entry(
        val kind: Kind,
        val text: String,
        /**
         * When an answer was given and by which model, as Claude Code's
         * detailed view (ctrl+o) heads each one ("06:00 PM claude-opus-5-5").
         * Not part of what the entry is: equality ignores it.
         */
        val reply: Reply? = null,
        /**
         * The mark the terminal puts before a note, where it sets it in the
         * conversation: "⎿" under the line before, "●", "◯", "›", "※",
         * Codex's "■", "•", "⚠". Equality ignores it too.
         */
        val mark: String? = null,
        /**
         * The id the log gives a call (a tool entry), which its result names:
         * what tells a call still under way from one that has come back
         * ([SessionTranscript.openCalls]). Equality ignores it too.
         */
        val call: String? = null,
    ) {
        data class Reply(val atMillis: Long?, val model: String?)

        override fun equals(other: Any?): Boolean = other is Entry && other.kind == kind && other.text == text

        override fun hashCode(): Int = 31 * kind.hashCode() + text.hashCode()

        sealed interface Kind {
            data object User : Kind
            data object Assistant : Kind

            /**
             * What the agent thought on the way, as its log keeps it: Claude
             * Code's thinking, Codex's reasoning summary. The desktop shows
             * it, so the session screen does too.
             */
            data object Thinking : Kind

            /** A tool call; the text is the argument worth showing (a command, a path). */
            data class Tool(val name: String) : Kind
            data class ToolResult(val failed: Boolean) : Kind

            /** What a command typed in the session printed ("Fast mode OFF"). */
            data object Note : Kind

            /**
             * The conversation above was compacted; the text is the summary
             * that replaced it, and [automatic] says no one asked for it.
             */
            data class Compacted(val automatic: Boolean) : Kind

            /**
             * The line Claude Code prints as a turn ends, "✻ Cogitated for
             * 1m 2s · done 6:05 PM": the text is its words before the dot,
             * [atMillis] when the turn ended (the screen writes the clock time).
             */
            data class Turn(val atMillis: Long?) : Kind
        }
    }

    /** What reading a session file from a stream gives back. */
    class Scan(
        val transcript: SessionTranscript?,
        /**
         * The file's text: all of it, or its first `textLimit` bytes cut at
         * a line end when [truncated] is set.
         */
        val head: ByteArray,
        val truncated: Boolean,
    )

    companion object {
        val extensions: Set<String> = setOf("jsonl", "ndjson")

        fun mayContain(name: String): Boolean {
            val last = name.trimEnd('/').substringAfterLast('/')
            val dot = last.lastIndexOf('.')
            return dot > 0 && last.substring(dot + 1).lowercase() in extensions
        }

        /**
         * Each call in a run on a line of its own, as Codex heads its steps
         * ("Ran  git status", "Explored  Read README.md"), cut to one line.
         */
        fun stepHeadings(run: List<Entry>): List<String> = run.mapNotNull { entry ->
            val tool = entry.kind as? Entry.Kind.Tool ?: return@mapNotNull null
            val line = if (entry.text.isEmpty()) tool.name else tool.name + "  " + SessionTranscriptScanner.oneLine(entry.text)
            if (line.length > 90) line.take(89) + "…" else line
        }

        fun parse(text: String): SessionTranscript? {
            val scanner = SessionTranscriptScanner()
            scanner.feed(text.toByteArray(Charsets.UTF_8))
            return scanner.finish()
        }

        /**
         * Reads the stream to its end and closes it, or stops once the file
         * is past [textLimit] and nothing in its first [giveUpAfter] bytes is
         * a conversation, so a large data file is not read through. Size is
         * never an error: a file with no conversation still gives its head.
         *
         * Blocking. An interrupted thread stops it with an
         * [InterruptedIOException]; [progress] gets the bytes read so far and
         * may throw to stop it too.
         */
        fun scan(
            stream: InputStream,
            textLimit: Int,
            giveUpAfter: Int = 4 * 1024 * 1024,
            progress: ((Long) -> Unit)? = null,
        ): Scan = stream.use { input ->
            val scanner = SessionTranscriptScanner()
            val head = ByteArrayOutputStream()
            var seen = 0L
            val buffer = ByteArray(256 * 1024)
            while (true) {
                checkInterrupted()
                val n = input.read(buffer)
                if (n < 0) break
                seen += n
                scanner.feed(buffer, 0, n)
                if (head.size() < textLimit) {
                    head.write(buffer, 0, minOf(n, textLimit - head.size()))
                }
                progress?.invoke(seen)
                if (seen > textLimit && seen > giveUpAfter && !scanner.hasConversation) break
            }
            val truncated = seen > textLimit
            Scan(
                transcript = scanner.finish(),
                head = if (truncated) TextHead.cutAtBoundary(head.toByteArray()) else head.toByteArray(),
                truncated = truncated,
            )
        }
    }
}

/**
 * Feeds on file chunks and keeps the conversation found in them. A chunk may
 * end anywhere, inside a line or inside a UTF-8 character.
 *
 * Not thread-safe: use it from one coroutine or thread at a time.
 */
class SessionTranscriptScanner {
    private val mainEntries = ArrayList<SessionTranscript.Entry>()

    /** The turns of the main conversation so far. A live view; copy it to keep it. */
    val entries: List<SessionTranscript.Entry> get() = mainEntries

    /**
     * Subagent turns. In a main session they are noise between the turns;
     * a subagent's own log holds nothing else, so there they are the
     * conversation.
     */
    private val sideEntries = ArrayList<SessionTranscript.Entry>()
    private var sawSideMessage = false
    private var sawSide = false
    private var onSidechain = false
    var title: String? = null
        private set
    var agent: SessionTranscript.Agent? = null
        private set
    var run = SessionTranscript.Run()
        private set

    /** Claude Code's queue of messages sent while it works. */
    private val queue = ArrayList<String>()

    /** The time on the line being read. */
    private var lineAt: Long? = null
    private var pending = EMPTY
    private var pendingSize = 0
    private var droppingLine = false
    private var sawMessage = false

    /**
     * The main conversation has begun: an entry of it, of any kind. The
     * subagents' turns read before it are dropped then.
     */
    private var sawMain = false

    /**
     * A compaction waiting for its summary, and for the command that asked
     * for it, which Claude Code writes after the break.
     */
    private var compaction: Compaction? = null

    private data class Compaction(val automatic: Boolean, val summary: String)

    /**
     * The Codex turn under way began with the person's message: a compaction
     * inside it is Codex's own, not a `/compact`.
     */
    private var codexTurnPrompted = false

    /**
     * Where each typed Claude Code message began in the entries, by the line
     * it follows (`parentUuid`, "" for none). Claude Code takes a message
     * back when it is stopped before it answers (into its input box), and on
     * a rewind; the next message then follows the same line, and what the
     * taken-back message started is no longer the conversation.
     */
    private val promptStarts = HashMap<String, Pair<String, Int>>()

    /** The person's messages dropped that way so far. */
    private var takenBackMessages = 0

    /** Background work not reported back yet. */
    private val background = ArrayList<SessionTranscript.BackgroundTask>()

    /**
     * Where each of the person's prompts to Grok Build began in [mainEntries], by its
     * `prompt_index`, for the ends of the turns ([GrokTurnEnds]), which its updates file keeps by
     * the same number.
     */
    private val grokPrompts = ArrayList<Pair<Int, Int>>()

    /** What each background call said it does, by call id, until it starts. */
    private val backgroundTitles = HashMap<String, String>()

    /**
     * Calls whose result Claude Code shows from what they were given (an
     * edit's diff, a written file), by call id, until the result comes.
     */
    private val shownCalls = HashMap<String, ShownCall>()

    /**
     * Calls to Claude Code's web-fetch agent, by call id, until the result
     * comes: it shows as a fetch ("Received 5.5KB").
     */
    private val webFetches = HashSet<String>()

    /** Calls of the main conversation whose result has not come yet, by id. */
    private val openCalls = HashSet<String>()

    internal data class ShownCall(val name: String, val input: Map<String, String>)

    /**
     * The Codex `exec` script under way: where its row is, and whether Codex
     * has reported what it did (`item_completed`), which then shows in its
     * place as Codex's screen shows it ("Ran …", "Edited …").
     */
    private var codexScript: CodexScript? = null

    private data class CodexScript(val callId: String, val row: Int, val keepsRow: Boolean, val reported: Boolean)

    /**
     * The heading of the answer being read (its time and model), for the
     * first of its lines that shows, and the id of the last one headed.
     */
    private var pendingReply: SessionTranscript.Entry.Reply? = null
    private var repliedMessage: String? = null

    /** The command each Codex terminal runs, by its process id, for the later writes to it. */
    private val codexTerminals = HashMap<String, String>()

    /**
     * How far Codex's usage limits had gone when it last warned, as its
     * screen tracks it (`RATE_LIMIT_WARNING_THRESHOLDS`).
     */
    private var limitWarnedPrimary = 0
    private var limitWarnedSecondary = 0

    /**
     * True once a user or assistant message has been seen: what makes a whole
     * file a conversation (tool traffic alone may be any program's).
     */
    val hasConversation: Boolean get() = sawMessage || sawSideMessage

    fun feed(chunk: ByteArray, offset: Int = 0, length: Int = chunk.size - offset) {
        require(offset >= 0 && length >= 0 && offset + length <= chunk.size) { "chunk range" }
        val end = offset + length
        var start = offset
        while (start < end) {
            val newline = indexOfNewline(chunk, start, end)
            if (newline < 0) break
            if (droppingLine) {
                droppingLine = false
            } else if (pendingSize == 0) {
                consume(chunk, start, newline)
            } else {
                appendPending(chunk, start, newline)
                consume(pending, 0, pendingSize)
            }
            clearPending()
            start = newline + 1
        }
        if (start >= end || droppingLine) return
        appendPending(chunk, start, end)
        if (pendingSize > LINE_LIMIT) {
            clearPending()
            droppingLine = true
        }
    }

    /**
     * Ends the reading: what is left without a line end counts as the last
     * line. For a log that may still grow, call [snapshot] instead and keep
     * feeding.
     *
     * [fromInside]: the lines are a stretch of a log known to be a session's,
     * read from inside it (the session screen reads a log from its end).
     * Whatever of the conversation they hold shows then, a run of tool calls
     * with nothing said too: a long one fills a log's end (a research run
     * writes megabytes of results between two messages), and the terminal
     * shows it all the same.
     */
    fun finish(turnEnds: GrokTurnEnds? = null, fromInside: Boolean = false): SessionTranscript? {
        if (pendingSize > 0 && !droppingLine) consume(pending, 0, pendingSize)
        clearPending()
        addCompaction()
        val agent = agent
        if (agent == null || !(hasConversation || (fromInside && (sawMain || sawSide)))) return null
        var shown = (if (sawMain) mainEntries else sideEntries).toList()
        // How Grok Build's turns ended, read from its updates file, each under its turn.
        if (agent == SessionTranscript.Agent.GROK && sawMain && turnEnds != null) shown = placing(turnEnds, shown, grokPrompts)
        return SessionTranscript(agent, title, shown, run, queue.toList(), takenBackMessages, background.toList(), openCalls.toSet())
    }

    /**
     * The conversation read so far, as [finish] would give it, while this
     * scanner keeps a half-written last line for the next [feed].
     */
    fun snapshot(turnEnds: GrokTurnEnds? = null, fromInside: Boolean = false): SessionTranscript? =
        copy().finish(turnEnds, fromInside)

    /** An independent scanner in the same state (the Swift scanner is a value type). */
    fun copy(): SessionTranscriptScanner {
        val other = SessionTranscriptScanner()
        other.mainEntries.addAll(mainEntries)
        other.sideEntries.addAll(sideEntries)
        other.sawSideMessage = sawSideMessage
        other.sawSide = sawSide
        other.onSidechain = onSidechain
        other.title = title
        other.agent = agent
        other.run = run
        other.queue.addAll(queue)
        other.lineAt = lineAt
        other.pending = pending.copyOf(pendingSize)
        other.pendingSize = pendingSize
        other.droppingLine = droppingLine
        other.sawMessage = sawMessage
        other.sawMain = sawMain
        other.compaction = compaction
        other.promptStarts.putAll(promptStarts)
        other.takenBackMessages = takenBackMessages
        other.background.addAll(background)
        other.backgroundTitles.putAll(backgroundTitles)
        other.shownCalls.putAll(shownCalls)
        other.webFetches.addAll(webFetches)
        other.openCalls.addAll(openCalls)
        other.codexScript = codexScript
        other.pendingReply = pendingReply
        other.repliedMessage = repliedMessage
        other.codexTerminals.putAll(codexTerminals)
        other.limitWarnedPrimary = limitWarnedPrimary
        other.limitWarnedSecondary = limitWarnedSecondary
        other.grokPrompts.addAll(grokPrompts)
        return other
    }

    // region Lines

    private fun appendPending(bytes: ByteArray, from: Int, to: Int) {
        val needed = pendingSize + (to - from)
        if (needed > pending.size) pending = pending.copyOf(maxOf(needed, pending.size * 2, 1024))
        System.arraycopy(bytes, from, pending, pendingSize, to - from)
        pendingSize = needed
    }

    private fun clearPending() {
        pendingSize = 0
        // A long line's buffer is not kept for the short ones that follow.
        if (pending.size > 64 * 1024) pending = EMPTY
    }

    private fun consume(bytes: ByteArray, from: Int, to: Int) {
        val length = to - from
        if (length <= 1) return
        if (length > UNFILTERED_LINE_LIMIT && MARKERS.none { contains(bytes, from, to, it) }) return
        val text = decodeUtf8(bytes, from, to) ?: return
        val line = parseJson(text) as? JsonVal.Obj ?: return
        val type = line["type"].string ?: return
        lineAt = (line["timestamp"].string ?: line["created_at"].string)?.let(::parseTime)

        if (type in AGY_STEP_TYPES && line["step_index"] != null) {
            agyStep(line, type)
            return
        }
        when (type) {
            "user", "assistant" -> {
                val message = line["message"] as? JsonVal.Obj
                if (message == null) {
                    // Grok writes the message itself as the line.
                    if (line["content"] != null) grokLine(line, type)
                    return
                }
                claudeMessage(line, message, role = type)
            }
            "system" -> {
                // Grok's log opens with its system prompt, as a line of its own.
                if (line["subtype"] == null && line["content"] is JsonVal.Str) {
                    if (agent == null) agent = SessionTranscript.Agent.GROK
                    return
                }
                claudeSystem(line)
            }
            "tool_result", "backend_tool_call" -> grokLine(line, type)
            "attachment" -> {
                val attachment = line["attachment"] as? JsonVal.Obj ?: return
                if (attachment["type"].string == "queued_command") {
                    // A message sent while Claude Code worked, read in the middle of its turn.
                    claudeQueuedCommand(line, attachment)
                } else if (!line["isSidechain"].isTrue) {
                    // What Claude Code prints for the files, skills and hooks it read in.
                    val note = attachmentNote(attachment) ?: return
                    if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
                    add(Kind.Note, clipped(note, NOTE_LIMIT), mark = attachmentMark(attachment))
                }
            }
            "queue-operation" -> claudeQueue(line)
            "ai-title" -> line["aiTitle"].string?.takeIf { it.isNotEmpty() }?.let { title = it }
            "summary" -> if (title == null) {
                line["summary"].string?.takeIf { it.isNotEmpty() }?.let { title = it }
            }
            "permission-mode" -> line["permissionMode"].string?.takeIf { it.isNotEmpty() }?.let {
                run = run.copy(permissionMode = it)
            }
            "turn_context" -> (line["payload"] as? JsonVal.Obj)?.let { payload ->
                // Codex writes the model and effort of each turn ahead of it.
                payload["model"].string?.takeIf { it.isNotEmpty() }?.let { run = run.copy(model = it) }
                payload["effort"].string?.takeIf { it.isNotEmpty() }?.let { run = run.copy(effort = it) }
                // And the permissions it ran under, as one of `/permissions`' presets.
                AgentStartOptions.codexPreset(
                    approval = payload["approval_policy"].string,
                    reviewer = payload["approvals_reviewer"].string,
                    sandbox = (payload["sandbox_policy"] as? JsonVal.Obj)?.get("type").string,
                )?.let { run = run.copy(permissionMode = it) }
            }
            "response_item" -> (line["payload"] as? JsonVal.Obj)?.let { codexItem(it) }
            "event_msg" -> {
                val payload = line["payload"] as? JsonVal.Obj ?: return
                when (payload["type"].string) {
                    "task_started" -> codexTurnPrompted = false
                    "turn_aborted" -> {
                        // A turn stopped from the keyboard; Codex's own screen says so.
                        if (payload["reason"].string != "interrupted") return
                        if (agent == null) agent = SessionTranscript.Agent.CODEX
                        add(Kind.Note, "Conversation interrupted - use /feedback if something went wrong", mark = "■")
                    }
                    "task_complete" -> {
                        if (agent == null) agent = SessionTranscript.Agent.CODEX
                        val error = (payload["error"] as? JsonVal.Obj)?.get("message").string ?: payload["error"].string
                        if (!error.isNullOrEmpty()) {
                            // "■ You've hit your usage limit…", in red on Codex's screen.
                            add(Kind.Note, clipped(error, NOTE_LIMIT), mark = "■")
                        }
                        // "Worked for 1m 50s • 2:39 PM" under the turn's answer.
                        val ms = (payload["duration_ms"] as? JsonVal.Num)?.value
                        if (ms != null) {
                            val at = (payload["completed_at"] as? JsonVal.Num)?.value?.let { (it * 1000).toLong() } ?: lineAt
                            add(Kind.Turn(at), "Worked for " + codexElapsed((ms / 1000).toInt()))
                        }
                    }
                    "item_completed" -> (payload["item"] as? JsonVal.Obj)?.let { codexReported(it) }
                    // "Heads up, you have less than 25% of your weekly limit left…",
                    // as Codex's screen warns while it runs.
                    "token_count" -> (payload["rate_limits"] as? JsonVal.Obj)?.let { limits ->
                        for (warning in codexLimitWarnings(limits)) add(Kind.Note, warning, mark = "⚠")
                    }
                }
            }
            "compacted" -> {
                // Codex replaced the history above with a summary for the model
                // ("Context compacted" on its screen). Codex 0.16x keeps that
                // summary encrypted (`message` is empty); older ones wrote it out.
                if (agent == null) agent = SessionTranscript.Agent.CODEX
                addCompaction()
                val summary = ((line["payload"] as? JsonVal.Obj)?.get("message").string ?: "").trim(::isSpaceOrNewline)
                compaction = Compaction(automatic = codexTurnPrompted, summary = clipped(summary, MESSAGE_LIMIT))
            }
            // Older Codex logs write the item itself as the line; Grok writes
            // its reasoning's summary as a line of its own.
            "message", "function_call", "function_call_output", "local_shell_call",
            "custom_tool_call", "custom_tool_call_output", "reasoning" ->
                if (type == "reasoning" && agent == SessionTranscript.Agent.GROK) grokLine(line, type) else codexItem(line)
        }
    }

    // region Grok Build

    /**
     * A line of Grok's `chat_history.jsonl`: the messages it sends the
     * model, as the model takes them. The person's words come wrapped in
     * `<user_query>`, among `user` lines of context Grok writes itself.
     */
    private fun grokLine(line: JsonVal.Obj, type: String) {
        if (agent == null) agent = SessionTranscript.Agent.GROK
        when (type) {
            "user" -> {
                val blocks = line["content"].objects.orEmpty()
                var text = blocks.mapNotNull { it["text"].string }.joinToString("\n")
                if (blocks.isEmpty()) line["content"].string?.let { text = it }
                val reason = line["synthetic_reason"].string
                val prompt = (line["prompt_index"] as? JsonVal.Num)?.value?.toInt()
                if (prompt != null && !onSidechain) grokPrompts += prompt to mainEntries.size
                if (reason == "compaction_meta" && !text.startsWith("<")) {
                    // What replaced the conversation above when it was compacted.
                    addCompaction()
                    compaction = Compaction(automatic = true, summary = clipped(text.trim(::isSpaceOrNewline), MESSAGE_LIMIT))
                    return
                }
                val typed = GrokUserText.typed(text, reason, prompted = line["prompt_index"] != null)
                if (typed != null) {
                    if (!onSidechain) run = run.copy(promptAtMillis = lineAt ?: run.promptAtMillis)
                    add(Kind.User, clipped(typed, MESSAGE_LIMIT))
                } else {
                    GrokUserText.note(text, reason)?.let { add(Kind.Note, clipped(it, NOTE_LIMIT), mark = "•") }
                }
            }
            "assistant" -> {
                val model = line["model_id"].string
                if (!model.isNullOrEmpty()) run = run.copy(model = model)
                line["reasoning_effort"].string?.takeIf { it.isNotEmpty() }?.let { run = run.copy(effort = it) }
                val text = (line["content"].string ?: resultText(line["content"])).trim(::isSpaceOrNewline)
                if (text.isNotEmpty()) {
                    pendingReply = SessionTranscript.Entry.Reply(lineAt, model)
                    add(Kind.Assistant, clipped(text, MESSAGE_LIMIT))
                }
                for (call in line["tool_calls"].objects.orEmpty()) {
                    var input: JsonVal? = call["arguments"]
                    input.string?.let { json -> parseJson(json)?.let { input = it } }
                    val name = call["name"].string ?: "tool"
                    add(Kind.Tool(grokToolName(name)), grokToolInput(name, input))
                }
            }
            "reasoning" -> {
                // Grok keeps its reasoning encrypted; the summary is what it shows.
                val text = line["summary"].objects.orEmpty()
                    .mapNotNull { it["text"].string?.trim(::isSpaceOrNewline) }
                    .filter { it.isNotEmpty() }
                    .joinToString("\n\n")
                if (text.isNotEmpty()) add(Kind.Thinking, clipped(text, MESSAGE_LIMIT))
            }
            "tool_result" -> {
                var text = resultText(line["content"])
                var failed = false
                // A command's result starts with its exit code: `exit: 0`.
                if (text.startsWith("exit: ")) {
                    val first = text.takeWhile { !isNewlineChar(it) }
                    val code = first.removePrefix("exit: ").trim(' ', '\t').toIntOrNull()
                    if (code != null) {
                        failed = code != 0
                        text = text.substring(first.length).trim(::isNewlineChar)
                    }
                }
                if (text.isNotEmpty() || failed) add(Kind.ToolResult(failed), text)
            }
            "backend_tool_call" -> {
                // A search the model ran on xAI's side.
                val kind = line["kind"] as? JsonVal.Obj
                val action = kind?.get("action") as? JsonVal.Obj
                val query = action?.get("query").string ?: ""
                add(Kind.Tool(kind?.get("tool_type").string ?: "web_search"), query)
            }
        }
    }

    // endregion

    // region Antigravity CLI

    /**
     * A step of an Antigravity CLI conversation, as its
     * `transcript_full.jsonl` keeps it: what was asked, what the model said
     * and called, what each call gave back.
     */
    private fun agyStep(step: JsonVal.Obj, type: String) {
        if (agent == null) agent = SessionTranscript.Agent.ANTIGRAVITY
        when (type) {
            "USER_INPUT" -> {
                val typed = AgyUserText.typed(step["content"].string ?: "") ?: return
                if (!onSidechain) run = run.copy(promptAtMillis = lineAt ?: run.promptAtMillis)
                add(Kind.User, clipped(typed, MESSAGE_LIMIT))
            }
            "PLANNER_RESPONSE" -> {
                val model = step["model"].string
                if (!model.isNullOrEmpty()) run = run.copy(model = model)
                step["thinking"].string?.trim(::isSpaceOrNewline)?.takeIf { it.isNotEmpty() }?.let {
                    add(Kind.Thinking, clipped(it, MESSAGE_LIMIT))
                }
                step["content"].string?.trim(::isSpaceOrNewline)?.takeIf { it.isNotEmpty() }?.let {
                    pendingReply = SessionTranscript.Entry.Reply(lineAt, model)
                    add(Kind.Assistant, clipped(it, MESSAGE_LIMIT))
                }
                for (call in step["tool_calls"].objects.orEmpty()) {
                    val name = call["name"].string ?: "tool"
                    add(Kind.Tool(agyToolName(name)), agyToolInput(name, call["args"]))
                }
            }
            "GENERIC" -> {
                // A call's result; the CLI heads a command's with its times.
                var failed = step["status"].string == "ERROR"
                var text = resultText(step["content"]).split(LINE_BREAK)
                    .filter { !it.startsWith("Created At: ") && !it.startsWith("Completed At: ") }
                    .joinToString("\n")
                    .replace("\r", "")
                    .trim(::isSpaceOrNewline)
                agyExitCode(text)?.let { failed = failed || it != 0 }
                step["error"].string?.trim(::isSpaceOrNewline)?.takeIf { it.isNotEmpty() }?.let { error ->
                    failed = true
                    text = if (text.isEmpty()) error else text + "\n" + error
                }
                if (text.isNotEmpty() || failed) add(Kind.ToolResult(failed), clipped(text, TOOL_RESULT_LIMIT))
            }
            "ERROR_MESSAGE" -> {
                // An API error the CLI shows and retries ("No capacity available…").
                val error = step["error"].string?.trim(::isSpaceOrNewline)?.takeIf { it.isNotEmpty() } ?: return
                add(Kind.Note, clipped(error, NOTE_LIMIT), mark = "⚠")
            }
            "CHECKPOINT" -> {
                // The summary a compaction left in place of the conversation above.
                val summary = (step["content"].string ?: "").trim(::isSpaceOrNewline)
                addCompaction()
                compaction = Compaction(automatic = true, summary = clipped(summary, MESSAGE_LIMIT))
            }
            // SYSTEM_MESSAGE: notes the CLI writes for the model alone.
        }
    }

    // endregion

    private fun add(
        kind: SessionTranscript.Entry.Kind,
        text: String,
        mark: String? = null,
        call: String? = null,
        keepingCompaction: Boolean = false,
    ) {
        if (!keepingCompaction) addCompaction()
        val isMessage = kind == Kind.User || kind == Kind.Assistant
        if (onSidechain) {
            // Once the main conversation has begun these are never shown.
            if (sawMain) return
            sideEntries.add(SessionTranscript.Entry(kind, text, mark = mark, call = call))
            sawSide = true
            if (isMessage) sawSideMessage = true
        } else {
            val reply = pendingReply.takeIf { kind == Kind.Assistant }
            if (reply != null) pendingReply = null
            mainEntries.add(SessionTranscript.Entry(kind, text, reply, mark, call))
            if (isMessage) sawMessage = true
            if (!sawMain) {
                sawMain = true
                sideEntries.clear()
            }
        }
    }

    /** The break a compaction left, once what follows it is known. */
    private fun addCompaction() {
        val compaction = compaction ?: return
        this.compaction = null
        val side = onSidechain
        onSidechain = false
        try {
            add(Kind.Compacted(compaction.automatic), compaction.summary, keepingCompaction = true)
        } finally {
            onSidechain = side
        }
    }

    // endregion

    // region Claude Code

    /**
     * Lines Claude Code writes about the session itself: a compaction, the
     * commands typed into it, its notices (the API retrying), the recap it
     * writes while the person is away, how long each turn took and stop
     * hooks that had something to say.
     */
    private fun claudeSystem(line: JsonVal.Obj) {
        if (line["isSidechain"].isTrue) return
        when (line["subtype"].string) {
            "turn_duration" -> {
                // "✻ Cogitated for 1m 2s · done 6:05 PM", its verb picked by the line's id.
                val ms = (line["durationMs"] as? JsonVal.Num)?.value ?: return
                if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
                add(Kind.Turn(lineAt), turnVerb(line["uuid"].string ?: "") + " for " + duration(ms))
            }
            "stop_hook_summary" -> {
                val note = stopHookNote(line) ?: return
                if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
                add(Kind.Note, clipped(note, NOTE_LIMIT), mark = "●")
            }
            "compact_boundary" -> {
                // A log's end may begin here: the break shows, with what follows.
                if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
                addCompaction()
                val trigger = (line["compactMetadata"] as? JsonVal.Obj)?.get("trigger").string
                compaction = Compaction(automatic = trigger == "auto", summary = "")
            }
            "local_command" -> {
                // A command handled by Claude Code itself (/fast, /restart) or what it printed.
                val text = line["content"].string ?: return
                if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
                addMessage(Kind.User, text)
            }
            "informational", "away_summary" -> {
                // "● Goal still active · the API was unavailable…", "※ recap: …".
                val text = line["content"].string ?: return
                if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
                val note = noteText(text)
                if (note.isEmpty()) return
                if (line["subtype"].string == "away_summary") add(Kind.Note, "recap: $note", mark = "※") else add(Kind.Note, note, mark = "●")
            }
        }
    }

    /** A user line someone typed, as opposed to a tool's result sent back. */
    private fun isTyped(content: JsonVal?): Boolean {
        content.string?.let { return !isOutput(it) }
        val blocks = content.objects ?: return false
        return blocks.none { it["type"].string == "tool_result" } && blocks.any { it["type"].string == "text" }
    }

    /**
     * Drops what a message Claude Code took back left, once a typed message
     * follows the same line as it. Logs without `parentUuid` (older ones,
     * hand-made ones) are read as they are.
     */
    private fun takeBack(before: JsonVal.Obj) {
        val uuid = before["uuid"].string ?: return
        val parent = before["parentUuid"] ?: return
        val key = (parent as? JsonVal.Str)?.value.orEmpty()
        val earlier = promptStarts[key]
        if (earlier != null && earlier.first != uuid && earlier.second <= mainEntries.size) {
            val dropped = mainEntries.subList(earlier.second, mainEntries.size)
            // A compaction break written in front of the message stays.
            val breaks = dropped.filter { it.kind is Kind.Compacted }
            takenBackMessages += dropped.count { it.kind == Kind.User }
            dropped.clear()
            mainEntries.addAll(breaks)
            promptStarts.values.removeAll { it.second >= earlier.second }
        }
        promptStarts[key] = uuid to mainEntries.size
    }

    /** Log times are ISO 8601 in UTC, with or without fractions of a second. */
    private fun parseTime(text: String): Long? = runCatching { java.time.Instant.parse(text).toEpochMilli() }.getOrNull()

    private fun claudeMessage(line: JsonVal.Obj, message: JsonVal.Obj, role: String) {
        // Notes the client wrote for the model are not the conversation. Another
        // session's message is marked so too, and Claude Code shows it all the same
        // ("› Message from @…").
        if (line["isMeta"].isTrue && origin(line) != "peer") return
        if (line["isCompactSummary"].isTrue) {
            // The summary that replaced a compacted history: kept with the break.
            val summary = compactSummary(message["content"])
            compaction = (compaction ?: Compaction(automatic = false, summary = "")).copy(summary = summary)
            return
        }
        if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
        onSidechain = line["isSidechain"].isTrue
        try {
            val kind = if (role == "user") Kind.User else Kind.Assistant
            val content = message["content"]
            if (!onSidechain && kind == Kind.User) {
                noteBackgroundStart(line, content)
                val notice = content.string?.let(::taskNotification)
                if (notice != null) {
                    // Background work reporting back starts a turn of its own;
                    // Claude Code shows it as a line of its own, not as the person's.
                    run = run.copy(promptAtMillis = lineAt ?: run.promptAtMillis)
                    finishBackground(notice)
                    return
                }
            }
            val origin = origin(line)
            val sender = sender(line)
            if (!onSidechain) {
                if (kind == Kind.Assistant) {
                    // "<synthetic>" marks a message Claude Code wrote itself.
                    message["model"].string?.takeIf { it.isNotEmpty() && !it.startsWith("<") }?.let { run = run.copy(model = it) }
                    line["effort"].string?.takeIf { it.isNotEmpty() }?.let { run = run.copy(effort = it) }
                    // One heading per answer, over the first of its lines that shows.
                    val id = message["id"].string
                    if (id == null || id != repliedMessage) {
                        repliedMessage = id
                        pendingReply = SessionTranscript.Entry.Reply(lineAt, message["model"].string)
                    }
                } else if (isTyped(content)) {
                    run = run.copy(promptAtMillis = lineAt ?: run.promptAtMillis)
                    takeBack(before = line)
                }
            }
            content.string?.let {
                addMessage(kind, it, origin, sender)
                return
            }
            val blocks = content.objects ?: return
            for (block in blocks) {
                when (block["type"].string) {
                    "text" -> block["text"].string?.let { addMessage(kind, it, origin, sender) }
                    "thinking" -> {
                        // Most are empty: only a signature, nothing to read.
                        val text = block["thinking"].string.orEmpty().trim(::isSpaceOrNewline)
                        if (text.isNotEmpty()) add(Kind.Thinking, clipped(text, MESSAGE_LIMIT))
                    }
                    // A tool the API runs (the advisor); its result comes back encrypted.
                    "server_tool_use" -> add(Kind.Tool(block["name"].string ?: "tool"), inputSummary(block["input"]))
                    // Encrypted; Claude Code says only how the call went.
                    "advisor_tool_result" -> advisorResult(block["content"])?.let { (text, failed) ->
                        add(Kind.ToolResult(failed), text)
                    }
                    "tool_use" -> {
                        val name = block["name"].string ?: "tool"
                        val input = block["input"] as? JsonVal.Obj
                        val id = block["id"].string
                        val webFetch = isWebFetch(name, block["input"])
                        if (id != null) {
                            if (!onSidechain && input != null && input["run_in_background"].isTrue) {
                                val said = input["description"].string ?: input["command"].string ?: ""
                                backgroundTitles[id] = clipped(said, TITLE_LIMIT)
                            }
                            if (name in SHOWN_RESULT_TOOLS) {
                                val strings = input?.map.orEmpty().mapNotNull { (key, value) -> value.string?.let { key to it } }.toMap()
                                shownCalls[id] = ShownCall(name, strings)
                            }
                            if (webFetch) webFetches.add(id)
                            if (!onSidechain) openCalls.add(id)
                        }
                        add(Kind.Tool(if (webFetch) WEB_FETCH_NAME else name), toolInput(name, block["input"]), call = id)
                    }
                    "tool_result" -> {
                        val failed = block["is_error"].isTrue
                        var text = resultText(block["content"])
                        val id = block["tool_use_id"].string
                        id?.let { openCalls.remove(it) }
                        val call = id?.let { shownCalls.remove(it) }
                        val webFetch = id != null && webFetches.remove(id)
                        if (!failed) {
                            // What Claude Code shows under the call: an edit's diff, the
                            // lines written, the size of an image read.
                            shownResult(call, line["toolUseResult"], text)?.let { text = clipped(it, TOOL_RESULT_LIMIT) }
                        }
                        if (webFetch && !failed) {
                            // A fetch's line ("Received 5.5KB"), then what an
                            // agent's detailed view shows.
                            webFetchResult(line["toolUseResult"])?.let { fetched ->
                                text = if (text.isEmpty()) fetched else clipped("$fetched\n\n$text", TOOL_RESULT_LIMIT)
                            }
                        }
                        if (text.isNotEmpty() || failed) add(Kind.ToolResult(failed), text)
                    }
                    // A kind of block this reader does not know yet: its text
                    // still shows (an image, an encrypted result has none).
                    else -> block["text"].string?.let { addMessage(kind, it, origin, sender) }
                }
            }
            // A pasted image: "⎿ [Image #1]" under the message, one per image.
            if (kind == Kind.User && (origin == null || origin in ClaudeTranscriptRules.personOrigins)) {
                val images = blocks.count { it["type"].string == "image" }
                for (number in 1..images) add(Kind.Note, "[Image #$number]", mark = "⎿")
            }
        } finally {
            onSidechain = false
        }
    }

    /**
     * Claude Code reads a message sent while it works at its next step, and
     * logs it as an attachment to that step rather than as a user line.
     * Task notifications and messages from other sessions arrive the same
     * way, and read as they do on a line of their own.
     */
    private fun claudeQueuedCommand(line: JsonVal.Obj, attachment: JsonVal.Obj) {
        val notice = if (line["isSidechain"].isTrue) null else attachment["prompt"].string?.let(::taskNotification)
        if (notice != null) {
            // Background work reporting back in the middle of a turn.
            if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
            finishBackground(notice)
            return
        }
        val origin = origin(attachment)
        val sender = sender(attachment)
        if (origin == null) {
            val mode = attachment["commandMode"].string
            if (mode != null && mode != "prompt") return
        }
        val prompt = attachment["prompt"]
        val text = prompt.string
            ?: prompt.objects?.mapNotNull { if (it["type"].string == "text") it["text"].string else null }?.joinToString("\n")
            ?: return
        if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
        onSidechain = line["isSidechain"].isTrue
        try {
            addMessage(Kind.User, text, origin, sender)
            val images = (attachment["imagePasteIds"] as? JsonVal.Arr)?.items?.size ?: 0
            for (number in 1..images) add(Kind.Note, "[Image #$number]", mark = "⎿")
        } finally {
            onSidechain = false
        }
    }

    /** A call that went to the background: a shell command (`backgroundTaskId`) or an agent (`async_launched`). */
    private fun noteBackgroundStart(line: JsonVal.Obj, content: JsonVal?) {
        val result = line["toolUseResult"] as? JsonVal.Obj ?: return
        val shell = result["backgroundTaskId"].string?.takeIf { it.isNotEmpty() }
        val agentId = result["agentId"].string?.takeIf { it.isNotEmpty() && result["status"].string == "async_launched" }
        val task = when {
            shell != null -> {
                val call = content.objects?.firstOrNull { it["type"].string == "tool_result" }?.get("tool_use_id").string
                SessionTranscript.BackgroundTask(shell, SessionTranscript.BackgroundTask.Kind.SHELL, call?.let(backgroundTitles::remove) ?: "")
            }
            agentId != null ->
                SessionTranscript.BackgroundTask(agentId, SessionTranscript.BackgroundTask.Kind.AGENT, result["description"].string ?: "")
            else -> return
        }
        background.removeAll { it.id == task.id }
        background += task
    }

    /** Claude Code's word that background work ended, shown as its summary ("Background command "Run tests" completed (exit code 0)"). */
    private fun finishBackground(notice: TaskNotice) {
        notice.id?.let { id -> background.removeAll { it.id == id } }
        if (notice.summary.isNotEmpty()) add(Kind.Note, clipped(notice.summary, MESSAGE_LIMIT), mark = "●")
    }

    /**
     * Who Claude Code says wrote a line or attachment (`origin.kind`,
     * 2.1.296 on); null in older logs and on lines it leaves unmarked.
     */
    private fun origin(obj: JsonVal.Obj): String? =
        (obj["origin"] as? JsonVal.Obj)?.get("kind").string ?: obj["origin"].string

    /**
     * The other session a message came from, as Claude Code names it
     * ("Message from @…"): its name, or its socket's.
     */
    private fun sender(obj: JsonVal.Obj): String? {
        val origin = obj["origin"] as? JsonVal.Obj ?: return null
        if (origin["kind"].string != "peer") return null
        origin["name"].string?.takeIf { it.isNotEmpty() }?.let { return it }
        val from = origin["from"].string?.takeIf { it.isNotEmpty() } ?: return null
        return from.split('/').lastOrNull { it.isNotEmpty() }.orEmpty().ifEmpty { from }.removeSuffix(".sock")
    }

    /**
     * The queue as Claude Code logs it: a message joins it as it arrives and
     * leaves it when read (`dequeue` for the next turn, `remove` mid-turn) or
     * when the person takes the queue back to edit (`popAll`).
     */
    private fun claudeQueue(line: JsonVal.Obj) {
        if (agent == null) agent = SessionTranscript.Agent.CLAUDE_CODE
        when (line["operation"].string) {
            "enqueue" -> queue.add(line["content"].string ?: "")
            "dequeue" -> if (queue.isNotEmpty()) queue.removeAt(0)
            "remove" -> {
                val index = line["content"].string?.let { queue.indexOf(it) } ?: -1
                if (index >= 0) queue.removeAt(index) else if (queue.isNotEmpty()) queue.removeAt(0)
            }
            "popAll" -> queue.clear()
        }
    }

    /**
     * Adds a message's text. A user line is the person's only when Claude
     * Code marks it so ([origin]), or, unmarked, when it is none of the
     * shapes the CLI writes; the lists are spec/transcripts/rules.json.
     */
    private fun addMessage(kind: SessionTranscript.Entry.Kind, raw: String, origin: String? = null, sender: String? = null) {
        val rules = ClaudeTranscriptRules
        var text = raw
        if (kind == Kind.User) {
            if (origin != null && origin !in rules.personOrigins) {
                // Written into the conversation for the model: a background
                // task that ended, a message from another session. The
                // screen shows those two; other kinds it keeps to itself.
                val inner = rules.noteOrigins[origin]?.let { element(it, text) }
                if (inner != null) {
                    val note = noteText(inner)
                    if (note.isNotEmpty()) {
                        add(Kind.Note, sender?.let { "Message from @$it: $note" } ?: note, mark = if (origin == "peer") "›" else "●")
                    }
                }
                return
            }
            for (tag in rules.removedTags) text = removingSpans(tag, text)
            val command = span("command-name", text)
            if (command != null) {
                // A slash command arrives wrapped in tags; show what was typed.
                val arguments = span("command-args", text) ?: ""
                text = if (arguments.isEmpty()) command else "$command $arguments"
                if (command == "/compact" && compaction != null) {
                    // Written after the break it caused; it goes above it.
                    add(Kind.User, clipped(text, MESSAGE_LIMIT), keepingCompaction = true)
                    return
                }
            } else if (isOutput(text)) {
                // What a command printed, as the terminal greys it under the command.
                val output = rules.outputTags.mapNotNull { span(it, text) }.joinToString("\n")
                if (compaction != null) {
                    // "Compacted (ctrl+o to see full summary)": the break says it.
                    addCompaction()
                    return
                }
                val note = noteText(output)
                if (note.isNotEmpty()) add(Kind.Note, note, mark = "⎿")
                return
            } else {
                val input = rules.inputTags.firstNotNullOfOrNull { (tag, prefix) -> span(tag, text)?.let { prefix + it } }
                if (input != null) {
                    // A shell command run from the prompt ("! git status").
                    text = input
                } else if (origin == null) {
                    // Older logs don't say who wrote a line; the shapes the CLI writes tell.
                    val trimmed = text.trim(::isSpaceOrNewline)
                    val inner = rules.noteTagsWithoutOrigin.firstOrNull { trimmed.startsWith("<${it.first}>") }?.second
                    if (inner != null) {
                        val note = span(inner, trimmed)?.let(::noteText).orEmpty()
                        if (note.isNotEmpty()) add(Kind.Note, note, mark = "●")
                        return
                    }
                    if (trimmed in rules.noteTextsWithoutOrigin) {
                        // "[Request interrupted by user]", as Claude Code words it under the message.
                        add(Kind.Note, "Interrupted · What should Claude do instead?", mark = "⎿")
                        return
                    }
                    if (rules.hiddenPrefixesWithoutOrigin.any { trimmed.startsWith(it) }) return
                }
            }
            for (tag in rules.unwrappedTags) text = unwrapping(tag, text)
        }
        text = text.trim(::isSpaceOrNewline)
        if (text.isEmpty()) return
        add(kind, clipped(text, MESSAGE_LIMIT))
    }

    // endregion

    // region Codex

    private fun codexItem(item: JsonVal.Obj) {
        when (item["type"].string) {
            "message" -> {
                val role = item["role"].string
                if (role != "user" && role != "assistant") return
                val blocks = item["content"].objects ?: return
                if (agent == null) agent = SessionTranscript.Agent.CODEX
                val texts = blocks.mapNotNull { it["text"].string }
                if (role == "user") {
                    // Codex and its apps also send setup in the user's name.
                    val typed = CodexUserText.typed(texts) ?: return
                    if (!onSidechain) run = run.copy(promptAtMillis = lineAt ?: run.promptAtMillis)
                    codexTurnPrompted = true
                    add(Kind.User, clipped(typed, MESSAGE_LIMIT))
                } else {
                    // A plan from Plan mode comes in tags; Codex's screen shows it as "Proposed Plan".
                    // Memory citations are for the app; Codex's screen leaves them out.
                    val text = removingSpans("oai-mem-citation", unwrapping("proposed_plan", texts.joinToString("\n")))
                        .trim(::isSpaceOrNewline)
                    if (text.isNotEmpty()) add(Kind.Assistant, clipped(text, MESSAGE_LIMIT))
                }
            }
            "function_call" -> {
                if (agent == null) agent = SessionTranscript.Agent.CODEX
                var input = item["arguments"]
                input.string?.let(::parseJson)?.let { input = it }
                val name = item["name"].string ?: "tool"
                // A question Codex asks shows as its titles and choices, not as JSON.
                val questions = if (name.startsWith("request_user_input")) codexQuestions(input) else null
                add(Kind.Tool(name), questions ?: inputSummary(input))
            }
            "reasoning" -> {
                // The summary Codex shows of its reasoning ("**Reading the log**");
                // the reasoning itself is encrypted.
                val parts = item["summary"].objects.orEmpty() + item["content"].objects.orEmpty()
                val text = parts.mapNotNull { it["text"].string?.trim(::isSpaceOrNewline) }
                    .filter { it.isNotEmpty() }
                    .joinToString("\n\n")
                if (text.isEmpty()) return
                if (agent == null) agent = SessionTranscript.Agent.CODEX
                add(Kind.Thinking, clipped(text, MESSAGE_LIMIT))
            }
            "local_shell_call" -> {
                if (agent == null) agent = SessionTranscript.Agent.CODEX
                add(Kind.Tool("shell"), inputSummary(item["action"]))
            }
            "custom_tool_call" -> {
                if (agent == null) agent = SessionTranscript.Agent.CODEX
                val name = item["name"].string ?: "tool"
                // Codex 0.16x runs commands as a few lines of script for its `exec`
                // tool (`tools.exec_command({cmd:"…"})`); the command is what it ran.
                val code = if (name == "exec") item["input"].string else null
                if (code != null) {
                    // Steps Codex logs no report for, drawn as its screen draws
                    // them: a plan update, a write to a running terminal.
                    val own = codexOwnSteps(code)
                    val commands = codexScriptCommands(code)
                    // The script's row shows while its steps run, and gives way to
                    // Codex's report of them, unless the script also called a tool
                    // that neither reports nor is drawn here. A script of drawn
                    // steps alone needs no row.
                    val keeps = codexScriptHasUnreportedCalls(code)
                    val showsRow = keeps || own.isEmpty() || commands != null
                    for (entry in own) add(entry.kind, entry.text)
                    val row = mainEntries.size
                    if (showsRow) add(Kind.Tool(name), commands?.let { clipped(it, TOOL_INPUT_LIMIT) } ?: inputSummary(item["input"]))
                    item["call_id"].string?.let { id ->
                        codexScript = CodexScript(id, if (showsRow) row else -1, keeps, reported = !showsRow)
                    }
                } else {
                    add(Kind.Tool(name), inputSummary(item["input"]))
                }
            }
            "function_call_output", "custom_tool_call_output" -> {
                if (agent == null) agent = SessionTranscript.Agent.CODEX
                val script = codexScript
                if (script != null && script.callId == item["call_id"].string) {
                    codexScript = null
                    // What the script told the model; Codex's screen showed each step instead.
                    if (script.reported && !script.keepsRow) return
                }
                var output = item["output"]
                var failed = false
                // The output is often a JSON string holding the text and an exit code.
                val parsed = output.string?.let(::parseJson) as? JsonVal.Obj
                if (parsed != null && parsed.map.containsKey("output")) {
                    output = parsed["output"]
                    val code = ((parsed["metadata"] as? JsonVal.Obj)?.get("exit_code") as? JsonVal.Num)?.value
                    if (code != null && code == code.toLong().toDouble()) failed = code != 0.0
                }
                val text = resultText(output)
                if (text.isNotEmpty() || failed) add(Kind.ToolResult(failed), text)
            }
        }
    }

    /**
     * A step of a Codex turn as Codex reports it (`item_completed`, 0.14x
     * on), drawn as its screen draws it: "Ran", "Explored", "Edited",
     * "Viewed Image", "Searched", "Called", a sub-agent's progress.
     */
    private fun codexReported(item: JsonVal.Obj) {
        val shown: List<SessionTranscript.Entry> = when (item["type"].string) {
            "CommandExecution" -> {
                val process = item["process_id"].string
                val command = item["command"].strings
                if (process != null && command != null) {
                    codexTerminals[process] = if (command.size == 3 && command[1].startsWith("-")) command[2] else command.joinToString(" ")
                }
                codexCommand(item)
            }
            "FileChange" -> codexFileChange(item)
            "ImageView" -> listOf(SessionTranscript.Entry(Kind.Tool("Viewed Image"), localPath(item["path"].string ?: "")))
            "WebSearch" -> codexSearch(item)
            "Extension" -> if (item["kind"].string == "web.search") codexSearch(item) else return
            "McpToolCall" -> codexToolCall(item)
            "SubAgentActivity" -> {
                val path = item["agent_path"].string ?: return
                val said = mapOf("started" to "Started", "interacted" to "Interacted with", "completed" to "Completed", "interrupted" to "Interrupted")
                listOf(SessionTranscript.Entry(Kind.Note, "${said[item["kind"].string ?: ""] ?: "Updated"} `$path`", mark = "•"))
            }
            "CollabAgentToolCall" -> {
                if (item["tool"].string != "wait") return
                val states = (item["agents_states"] as? JsonVal.Obj)?.map.orEmpty().entries.sortedBy { it.key }.map { (key, value) ->
                    "$key: ${(value as? JsonVal.Obj)?.get("status").string ?: value.string ?: ""}"
                }
                listOf(SessionTranscript.Entry(Kind.Note, (listOf("Finished waiting") + states).joinToString("\n"), mark = "•"))
            }
            else -> return
        }
        if (shown.isEmpty()) return
        if (agent == null) agent = SessionTranscript.Agent.CODEX
        val script = codexScript
        if (script != null && !script.reported) {
            codexScript = script.copy(reported = true)
            if (!script.keepsRow && script.row >= 0 && script.row < mainEntries.size && mainEntries[script.row].kind == Kind.Tool("exec")) {
                mainEntries.removeAt(script.row)
            }
        }
        for (entry in shown) add(entry.kind, entry.text, mark = entry.mark)
    }

    /**
     * A plan update ("Updated Plan", its note and steps ✔/□) and writes to a
     * running terminal ("↳ Interacted with background terminal · cmd",
     * "Waited for background terminal" when nothing was sent), from the script.
     */
    private fun codexOwnSteps(code: String): List<SessionTranscript.Entry> {
        val out = ArrayList<SessionTranscript.Entry>()
        fun literal(text: String): String = runCatching { (Json.parse(text) as? JsonVal.Str)?.value }.getOrNull() ?: ""
        if ("update_plan" in code) {
            val steps = PLAN_STEP.findAll(code).map { match ->
                (if (match.groupValues[2] == "completed") "✔ " else "□ ") + literal(match.groupValues[1])
            }.toList()
            val lines = ArrayList<String>()
            PLAN_NOTE.find(code)?.let { literal(it.groupValues[1]) }?.takeIf { it.isNotEmpty() }?.let { lines += it }
            lines += steps.ifEmpty { listOf("(no steps provided)") }
            out += SessionTranscript.Entry(Kind.Tool("Updated Plan"), lines.joinToString("\n"))
        }
        if ("write_stdin" in code) {
            for (match in STDIN_CALL.findAll(code)) {
                val fields = match.groupValues[1]
                fun field(key: String): String? {
                    val raw = Regex("\"?" + Regex.escape(key) + "\"?\\s*:\\s*(" + STRING_LITERAL + "|\\d+)").find(fields)?.groupValues?.get(1)
                        ?: return null
                    return if (raw.startsWith("\"")) literal(raw) else raw
                }
                val chars = field("chars") ?: ""
                val command = field("session_id")?.let { codexTerminals[it] }
                val name = if (chars.isEmpty()) "Waited for background terminal" else "Interacted with background terminal"
                out += SessionTranscript.Entry(Kind.Tool(name), listOfNotNull(command, chars.ifEmpty { null }).joinToString("\n"))
            }
        }
        return out
    }

    /**
     * Codex's usage warnings for one reading of its limits: past 75% used
     * (50% on a Plus or Team plan's 5h window), then 90% and 95%, once each;
     * none once a limit is reached, or when credits pay for more.
     */
    private fun codexLimitWarnings(limits: JsonVal.Obj): List<String> {
        if ((limits["limit_id"].string ?: "codex") != "codex") return emptyList()
        if ((limits["credits"] as? JsonVal.Obj)?.get("has_credits").isTrue) return emptyList()
        val plan = limits["plan_type"].string
        val thresholds = listOf(50.0, 75.0, 90.0, 95.0)
        fun window(key: String): Pair<Double, Int?>? {
            val window = limits[key] as? JsonVal.Obj ?: return null
            val used = window["used_percent"].number ?: return null
            return used to window["window_minutes"].number?.toInt()
        }
        val primary = window("primary")
        val secondary = window("secondary")
        if (primary?.first == 100.0 || secondary?.first == 100.0) return emptyList()
        fun near(minutes: Int, expected: Int): Boolean = minutes >= expected * 0.95 && minutes <= expected * 1.05
        fun label(minutes: Int?, isSecondary: Boolean): String {
            if (minutes != null) {
                for ((expected, name) in listOf(300 to "5h", 1440 to "daily", 10080 to "weekly", 43200 to "monthly", 525_600 to "annual")) {
                    if (near(minutes, expected)) return name
                }
            }
            return if (isSecondary) "secondary usage" else "usage"
        }
        fun warn(window: Pair<Double, Int?>?, start: Int, isSecondary: Boolean): Pair<String?, Int> {
            if (window == null) return null to start
            val (used, minutes) = window
            val floor = if (plan in setOf("plus", "team") && minutes?.let { near(it, 300) } == true) 50.0 else 75.0
            var index = start
            var highest: Double? = null
            while (index < thresholds.size && used >= thresholds[index]) {
                if (thresholds[index] >= floor) highest = thresholds[index]
                index++
            }
            val said = highest?.let {
                "Heads up, you have less than ${(100 - it).toInt()}% of your ${label(minutes, isSecondary)} limit left. Run /status for a breakdown."
            }
            return said to index
        }
        val out = ArrayList<String>()
        warn(secondary, limitWarnedSecondary, isSecondary = true).let { (said, index) -> limitWarnedSecondary = index; said?.let { out += it } }
        warn(primary, limitWarnedPrimary, isSecondary = false).let { (said, index) -> limitWarnedPrimary = index; said?.let { out += it } }
        return out
    }

    // endregion

    companion object {
        /**
         * The ends of Grok's turns, each in front of the next prompt (one sent in two lines counts
         * once) or after the last; for a read part that starts inside a turn, that turn's end in
         * front of the first prompt. A turn still running has no end yet. A failure carries Grok's
         * bar. [prompts] pairs each prompt's index with where it began in [entries].
         */
        fun placing(ends: GrokTurnEnds, entries: List<SessionTranscript.Entry>, prompts: List<Pair<Int, Int>>): List<SessionTranscript.Entry> {
            if (prompts.isEmpty() || ends.byPrompt.isEmpty()) return entries
            fun lines(prompt: Int): List<SessionTranscript.Entry> = ends.byPrompt[prompt].orEmpty().map { end ->
                if (end.failed) SessionTranscript.Entry(Kind.Note, end.text, mark = "┃")
                else SessionTranscript.Entry(Kind.Turn(end.atMillis), end.text)
            }
            val before = HashMap<Int, MutableList<SessionTranscript.Entry>>()
            val first = prompts.first()
            if (first.second > 0) before.getOrPut(first.second) { mutableListOf() } += lines(first.first - 1)
            for ((i, prompt) in prompts.withIndex()) {
                val next = prompts.getOrNull(i + 1)
                if (next != null && next.first == prompt.first) continue
                before.getOrPut(next?.second ?: entries.size) { mutableListOf() } += lines(prompt.first)
            }
            val out = ArrayList<SessionTranscript.Entry>(entries.size + before.values.sumOf { it.size })
            for ((i, entry) in entries.withIndex()) {
                before[i]?.let { out += it }
                out += entry
            }
            before[entries.size]?.let { out += it }
            return out
        }

        /**
         * A message, and a compaction's summary, show whole; sessions hold
         * pasted files and long reports (one seen was 110 KB). This
         * only bounds an odd log.
         */
        const val MESSAGE_LIMIT = 1024 * 1024

        /**
         * A tool call's input is kept whole, in its own lines, for its row to
         * open in full; folded, the row shows it on one line ([oneLine]).
         */
        const val TOOL_INPUT_LIMIT = 1024 * 1024

        /** A background command's name in the list of what is running. */
        const val TITLE_LIMIT = 400

        /** How much of a tool call's input a folded row shows. */
        const val ONE_LINE_LIMIT = 800

        // The string literal unrolled ("[^"\\]*(\\.[^"\\]*)*", possessive): `(?:\\.|[^"\\])*`
        // recurses once per character in Java's engine and overflows the stack on
        // a long command (real logs hold scripts of tens of KB).
        private val codexScriptCommand = Regex("""exec_command\(\s*\{\s*cmd\s*:\s*("[^"\\]*+(?:\\.[^"\\]*+)*+")""")

        /**
         * The shell commands in a script Codex wrote for its `exec` tool:
         * each `tools.exec_command({cmd:"…"})`, in order. Null when there is none.
         */
        fun codexScriptCommands(code: String): String? {
            val commands = codexScriptCommand.findAll(code).mapNotNull { match ->
                runCatching { Json.parse(match.groupValues[1]) }.getOrNull()?.let { (it as? JsonVal.Str)?.value }
            }.toList()
            return if (commands.isEmpty()) null else commands.joinToString("; ")
        }
        /**
         * A tool's output is kept whole, for its row to open in full; Claude
         * Code cuts what it logs to tens of KB. This only bounds an odd log.
         */
        const val TOOL_RESULT_LIMIT = 2 * 1024 * 1024

        /** A command's output between the turns is kept whole too. */
        const val NOTE_LIMIT = 1024 * 1024

        /** A longer line is parsed only when it carries a turn marker. */
        const val UNFILTERED_LINE_LIMIT = 256 * 1024

        /** A line past this is dropped unread (an embedded image, a request dump). */
        const val LINE_LIMIT = 16 * 1024 * 1024

        private val EMPTY = ByteArray(0)

        private val MARKERS: List<ByteArray> = listOf(
            "\"type\":\"user\"", "\"type\":\"assistant\"", "\"type\":\"response_item\"", "\"type\":\"message\"",
            "\"type\":\"queued_command\"", "\"type\":\"queue-operation\"", "\"type\":\"compacted\"",
            // Grok and the Antigravity CLI put a space after each colon.
            "\"type\": \"user\"", "\"type\": \"assistant\"", "\"type\": \"tool_result\"",
            "\"type\": \"USER_INPUT\"", "\"type\": \"PLANNER_RESPONSE\"", "\"type\": \"GENERIC\"", "\"type\": \"CHECKPOINT\"",
        ).map { it.toByteArray(Charsets.UTF_8) }

        internal val AGY_STEP_TYPES = setOf(
            "USER_INPUT", "PLANNER_RESPONSE", "GENERIC", "SYSTEM_MESSAGE", "ERROR_MESSAGE", "CHECKPOINT",
        )

        /** A line break as Swift's `isNewline` takes one; `\r\n` is one. */
        private val LINE_BREAK = Regex("\r\n|[\n\r\u000B\u000C\u0085  ]")

        private fun isNewlineChar(c: Char): Boolean =
            c == '\n' || c == '\r' || c == '\u000B' || c == '\u000C' || c == '\u0085' || c == ' ' || c == ' '

        /** The word a Grok row starts with: "Ran" for a command, as its screen says; other tools by their own names. */
        fun grokToolName(name: String): String = if (name == "run_terminal_command") "Ran" else name

        fun grokToolInput(name: String, input: JsonVal?): String {
            val fields = input as? JsonVal.Obj ?: return inputSummary(input)
            fun text(key: String): String? = fields[key].string?.takeIf { it.isNotEmpty() }?.let(::whole)
            when (name) {
                "read_file" -> text("target_file")?.let { file ->
                    val offset = fields["offset"].int
                    val limit = fields["limit"].int
                    if (offset == null && limit == null) return file
                    val first = offset ?: 1
                    return "$file · " + (limit?.let { "lines $first-${first + it - 1}" } ?: "from line $first")
                }
                "grep" -> text("pattern")?.let { pattern ->
                    val place = listOfNotNull(text("path"), text("glob")).joinToString(" ")
                    return if (place.isEmpty()) pattern else "$pattern · $place"
                }
                "list_dir" -> text("target_directory")?.let { return it }
                "spawn_subagent" -> text("description")?.let { description ->
                    return text("prompt")?.let { "$description\n\nPrompt:\n$it" } ?: description
                }
                "get_command_or_subagent_output" ->
                    fields["task_ids"].strings?.takeIf { it.isNotEmpty() }?.let { return it.joinToString(", ") }
                "use_tool" -> text("tool_name")?.let { return it }
                "kill_command_or_subagent" -> text("task_id")?.let { return it }
            }
            return inputSummary(fields)
        }

        /** "Ran" for a command, as the CLI's screen says (`● Ran (ls -la)`); other tools by their own names. */
        fun agyToolName(name: String): String = if (name == "run_command") "Ran" else name

        fun agyToolInput(name: String, input: JsonVal?): String {
            val fields = input as? JsonVal.Obj ?: return inputSummary(input)
            fun text(key: String): String? = fields[key].string?.takeIf { it.isNotEmpty() }?.let(::whole)
            when (name) {
                "run_command" -> text("CommandLine")?.let { return it }
                "view_file", "read_file" -> (text("AbsolutePath") ?: text("Path"))?.let { file ->
                    val first = fields["StartLine"].int
                    val last = fields["EndLine"].int
                    return if (first != null && last != null) "$file · lines $first-$last" else file
                }
                "replace_file_content", "write_to_file", "write_file" -> (text("TargetFile") ?: text("Path"))?.let { return it }
                "grep_search" -> text("Query")?.let { query -> return text("SearchPath")?.let { "$query · $it" } ?: query }
                "find_by_name" -> text("Pattern")?.let { pattern ->
                    return text("SearchDirectory")?.let { "$pattern · $it" } ?: pattern
                }
                "list_dir" -> text("DirectoryPath")?.let { return it }
                "search_web" -> text("query")?.let { return it }
            }
            // What the model said the call is for, when nothing else says it.
            val rest = LinkedHashMap(fields.map)
            for (key in listOf("toolAction", "WaitMsBeforeAsync")) rest.remove(key)
            text("toolSummary")?.let { summary -> if (rest.size <= 2) return summary }
            rest.remove("toolSummary")
            return inputSummary(JsonVal.Obj(rest))
        }

        /** The code in "Command exited with code 2." */
        fun agyExitCode(text: String): Int? {
            val marker = "Command exited with code "
            val at = text.indexOf(marker)
            if (at < 0) return null
            return text.substring(at + marker.length).takeWhile { it in '0'..'9' || it == '-' }.toIntOrNull()
        }

        private val SUMMARY_KEYS =
            listOf("command", "file_path", "path", "pattern", "query", "url", "description", "prompt", "skill")

        // region Bytes and JSON

        private fun indexOfNewline(bytes: ByteArray, from: Int, to: Int): Int {
            for (i in from until to) if (bytes[i] == NEWLINE) return i
            return -1
        }

        private const val NEWLINE: Byte = 0x0A

        private fun contains(bytes: ByteArray, from: Int, to: Int, pattern: ByteArray): Boolean {
            val first = pattern[0]
            val last = to - pattern.size
            var i = from
            while (i <= last) {
                if (bytes[i] == first) {
                    var j = 1
                    while (j < pattern.size && bytes[i + j] == pattern[j]) j++
                    if (j == pattern.size) return true
                }
                i++
            }
            return false
        }

        /** Null for bytes that are not UTF-8, as `JSONSerialization` refuses them. */
        private fun decodeUtf8(bytes: ByteArray, from: Int, to: Int): String? = try {
            Charsets.UTF_8.newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT)
                .decode(ByteBuffer.wrap(bytes, from, to - from))
                .toString()
        } catch (_: CharacterCodingException) {
            null
        }

        /**
         * A JSON object or array, or null for anything else. The module's
         * codec throws on most broken input and takes some of it (a bare
         * `true`, an empty text, words after the value), so the result is
         * checked against what `JSONSerialization` accepts.
         */
        private fun parseJson(source: String): JsonVal? {
            val text = if (source.startsWith('﻿')) source.substring(1) else source
            val last = text.indexOfLast { it != ' ' && it != '\t' && it != '\n' && it != '\r' }
            if (last < 0) return null
            val value = try {
                Json.parse(text)
            } catch (_: RuntimeException) {
                return null
            } catch (_: StackOverflowError) {
                // Brackets nested past what the recursive parser can take.
                return null
            }
            return when (value) {
                is JsonVal.Obj -> value.takeIf { text[last] == '}' }
                is JsonVal.Arr -> value.takeIf { text[last] == ']' }
                else -> null
            }
        }

        private val JsonVal?.string: String? get() = (this as? JsonVal.Str)?.value

        private val JsonVal?.isTrue: Boolean get() = (this as? JsonVal.Bool)?.value == true

        /** The items of an array of objects; null when any item is something else. */
        private val JsonVal?.objects: List<JsonVal.Obj>?
            get() {
                val items = (this as? JsonVal.Arr)?.items ?: return null
                return items.map { it as? JsonVal.Obj ?: return null }
            }

        private val JsonVal?.strings: List<String>?
            get() {
                val items = (this as? JsonVal.Arr)?.items ?: return null
                return items.map { (it as? JsonVal.Str)?.value ?: return null }
            }

        // endregion

        // region What Claude Code prints

        private val JsonVal?.number: Double? get() = (this as? JsonVal.Num)?.value

        /** A whole number, as `NSNumber` bridges to `Int` only when exact. */
        private val JsonVal?.int: Int?
            get() = number?.takeIf { it == Math.floor(it) && !it.isInfinite() && it >= Int.MIN_VALUE && it <= Int.MAX_VALUE }?.toInt()

        private val TURN_VERBS = listOf("Baked", "Brewed", "Churned", "Cogitated", "Cooked", "Crunched", "Sautéed", "Worked")

        /**
         * The verb of the line that ends a turn: one of eight, picked by the
         * line's id the way Claude Code picks it (a Java string hash).
         */
        fun turnVerb(uuid: String): String = TURN_VERBS[((uuid.hashCode().toLong() and 0xFFFFFFFFL) % TURN_VERBS.size).toInt()]

        /** A span of time as Claude Code writes it: "5s", "1m 2s", "1h 2m 5s", "2d 3h 4m". */
        fun duration(ms: Double): String {
            if (ms < 60_000) {
                if (ms <= 0) return "0s"
                return "${(ms / 1000).toInt()}s"
            }
            var days = (ms / 86_400_000).toInt()
            var hours = ((ms % 86_400_000) / 3_600_000).toInt()
            var minutes = ((ms % 3_600_000) / 60_000).toInt()
            var seconds = Math.round((ms % 60_000) / 1000).toInt()
            if (seconds == 60) { seconds = 0; minutes++ }
            if (minutes == 60) { minutes = 0; hours++ }
            if (hours == 24) { hours = 0; days++ }
            if (days > 0) return "${days}d ${hours}h ${minutes}m"
            if (hours > 0) return "${hours}h ${minutes}m ${seconds}s"
            return "${minutes}m ${seconds}s"
        }

        private fun oneDecimal(value: Double): String =
            String.format(java.util.Locale.ROOT, "%.1f", value).removeSuffix(".0")

        /** A file size as Claude Code writes it: "70 bytes", "1.2KB", "3MB". */
        fun size(bytes: Int): String {
            val kb = bytes / 1024.0
            if (kb < 1) return "$bytes bytes"
            if (kb < 1024) return oneDecimal(kb) + "KB"
            val mb = kb / 1024
            if (mb < 1024) return oneDecimal(mb) + "MB"
            return oneDecimal(mb / 1024) + "GB"
        }

        private fun counted(n: Int, word: String): String = "$n $word${if (n == 1) "" else "s"}"

        /**
         * The mark Claude Code sets before an attachment's line: "●" for a
         * task's status, the goal's own (◯ under way, ✔ achieved, ✘ failed),
         * "⎿" under the line before for the rest.
         */
        fun attachmentMark(attachment: JsonVal.Obj): String = when (attachment["type"].string) {
            "task_status" -> "●"
            "goal_status" -> if (attachment["failed"].isTrue) "✘" else if (attachment["met"].isTrue) "✔" else "◯"
            else -> "⎿"
        }

        /** The attachments [attachmentNote] shows. */
        val SHOWN_ATTACHMENT_TYPES: List<String> = listOf(
            "file", "already_read_file", "directory", "compact_file_reference", "pdf_reference", "nested_memory",
            "invoked_skills", "skill_listing", "agent_listing_delta", "plan_file_reference", "mcp_resource", "task_status",
            "goal_status", "hook_blocking_error", "hook_non_blocking_error", "hook_error_during_execution",
            "hook_stopped_continuation", "hook_cancelled", "hook_system_message", "hook_permission_decision",
        )

        /**
         * What Claude Code prints for an attachment it shows (2.1.32x), from
         * its renderer; null for one it keeps for the model only (reminders,
         * tool lists, the date), which its screen doesn't show either.
         */
        fun attachmentNote(attachment: JsonVal.Obj): String? {
            fun string(key: String): String? = attachment[key].string?.takeIf { it.isNotEmpty() }
            val path = string("displayPath") ?: string("filename") ?: ""
            val hook = string("hookName") ?: string("hookEvent") ?: "Hook"
            val stopEvent = (string("hookEvent") ?: "") in setOf("Stop", "SubagentStop")
            return when (attachment["type"].string) {
                "file", "already_read_file" -> {
                    // A file named with @ in the message.
                    val file = (attachment["content"] as? JsonVal.Obj)?.get("file") as? JsonVal.Obj
                    val lines = file?.get("numLines").int?.let { " (${counted(it, "line")})" } ?: ""
                    "Read $path$lines"
                }
                "directory" -> "Listed directory $path/"
                "compact_file_reference" -> "Referenced file $path"
                "pdf_reference" -> {
                    val pages = attachment["pageCount"].int?.let { counted(it, "page") } ?: "page count unknown"
                    "Referenced PDF $path ($pages)"
                }
                "nested_memory" -> "Loaded $path"
                "invoked_skills" -> {
                    val names = (attachment["skills"].objects ?: emptyList()).mapNotNull { it["name"].string }
                    if (names.isEmpty()) null else "Skills restored (${names.joinToString(", ")})"
                }
                "skill_listing" -> {
                    val n = attachment["skillCount"].int
                    if (attachment["isInitial"].isTrue || n == null) null else "${counted(n, "skill")} available"
                }
                "agent_listing_delta" -> {
                    if (attachment["isInitial"].isTrue) return null
                    val builtIn = (attachment["builtInPluginTypes"].strings ?: emptyList()).toSet()
                    val added = (attachment["addedTypes"].strings ?: emptyList()).filter { it !in builtIn }
                    if (added.isEmpty()) null else "${added.size} agent ${if (added.size == 1) "type" else "types"} available"
                }
                "plan_file_reference" -> string("planFilePath")?.let { "Plan file referenced ($it)" } ?: "Plan referenced"
                "mcp_resource" -> "Read MCP resource ${string("name") ?: ""} from ${string("server") ?: ""}"
                "task_status" -> {
                    // Background work Claude Code checked on.
                    val status = string("status") ?: ""
                    val said = when (status) {
                        "completed" -> "completed in background"
                        "killed" -> "stopped"
                        "running" -> "still running in background"
                        else -> status
                    }
                    "Task \"${string("description") ?: string("taskId") ?: ""}\" $said"
                }
                "goal_status" -> {
                    if (attachment["sentinel"].isTrue) return null
                    val failed = attachment["failed"].isTrue
                    val met = attachment["met"].isTrue
                    val parts = ArrayList<String>()
                    if (met || failed) {
                        attachment["durationMs"].number?.let { parts += mostSignificant(it) }
                        attachment["iterations"].int?.let { parts += counted(it, "turn") }
                        attachment["tokens"].int?.let { parts += compact(it) + " tokens" }
                    }
                    val head = (if (failed) "Goal couldn't be achieved" else if (met) "Goal achieved" else "Goal not yet met… continuing") +
                        (if (parts.isEmpty()) "" else " (${parts.joinToString(" · ")})")
                    val lines = arrayListOf(head)
                    string("condition")?.let { lines += "Goal: $it" }
                    string("reason")?.let { lines += "Reason: $it" }
                    lines.joinToString("\n")
                }
                "hook_blocking_error" -> if (stopEvent) null else {
                    val reason = (attachment["blockingError"] as? JsonVal.Obj)?.get("blockingError").string ?: ""
                    joinedLines(listOf("$hook hook reported a problem", reason))
                }
                "hook_non_blocking_error" -> if (stopEvent) null else
                    joinedLines(listOf("$hook hook failed", string("stderr"), string("stdout")))
                "hook_error_during_execution" -> if (stopEvent) null else
                    joinedLines(listOf("$hook hook failed", string("content")))
                "hook_stopped_continuation" -> if (stopEvent) null else
                    joinedLines(listOf("$hook hook stopped Claude", string("message")))
                "hook_cancelled" -> {
                    if (string("hookEvent") != "UserPromptSubmit" || !attachment["timedOut"].isTrue) return null
                    val command = string("command")?.let { " [$it]" } ?: ""
                    val after = attachment["timeoutMs"].number?.let { ms ->
                        " after " + if (ms < 1000) "${ms.toInt()}ms" else duration(ms)
                    } ?: ""
                    "$hook hook$command timed out$after\nIts output was discarded. Raise the hook's \"timeout\" to allow more time."
                }
                "hook_system_message" -> string("content")?.let { "$hook says: $it" }
                "hook_permission_decision" -> {
                    val decision = if (string("decision") == "allow") "Allowed" else "Denied"
                    "$decision by ${string("hookEvent") ?: ""} hook"
                }
                else -> null
            }
        }

        private fun joinedLines(parts: List<String?>): String =
            parts.mapNotNull { it?.trim(::isSpaceOrNewline) }.filter { it.isNotEmpty() }.joinToString("\n")

        /** "2h", "5m": the largest unit only. */
        private fun mostSignificant(ms: Double): String {
            val seconds = (ms / 1000).toInt()
            return when {
                seconds >= 86_400 -> "${seconds / 86_400}d"
                seconds >= 3600 -> "${seconds / 3600}h"
                seconds >= 60 -> "${seconds / 60}m"
                else -> "${seconds}s"
            }
        }

        /** "5k", "1.2m": a count the way Claude Code shortens it. */
        private fun compact(n: Int): String = when {
            n >= 1_000_000_000 -> oneDecimal(n / 1e9) + "b"
            n >= 1_000_000 -> oneDecimal(n / 1e6) + "m"
            n >= 1000 -> oneDecimal(n / 1e3) + "k"
            else -> "$n"
        }

        /**
         * Stop hooks Claude Code reports at the end of a turn: only those that
         * failed, gave feedback or stopped it; a quiet run shows nothing.
         */
        fun stopHookNote(line: JsonVal.Obj): String? {
            val errors = (line["hookErrors"].strings ?: emptyList()).filter { it.isNotEmpty() }
            val feedback = (line["hookAdditionalContext"].strings ?: emptyList()).filter { it.isNotEmpty() }
            val prevented = line["preventedContinuation"].isTrue
            if (errors.isEmpty() && feedback.isEmpty() && !prevented) return null
            val infos = line["hookInfos"].objects ?: emptyList()
            val n = line["hookCount"].int ?: infos.size
            val out = arrayListOf("Ran $n stop ${if (n == 1) "hook" else "hooks"}")
            out += infos.mapNotNull { it["command"].string }.filter { it.isNotEmpty() }
            if (prevented) line["stopReason"].string?.takeIf { it.isNotEmpty() }?.let { out += it }
            if (errors.isNotEmpty()) out += "Stop hook reported a problem"
            out += errors
            out += feedback.map { "Stop hook feedback: $it" }
            return out.joinToString("\n")
        }

        /** What an advisor call came to: Claude Code can't read the advice either. */
        fun advisorResult(content: JsonVal?): Pair<String, Boolean>? {
            val obj = content as? JsonVal.Obj ?: return null
            return when (obj["type"].string) {
                "advisor_tool_result_error" ->
                    ("Advisor unavailable" + (obj["error_code"].string?.let { " ($it)" } ?: "")) to true
                "advisor_declined_result" -> "Advisor declined to advise on this request" to false
                else -> "Advisor has reviewed the conversation and will apply the feedback" to false
            }
        }

        /** Tools whose result Claude Code draws from the call: the change an edit made, the lines written. */
        val SHOWN_RESULT_TOOLS: Set<String> = setOf("Edit", "MultiEdit", "Write")

        /**
         * The name of Claude Code's built-in agent that fetches web pages,
         * which stands in for `WebFetch` where a session has no such tool of
         * its own.
         */
        const val WEB_FETCH_AGENT = "web-fetch"

        /**
         * What Claude Code calls a call to its web-fetch agent: its main view
         * draws one as it draws a fetch, "● Fetch(https://…)", on a line of
         * its own (2.1.335).
         */
        const val WEB_FETCH_NAME = "Fetch"

        /** The start of the notes Claude Code adds after an agent's report. */
        private const val HARNESS_NOTE = "[Harness note, not part of the agent's report: "

        /** Whether a call is to Claude Code's web-fetch agent. */
        fun isWebFetch(name: String, input: JsonVal?): Boolean =
            (name == "Agent" || name == "Task") && (input as? JsonVal.Obj)?.get("subagent_type").string == WEB_FETCH_AGENT

        /** JavaScript's `\s`, which the CLI's pattern stops at, and the rest. */
        private fun stopsUrl(c: Char): Boolean =
            c <= ' ' || c in '\u2000'..'\u200a' || c in "\"'<>\\…\u00a0\u1680\u2028\u2029\u202f\u205f\u3000\ufeff"

        /**
         * The first web address in `text`, as Claude Code picks one to name a
         * fetch by: from "http://" or "https://" up to a space, a quote, an
         * angle bracket, a backslash, "…" or a control character, less the
         * punctuation that ends a sentence and a closing bracket opened before
         * the address.
         */
        fun firstUrl(text: String): String? {
            var start = text.indexOf("http")
            while (start >= 0) {
                val after = when {
                    text.startsWith("s://", start + 4) -> start + 8
                    text.startsWith("://", start + 4) -> start + 7
                    else -> -1
                }
                if (after >= 0) {
                    var end = after
                    while (end < text.length && !stopsUrl(text[end])) end++
                    if (end > after) return urlWithoutTrail(text.substring(start, end))
                }
                start = text.indexOf("http", start + 4)
            }
            return null
        }

        /** An address without the "." or ")" after it that belongs to the words around it. */
        private fun urlWithoutTrail(address: String): String {
            var url = address
            while (url.isNotEmpty()) {
                val last = url.last()
                if (last in ".,;:!?") {
                    url = url.dropLast(1)
                    continue
                }
                val open = when (last) {
                    ')' -> '('
                    ']' -> '['
                    '}' -> '{'
                    else -> break
                }
                if (url.count { it == last } <= url.count { it == open }) break
                url = url.dropLast(1)
            }
            return url
        }

        /**
         * The address Claude Code's main view names a call to its web-fetch
         * agent by: the first in its prompt, else in its description. Without
         * one it shows the description, as for any agent.
         */
        private fun webFetchUrl(fields: JsonVal.Obj): String? {
            val prompt = fields["prompt"].string?.takeIf { it.isNotEmpty() }
            val description = fields["description"].string?.takeIf { it.isNotEmpty() }
            return prompt?.let { firstUrl(it) } ?: description?.let { firstUrl(it) }
        }

        /**
         * What Claude Code's main view shows under a call to its web-fetch
         * agent once it has come back: "Received 5.5KB", the size of the
         * agent's report without the notes Claude Code adds after it, or
         * "Fetching in background" for one sent there. Null for one that
         * failed, whose error shows.
         */
        internal fun webFetchResult(result: JsonVal?): String? {
            val obj = result as? JsonVal.Obj ?: return null
            when (obj["status"].string) {
                "async_launched" -> return "Fetching in background"
                "completed" -> {}
                else -> return null
            }
            val parts = (obj["content"].objects ?: return null).mapNotNull { it["text"].string }.toMutableList()
            // The note on files saved, and the one on a report cut short before it.
            if (parts.lastOrNull()?.startsWith(HARNESS_NOTE + "WebFetch saved ") == true) {
                parts.removeAt(parts.lastIndex)
                if (parts.lastOrNull()?.startsWith(HARNESS_NOTE) == true) parts.removeAt(parts.lastIndex)
            }
            return "Received " + size(parts.sumOf { it.toByteArray(Charsets.UTF_8).size })
        }

        /**
         * A tool call's input as its row keeps it: the argument that says what
         * it did, with what Claude Code shows beside it in its detailed view
         * (a Read's lines, a Fetch's prompt). A call to the web-fetch agent
         * puts the address its line shows first, then what an agent's row
         * keeps.
         */
        fun toolInput(name: String, input: JsonVal?): String {
            val agent = agentInput(name, input)
            if (!isWebFetch(name, input)) return agent
            val url = (input as? JsonVal.Obj)?.let { webFetchUrl(it) } ?: return agent
            return if (agent.isEmpty()) url else "$url\n$agent"
        }

        private fun agentInput(name: String, input: JsonVal?): String {
            var text = inputSummary(input)
            val fields = input as? JsonVal.Obj ?: return text
            when (name) {
                "Read" -> {
                    val offset = fields["offset"].number?.toInt()
                    val limit = fields["limit"].number?.toInt()
                    val pages = fields["pages"].string
                    if (!pages.isNullOrEmpty()) {
                        text += " · pages $pages"
                    } else if (offset != null || limit != null) {
                        val first = offset ?: 1
                        text += " · " + (limit?.let { "lines $first-${first + it - 1}" } ?: "from line $first")
                    }
                }
                "WebFetch" -> {
                    val prompt = fields["prompt"].string
                    if (!prompt.isNullOrEmpty() && text.isNotEmpty()) text += "\n" + whole(prompt)
                }
                // Its ctrl+o view shows the whole prompt under the description.
                "Agent", "Task" -> {
                    val prompt = fields["prompt"].string
                    if (!prompt.isNullOrEmpty() && text.isNotEmpty() && text != whole(prompt)) text += "\n\nPrompt:\n" + whole(prompt)
                }
            }
            return text
        }

        /**
         * What Claude Code shows under a call in place of what the model was
         * told: an edit's diff ("Added 1 line, removed 1 line"), the lines a
         * Write wrote, the size of an image or PDF read. Null keeps the output.
         */
        internal fun shownResult(call: ShownCall?, result: JsonVal?, text: String): String? {
            val obj = result as? JsonVal.Obj
            if (text.isEmpty() && obj != null && obj["file"] is JsonVal.Obj) {
                val file = obj["file"] as JsonVal.Obj
                when (obj["type"].string) {
                    "image" -> return "Read image (${size(file["originalSize"].number?.toInt() ?: 0)})"
                    "pdf" -> return "Read PDF (${size(file["originalSize"].number?.toInt() ?: 0)})"
                }
            }
            val uses = obj?.get("totalToolUseCount").number?.toInt()
            if (obj != null && obj["status"].string == "completed" && uses != null) {
                // A subagent's end: "Done (5 tool uses · 45.8k tokens · 27s)", then what it said.
                val parts = mutableListOf(counted(uses, "tool use"))
                obj["totalTokens"].number?.toInt()?.let { parts += compact(it) + " tokens" }
                obj["totalDurationMs"].number?.toDouble()?.let { parts += duration(it) }
                return "Done (" + parts.joinToString(" · ") + ")" + (if (text.isEmpty()) "" else "\n\n" + text)
            }
            // Without the call (a line read alone, as search reads it), the
            // result says what it was: a patch, or a file created.
            @Suppress("NAME_SHADOWING")
            val call = call ?: obj?.let(::callFromResult) ?: return null
            val hunks = obj?.get("structuredPatch").objects ?: emptyList()
            if (call.name == "Write" && hunks.isEmpty()) {
                val content = obj?.get("content").string ?: call.input["content"] ?: ""
                val path = call.input["file_path"] ?: obj?.get("filePath").string ?: ""
                val lines = content.split("\n").toMutableList()
                if (lines.lastOrNull() == "") lines.removeAt(lines.size - 1)
                val width = lines.size.toString().length
                val numbered = lines.mapIndexed { index, line -> (index + 1).toString().padStart(width) + " " + line }
                return (listOf("Wrote ${counted(lines.size, "line")} to $path") + numbered).joinToString("\n")
            }
            if (hunks.isNotEmpty()) return diff(hunks)
            // Older logs keep no patch: the strings the edit swapped.
            val old = call.input["old_string"] ?: call.input["old_str"] ?: return null
            val new = call.input["new_string"] ?: call.input["new_str"] ?: return null
            val removed = if (old.isEmpty()) emptyList() else old.split("\n")
            val added = if (new.isEmpty()) emptyList() else new.split("\n")
            return (listOf(changeSummary(added.size, removed.size)) + removed.map { "-$it" } + added.map { "+$it" })
                .joinToString("\n")
        }

        /** The edit or write a `toolUseResult` came from, when it says. */
        private fun callFromResult(result: JsonVal.Obj): ShownCall? {
            val path = result["filePath"].string ?: ""
            val content = result["content"].string
            if (result["type"].string == "create" && content != null) {
                return ShownCall("Write", mapOf("file_path" to path, "content" to content))
            }
            val patched = (result["structuredPatch"] as? JsonVal.Arr)?.items?.isNotEmpty() == true
            val old = result["oldString"].string
            if (patched || old != null) {
                val input = mutableMapOf("file_path" to path)
                old?.let { input["old_string"] = it }
                result["newString"].string?.let { input["new_string"] = it }
                return ShownCall("Edit", input)
            }
            return null
        }

        /** "Added 1 line, removed 1 line". */
        private fun changeSummary(added: Int, removed: Int): String {
            val parts = ArrayList<String>()
            if (added > 0) parts += "Added ${counted(added, "line")}"
            if (removed > 0) parts += (if (parts.isEmpty()) "Removed " else "removed ") + counted(removed, "line")
            return if (parts.isEmpty()) "No changes" else parts.joinToString(", ")
        }

        private data class DiffRow(val number: Int, val sign: String, val text: String)

        /**
         * A structured patch as Claude Code draws it: each line numbered,
         * "-" for a line taken out, "+" for one put in, "…" between hunks.
         */
        fun diff(hunks: List<JsonVal.Obj>): String = diffOf(
            hunks.map { Hunk(it["oldStart"].number?.toInt() ?: 1, it["newStart"].number?.toInt() ?: 1, it["lines"].strings ?: emptyList()) },
        )

        /** A hunk of a patch: where it starts in the old and new file, and its lines. */
        internal data class Hunk(val oldStart: Int, val newStart: Int, val lines: List<String>)

        internal fun diffOf(hunks: List<Hunk>): String {
            val rows = ArrayList<DiffRow>()
            var added = 0
            var removed = 0
            val gaps = HashSet<Int>()
            hunks.forEachIndexed { index, hunk ->
                if (index > 0) gaps += rows.size
                var old = hunk.oldStart
                var new = hunk.newStart
                for (line in hunk.lines) {
                    val sign = line.firstOrNull()?.toString() ?: " "
                    val text = line.drop(1)
                    when (sign) {
                        "-" -> { rows += DiffRow(old, "-", text); old++; removed++ }
                        "+" -> { rows += DiffRow(new, "+", text); new++; added++ }
                        "\\" -> continue
                        else -> { rows += DiffRow(new, " ", text); old++; new++ }
                    }
                }
            }
            val width = (rows.maxOfOrNull { it.number } ?: 0).toString().length
            val out = arrayListOf(changeSummary(added, removed))
            rows.forEachIndexed { index, row ->
                if (index in gaps) out += " ".repeat(width) + " …"
                out += row.number.toString().padStart(width) + " " + row.sign + row.text
            }
            return out.joinToString("\n")
        }

        // region What Codex prints

        /**
         * Tools whose steps Codex reports; a script calling any other (writing
         * to a terminal, updating the plan) keeps its row as well.
         */
        /**
         * Tools whose steps Codex reports, or that are drawn here from the
         * script; a script calling any other keeps its row as well.
         */
        private val REPORTED_SCRIPT_TOOLS =
            setOf("exec_command", "apply_patch", "view_image", "web__run", "clock__sleep", "update_plan", "write_stdin")

        /** A JSON string literal, unrolled and possessive so a long one doesn't overflow the stack. */
        private const val STRING_LITERAL = """"[^"\\]*+(?:\\.[^"\\]*+)*+""""
        private val PLAN_STEP = Regex(""""?step"?\s*:\s*(""" + STRING_LITERAL + """)\s*,\s*"?status"?\s*:\s*"(\w+)"""")
        private val PLAN_NOTE = Regex(""""?explanation"?\s*:\s*(""" + STRING_LITERAL + """)""")
        private val STDIN_CALL = Regex("""write_stdin\(\s*\{([^{}]*)\}""")

        private val SCRIPT_TOOL_CALL = Regex("""tools\.(\w+)\s*\(""")

        fun codexScriptHasUnreportedCalls(code: String): Boolean =
            SCRIPT_TOOL_CALL.findAll(code).map { it.groupValues[1] }.any { it !in REPORTED_SCRIPT_TOOLS && !it.startsWith("mcp__") }

        /** `file:///a/b` → `/a/b`. */
        private fun localPath(text: String): String =
            if (text.startsWith("file://")) runCatching { java.net.URI(text).path }.getOrNull() ?: text.drop(7) else text

        /** "1m 50s", "41s", "<1s", as Codex writes how long a turn took. */
        fun codexElapsed(seconds: Int): String {
            val hours = seconds / 3600
            val minutes = (seconds % 3600) / 60
            val rest = seconds % 60
            if (hours > 0) return "${hours}h ${minutes}m ${rest}s"
            if (minutes > 0) return "${minutes}m ${rest}s"
            return if (rest == 0) "<1s" else "${rest}s"
        }

        /** "0ms", "2.47s", "1m 05s", as Codex writes how long a command ran. */
        fun codexDuration(ms: Int): String {
            if (ms < 1000) return "${ms}ms"
            if (ms < 60_000) return String.format(java.util.Locale.ROOT, "%.2fs", ms / 1000.0)
            return "${ms / 60_000}m " + String.format(java.util.Locale.ROOT, "%02ds", (ms % 60_000) / 1000)
        }

        private fun milliseconds(duration: JsonVal?): Int? {
            duration.number?.let { return it.toInt() }
            val parts = duration as? JsonVal.Obj ?: return null
            val secs = parts["secs"].number?.toInt() ?: 0
            val nanos = parts["nanos"].number?.toInt() ?: 0
            return secs * 1000 + nanos / 1_000_000
        }

        /**
         * A command: "Ran" and what ran, or "Explored" and what it read, then
         * its output and "✓ • 2.47s" / "✗ (1) • 0ms", as Codex's transcript ends it.
         */
        fun codexCommand(item: JsonVal.Obj): List<SessionTranscript.Entry> {
            val command = item["command"].strings ?: emptyList()
            val script = if (command.size == 3 && command[1].startsWith("-")) command[2] else command.joinToString(" ")
            val parsed = item["parsed_cmd"].objects ?: emptyList()
            val exploring = parsed.isNotEmpty() && parsed.all { (it["type"].string ?: "") in setOf("read", "search", "list_files") }
            val call = if (exploring) {
                val steps = parsed.map { step ->
                    when (step["type"].string) {
                        "read" -> "Read " + (step["name"].string ?: step["path"].string ?: "")
                        "search" -> "Search " + (step["query"].string ?: "") + (step["path"].string?.let { " in $it" } ?: "")
                        else -> "List " + (step["path"].string ?: ".")
                    }
                }
                SessionTranscript.Entry(Kind.Tool("Explored"), steps.joinToString("\n"))
            } else {
                SessionTranscript.Entry(Kind.Tool("Ran"), whole(script))
            }
            val code = item["exit_code"].number?.toInt()
            val failed = (code ?: 0) != 0 || item["status"].string == "failed"
            var result = (item["aggregated_output"].string ?: item["formatted_output"].string ?: "").trim(::isSpaceOrNewline)
            val duration = milliseconds(item["duration"])
            if (duration != null || failed) {
                val mark = if (failed) "✗ (${code ?: 1})" else "✓"
                result += (if (result.isEmpty()) "" else "\n") + mark + (duration?.let { " • " + codexDuration(it) } ?: "")
            }
            return listOf(call, SessionTranscript.Entry(Kind.ToolResult(failed), clipped(result, TOOL_RESULT_LIMIT)))
        }

        /**
         * A patch: "Edited 2 files (+5 -1)" or "Added a.txt (+3 -0)", and each
         * file's diff, numbered.
         */
        fun codexFileChange(item: JsonVal.Obj): List<SessionTranscript.Entry> {
            val changes = (item["changes"] as? JsonVal.Obj)?.map.orEmpty().entries.sortedBy { it.key }
            if (changes.isEmpty()) return emptyList()
            var added = 0
            var removed = 0
            val bodies = ArrayList<String>()
            val kinds = HashSet<String>()
            for ((path, raw) in changes) {
                val change = raw as? JsonVal.Obj ?: continue
                val kind = change["type"].string ?: "update"
                kinds += kind
                val hunks = when (kind) {
                    "add", "delete" -> {
                        val lines = (change["content"].string ?: "").split("\n").toMutableList()
                        if (lines.lastOrNull() == "") lines.removeAt(lines.size - 1)
                        val sign = if (kind == "add") "+" else "-"
                        listOf(Hunk(1, 1, lines.map { sign + it }))
                    }
                    else -> unifiedHunks(change["unified_diff"].string ?: "")
                }
                val lines = hunks.flatMap { it.lines }
                val plus = lines.count { it.startsWith("+") }
                val minus = lines.count { it.startsWith("-") }
                added += plus
                removed += minus
                val moved = change["move_path"].string?.let { " → $it" } ?: ""
                val body = diffOf(hunks).split("\n").drop(1).joinToString("\n")
                bodies += "$path$moved (+$plus -$minus)" + (if (body.isEmpty()) "" else "\n" + body)
            }
            val verb = when (kinds) {
                setOf("add") -> "Added"
                setOf("delete") -> "Deleted"
                else -> "Edited"
            }
            val paths = changes.joinToString("\n") { it.key }
            val failed = item["status"].string == "failed"
            val summary = if (changes.size == 1) null else "${changes.size} files (+$added -$removed)"
            return listOf(
                SessionTranscript.Entry(Kind.Tool(verb), summary?.let { "$it\n$paths" } ?: paths),
                SessionTranscript.Entry(Kind.ToolResult(failed), clipped(bodies.joinToString("\n\n"), TOOL_RESULT_LIMIT)),
            )
        }

        /** `@@ -27,2 +27,4 @@` hunks of a unified diff, as structured patch hunks. */
        internal fun unifiedHunks(text: String): List<Hunk> {
            val hunks = ArrayList<Hunk>()
            var lines = ArrayList<String>()
            var start: Pair<Int, Int>? = null
            fun flush() {
                start?.let { hunks += Hunk(it.first, it.second, lines) }
                lines = ArrayList()
            }
            for (line in text.split("\n")) {
                if (line.startsWith("@@")) {
                    flush()
                    val numbers = line.split(' ').filter { it.isNotEmpty() }.drop(1).take(2).map { part ->
                        part.drop(1).split(',').firstOrNull { it.isNotEmpty() }?.toIntOrNull() ?: 1
                    }
                    start = (numbers.firstOrNull() ?: 1) to (numbers.getOrNull(1) ?: 1)
                } else if (start != null && line.isNotEmpty()) {
                    lines += line
                }
            }
            flush()
            return hunks
        }

        /** "Searched the web" and the query, "Opened" and the page, as Codex heads a search. */
        fun codexSearch(item: JsonVal.Obj): List<SessionTranscript.Entry> {
            val action = item["action"] as? JsonVal.Obj
            val query = item["query"].string ?: ""
            return when (action?.get("type").string) {
                "open_page" -> {
                    val url = action?.get("url").string ?: query
                    listOf(SessionTranscript.Entry(Kind.Tool(if (url.isEmpty()) "Opened page" else "Opened"), url))
                }
                "find_in_page" -> {
                    val pattern = action?.get("pattern").string ?: ""
                    listOf(SessionTranscript.Entry(Kind.Tool(if (pattern.isEmpty()) "Searched page" else "Searched for"), pattern))
                }
                else -> {
                    val queries = action?.get("queries").strings ?: emptyList()
                    val detail = if (queries.size > 1) queries.joinToString(" · ") else action?.get("query").string ?: query
                    listOf(SessionTranscript.Entry(Kind.Tool("Searched the web"), detail))
                }
            }
        }

        /** "Called server.tool({args})" and what it returned. */
        fun codexToolCall(item: JsonVal.Obj): List<SessionTranscript.Entry> {
            val server = item["server"].string ?: ""
            val tool = item["tool"].string ?: "tool"
            val args = item["arguments"]
            val arguments = if (args == null || args == JsonVal.Null) "" else StringBuilder().also { writeSorted(args, it) }.toString()
            val resultObj = item["result"] as? JsonVal.Obj
            val failed = item["status"].string == "failed" || resultObj?.get("isError").isTrue
            var result = resultText(resultObj?.get("content"))
            val error = item["error"].string ?: (item["error"] as? JsonVal.Obj)?.get("message").string
            if (!error.isNullOrEmpty()) result = if (result.isEmpty()) error else "$result\n$error"
            val name = if (server.isEmpty()) tool else "$server.$tool"
            return listOf(
                SessionTranscript.Entry(Kind.Tool("Called"), whole("$name($arguments)")),
                SessionTranscript.Entry(Kind.ToolResult(failed), result),
            ).filter { (it.kind as? Kind.ToolResult)?.failed != false || it.text.isNotEmpty() }
        }

        /** The questions Codex asks, with their choices, as its screen lists them. */
        fun codexQuestions(input: JsonVal?): String? {
            val questions = (input as? JsonVal.Obj)?.get("questions").objects?.takeIf { it.isNotEmpty() } ?: return null
            return questions.joinToString("\n\n") { question ->
                val title = question["question"].string ?: question["header"].string ?: ""
                val options = (question["options"].objects ?: emptyList()).mapNotNull { option ->
                    val label = option["label"].string ?: return@mapNotNull null
                    val description = option["description"].string?.takeIf { it.isNotEmpty() }?.let { " — $it" } ?: ""
                    "- $label$description"
                }
                (listOf(title) + options).joinToString("\n")
            }
        }

        // endregion

        /**
         * The text inside the first [tag] element, which may carry attributes
         * (`<cross-session-message from="…">`).
         */
        internal fun element(tag: String, text: String): String? {
            val openPrefix = "<$tag"
            var at = 0
            while (true) {
                val open = text.indexOf(openPrefix, at)
                if (open < 0) return null
                val afterIndex = open + openPrefix.length
                val after = text.getOrNull(afterIndex)
                val tagEnd = text.indexOf('>', afterIndex)
                val close = if (tagEnd >= 0) text.indexOf("</$tag>", tagEnd + 1) else -1
                if ((after == '>' || after == ' ' || after == '\n') && tagEnd >= 0 && close >= 0) {
                    return text.substring(tagEnd + 1, close).trim(::isSpaceOrNewline)
                }
                at = afterIndex
            }
        }

        // endregion

        // region Text

        /** The one argument that says what a tool call did, whole and in its own lines ([oneLine] folds it). */
        fun inputSummary(input: JsonVal?): String {
            input.string?.let { return whole(it) }
            val fields = (input as? JsonVal.Obj)?.map ?: return ""
            for (key in SUMMARY_KEYS) {
                val value = fields[key]
                value.string?.takeIf { it.isNotEmpty() }?.let { return whole(it) }
                value.strings?.takeIf { it.isNotEmpty() }?.let { parts ->
                    // ["bash", "-lc", "the command"]: the script is what ran.
                    val text = if (parts.size == 3 && parts[1].startsWith("-")) parts[2] else parts.joinToString(" ")
                    return whole(text)
                }
            }
            if (fields.isEmpty()) return ""
            val out = StringBuilder()
            writeSorted(input, out)
            return clipped(out.toString(), TOOL_INPUT_LIMIT)
        }

        /** A command's output without its terminal colours. */
        fun noteText(raw: String): String {
            val out = StringBuilder(raw.length)
            var i = 0
            while (i < raw.length) {
                val c = raw[i++]
                if (c != '\u001B') {
                    out.append(c)
                    continue
                }
                // ESC [ parameters final-byte: a colour or cursor code.
                if (i >= raw.length || raw[i++] != '[') continue
                while (i < raw.length && raw[i++] !in '@'..'~') Unit
            }
            return clipped(removingSpans("system-reminder", out.toString()).trim(::isSpaceOrNewline), NOTE_LIMIT)
        }

        /**
         * The summary Claude Code wrote for the model, without its notes to
         * the model before and after it.
         */
        fun compactSummary(content: JsonVal?): String {
            var text = content.string
                ?: content.objects?.mapNotNull { it["text"].string }?.joinToString("\n")
                ?: ""
            text = removingSpans("system-reminder", text)
            if (text.startsWith("This session is being continued from a previous conversation")) {
                val end = text.indexOf("\n\n")
                if (end >= 0) text = text.substring(end + 2)
            }
            val tail = text.indexOf("\nIf you need specific details from before compaction")
            if (tail >= 0) text = text.substring(0, tail)
            text = text.trim(::isSpaceOrNewline).removePrefix("Summary:")
            return clipped(text.trim(::isSpaceOrNewline), MESSAGE_LIMIT)
        }

        fun resultText(content: JsonVal?): String {
            var text = content.string
                ?: content.objects?.mapNotNull { it["text"].string }?.joinToString("\n")
                ?: ""
            text = removingSpans("system-reminder", text).trim(::isSpaceOrNewline)
            return clipped(text, TOOL_RESULT_LIMIT)
        }


        /** A tool call's input as it was given, without the blank lines around it. */
        private fun whole(text: String): String =
            // Cut first so a huge argument is not walked end to end.
            clipped(text, TOOL_INPUT_LIMIT).trim(::isSpaceOrNewline)

        /** A tool call's input on one line, its lines joined by ⏎, as its folded row shows it. */
        fun oneLine(text: String): String =
            // Cut first so a long script is not walked end to end.
            clipped(text, ONE_LINE_LIMIT)
                .split('\n', '\r', '\u000B', '\u000C', '\u0085', ' ', ' ')
                .map { it.trim(::isSpace) }
                .filter { it.isNotEmpty() }
                .joinToString(" ⏎ ")

        /**
         * At most [limit] characters of [text], with an ellipsis when cut.
         * Counts code points, so an emoji is never cut in half.
         */
        fun clipped(text: String, limit: Int): String {
            if (text.length <= limit) return text
            var end = 0
            var count = 0
            while (count < limit && end < text.length) {
                end += Character.charCount(text.codePointAt(end))
                count++
            }
            if (end >= text.length) return text
            return text.substring(0, end) + "…"
        }

        /** What a command printed, which Claude Code logs as a user line. */
        private fun isOutput(text: String): Boolean =
            ClaudeTranscriptRules.outputTags.any { text.contains("<$it>") }

        /**
         * The text inside each [tag] wrapper, without the wrapper. Claude Code
         * 2.1.3xx sends a paste, and a prompt given at start, as
         * `<pasted_content id="313e">…</pasted_content id="313e">`; the text
         * inside is what the person sent. A tag with no matching close is
         * left as written, so a paste that quotes the tag is not cut.
         */
        internal fun unwrapping(tag: String, text: String): String {
            val openPrefix = "<$tag"
            if (!text.contains(openPrefix)) return text
            val out = StringBuilder()
            var at = 0
            while (true) {
                val open = text.indexOf(openPrefix, at)
                if (open < 0) break
                val tagEnd = text.indexOf('>', open + openPrefix.length)
                if (tagEnd < 0) break
                val attributes = text.substring(open + openPrefix.length, tagEnd)
                val bodyStart = tagEnd + 1
                var closeTag = "</$tag$attributes>"
                var close = -1
                if (attributes.isEmpty() || attributes[0].isWhitespace()) {
                    close = text.indexOf(closeTag, bodyStart)
                    if (close < 0) {
                        closeTag = "</$tag>"
                        close = text.indexOf(closeTag, bodyStart)
                    }
                }
                if (close < 0) {
                    out.append(text, at, bodyStart)
                    at = bodyStart
                    continue
                }
                var bodyFrom = bodyStart
                var bodyTo = close
                // The tags sit on their own lines.
                if (text.startsWith("\r\n", bodyFrom) && bodyFrom + 2 <= bodyTo) bodyFrom += 2
                else if (bodyFrom < bodyTo && text[bodyFrom] == '\n') bodyFrom++
                if (bodyFrom < bodyTo && text[bodyTo - 1] == '\n') bodyTo--
                if (bodyFrom < bodyTo && text[bodyTo - 1] == '\r') bodyTo--
                out.append(text, at, open).append(text, bodyFrom, bodyTo)
                at = close + closeTag.length
            }
            out.append(text, at, text.length)
            return out.toString()
        }

        /** Background work that ended: its task id, and Claude Code's summary of it. */
        internal data class TaskNotice(val id: String?, val summary: String)

        /** `<task-notification><task-id>…</task-id>…<summary>…</summary>…`. */
        internal fun taskNotification(text: String): TaskNotice? {
            val trimmed = text.trim(::isSpaceOrNewline)
            if (!trimmed.startsWith("<task-notification>")) return null
            // Without a summary there is nothing to show; a bare status ("failed") says nothing on its own.
            val summary = span("summary", trimmed) ?: ""
            return TaskNotice(span("task-id", trimmed), summary)
        }

        private fun span(tag: String, text: String): String? {
            val open = text.indexOf("<$tag>")
            if (open < 0) return null
            val start = open + tag.length + 2
            val close = text.indexOf("</$tag>", start)
            if (close < 0) return null
            return text.substring(start, close).trim(::isSpaceOrNewline)
        }

        private fun removingSpans(tag: String, text: String): String {
            val openTag = "<$tag>"
            val closeTag = "</$tag>"
            var out = text
            while (true) {
                val open = out.indexOf(openTag)
                if (open < 0) break
                val close = out.indexOf(closeTag, open + openTag.length)
                if (close < 0) {
                    out = out.substring(0, open)
                    break
                }
                out = out.removeRange(open, close + closeTag.length)
            }
            return out
        }

        /** Foundation's `CharacterSet.whitespaces`; Kotlin's `isWhitespace` differs by a few characters. */
        private fun isSpace(c: Char): Boolean =
            c == ' ' || c == '\t' || c == ' ' || c == ' ' || c in ' '..'​' ||
                c == ' ' || c == ' ' || c == '　'

        /** Foundation's `CharacterSet.whitespacesAndNewlines`. */
        private fun isSpaceOrNewline(c: Char): Boolean =
            isSpace(c) || c in '\n'..'\r' || c == '\u0085' || c == ' ' || c == ' '

        /**
         * Compact JSON with sorted keys and escaped slashes, as
         * `JSONSerialization` writes it with `.sortedKeys`. Stops early once
         * there is more than a summary shows.
         */
        private fun writeSorted(value: JsonVal, out: StringBuilder) {
            if (out.length > TOOL_INPUT_LIMIT * 2) return
            when (value) {
                is JsonVal.Obj -> {
                    out.append('{')
                    var first = true
                    for (key in value.map.keys.sortedWith(KEY_ORDER)) {
                        if (!first) out.append(',')
                        first = false
                        writeString(key, out)
                        out.append(':')
                        writeSorted(value.map.getValue(key), out)
                    }
                    out.append('}')
                }
                is JsonVal.Arr -> {
                    out.append('[')
                    value.items.forEachIndexed { index, item ->
                        if (index > 0) out.append(',')
                        writeSorted(item, out)
                    }
                    out.append(']')
                }
                is JsonVal.Str -> writeString(value.value, out)
                is JsonVal.Num -> {
                    val number = value.value
                    if (number == number.toLong().toDouble()) out.append(number.toLong()) else out.append(number)
                }
                is JsonVal.Bool -> out.append(value.value)
                JsonVal.Null -> out.append("null")
            }
        }

        /** Letters without regard to case, lower case first: close to Foundation's key order. */
        private val KEY_ORDER: Comparator<String> =
            compareBy<String> { it.lowercase() }.thenByDescending { it }

        private fun writeString(text: String, out: StringBuilder) {
            out.append('"')
            for (c in text) {
                when (c) {
                    '"' -> out.append("\\\"")
                    '\\' -> out.append("\\\\")
                    '/' -> out.append("\\/")
                    '\n' -> out.append("\\n")
                    '\r' -> out.append("\\r")
                    '\t' -> out.append("\\t")
                    '\b' -> out.append("\\b")
                    '\u000C' -> out.append("\\f")
                    else -> if (c.code < 0x20) {
                        out.append("\\u").append(c.code.toString(16).padStart(4, '0'))
                    } else {
                        out.append(c)
                    }
                }
            }
            out.append('"')
        }

        // endregion
    }
}

internal fun checkInterrupted() {
    if (Thread.currentThread().isInterrupted) throw InterruptedIOException("interrupted")
}

/**
 * What the person typed in a Codex user message.
 *
 * Codex and its apps send more than that in the user's name: the
 * environment, AGENTS.md, lists of plugins, the page open beside the chat.
 * Each of those is a tagged block, or AGENTS.md under its own heading, and
 * one message may carry several. And when files or review guidelines come
 * with a message, the app lists them first and puts what was typed under
 * "## My request:" (the IDE extensions: "## My request for Codex:").
 *
 * Kotlin port of `CodexUserText` in `SessionTranscript.swift`.
 */
/**
 * The person's words in a `user` line of Grok's log. Grok wraps them in
 * `<user_query>` and sends its own context the same way: the folder and
 * rules (`<user_info>`), reminders, and reports of work that finished,
 * marked with a `synthetic_reason`.
 */
object GrokUserText {
    /**
     * What the person typed; null for a line Grok wrote. A message typed
     * while Grok worked, or after a stop, comes inside Grok's own words
     * ("The user sent a message while you were working:").
     */
    fun typed(text: String, reason: String?, prompted: Boolean): String? {
        val query = SessionTranscriptScanner.element("user_query", text)
        if (query != null) {
            val typed = query.trim()
            val images = imageFiles(text)
            if (typed.isEmpty() && images.isEmpty()) return null
            return (images.map { "[Image: $it]" } + listOfNotNull(typed.ifEmpty { null })).joinToString("\n")
        }
        // A subagent's prompt, and messages from Grok builds that did not
        // wrap them, come plain.
        if (reason != null || !prompted) return null
        val plain = text.trim()
        if (plain.isEmpty() || plain.startsWith("<")) return null
        return plain
    }

    /**
     * What a report Grok put in the conversation says, without its tags: a
     * background command or subagent that finished, a monitor's events.
     */
    fun note(text: String, reason: String?): String? {
        if (reason == null || reason !in NOTE_REASONS) return null
        var body = text
        for (tag in listOf("system-reminder", "subagent_meta", "subagent_result", "monitor-event", "monitor")) {
            body = SessionTranscriptScanner.unwrapping(tag, body)
        }
        return body.trim().ifEmpty { null }
    }

    internal val NOTE_REASONS = setOf("task_completed", "subagent_completed", "notification_drain")

    /** The images Grok saved for a message (`<image_files>`), by path. */
    internal fun imageFiles(text: String): List<String> {
        val list = SessionTranscriptScanner.element("image_files", text) ?: return emptyList()
        return list.split('\n', '\r').mapNotNull { line ->
            val trimmed = line.trim(' ', '\t')
            val dot = trimmed.indexOf('.')
            if (dot <= 0 || !trimmed.substring(0, dot).all { it in '0'..'9' }) return@mapNotNull null
            val path = trimmed.substring(dot + 1).trim(' ', '\t')
            if (path.startsWith("/")) path else null
        }
    }
}

/**
 * The person's words in an Antigravity CLI `USER_INPUT` step: the CLI wraps
 * them in `<USER_REQUEST>` and adds notes for the model after them
 * (`<ADDITIONAL_METADATA>`, `<USER_SETTINGS_CHANGE>`).
 */
object AgyUserText {
    fun typed(content: String): String? {
        val request = SessionTranscriptScanner.element("USER_REQUEST", content)
        val trimmed = (request ?: content).trim()
        // Without the wrapper, a tagged block is the CLI's own.
        if (trimmed.isEmpty() || (request == null && trimmed.startsWith("<"))) return null
        return trimmed
    }
}

object CodexUserText {
    /** The message's own blocks as the person wrote them; null when the client wrote all of it. */
    fun typed(blocks: List<String>): String? {
        val kept = blocks.mapNotNull(::typed)
        return if (kept.isEmpty()) null else kept.joinToString("\n\n")
    }

    /**
     * One block as the person wrote it, with the files that came with it on
     * their own lines; null for one the client wrote.
     */
    fun typed(raw: String): String? {
        val text = raw.trim(AgentText::isSpaceOrNewline)
        if (text.isEmpty() || text.startsWith("# AGENTS.md instructions for ")) return null
        val names = elementNames(text)
        if (names != null) {
            // An answer to a question the agent asked through the app.
            return if (names == listOf("send_user_message_question_reply")) answers(text) else null
        }
        val request = request(text)
        if (request.isEmpty()) return null
        val files = attachedFiles(text)
        return if (files.isEmpty()) request else request + "\n\n" + files.joinToString("\n") { "📎 $it" }
    }

    private val requestHeadings = listOf("## My request for Codex:", "## My request:")

    /**
     * What follows the last "## My request…:" heading, or the whole text
     * without one; image tags give way to their names ("[Image #1]").
     */
    fun request(text: String): String {
        var best = -1
        var bestEnd = -1
        for (heading in requestHeadings) {
            // The last one that starts a line.
            var from = text.length
            while (from > 0) {
                val found = text.lastIndexOf(heading, from - 1)
                if (found < 0) break
                if (found == 0 || isNewline(text[found - 1])) {
                    if (found > best) {
                        best = found
                        bestEnd = found + heading.length
                    }
                    break
                }
                from = found
            }
        }
        val body = if (best >= 0) text.substring(bestEnd) else text
        return replacingImageTags(body).trim(AgentText::isSpaceOrNewline)
    }

    /** The names under "# Files mentioned by the user:" or "# Files pasted by the user:", one "## name: path" line each. */
    internal fun attachedFiles(text: String): List<String> {
        if (!text.startsWith("# Files mentioned by the user:") && !text.startsWith("# Files pasted by the user:")) {
            return emptyList()
        }
        val names = ArrayList<String>()
        for (line in AgentText.lines(text).drop(1)) {
            if (requestHeadings.any { line.startsWith(it) }) break
            if (!line.startsWith("## ")) continue
            var name = line.substring(3)
            val cut = name.lastIndexOf(": /").takeIf { it >= 0 } ?: name.lastIndexOf(": ")
            if (cut >= 0) name = name.substring(0, cut)
            val trimmed = AgentText.trimSpaces(name)
            if (trimmed.isNotEmpty()) names.add(trimmed)
        }
        return names
    }

    /**
     * The names of the tagged blocks the whole message is made of; null when
     * anything else is in it. Codex's own tags are snake_case (or `skill`),
     * which keeps a person's pasted `<div>…</div>` a message.
     */
    internal fun elementNames(text: String): List<String>? {
        val names = ArrayList<String>()
        var rest = text
        while (rest.isNotEmpty()) {
            if (rest[0] != '<') return null
            val name = rest.drop(1).takeWhile { it in 'a'..'z' || it == '_' }
            if (name.isEmpty() || !(name.contains('_') || name == "skill")) return null
            val after = rest.getOrNull(1 + name.length)
            if (after != '>' && after != ' ' && after != '\n') return null
            val close = rest.indexOf("</$name>")
            if (close < 0) return null
            names.add(name)
            rest = rest.substring(close + name.length + 3).trimStart(AgentText::isWhitespace)
        }
        return names.ifEmpty { null }
    }

    /** `[{"question": …, "answer": …}]` between the tags, as the answers. */
    private fun answers(text: String): String? {
        val open = text.indexOf('[')
        val close = text.lastIndexOf(']')
        if (open < 0 || close <= open) return null
        val items = try {
            (Json.parse(text.substring(open, close + 1)) as? JsonVal.Arr)?.items
        } catch (_: Exception) {
            null
        } ?: return null
        val answers = items.mapNotNull { (it["answer"] as? JsonVal.Str)?.value?.trim(AgentText::isSpaceOrNewline) }
            .filter { it.isNotEmpty() }
        return if (answers.isEmpty()) null else answers.joinToString("\n")
    }

    /** `<image name=[Image #1] path="…"></image>` → `[Image #1]`. */
    private fun replacingImageTags(text: String): String {
        if (!text.contains("<image")) return text
        val out = StringBuilder()
        var rest = text
        while (true) {
            val open = rest.indexOf("<image")
            if (open < 0) break
            val next = rest.getOrNull(open + 6)
            if (next != ' ' && next != '>' && next != '/') {
                out.append(rest, 0, open + 6)
                rest = rest.substring(open + 6)
                continue
            }
            out.append(rest, 0, open)
            val tailStart = open + 6
            val end = listOf("</image>", "/>", ">").firstNotNullOfOrNull { mark ->
                rest.indexOf(mark, tailStart).takeIf { it >= 0 }?.let { it + mark.length }
            }
            if (end == null) {
                rest = ""
                break
            }
            val tag = rest.substring(open, end)
            val name = tag.indexOf("name=")
            if (name >= 0) {
                val value = tag.substring(name + 5)
                if (value.startsWith("[")) {
                    val closing = value.indexOf(']')
                    if (closing >= 0) out.append(value, 0, closing + 1)
                } else if (value.startsWith("\"")) {
                    val closing = value.indexOf('"', 1)
                    if (closing >= 0) out.append(value, 1, closing)
                }
            }
            rest = rest.substring(end)
        }
        out.append(rest)
        return out.toString()
    }

    /** Swift's `Character.isNewline`. */
    private fun isNewline(ch: Char): Boolean = ch in '\n'..'\r' || ch == '\u0085' || ch == ' ' || ch == ' '
}
