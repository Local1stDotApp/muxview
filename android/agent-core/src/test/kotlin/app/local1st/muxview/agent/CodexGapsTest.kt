package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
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
    private fun fixture(name: String): String =
        requireNotNull(javaClass.classLoader!!.getResourceAsStream("codex/$name")) { name }.use { it.readBytes().toString(Charsets.UTF_8) }

    private fun catalog(): CodexModelCatalog = requireNotNull(CodexModelCatalog.parse(fixture("models_cache.json")))

    // ---- Models ----

    @Test
    fun modelListAsCodexOrdersIt() {
        val catalog = catalog()
        assertEquals(listOf("gpt-reserve", "gpt-6-luna", "gpt-5.6-terra", "gpt-5.6-luna", "codex-auto-review"), catalog.models.map { it.slug })
        // `/model` lists the visible ones only.
        assertEquals(listOf("gpt-6-luna", "gpt-5.6-terra", "gpt-5.6-luna"), catalog.listed.map { it.slug })
        val terra = requireNotNull(catalog.model("gpt-5.6-terra"))
        assertEquals("GPT-5.6-Terra", terra.displayName)
        assertEquals(listOf("low", "medium", "high", "xhigh", "max", "ultra"), terra.efforts)
        assertEquals("medium", terra.defaultEffort)
        assertEquals("Older balanced model for straightforward work.", terra.summary)
    }

    @Test
    fun effortsFollowTheModel() {
        val catalog = catalog()
        assertEquals(listOf("low", "medium", "high", "xhigh", "max"), catalog.efforts("gpt-6-luna"))
        // No model picked: whatever a listed model takes.
        assertEquals(listOf("low", "medium", "high", "xhigh", "max", "ultra"), catalog.efforts(null))
        assertEquals("ultra", AgentStartOptions.efforts(AgentKind.CODEX, "gpt-5.6-terra", catalog).last())
        assertEquals(AgentStartOptions.CODEX_EFFORTS, AgentStartOptions.efforts(AgentKind.CODEX, null, null))
        assertEquals(listOf("gpt-6-luna", "gpt-5.6-terra", "gpt-5.6-luna"), AgentStartOptions.models(AgentKind.CODEX, catalog))
        assertEquals(emptyList<String>(), AgentStartOptions.models(AgentKind.CODEX))
    }

    @Test
    fun startOptionsCheckedAgainstTheList() {
        val catalog = catalog()
        val picked = AgentStartOptions(mode = AgentStartOptions.CODEX_ASK, effort = "ultra", model = "gpt-5.6-terra")
        assertEquals(picked, picked.known(AgentKind.CODEX, catalog))
        assertEquals(
            listOf("--sandbox", "workspace-write", "--ask-for-approval", "on-request", "--model", "gpt-5.6-terra", "-c", "model_reasoning_effort=\"ultra\""),
            picked.arguments(AgentKind.CODEX, catalog),
        )
        // Luna has no Ultra: the effort falls away, the model stays.
        assertEquals(
            AgentStartOptions(mode = AgentStartOptions.CODEX_ASK, effort = null, model = "gpt-6-luna"),
            picked.copy(model = "gpt-6-luna").known(AgentKind.CODEX, catalog),
        )
        // A model Codex no longer lists is dropped.
        assertNull(AgentStartOptions(model = "gpt-4-old").known(AgentKind.CODEX, catalog).model)
        // Without the list nothing can be checked, so nothing is dropped.
        assertEquals(picked, picked.known(AgentKind.CODEX))
        assertNull(AgentStartOptions(effort = "ultra").known(AgentKind.CLAUDE).effort)
    }

    @Test
    fun modelNamesAsCodexShowsThem() {
        val catalog = catalog()
        assertEquals("GPT-6-Luna", CodexModelCatalog.displayName("gpt-6-luna", catalog))
        assertEquals("GPT-6-Luna", CodexModelCatalog.displayName("GPT-6-LUNA", catalog))
        // Not in the list (or no list yet): named the way Codex names them.
        assertEquals("GPT-5.6-Terra", CodexModelCatalog.displayName("gpt-5.6-terra", null))
        assertEquals("GPT-5-Codex", CodexModelCatalog.displayName("gpt-5-codex", null))
        assertEquals("O3", CodexModelCatalog.displayName("o3", null))
        assertNull(CodexModelCatalog.parse("{\"models\":[]}"))
        assertNull(CodexModelCatalog.parse("not json"))
    }

    @Test
    fun ultraOnCodexScreens() {
        assertEquals("ultra", CodexScreens.effortValue("Ultra"))
        val footer = CodexScreens.footer("• done\n\n› Ask Codex to do anything\n\n  GPT-5.6-Terra ultra · ~/code/probe\n  ← for agents · ? for shortcuts")
        assertEquals("GPT-5.6-Terra", footer?.model)
        assertEquals("ultra", footer?.effort)
    }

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

    private fun printed(before: String, after: String, command: String): String? {
        val old = requireNotNull(CodexScreens.conversation(fixture(before)))
        val new = requireNotNull(CodexScreens.conversation(fixture(after)))
        return CodexCommandOutput.printed(old, new, command)
    }

    @Test
    fun psPrintsItsBlock() {
        assertEquals("Background terminals\n\n  • No background terminals running.", printed("ps-before.txt", "ps-after.txt", "/ps"))
    }

    @Test
    fun psNamesTheBackgroundCommands() {
        assertEquals(listOf("sleep 240", "sleep 300"), CodexCommandOutput.backgroundCommands("Background terminals\n\n  • sleep 240\n  • sleep 300"))
        assertEquals(emptyList<String>(), CodexCommandOutput.backgroundCommands("Background terminals\n\n  • No background terminals running."))
        assertNull(CodexCommandOutput.backgroundCommands("🔌  MCP Tools"))
    }

    /** The same block twice in a row: only the second is new. */
    @Test
    fun theSameOutputAgainIsStillNew() {
        assertEquals("Background terminals\n\n  • No background terminals running.", printed("ps-after.txt", "ps-again.txt", "/ps"))
    }

    /** `/pwd` prints a line without echoing the command. */
    @Test
    fun outputWithoutAnEcho() {
        assertEquals("• Current working directory: /Users/Shared/codexlab/code/probe", printed("ps-again.txt", "pwd-after.txt", "/pwd"))
    }

    @Test
    fun statusKeepsItsColumns() {
        val text = requireNotNull(printed("status-before.txt", "status-after.txt", "/status"))
        val lines = text.split("\n")
        assertEquals(">_ OpenAI Codex (v0.169.0)", lines.first())
        assertTrue(text, "Model:               GPT-6-Luna (reasoning medium)" in lines)
        assertTrue(text, "Permissions:         Workspace (Ask for approval)" in lines)
        assertFalse(text.contains("Ask Codex to do anything"))
    }

    @Test
    fun nothingNewIsNoOutput() {
        assertNull(printed("ps-after.txt", "ps-after.txt", "/ps"))
    }

    @Test
    fun conversationStopsAtTheBox() {
        val lines = requireNotNull(CodexScreens.conversation(fixture("ps-after.txt")))
        assertEquals("  • No background terminals running.", lines.last())
        // A full-screen view has no box.
        assertNull(CodexScreens.conversation(fixture("diff-page1.txt")))
        assertFalse(CodexScreens.isWorking(fixture("ps-after.txt")))
        assertTrue(CodexScreens.isWorking("› Run it\n\n• Working (3s • esc to interrupt)\n\n› Ask Codex to do anything\n\n  GPT-6-Luna default · ~"))
    }

    // ---- Full-screen views ----

    @Test
    fun diffViewPageByPage() {
        val first = requireNotNull(CodexCommandOutput.page(fixture("diff-page1.txt")))
        assertEquals("DIFF", first.title)
        assertEquals(0, first.percent)
        assertEquals("diff --git a/a.txt b/a.txt", first.lines.first())
        val second = requireNotNull(CodexCommandOutput.page(fixture("diff-page2.txt")))
        val end = requireNotNull(CodexCommandOutput.page(fixture("diff-end.txt")))
        assertEquals(100, end.percent)
        assertEquals("+120", end.lines.last())
        fun numbers(lines: List<String>) = lines.filter { it.startsWith("+") }.mapNotNull { it.drop(1).toIntOrNull() }
        // The second page was 34 ↓ down: it overlaps the first.
        var read = CodexCommandOutput.appending(first.lines, emptyList())
        read = CodexCommandOutput.appending(second.lines, read)
        assertEquals("each line once, in order", (1..56).toList(), numbers(read))
        // The fixture's end page was a jump past the lines between: no overlap, nothing doubled.
        read = CodexCommandOutput.appending(end.lines, read)
        assertEquals((1..56).toList() + (86..120).toList(), numbers(read))
        assertNull(CodexCommandOutput.page(fixture("ps-after.txt")))
    }

    @Test
    fun pagesLineUpOnTheirOverlap() {
        assertEquals(listOf("a", "b", "c", "d", "e"), CodexCommandOutput.appending(listOf("c", "d", "e"), listOf("a", "b", "c")))
        assertEquals(listOf("a", "x"), CodexCommandOutput.appending(listOf("x"), listOf("a")))
        assertEquals(listOf("a", "b", "c"), CodexCommandOutput.appending(listOf("b", "c"), listOf("a", "b", "c")))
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

    @Test
    fun codexMemoriesAsDocuments() {
        val home = AgentHome(AgentKind.CODEX, "/home/dev/.codex", true)
        assertTrue(AgentDocumentKind.MEMORY.available(AgentKind.CODEX))
        assertEquals("memories", AgentDocumentKind.MEMORY.folder(AgentKind.CODEX))
        assertEquals("projects", AgentDocumentKind.MEMORY.folder(AgentKind.CLAUDE))
        assertTrue(AgentDocuments.listCommand(AgentDocumentKind.MEMORY, home).contains("/home/dev/.codex/memories"))
        val root = "/home/dev/.codex/memories"
        val output = listOf(
            "xf-doc $root/MEMORY.md", "xf-body", "# Handbook", "", "xf-end",
            "xf-doc $root/memory_summary.md", "xf-body", "v1", "", "xf-end",
            "xf-doc $root/rollout_summaries/2026-11-15-hello.md", "xf-body", "Added hello.sh", "", "xf-end",
            "xf-done",
        ).joinToString("\n")
        val items = assertNotNullAndGet(AgentDocuments.parseList(output, AgentDocumentKind.MEMORY, home))
        // Codex's MEMORY.md is a memory, unlike Claude Code's index.
        assertEquals(listOf("MEMORY", "memory_summary", "2026-11-15-hello"), items.map { it.name })
        assertEquals(listOf(null, null, "rollout_summaries"), items.map { it.group })
        assertEquals("Handbook", items.first().excerpt)
    }

    private fun <T : Any> assertNotNullAndGet(value: T?): T {
        assertNotNull(value)
        return value!!
    }
}
