package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Port of `apple/Tests/MuxviewCoreTests/CodexGapsTests.swift`: what Claude Code showed and Codex
 * did not: Codex's model list (start options, Setup, model names), what its
 * slash commands print, its memories and plugins. Screens and files from the
 * Codex CLI 0.169 lab on 2026-11-16 (a lab account; the address in `/status`
 * replaced), the same fixtures as iOS.
 */
class CodexGapsTest {
    // ---- What a slash command printed ----

    @Test
    fun whichTextsAreCommands() {
        assertTrue(CodexCommandOutput.isCommand("/status"))
        assertTrue(CodexCommandOutput.isCommand(" /mcp verbose "))
        assertTrue(CodexCommandOutput.isCommand("/debug-config"))
        assertFalse(CodexCommandOutput.isCommand("/new"))
        assertFalse(CodexCommandOutput.isCommand("/clear"))
        assertFalse(CodexCommandOutput.isCommand("/Users/me/file.txt is broken"))
        assertFalse(CodexCommandOutput.isCommand("/status\nand more"))
        assertFalse(CodexCommandOutput.isCommand("status"))
        assertFalse(CodexCommandOutput.isCommand("// comment"))
    }

    // ---- Setup: memories and plugins ----

    @Test
    fun setupReadsCodexMemoriesAndPlugins() {
        val home = AgentHome(AgentKind.CODEX, "/home/dev/.codex", true)
        val command = AgentSetupSummary.command(home)
        assertTrue(command.contains("/memories"))
        assertTrue(command.contains("/plugins/cache/*/*/*/.codex-plugin/plugin.json"))
        val manifest = """{"name":"visualize","version":"1.0.89","description":"Create interactive charts.","interface":{"displayName":"Visualize","shortDescription":"Create interactive visuals"}}"""
        val older = """{"name":"visualize","version":"1.0.9","interface":{"displayName":"Visualize"}}"""
        val pets = """{"name":"work-pets","version":"0.1.6","description":"Pets that keep you company."}"""
        val root = "/home/dev/.codex/plugins/cache/openai-curated-remote"
        val output = listOf(
            "xf-count skill 2",
            "xf-count memory 4",
            "xf-none settings",
            "xf-plugin $root/visualize/1.0.89/.codex-plugin/plugin.json", manifest, "xf-plugin-end",
            "xf-plugin $root/visualize/1.0.9/.codex-plugin/plugin.json", older, "xf-plugin-end",
            "xf-plugin $root/work-pets/0.1.6/.codex-plugin/plugin.json", pets, "xf-plugin-end",
            "xf-plugin $root/broken/1.0.0/.codex-plugin/plugin.json", "{not json", "xf-plugin-end",
            "xf-done",
        ).joinToString("\n")
        val summary = requireNotNull(AgentSetupSummary.parse(output))
        assertEquals(4, summary.count(AgentDocumentKind.MEMORY))
        assertEquals(listOf("Visualize", "work-pets"), summary.codexPlugins.map { it.displayName })
        val visualize = summary.codexPlugins.first()
        assertEquals("1.0.89", visualize.version)
        assertEquals("Create interactive visuals", visualize.summary)
        assertEquals("openai-curated-remote", visualize.marketplace)
        assertEquals("$root/visualize/1.0.89", visualize.folder)
        assertEquals("Pets that keep you company.", summary.codexPlugins.last().summary)
    }
}
