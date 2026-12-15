package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/** The samples in spec/completion/cases.json, which iOS runs too, and the generated lists. */
class AgentCompletionTest {
    private val spec: File by lazy {
        var dir: File? = File(System.getProperty("user.dir")).absoluteFile
        // Muxview's root: muxview/ inside XFiles, or the repository itself.
        while (dir != null && !File(dir, "spec/completion/cases.json").isFile) dir = dir.parentFile
        File(requireNotNull(dir) { "spec/completion not found above the test's folder" }, "spec/completion")
    }

    private val cases: JsonVal by lazy { Json.parse(File(spec, "cases.json").readText()) }

    private fun kind(name: String): AgentKind = when (name) {
        "claude" -> AgentKind.CLAUDE
        "codex" -> AgentKind.CODEX
        "grok" -> AgentKind.GROK
        "agy" -> AgentKind.AGY
        else -> error("unknown agent $name")
    }

    private fun token(value: JsonVal?): AgentCompletionToken? {
        val parts = value?.arr()?.takeIf { it.isNotEmpty() } ?: return null
        val kind = if (parts[0].str() == "command") AgentCompletionKind.COMMAND else AgentCompletionKind.FILE
        return AgentCompletionToken(kind, parts[1].long().toInt(), parts[2].long().toInt(), parts[3].str())
    }

    @Test
    fun tokens() {
        for (sample in cases["tokens"]!!.arr()) {
            val text = sample["text"]!!.str()
            val cursor = sample["cursor"]!!.long().toInt()
            assertEquals("$text @ $cursor", token(sample["token"]), AgentCompletion.token(text, cursor))
        }
    }

    @Test
    fun apply() {
        for (sample in cases["apply"]!!.arr()) {
            val token = token(sample["token"])!!
            val insert = sample["insert"]!!.str()
            val kind = if (token.kind == AgentCompletionKind.COMMAND) AgentCompletionItem.Kind.COMMAND else AgentCompletionItem.Kind.FILE
            val edit = AgentCompletion.apply(sample["text"]!!.str(), token, AgentCompletionItem(insert.trim(), "", insert, kind))
            assertEquals(sample["text"]!!.str(), AgentCompletionEdit(sample["result"]!!.str(), sample["cursor"]!!.long().toInt()), edit)
        }
    }

    // ---- The scripts, run here by /bin/sh on made-up folders ----
}
