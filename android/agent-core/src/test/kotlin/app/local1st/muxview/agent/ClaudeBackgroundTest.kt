package app.local1st.muxview.agent

import app.local1st.muxview.agent.AgentConversation.Background.Claude.Agent
import app.local1st.muxview.agent.AgentConversation.Background.Claude.Workflow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * What a look tells the screens of the work Claude Code lists under its
 * footer, and of its Ultracode. Screens as Claude Code 2.1.358 draws them,
 * with made-up work.
 */
class ClaudeBackgroundTest {
    private val session = "5d0c9a11-7e2b-4c3d-9f10-a1b2c3d4e5f6"

    /** A server whose Herdr runs one Claude Code, which shows [screen]. */
    private inner class Desk(override val id: String, var screen: String) : AgentHost {
        override val name = "garden"
        override val usesHerdr = true
        override val usesRex = false

        override fun exec(command: String, timeoutMillis: Long): ByteArray = when {
            "agent list" in command ->
                """
                xf-session default
                {"id":"cli:agent:list","result":{"agents":[{"agent":"claude","agent_session":{"value":"$session"},"agent_status":"idle","pane_id":"w1:p1"}]}}

                xf-no-hc
                xf-done

                """.trimIndent()
            "read" in command && "w1:p1" in command -> screen
            else -> ""
        }.toByteArray()

        override fun <T> withFiles(block: (AgentHostFiles) -> T): T = throw IllegalStateException("no files here")
    }

    private fun drawn(colour: String, text: String) = "\u001B[38;2;${colour}m$text\u001B[0m"

    private fun grey(text: String) = drawn("168;168;168", text)

    private fun green(text: String) = drawn("78;186;101", text)

    private fun red(text: String) = drawn("255;107;128", text)

    /** Claude Code's box, with [label] in its top edge, over [under]. */
    private fun box(label: String, vararg under: String) =
        listOf("─".repeat(60 - label.length) + label + "─", "❯ ", "─".repeat(61), *under).joinToString("\n")

    private fun look(host: AgentHost): AgentConversation.Look =
        AgentConversation(AgentRemote(host), AgentHome(AgentKind.CLAUDE, "/home/sam/.claude", binaryInstalled = true), AgentConversation.Target.Session(session))
            .use { it.look() }

    private fun background(look: AgentConversation.Look) =
        (look.live as AgentConversation.Live.Agent).background as AgentConversation.Background.Claude

    @Test
    fun aLookGivesAgentsWorkflowsAndShells() {
        val host = Desk(
            "background-all",
            box(
                "",
                "  ⏵⏵ bypass permissions on · 12 background tasks · ↓ to manage",
                "",
                "  ● main",
                "  " + grey("◯ general-purpose") + "  " + grey("Check the docs") + "       " + grey("6s · ↓ 31.2k tokens"),
                "  " + grey("↓ 7 more"),
                "  " + grey("◯ release-notes") + "    ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰" + grey("▱▱▱▱") + "  " + grey("8/10 · 49m06s · ↓ 2.2m tokens"),
                "  " + green("◯ ") + grey("tile-map") + "         ▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰▰  " + grey("4/4 · 12s · ↓ 4.0k tokens"),
                "  " + red("◯ ") + grey("recipes") + "          ▰▰▰▰▰" + grey("▱▱▱▱▱▱▱▱▱▱▱▱▱▱▱") + "  " + grey("2/8 · 40s"),
            ),
        )
        val work = background(look(host))
        assertEquals(listOf(Agent("general-purpose", "Check the docs", "6s · ↓ 31.2k tokens")), work.agents)
        assertEquals(7, work.moreAgents)
        assertEquals(
            listOf(
                Workflow("release-notes", Workflow.State.RUNNING, 80, "8/10 · 49m06s · ↓ 2.2m tokens"),
                Workflow("tile-map", Workflow.State.COMPLETED, 100, "4/4 · 12s · ↓ 4.0k tokens"),
                Workflow("recipes", Workflow.State.FAILED, 25, "2/8 · 40s"),
            ),
            work.workflows,
        )
        // Counted with the rest in the footer: what has no row of its own.
        assertEquals(2, work.shells)
    }

    /** The word in the box's top edge; the effort by the box stays the effort. */
    @Test
    fun aLookTellsWhetherUltracodeIsOn() {
        val footer = "  ⏵⏵ bypass permissions on (shift+tab to cycle)"
        assertTrue(look(Desk("ultracode-on", box(" ultracode ", footer))).runs.ultracode)
        assertFalse(look(Desk("ultracode-off", box("", footer))).runs.ultracode)
    }

    /** Turned on or off from here, it shows at once, ahead of the next read of the screen. */
    @Test
    fun aPickShowsBeforeTheScreenIsReadAgain() {
        val host = Desk("ultracode-picked", box("", "  ⏵⏵ bypass permissions on (shift+tab to cycle)"))
        AgentConversation(
            AgentRemote(host),
            AgentHome(AgentKind.CLAUDE, "/home/sam/.claude", binaryInstalled = true),
            AgentConversation.Target.Session(session),
        ).use { conversation ->
            assertFalse(conversation.look().runs.ultracode)
            conversation.pickedUltracode(true)
            assertTrue(conversation.look().runs.ultracode)
            assertTrue(conversation.bypassOptions().ultracode)
            conversation.pickedUltracode(false)
            assertFalse(conversation.look().runs.ultracode)
        }
    }

    /** The title's menu: the lines around the box, the terminal's last ones while a menu hides it, and none only when it is blank. */
    @Test
    fun theTerminalsLinesAreMissingOnlyWhenItIsBlank() {
        val idle = AgentScreens.statusLines(AgentKind.CLAUDE, box(" ultracode ", "  ⏵⏵ bypass permissions on (shift+tab to cycle)"))
        assertTrue(idle.toString(), idle.any { "bypass permissions on" in it })
        assertTrue(idle.toString(), idle.any { "ultracode" in it })
        val menu = AgentScreens.statusLines(AgentKind.CLAUDE, "  Select model\n\n  ❯ 1. Opus\n    2. Sonnet\n\n  Esc to cancel\n")
        assertTrue(menu.toString(), menu.any { "Sonnet" in it })
        assertEquals(emptyList<String>(), AgentScreens.statusLines(AgentKind.CLAUDE, "\n   \n\n"))
    }
}
