package app.local1st.muxview.agent.transcript

import app.local1st.muxview.agent.transcript.SessionTranscript.Agent
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry
import app.local1st.muxview.agent.transcript.SessionTranscript.Entry.Kind
import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The samples in spec/fold/cases.json, which the Rust and Swift cores run
 * too: a folded run of tool calls in one line, and the run under way.
 */
class TranscriptFoldTest {

    private val cases: JsonVal by lazy {
        var dir: File? = File(System.getProperty("user.dir")).absoluteFile
        // Muxview's root: muxview/ inside XFiles, or the repository itself.
        while (dir != null && !File(dir, "spec/fold/cases.json").isFile) dir = dir.parentFile
        val spec = File(requireNotNull(dir) { "spec/fold not found above the test's folder" }, "spec/fold")
        Json.parse(File(spec, "cases.json").readText())
    }

    /** An entry kind as spec/transcripts/cases.json writes it. */
    private fun kind(name: String): Kind = when (name) {
        "user" -> Kind.User
        "assistant" -> Kind.Assistant
        "thinking" -> Kind.Thinking
        "note" -> Kind.Note
        "result" -> Kind.ToolResult(false)
        "failed result" -> Kind.ToolResult(true)
        "compacted" -> Kind.Compacted(false)
        "compacted (auto)" -> Kind.Compacted(true)
        "turn" -> Kind.Turn(null)
        else -> {
            require(name.startsWith("tool:")) { "an entry kind: $name" }
            Kind.Tool(name.removePrefix("tool:"))
        }
    }

    /** Entries as the cases write them: kind, text, and a call's id. */
    private fun entries(value: JsonVal?): List<Entry> = requireNotNull(value) { "entries" }.arr().map { row ->
        val parts = row.arr()
        Entry(kind(parts[0].str()), parts[1].str(), call = parts.getOrNull(2)?.str())
    }

    private fun agent(name: String): Agent = when (name) {
        "claudeCode" -> Agent.CLAUDE_CODE
        "codex" -> Agent.CODEX
        "grok" -> Agent.GROK
        "antigravity" -> Agent.ANTIGRAVITY
        else -> error("an agent: $name")
    }

    /** Each run reads as its sample says, here, in the Rust core and on iOS. */
    @Test
    fun sharedSummaries() {
        val samples = cases["summaries"]!!.arr()
        assertTrue(samples.isNotEmpty())
        for (sample in samples) {
            val name = sample["name"]!!.str()
            val summary = TranscriptFold.summary(entries(sample["entries"]), agent(sample["agent"]!!.str()), sample["running"]!!.bool())
            assertEquals(name, sample["summary"]!!.str(), summary)
        }
    }

    /** The run under way is the one each sample names, here, in the Rust core and on iOS. */
    @Test
    fun sharedRunsUnderWay() {
        val samples = cases["underWay"]!!.arr()
        assertTrue(samples.isNotEmpty())
        for (sample in samples) {
            val name = sample["name"]!!.str()
            val openCalls = sample["openCalls"]!!.arr().map { it.str() }.toSet()
            val start = sample["start"]!!.takeIf { it != JsonVal.Null }?.long()?.toInt()
            assertEquals(name, start, TranscriptFold.runUnderWay(entries(sample["entries"]), openCalls, sample["working"]!!.bool()))
        }
    }

    /** The failures show beside the line, not in it. */
    @Test
    fun aSummaryLeavesFailuresToTheCaller() {
        val run = listOf(Entry(Kind.Tool("Bash"), "make"), Entry(Kind.ToolResult(true), "error"))
        assertEquals("Ran 1 shell command", TranscriptFold.summary(run, Agent.CLAUDE_CODE, running = false))
        assertEquals(1, TranscriptFold.failedCount(run))
    }
}
