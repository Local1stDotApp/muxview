package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * [AgentRemote.start] against a scripted Herdr: Continue on a session whose
 * tab, named after it, runs another session since a `/clear` typed there.
 * Herdr 0.9.5 refuses a name a live agent holds with `agent_name_taken`
 * (checked 2026-12-10). The same cases pin the Rust and Swift cores.
 */
class AgentStartTest {
    private val old = "7c1e2a90-4b3d-4f5e-8a6b-0c9d8e7f6a5b"
    private val new = "3f8b6d21-9e4c-4a7b-b1d2-5e6f7a8b9c0d"

    /**
     * Herdr on a server, answering each command by what it asks for, and
     * remembering every command it ran, its shell quoting taken out.
     * [holderSession]: the session Herdr names for the tab the session ran
     * in (pane w1:p4), if any.
     */
    private inner class ScriptedHerdr(private val holderSession: String?) : AgentHost {
        val commands = mutableListOf<String>()
        private val taken = agentName(old)

        override val id = "scripted-start"
        override val name = "studio"
        override val usesHerdr = true
        override val usesRex = false

        fun ran(part: String) = commands.filter { it.contains(part) }

        private fun agentJson(pane: String, name: String, session: String?): String {
            val sessionJson = session?.let {
                """"agent_session":{"agent":"claude","kind":"id","source":"herdr:claude","value":"$it"},"""
            }.orEmpty()
            return """{"agent":"claude",$sessionJson"agent_status":"idle","cwd":"/home/sam/code","focused":false,"interactive_ready":true,"name":"$name","pane_id":"$pane","tab_id":"w1:t9","workspace_id":"w1"}"""
        }

        private fun holderJson() = agentJson("w1:p4", taken, holderSession)

        private fun list() = """{"id":"cli:agent:list","result":{"agents":[${holderJson()}],"type":"agent_list"}}"""

        private fun reply(command: String): String = when {
            "xf-session" in command -> "xf-session default\n${list()}\n\n${HerdrCore.MISSING}\nxf-done\n"
            "agent start" in command ->
                if (taken in command) {
                    """{"error":{"code":"agent_name_taken","message":"agent name $taken is already used; candidates: pane_id=w1:p4"},"id":"cli:agent:start"}"""
                } else {
                    """{"id":"cli:agent:start","result":{"agent":${agentJson("w1:p9", "xf-fresh", old)},"argv":["claude","--resume","$old"],"type":"agent_started"}}"""
                }
            "agent get" in command ->
                if (taken in command) {
                    """{"id":"cli:agent:get","result":{"agent":${holderJson()},"type":"agent_info"}}"""
                } else {
                    """{"error":{"code":"agent_not_found","message":"no agent"},"id":"cli:agent:get"}"""
                }
            "agent list" in command -> list()
            "workspace list" in command ->
                """{"id":"cli:workspace:list","result":{"type":"workspace_list","workspaces":[{"active_tab_id":"w1:t1","agent_status":"idle","focused":true,"label":"code","number":1,"pane_count":1,"tab_count":1,"workspace_id":"w1"}]}}"""
            "tab create" in command ->
                """{"id":"cli:tab:create","result":{"root_pane":{"agent_status":"unknown","cwd":"/home/sam/code","focused":false,"pane_id":"w1:p9","revision":0,"tab_id":"w1:t9","terminal_id":"term_9","workspace_id":"w1"},"type":"tab_created"}}"""
            "pane process-info" in command ->
                """{"id":"cli:pane:process_info","result":{"process_info":{"foreground_process_group_id":15784,"foreground_processes":[{"argv":["-zsh"],"name":"zsh","pid":15784}],"pane_id":"w1:p9","shell_pid":15784},"type":"pane_process_info"}}"""
            "pane read" in command -> "sam@studio code % \n"
            else -> ""
        }

        override fun exec(command: String, timeoutMillis: Long): ByteArray {
            // Herdr's words arrive quoted for the login shell.
            val plain = command.filter { it != '\'' && it != '\\' }
            commands += plain
            return reply(plain).toByteArray()
        }

        override fun <T> withFiles(block: (AgentHostFiles) -> T): T = throw IllegalStateException("no files here")
    }

    private fun continueOld(host: ScriptedHerdr) =
        AgentRemote(host).start(AgentKind.CLAUDE, "/home/sam/code", "Battery drain", resume = old)

    /**
     * The tab still wears the session's name but runs the one its `/clear`
     * began: Continue opens the session under a name of its own.
     */
    @Test
    fun continueTakesANewNameFromATabThatMovedOn() {
        val host = ScriptedHerdr(holderSession = new)
        val agent = continueOld(host)
        assertEquals("w1:p9", agent.paneId)
        assertEquals(old, agent.sessionId)
        val starts = host.ran("agent start")
        assertEquals(starts.toString(), 1, starts.size)
        assertFalse(starts[0], agentName(old) in starts[0])
        assertTrue(starts[0], "--resume $old" in starts[0])
        assertTrue(host.ran("pane close").isEmpty())
    }

    /**
     * Where Herdr names no session for that tab, it may still run this one:
     * no second copy. The start fails, the agent holding the name is not
     * taken for this one, and the new tab, left at its prompt, is closed.
     */
    @Test
    fun aNameHeldByAnUnknownTabFailsCleanly() {
        val host = ScriptedHerdr(holderSession = null)
        val error = assertThrows(HerdrError::class.java) { continueOld(host) }
        assertEquals("agent_name_taken", error.code)
        assertTrue(host.ran("report-agent-session").none { "w1:p4" in it })
        val closed = host.ran("pane close")
        assertEquals(closed.toString(), 1, closed.size)
        assertTrue(closed[0], "w1:p9" in closed[0])
    }
}

/**
 * The name Herdr knows an agent started for [sessionId] by: `xf-` and the
 * id's letters and digits, its start and end when they are too many (as
 * Muxview's core names it).
 */
private fun agentName(sessionId: String): String {
    val clean = sessionId.lowercase().filter { it in 'a'..'z' || it in '0'..'9' }
    return if (clean.length <= 29) "xf-$clean" else "xf-" + clean.take(12) + clean.takeLast(17)
}
