package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * The agents' names and folders come from the Rust core: every kind the apps
 * save has a row there, with the values the apps have always used.
 */
class AgentKindTest {
    @Test
    fun everyKindComesFromTheCore() {
        val kinds = AgentKind.entries
        assertEquals(listOf("claude", "codex", "grok", "agy"), kinds.map { it.rawValue })
        assertEquals(listOf(".claude", ".codex", ".grok", ".gemini/antigravity-cli"), kinds.map { it.folderName })
        assertEquals(listOf("Claude Code", "Codex", "Grok Build", "Antigravity CLI"), kinds.map { it.displayName })
        assertEquals(listOf("Claude", "Codex", "Grok", "Antigravity"), kinds.map { it.speakerName })
        assertEquals(listOf("claude", "codex", "grok", "agy"), kinds.map { it.binaryName })
        assertEquals(listOf("CLAUDE.md", "AGENTS.md", "AGENTS.md", "GEMINI.md"), kinds.map { it.instructionsFileName })
        assertEquals(
            listOf("settings.json", "config.toml", "config.toml", "settings.json"),
            kinds.map { it.settingsFileName },
        )
    }

    @Test
    fun folderNamesFindTheirKind() {
        assertEquals(AgentKind.AGY, AgentKind.kind("antigravity-cli"))
        assertEquals(AgentKind.CODEX, AgentKind.kind(".codex"))
        assertNull(AgentKind.kind(".gemini"))
        assertEquals("/home/dev/.gemini/GEMINI.md", AgentKind.AGY.instructionsPath("/home/dev/.gemini/antigravity-cli"))
    }
}
