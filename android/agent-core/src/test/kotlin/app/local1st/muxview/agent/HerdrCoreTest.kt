package app.local1st.muxview.agent

import app.local1st.muxview.json.JsonVal
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * herdr-core (`hc` 0.1.23) as XFiles reads it, from what it printed on the agent fixture
 * (`XFILES_AGENT_FIXTURE_MUX=core`). Mirrors iOS `HerdrCoreTests`.
 */
class HerdrCoreTest {
    @Test
    fun theSocketIsWhereHcLooks() {
        // HC_SOCKET, else `socket` at the top of config.toml, else the runtime folder
        // (herdr-core's paths.rs), as a POSIX shell finds it.
        val home = kotlin.io.path.createTempDirectory("xf-hc").toFile()
        try {
            val config = java.io.File(home, ".config/herdr-core/config.toml").apply { parentFile.mkdirs() }
            fun socket(vararg env: Pair<String, String>): String {
                val process = ProcessBuilder("/bin/sh", "-c", HerdrCore.SOCKET + "; printf '%s' \"\$hs\"").apply {
                    environment().clear()
                    environment()["HOME"] = home.path
                    environment()["PATH"] = "/usr/bin:/bin"
                    environment().putAll(env)
                }.start()
                return process.inputStream.bufferedReader().readText().also { process.waitFor() }
            }
            // With nothing set, the runtime folder is /run/user/<uid> where the host has
            // one (most Linux machines), else the state folder (macOS, containers).
            val uid = ProcessBuilder("id", "-u").start().inputStream.bufferedReader().readText().trim()
            val fallback = if (java.io.File("/run/user/$uid").isDirectory) "/run/user/$uid/herdr-core/default.sock"
                else "${home.path}/.local/state/herdr-core/default/default.sock"
            assertEquals(fallback, socket())
            config.writeText("notes = false\n  socket = '/tmp/my core.sock'   # mine\n")
            assertEquals("/tmp/my core.sock", socket())
            config.writeText("socket = \"/tmp/a.sock\"\n")
            assertEquals("/tmp/a.sock", socket())
            assertEquals("HC_SOCKET wins", "/tmp/env.sock", socket("HC_SOCKET" to "/tmp/env.sock"))
            assertEquals("/run/user/1000/herdr-core/work.sock",
                socket("XDG_CONFIG_HOME" to "${home.path}/elsewhere", "XDG_RUNTIME_DIR" to "/run/user/1000", "HC_SESSION" to "work"))
            config.writeText("[machines]\nsocket = \"/tmp/table.sock\"\n")
            assertEquals("only a top-level socket counts", fallback, socket())
            config.writeText("sockets = \"/tmp/other.sock\"\nsocket = \"\"\n")
            assertEquals(fallback, socket())
        } finally {
            home.deleteRecursively()
        }
    }

    @Test
    fun whichAgentATerminalRuns() {
        fun foreground(name: String, vararg argv: String): Map<String, JsonVal> =
            mapOf("name" to JsonVal.Str(name), "argv" to JsonVal.Arr(argv.map { JsonVal.Str(it) }))
        assertEquals(AgentKind.CODEX, HerdrCore.kind("codex", null))
        assertEquals(AgentKind.GROK, HerdrCore.kind("Grok Build", null))
        assertEquals(AgentKind.AGY, HerdrCore.kind("antigravity-cli", null))
        // Before it reports: by the program in front, a Node launcher too.
        assertEquals(AgentKind.CLAUDE, HerdrCore.kind(null, foreground("node", "node", "/usr/lib/node_modules/.bin/claude")))
        assertEquals(AgentKind.AGY, HerdrCore.kind(null, foreground("agy", "agy")))
        assertNull(HerdrCore.kind(null, foreground("bash", "/bin/bash")))
        assertEquals(HerdrAgentStatus.IDLE, HerdrCore.status("error"))
        assertEquals(HerdrAgentStatus.BLOCKED, HerdrCore.status("blocked"))
        assertEquals(HerdrAgentStatus.UNKNOWN, HerdrCore.status(null))
    }

    @Test
    fun terminalStates() {
        val shell = HerdrCore.terminalState(SHELL)!!
        assertTrue(shell.shellOnly)
        assertFalse(shell.finished)
        val gone = HerdrCore.terminalState(FINISHED)!!
        assertTrue(gone.finished)
        assertFalse(gone.shellOnly)
        assertNull(HerdrCore.agent(FINISHED))
        assertFalse(HerdrCore.terminalState(DESK)!!.shellOnly)
        val error = assertThrows(HerdrError::class.java) {
            HerdrCore.check("""{"error":{"kind":"blocked","message":"t1 is blocked (permission)"}}""")
        }
        assertEquals(HerdrError.AGENT_BLOCKED, error.code)
    }

    /** Core reads its screens without colours: an empty box's hint is known by its words. */
    @Test
    fun plainScreensKnowEachAgentsHint() {
        val rule = "─".repeat(72)
        val claude = "$rule\n❯ Try \"how does <filepath> work?\"\n$rule\n  ? for shortcuts"
        assertEquals(true, AgentScreens.inputBox(AgentKind.CLAUDE, claude, plain = true)?.isEmpty)
        assertEquals("with colours, only dim text is a hint", false, AgentScreens.inputBox(AgentKind.CLAUDE, claude)?.isEmpty)
        assertTrue(AgentScreens.isHint(AgentKind.CODEX, "Ask Codex to do anything"))
        assertTrue(AgentScreens.isHint(AgentKind.AGY, "Auto mode: edits & safe commands auto-approved (shift+tab to cycle)"))
        assertFalse(AgentScreens.isHint(AgentKind.CLAUDE, "fix the build"))
        assertFalse(AgentScreens.isHint(AgentKind.GROK, "anything"))
    }

    companion object {
        /** `hc ls --json`: a summary only. */
        const val LIST =
            """{"hidden_finished":0,"terminals":[{"address":"t1","agent":"claude-code","cwd":"/home/xfiles/code","name":"desk-93c993b8","state":"live","status":"idle","turn":0},{"address":"t5","agent":"bash","cwd":"/home/xfiles/code","name":"shonly","state":"live","turn":0}]}"""

        /** `hc get --json t1`: Claude Code started at the desk with `hc run`. */
        const val DESK =
            """{"address":"t1","argv":["claude","--session-id","93c993b8-e00f-49b6-bb8f-1bafe54c10c3"],"cols":200,"created_ms":1796227877835,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":null,"finished_ms":null,"foreground":{"argv":["/bin/bash","/usr/local/bin/claude","--session-id","93c993b8-e00f-49b6-bb8f-1bafe54c10c3"],"cwd":"/home/xfiles/code","name":"claude","pid":457},"identity":"ghostty 1.3.2-dev","keep":false,"labels":{},"name":"desk-93c993b8","notify":true,"parent":null,"pid":457,"reason":null,"reported":true,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"live","status":{"app":"claude-code","state":"idle"},"status_ms":1796227877850,"template":null,"title":"","turn":0}"""

        /** A shell XFiles opened, the agent not (or no longer) in it. */
        const val SHELL =
            """{"address":"t5","argv":["/bin/bash"],"cols":200,"created_ms":1796228073778,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":null,"finished_ms":null,"foreground":{"argv":["/bin/bash"],"cwd":"/home/xfiles/code","name":"bash","pid":1037},"identity":"ghostty 1.3.2-dev","keep":false,"labels":{"herdr.space":"xfiles","herdr.tab":"shonly"},"name":"shonly","notify":true,"parent":null,"pid":1037,"reason":null,"reported":false,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"live","status":null,"status_ms":null,"template":null,"title":"","turn":0}"""

        const val FINISHED =
            """{"address":"t6","argv":["true"],"cols":200,"created_ms":1796228074793,"cwd":"/home/xfiles/code","die_with_parent":false,"exit_code":0,"finished_ms":1796228074795,"identity":"ghostty 1.3.2-dev","keep":false,"labels":{},"name":"gone","notify":true,"parent":null,"pid":1044,"reason":"exited","reported":false,"rm":false,"rows":120,"screen":"exact","signal":null,"state":"finished","status":null,"status_ms":null,"template":null,"title":"","turn":0}"""
    }
}
