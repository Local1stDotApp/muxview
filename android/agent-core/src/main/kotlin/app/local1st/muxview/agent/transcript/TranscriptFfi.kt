package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.AgentLogReader
import app.local1st.muxview.agent.GrokTurnEnds
import app.local1st.muxview.agent.HerdrError
import app.local1st.muxview.ffi.FfiBackgroundTask
import app.local1st.muxview.ffi.FfiBackgroundTaskKind
import app.local1st.muxview.ffi.FfiEntry
import app.local1st.muxview.ffi.FfiEntryKind
import app.local1st.muxview.ffi.FfiEntryReply
import app.local1st.muxview.ffi.FfiException
import app.local1st.muxview.ffi.FfiGrokPromptEnds
import app.local1st.muxview.ffi.FfiGrokTurnEnd
import app.local1st.muxview.ffi.FfiTranscript
import app.local1st.muxview.ffi.FfiTranscriptAgent
import app.local1st.muxview.ffi.FfiTranscriptRun
import java.io.IOException

// The transcript family's records as they cross to the Rust core and back.

internal fun SessionTranscript.Agent.toFfi(): FfiTranscriptAgent = when (this) {
    SessionTranscript.Agent.CLAUDE_CODE -> FfiTranscriptAgent.CLAUDE_CODE
    SessionTranscript.Agent.CODEX -> FfiTranscriptAgent.CODEX
    SessionTranscript.Agent.GROK -> FfiTranscriptAgent.GROK
    SessionTranscript.Agent.ANTIGRAVITY -> FfiTranscriptAgent.ANTIGRAVITY
}

internal fun FfiTranscriptAgent.toAgent(): SessionTranscript.Agent = when (this) {
    FfiTranscriptAgent.CLAUDE_CODE -> SessionTranscript.Agent.CLAUDE_CODE
    FfiTranscriptAgent.CODEX -> SessionTranscript.Agent.CODEX
    FfiTranscriptAgent.GROK -> SessionTranscript.Agent.GROK
    FfiTranscriptAgent.ANTIGRAVITY -> SessionTranscript.Agent.ANTIGRAVITY
}

internal fun FfiTranscriptRun.toRun(): SessionTranscript.Run =
    SessionTranscript.Run(model, effort, permissionMode, promptAtMillis)

private fun FfiBackgroundTask.toTask(): SessionTranscript.BackgroundTask = SessionTranscript.BackgroundTask(
    id = id,
    kind = when (kind) {
        FfiBackgroundTaskKind.SHELL -> SessionTranscript.BackgroundTask.Kind.SHELL
        FfiBackgroundTaskKind.AGENT -> SessionTranscript.BackgroundTask.Kind.AGENT
    },
    title = title,
)

internal fun SessionTranscript.Entry.toFfi(): FfiEntry = FfiEntry(
    kind = when (val kind = kind) {
        SessionTranscript.Entry.Kind.User -> FfiEntryKind.User
        SessionTranscript.Entry.Kind.Assistant -> FfiEntryKind.Assistant
        SessionTranscript.Entry.Kind.Thinking -> FfiEntryKind.Thinking
        is SessionTranscript.Entry.Kind.Tool -> FfiEntryKind.Tool(kind.name)
        is SessionTranscript.Entry.Kind.ToolResult -> FfiEntryKind.ToolResult(kind.failed)
        SessionTranscript.Entry.Kind.Note -> FfiEntryKind.Note
        is SessionTranscript.Entry.Kind.Compacted -> FfiEntryKind.Compacted(kind.automatic)
        is SessionTranscript.Entry.Kind.Turn -> FfiEntryKind.Turn(kind.atMillis)
    },
    text = text,
    reply = reply?.let { FfiEntryReply(it.atMillis, it.model) },
    mark = mark,
    call = call,
)

internal fun FfiEntry.toEntry(): SessionTranscript.Entry = SessionTranscript.Entry(
    kind = when (val kind = kind) {
        FfiEntryKind.User -> SessionTranscript.Entry.Kind.User
        FfiEntryKind.Assistant -> SessionTranscript.Entry.Kind.Assistant
        FfiEntryKind.Thinking -> SessionTranscript.Entry.Kind.Thinking
        is FfiEntryKind.Tool -> SessionTranscript.Entry.Kind.Tool(kind.name)
        is FfiEntryKind.ToolResult -> SessionTranscript.Entry.Kind.ToolResult(kind.failed)
        FfiEntryKind.Note -> SessionTranscript.Entry.Kind.Note
        is FfiEntryKind.Compacted -> SessionTranscript.Entry.Kind.Compacted(kind.automatic)
        is FfiEntryKind.Turn -> SessionTranscript.Entry.Kind.Turn(kind.atMillis)
    },
    text = text,
    reply = reply?.let { SessionTranscript.Entry.Reply(it.atMillis, it.model) },
    mark = mark,
    call = call,
)

internal fun List<SessionTranscript.Entry>.toFfi(): List<FfiEntry> = map { it.toFfi() }

/** The conversation, its entries being [entries] (those the app holds, and what came after them). */
internal fun FfiTranscript.toTranscript(entries: List<SessionTranscript.Entry> = this.entries.map { it.toEntry() }) =
    SessionTranscript(
        agent = agent.toAgent(),
        title = title,
        entries = entries,
        run = run.toRun(),
        queued = queued,
        takenBackMessages = takenBackMessages,
        background = background.map { it.toTask() },
        openCalls = openCalls.toCollection(LinkedHashSet()),
    )

internal fun GrokTurnEnds.toFfi(): List<FfiGrokPromptEnds> = byPrompt.map { (prompt, ends) ->
    FfiGrokPromptEnds(prompt, ends.map { FfiGrokTurnEnd(it.text, it.atMillis, it.failed) })
}

/** The core's failure as the exception Kotlin code catches. */
internal fun FfiException.toThrowable(): Throwable = when (this) {
    is FfiException.Herdr -> HerdrError(code, reason)
    is FfiException.Io -> IOException(reason)
    is FfiException.BadReply -> AgentLogReader.BadReply()
    is FfiException.Other -> IllegalStateException(reason)
}

/**
 * What a host the app implements threw while the core ran it: the core sees
 * it as one of its own failures, and when that failure comes back out the
 * original is thrown again, unchanged.
 */
internal class HostFailure {
    /**
     * The host's own failure while the core runs a call, per thread: the core
     * calls the host back on the thread that called it, and a bridge that
     * lives on (a conversation's) serves calls from several threads.
     */
    private val parked = ThreadLocal<Throwable?>()

    /** Runs [block] for the core; a throw becomes the core's failure. */
    fun <T> hosting(block: () -> T): T = try {
        block()
    } catch (e: Throwable) {
        parked.set(e)
        throw when (e) {
            is HerdrError -> FfiException.Herdr(e.code, e.message)
            is IOException -> FfiException.Io(e.message ?: e.toString())
            else -> FfiException.Other(e.message ?: e.toString())
        }
    }

    /** Calls the core; its failure is the host's own when that is what it was. */
    fun <T> calling(block: () -> T): T {
        parked.set(null)
        try {
            return block()
        } catch (e: FfiException) {
            val parked = parked.get()
            val reason = when (e) {
                is FfiException.Herdr -> e.reason
                is FfiException.Io -> e.reason
                is FfiException.Other -> e.reason
                is FfiException.BadReply -> null
            }
            if (parked != null && reason == (parked.message ?: parked.toString())) throw parked
            throw e.toThrowable()
        } finally {
            parked.set(null)
        }
    }
}
