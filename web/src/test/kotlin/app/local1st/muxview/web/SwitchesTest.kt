package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentLiveChoice
import app.local1st.muxview.agent.AgentLiveLook
import app.local1st.muxview.agent.AgentLiveStep
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.CodexScreens
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SwitchesTest {
    @Test
    fun eachAgentOffersWhatItsOwnKeysSwitch() {
        assertEquals(AgentStartOptions.MODES, Switches.choices(AgentKind.CLAUDE)["modes"])
        assertEquals(listOf("opus", "sonnet", "haiku", "fable"), Switches.choices(AgentKind.CLAUDE)["models"])
        assertEquals(AgentStartOptions.CODEX_MODES, Switches.choices(AgentKind.CODEX)["modes"])
        // Shift+Tab's own order.
        assertEquals(listOf("bypassPermissions", "default", "plan", "auto"), Switches.choices(AgentKind.GROK)["modes"])
        assertEquals(listOf("auto", "plan", "default", "acceptEdits"), Switches.choices(AgentKind.AGY)["modes"])
    }

    @Test
    fun grokSaysWhichSwitchesItSaves() {
        val look = Switches.look(AgentKind.GROK, AgentLiveLook("bypassPermissions", "Grok 4.7", "high"))
        @Suppress("UNCHECKED_CAST")
        val saves = look["saves"] as Map<String, Any?>
        @Suppress("UNCHECKED_CAST")
        val modes = saves["modes"] as Map<String, String?>
        // Where it is now saves nothing; on the way to Plan it stops at Manual, which it saves.
        assertNull(modes["bypassPermissions"])
        assertEquals("~/.grok/config.toml", modes["plan"])
        assertEquals("~/.grok/config.toml", saves["picker"])
    }

    @Test
    fun theAntigravityCliSavesItsModelButNeverItsMode() {
        val look = Switches.look(AgentKind.AGY, AgentLiveLook("auto", "Gemini 4 Hydrogen", "high"))
        @Suppress("UNCHECKED_CAST")
        val saves = look["saves"] as Map<String, Any?>
        @Suppress("UNCHECKED_CAST")
        assertEquals(setOf<String?>(null), (saves["modes"] as Map<String, String?>).values.toSet())
        assertEquals("~/.gemini/antigravity-cli/settings.json", saves["picker"])
    }

    @Test
    fun aCodexStepShowsItsRowsInCodexsWords() {
        val picker = CodexScreens.Picker(
            title = "Select Reasoning Level for GPT-6-Luna",
            rows = listOf(
                CodexScreens.Picker.Row(1, "Low", "Fast responses", isCurrent = false, isDefault = false),
                CodexScreens.Picker.Row(2, "Medium", "", isCurrent = true, isDefault = true),
            ),
            cursor = 1,
            offersSessionOnly = true,
            enterSavesDefault = true,
        )
        val json = Switches.stepJson(Switches.Shown(7, picker, emptyList()))
        assertEquals(
            """{"token":7,"title":"Select Reasoning Level for GPT-6-Luna","rows":[""" +
                """{"label":"Low","detail":"Fast responses","marks":[]},""" +
                """{"label":"Medium","detail":null,"marks":["(current)","(default)"]}]}""",
            Json.stringify(json),
        )
    }

    @Test
    fun aGrokStepMarksTheCurrentRowWithItsOwnWord() {
        val step = AgentLiveStep(AgentLiveChoice.EFFORT, listOf("Extra High", "High"), current = 1, mark = "(active)")
        val json = Switches.stepJson(Switches.Shown(3, step, emptyList()))
        assertEquals(
            """{"token":3,"choice":"effort","rows":[{"label":"Extra High","detail":null,"marks":[]},""" +
                """{"label":"High","detail":null,"marks":["(active)"]}]}""",
            Json.stringify(json),
        )
    }

    @Test
    fun bypassRestartsTheSessionWithTheEffortAndModelShown() {
        val restart = Switches.bypassRestart(
            "7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01",
            Json.parse("""{"effort":"low","model":"opus","mode":"default"}"""),
        )
        assertEquals(
            "claude --dangerously-skip-permissions --model opus --effort low --resume 7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01",
            restart["command"],
        )
        // Only Bypass, and only an effort and a model Claude Code's own lists hold.
        val options = Switches.restartOptions(Json.parse("""{"effort":"--rm","model":"x; y"}"""))
        assertEquals(AgentStartOptions(mode = AgentStartOptions.BYPASS_MODE), options)
    }

    @Test
    fun aRestartGoesOnTheSessionTheAddressOrTheAgentNames() {
        val agent = HerdrAgent(paneId = "w1:p2", sessionId = "9F8E7D6C-0000-4000-8000-000000000001")
        assertEquals("7a1c2e90-3b4d-4f6a-9c1e-2d3f4a5b6c01", Switches.sessionOf("7A1C2E90-3B4D-4F6A-9C1E-2D3F4A5B6C01", agent))
        assertEquals("9f8e7d6c-0000-4000-8000-000000000001", Switches.sessionOf("agent:default/w1:p2", agent))
        assertNull(Switches.sessionOf("agent:default/w1:p2", HerdrAgent(paneId = "w1:p2")))
    }
}
