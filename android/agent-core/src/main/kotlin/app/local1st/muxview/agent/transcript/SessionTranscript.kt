package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentText
import app.local1st.muxview.agent.GrokTurnEnds
import app.local1st.muxview.ffi.FfiTranscriptScanner
import app.local1st.muxview.ffi.transcriptClipped
import app.local1st.muxview.ffi.transcriptCodexScriptCommands
import app.local1st.muxview.ffi.transcriptConstants
import app.local1st.muxview.ffi.transcriptDuration
import app.local1st.muxview.ffi.transcriptElement
import app.local1st.muxview.ffi.transcriptInputSummary
import app.local1st.muxview.ffi.transcriptMayContain
import app.local1st.muxview.ffi.transcriptNoteText
import app.local1st.muxview.ffi.transcriptOneLine
import app.local1st.muxview.ffi.transcriptParse
import app.local1st.muxview.ffi.transcriptResultText
import app.local1st.muxview.ffi.transcriptStepHeadings
import app.local1st.muxview.ffi.transcriptUnwrapping
import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.InterruptedIOException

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

        fun mayContain(name: String): Boolean = transcriptMayContain(name)

        /**
         * Each call in a run on a line of its own, as Codex heads its steps
         * ("Ran  git status", "Explored  Read README.md"), cut to one line.
         */
        fun stepHeadings(run: List<Entry>): List<String> = transcriptStepHeadings(run.toFfi())

        fun parse(text: String): SessionTranscript? = transcriptParse(text)?.toTranscript()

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
 * end anywhere, inside a line or inside a UTF-8 character. The reading is
 * Muxview's Rust core; this keeps its Kotlin face.
 *
 * Calls take turns.
 */
class SessionTranscriptScanner private constructor(private val native: FfiTranscriptScanner) {
    constructor() : this(FfiTranscriptScanner())

    /** The conversation's entries so far. */
    val entries: List<SessionTranscript.Entry> get() = native.entries().map { it.toEntry() }

    val title: String? get() = native.title()

    val agent: SessionTranscript.Agent? get() = native.agent()?.toAgent()

    val run: SessionTranscript.Run get() = native.run().toRun()

    val hasConversation: Boolean get() = native.hasConversation()

    fun feed(chunk: ByteArray, offset: Int = 0, length: Int = chunk.size - offset) {
        native.feed(if (offset == 0 && length == chunk.size) chunk else chunk.copyOfRange(offset, offset + length))
    }

    /**
     * The conversation once the log has been read to its end; null when it
     * holds none. [turnEnds]: how Grok Build's turns ended. [fromInside]:
     * the log was read from inside (a stretch of it), so what is there shows
     * even without a message.
     */
    fun finish(turnEnds: GrokTurnEnds? = null, fromInside: Boolean = false): SessionTranscript? =
        native.finish(turnEnds?.toFfi(), fromInside)?.toTranscript()

    /** What [finish] would give now, while a half-written last line waits. */
    fun snapshot(turnEnds: GrokTurnEnds? = null, fromInside: Boolean = false): SessionTranscript? =
        native.snapshot(turnEnds?.toFfi(), fromInside)?.toTranscript()

    /** An independent scanner in the same state. */
    fun copy(): SessionTranscriptScanner = SessionTranscriptScanner(native.copy())

    companion object {
        private val constants by lazy { transcriptConstants() }

        /** What the scanner keeps of a message, in UTF-16 units. */
        val MESSAGE_LIMIT: Int get() = constants.messageLimit

        /** What it keeps of a tool call's input. */
        val TOOL_INPUT_LIMIT: Int get() = constants.toolInputLimit

        /** What it keeps of a tool's result. */
        val TOOL_RESULT_LIMIT: Int get() = constants.toolResultLimit

        /** A line longer than this is read only for what the conversation needs. */
        val UNFILTERED_LINE_LIMIT: Int get() = constants.unfilteredLineLimit

        /** The attachments Claude Code shows in the conversation. */
        val SHOWN_ATTACHMENT_TYPES: List<String> get() = constants.shownAttachmentTypes

        /** The agent and the tool name of a web fetch Claude Code makes for itself. */
        val WEB_FETCH_AGENT: String get() = constants.webFetchAgent
        val WEB_FETCH_NAME: String get() = constants.webFetchName

        /** A turn's length as Claude Code writes it ("1m 2s"). */
        fun duration(ms: Double): String = transcriptDuration(ms)

        /** The text on one line, as the screens head a call with it. */
        fun oneLine(text: String): String = transcriptOneLine(text)

        /** The text of the first `<tag>…</tag>` in [text]. */
        internal fun element(tag: String, text: String): String? = transcriptElement(tag, text)

        /** [text] with every `<tag>…</tag>` around it unwrapped. */
        internal fun unwrapping(tag: String, text: String): String = transcriptUnwrapping(tag, text)

        /** [text] cut to [limit] UTF-16 units, as the scanner cuts what it keeps. */
        fun clipped(text: String, limit: Int): String = transcriptClipped(text, limit)

        /** The commands a Codex script runs, one per line. */
        fun codexScriptCommands(code: String): String? = transcriptCodexScriptCommands(code)

        /** A tool call's input as the line that heads it. */
        fun inputSummary(input: JsonVal?): String = transcriptInputSummary(input?.let { Json.stringify(it) })

        /** What a command typed in the session printed, as the note shows it. */
        fun noteText(raw: String): String = transcriptNoteText(raw)

        /** A tool result's content as text. */
        fun resultText(content: JsonVal?): String = transcriptResultText(content?.let { Json.stringify(it) })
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
