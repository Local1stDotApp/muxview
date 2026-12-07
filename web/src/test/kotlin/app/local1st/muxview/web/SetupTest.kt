package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentDocumentKind
import app.local1st.muxview.agent.AgentDocumentSummary
import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentProject
import app.local1st.muxview.agent.AgentSetupSummary
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SetupTest {
    private val claude = AgentHome(AgentKind.CLAUDE, "/home/dev/.claude", binaryInstalled = true)
    private val codex = AgentHome(AgentKind.CODEX, "/home/dev/.codex", binaryInstalled = true)
    private val agy = AgentHome(AgentKind.AGY, "/home/dev/.gemini/antigravity-cli", binaryInstalled = true)

    @Test
    fun onlyTheAgentsOwnFilesCanBeOpened() {
        assertTrue(SetupPaths.allowed("/home/dev/.claude/settings.json", claude))
        assertTrue(SetupPaths.allowed("/home/dev/.claude/skills/notes/SKILL.md", claude))
        // The Antigravity CLI reads Gemini's GEMINI.md, beside its own folder.
        assertTrue(SetupPaths.allowed("/home/dev/.gemini/GEMINI.md", agy))
        assertFalse(SetupPaths.allowed("/home/dev/.gemini/settings.json", agy))
        assertFalse(SetupPaths.allowed("/home/dev/.claude", claude))
        assertFalse(SetupPaths.allowed("/home/dev/.claudex/settings.json", claude))
        assertFalse(SetupPaths.allowed("/etc/passwd", claude))
        assertFalse(SetupPaths.allowed("/home/dev/.claude/../.ssh/authorized_keys", claude))
        assertFalse(SetupPaths.allowed("/home/dev/.claude/./settings.json", claude))
        assertFalse(SetupPaths.allowed("/home/dev/.claude//settings.json", claude))
        assertFalse(SetupPaths.allowed("home/dev/.claude/settings.json", claude))
        assertFalse(SetupPaths.allowed("/home/dev/.claude/settings.json\u0000.md", claude))
    }

    @Test
    fun aDocumentIsBelowItsKindsFolder() {
        assertTrue(SetupPaths.document("/home/dev/.claude/skills/notes", AgentDocumentKind.SKILL, claude))
        assertTrue(SetupPaths.document("/home/dev/.claude/agents/reviewer.md", AgentDocumentKind.SUBAGENT, claude))
        assertTrue(SetupPaths.document("/home/dev/.claude/projects/-home-dev-atlas/memory/tiles.md", AgentDocumentKind.MEMORY, claude))
        assertTrue(SetupPaths.document("/home/dev/.codex/memories/tiles.md", AgentDocumentKind.MEMORY, codex))
        // Never the folder itself, nor another kind's.
        assertFalse(SetupPaths.document("/home/dev/.claude/skills", AgentDocumentKind.SKILL, claude))
        assertFalse(SetupPaths.document("/home/dev/.claude/agents/reviewer.md", AgentDocumentKind.SKILL, claude))
        assertFalse(SetupPaths.document("/home/dev/.claude/settings.json", AgentDocumentKind.SKILL, claude))
        assertFalse(SetupPaths.document("/home/dev/.claude/skills/../settings.json", AgentDocumentKind.SKILL, claude))
    }

    @Test
    fun pathsShowAsThePersonKnowsThem() {
        assertEquals("~/.claude/skills/notes/SKILL.md", SetupViews.shown("/home/dev/.claude/skills/notes/SKILL.md", claude))
        assertEquals("~/.gemini/antigravity-cli/settings.json", SetupViews.shown("/home/dev/.gemini/antigravity-cli/settings.json", agy))
        assertEquals("/home/dev/.gemini/GEMINI.md", SetupViews.shown("/home/dev/.gemini/GEMINI.md", agy))
    }

    @Test
    fun theInstructionsAreTheFileTheAgentReads() {
        assertEquals("/home/dev/.claude/CLAUDE.md" to "CLAUDE.md", SetupViews.instructions(claude, AgentSetupSummary()))
        assertEquals("/home/dev/.codex/AGENTS.md" to "AGENTS.md", SetupViews.instructions(codex, AgentSetupSummary()))
        // Codex reads AGENTS.override.md instead when it has text.
        assertEquals(
            "/home/dev/.codex/AGENTS.override.md" to "AGENTS.override.md",
            SetupViews.instructions(codex, AgentSetupSummary(codexOverride = true)),
        )
        assertEquals("/home/dev/.gemini/GEMINI.md" to "~/.gemini/GEMINI.md", SetupViews.instructions(agy, AgentSetupSummary()))
    }

    @Test
    fun claudeCodesSetupShowsWhatItsFilesSay() {
        val settings = """{"model": "sonnet", "permissions": {"defaultMode": "plan"}, "enabledPlugins": {"tools@acme": true}}"""
        val installed = """{"version": 2, "plugins": {"tools@acme": [{"scope": "user"}], "search@acme": [{"scope": "user"}]}}"""
        val summary = AgentSetupSummary(
            counts = mapOf(AgentDocumentKind.SKILL to 2),
            syncedSkills = 1,
            settings = settings.toByteArray(),
            installedPlugins = installed.toByteArray(),
        )
        val view = SetupViews.setup(claude, "Lab", canStart = true, summary = summary, codex = null)
        @Suppress("UNCHECKED_CAST")
        val claudeView = view["claude"] as Map<String, Any?>
        assertEquals("sonnet", claudeView["model"])
        assertEquals("plan", claudeView["mode"])
        assertEquals(2, (view["counts"] as Map<*, *>)["skill"])
        assertEquals(1, view["syncedSkills"])
        assertEquals("~/.claude", view["folderShown"])
        @Suppress("UNCHECKED_CAST")
        val plugins = view["plugins"] as List<Map<String, Any?>>
        assertEquals(listOf("search@acme" to false, "tools@acme" to true), plugins.map { it["key"] to it["enabled"] }.sortedBy { it.first as String })
        assertNull(view["codex"])
    }

    @Test
    fun aSettingsFileThatCantBeReadShowsAsOneThatSetsNothing() {
        val view = SetupViews.setup(claude, "Lab", canStart = false, summary = AgentSetupSummary(settings = "{ not json".toByteArray()), codex = null)
        @Suppress("UNCHECKED_CAST")
        val claudeView = view["claude"] as Map<String, Any?>
        assertNull(claudeView["model"])
        assertTrue((claudeView["models"] as List<*>).contains("opus"))
    }

    @Test
    fun codexsValuesComeWithTheOnesItKnows() {
        val config = "model = \"gpt-5.2-codex\"\napproval_policy = \"never\"\n"
        val view = SetupViews.setup(codex, "Lab", canStart = true, summary = AgentSetupSummary(settings = config.toByteArray()), codex = null)
        @Suppress("UNCHECKED_CAST")
        val codexView = view["codex"] as Map<String, Any?>
        assertEquals("gpt-5.2-codex", codexView["model"])
        @Suppress("UNCHECKED_CAST")
        val approvals = codexView["approval_policy"] as Map<String, Any?>
        assertEquals("never", approvals["value"])
        assertEquals(true, approvals["editable"])
        assertEquals(listOf("on-request", "never"), approvals["known"])
        @Suppress("UNCHECKED_CAST")
        val sandbox = codexView["sandbox_mode"] as Map<String, Any?>
        assertNull(sandbox["value"])
    }

    /** A memory group is named as its project is; a folder no known session ran in, after its folder. */
    @Test
    fun memoryGroupsAreNamedAsTheirProjects() {
        fun note(group: String) = AgentDocumentSummary(AgentDocumentKind.MEMORY, "/home/dev/.claude/projects/$group/memory/a.md", "a", null, null, false, group)
        val items = listOf(note("-home-dev-code-lantern"), note("-home-dev-code-lantern"), note("-home-dev-old-kite"))
        val projects = listOf(AgentProject("/home/dev/.claude/projects/-home-dev-code-lantern", "/home/dev/code/lantern", "lantern", emptyList()))
        assertEquals(
            mapOf("-home-dev-code-lantern" to "lantern", "-home-dev-old-kite" to "home-dev-old-kite"),
            SetupViews.projectNames(items, projects),
        )
    }
}
