package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Rex (`rex` 1.0.1) as the clients read it, from what it printed on the agent fixture
 * (`install.sh --mux rex`). Mirrors iOS `RexTests`.
 */
class RexTest {
    private fun obj(json: String): Map<String, JsonVal> = (Json.parse(json) as JsonVal.Obj).map

    @Test
    fun agentsFromTheList() {
        val agents = Rex.agents(LIST)
        assertEquals("a bare shell runs no agent", 1, agents.size)
        val desk = agents.single()
        assertEquals("block:01a24b68-75cb-7185-9300-966b1d10554c", desk.paneId)
        assertEquals("@rex/block:01a24b68-75cb-7185-9300-966b1d10554c", desk.id)
        assertTrue(desk.isRex)
        assertFalse(desk.isCore)
        assertTrue(desk.knownByProcess)
        assertTrue("Rex keeps colours for a reader", desk.screenHasColours)
        assertEquals(AgentKind.CLAUDE, desk.kind)
        assertEquals(HerdrAgentStatus.IDLE, desk.status)
        assertEquals(576, desk.processId)
        assertEquals("/home/xfiles/code", desk.cwd)
        assertEquals("shell", desk.name)
        assertEquals("window:01a24b68-75ce-75a9-be12-e47a03782a4f", desk.tabId)
        assertNull("an empty title says nothing", desk.title)
        assertNull("Rex keeps no sessions; the process says (AgentProcessSession)", desk.sessionId)
        assertNull("no terminal attaches to a Rex block", desk.terminalSession)
        assertFalse(desk.canOpenTerminal)
        assertFalse(AgentIdleTabs.isOwn(desk))

        assertTrue("no terminals at all", Rex.agents("""{"blocks":{},"rex":1}""").isEmpty())
        assertThrows("another `rex` is not Rex", HerdrError::class.java) { Rex.agents("Usage: rex [-h|--help] [-v|--version]") }
        assertEquals(HerdrError.SERVER_NOT_RUNNING, assertThrows(HerdrError::class.java) { Rex.agents(NO_SERVER) }.code)
    }

    @Test
    fun whichAgentATerminalRuns() {
        // A Claude Code is a file named for its version, started as `claude`.
        val native = obj("""{"name":"2.1.337","argv0":"claude","path":"/home/x/.local/share/claude/versions/2.1.337","pid":9}""")
        assertEquals(AgentKind.CLAUDE, Rex.kind(null, native))
        assertEquals(
            AgentKind.CODEX,
            Rex.kind(null, obj("""{"name":"node","argv0":"node","script":"/usr/lib/node_modules/@openai/codex/bin/codex.js","pid":9}""")),
        )
        assertEquals(AgentKind.AGY, Rex.kind(null, obj("""{"name":"agy","argv0":"agy","pid":9}""")))
        assertNull(Rex.kind(null, obj("""{"name":"zsh","argv0":"-zsh","pid":9}""")))
        // By its own record, where Rex names only an interpreter.
        val script = obj("""{"name":"bash","argv0":"/bin/bash","pid":41}""")
        assertEquals(AgentKind.GROK, Rex.kind(obj("""{"app":"grok","state":"working","owner":{"pid":41,"name":"bash"}}"""), script))
        // A record left by an agent that quit says nothing of the shell after it.
        assertNull(Rex.kind(obj("""{"app":"claude-code","state":"done","owner":{"pid":40,"name":"2.1.337"}}"""), script))
        assertNull(Rex.kind(obj("""{"app":"cargo","state":"working","owner":{"pid":41}}"""), script))
        // Its state from its own record; another program's says nothing.
        assertEquals(HerdrAgentStatus.BLOCKED, Rex.status(obj("""{"app":"claude-code","state":"blocked"}"""), AgentKind.CLAUDE))
        assertEquals(
            "a record without app is the program's own",
            HerdrAgentStatus.WORKING,
            Rex.status(obj("""{"state":"working"}"""), AgentKind.CODEX),
        )
        assertEquals(HerdrAgentStatus.UNKNOWN, Rex.status(obj("""{"app":"codex","state":"done"}"""), AgentKind.CLAUDE))
        assertEquals(HerdrAgentStatus.IDLE, Rex.status(obj("""{"app":"claude-code","state":"error"}"""), AgentKind.CLAUDE))
        assertEquals(HerdrAgentStatus.UNKNOWN, Rex.status(null, AgentKind.CLAUDE))
        // A worker's record is not the program's own.
        val records = Json.parse("""{"records":[{"id":"build","state":"blocked"},{"state":"idle"}]}""")
        assertEquals(JsonVal.Str("idle"), Rex.rootRecord(records)?.get("state"))
        assertNull(Rex.rootRecord(Json.parse("""{"records":{}}""")))
    }

    @Test
    fun terminalStates() {
        val shell = Rex.terminalState(SHELL)!!
        assertTrue(shell.shellOnly)
        assertFalse(shell.finished)
        assertFalse(Rex.terminalState(DESK)!!.shellOnly)
        assertNotNull(Rex.agent(DESK))
        assertNull(Rex.agent(SHELL))
        val gone = Rex.terminalState(GONE)
        assertNotNull("its program ended and took the terminal along", gone)
        assertTrue(gone!!.finished)
        val error = assertThrows(HerdrError::class.java) { Rex.agent(GONE) }
        assertEquals(HerdrError.AGENT_GONE, error.code)
        assertTrue("the CLI's own words, without its prefix", error.message!!.startsWith("block target"))
        assertNull(Rex.terminalState("garbage"))
    }

    @Test
    fun replies() {
        val blocked = assertThrows(HerdrError::class.java) {
            Rex.check("""{"error":{"kind":"blocked","message":"The agent is waiting at a dialog"}}""")
        }
        assertEquals(HerdrError.AGENT_BLOCKED, blocked.code)
        val missing = assertThrows(HerdrError::class.java) { Rex.check("xf-no-rex") }
        assertEquals(HerdrError.NO_REPLY, missing.code)
        assertEquals("Rex is not installed", missing.message)
        // A paste that went in, then an Enter that did not.
        val enter = assertThrows(HerdrError::class.java) { Rex.check("""{"ok":true,"rex":1}""" + "\nxf-rex-error 1 Error: boom ") }
        assertEquals("boom", enter.message)
        Rex.check("""{"ok":true,"rex":1}""")
        val opened = Rex.jsonObject("""{"block":"block:1","existing":true,"rex":1,"session":"session:1","window":"window:1"}""")
        assertEquals(JsonVal.Bool(true), opened["existing"])
    }

    /** One look at the server: Herdr's sessions, core's terminals and Rex's; not installed only where none of them is. */
    @Test
    fun liveStateWithRex() {
        val tui = """{"id":"cli:agent:list","result":{"agents":[{"pane_id":"w1:p1","agent":"codex","agent_status":"working","cwd":"/home/xfiles/code"}]}}"""
        val all = listOf("xf-session default", tui, "", "xf-no-hc", "xf-rex", LIST, "xf-done").joinToString("\n")
        val agents = (HerdrReply.liveAcrossSessions(all) as AgentLiveState.Running).agents
        assertEquals(listOf("default/w1:p1", "@rex/block:01a24b68-75cb-7185-9300-966b1d10554c"), agents.map { it.id })

        val rexOnly = listOf("xf-no-herdr", "xf-no-hc", "xf-rex", LIST, "xf-done").joinToString("\n")
        assertEquals(
            listOf("@rex/block:01a24b68-75cb-7185-9300-966b1d10554c"),
            (HerdrReply.liveAcrossSessions(rexOnly) as AgentLiveState.Running).agents.map { it.id },
        )
        assertEquals(AgentLiveState.NotRunning, HerdrReply.liveAcrossSessions("xf-no-herdr\nxf-no-hc\nxf-rex-stopped\nxf-done"))
        assertEquals(AgentLiveState.NotInstalled, HerdrReply.liveAcrossSessions("xf-no-herdr\nxf-no-hc\nxf-no-rex\nxf-done"))
        assertEquals(
            "a script that asked no Rex",
            AgentLiveState.NotInstalled,
            HerdrReply.liveAcrossSessions("xf-no-herdr\nxf-no-hc\nxf-done"),
        )
        assertEquals(
            "a reply that is not Rex's counts as no Rex",
            AgentLiveState.NotInstalled,
            HerdrReply.liveAcrossSessions("xf-no-herdr\nxf-no-hc\nxf-rex\nxf-rex-error 1 Error: boom \nxf-done"),
        )
        assertEquals(AgentLiveState.NotRunning, HerdrReply.liveAcrossSessions("xf-no-herdr\nxf-core-stopped\nxf-no-rex\nxf-done"))
    }

    @Test
    fun screens() {
        val vt = "\u001B[0m\u001B[2mTry it\u001B[0m\r\n\u001B[7m \u001B[0m\r\n"
        assertEquals("Rex's CR LF lines, as Herdr's", "\u001B[0m\u001B[2mTry it\u001B[0m\n\u001B[7m \u001B[0m\n", Rex.screen(vt))
        assertEquals("Try it\n\n", Rex.screen(vt, ansi = false))
        assertEquals(HerdrError.AGENT_GONE, assertThrows(HerdrError::class.java) { Rex.screen(GONE + "\n") }.code)
        assertThrows(HerdrError::class.java) { Rex.screen("xf-no-rex\n") }
        assertEquals("$ \n", Rex.screen("$ \n"))
    }

    @Test
    fun commands() {
        val block = "block:01a24b68-75cb-7185-9300-966b1d10554c"
        val quoted = """'\''block:01a24b68-75cb-7185-9300-966b1d10554c'\''"""
        val get = Rex.get(block)
        assertTrue(get, get.contains("xf_rex do -s $quoted -b $quoted -e "))
        assertTrue(get, get.contains($$"""[ -n "$rx" ] || { echo xf-no-rex; exit 0; }"""))

        val read = Rex.read(block)
        assertTrue(read, read.contains("block call -b $quoted size"))
        assertTrue(read, read.contains($$"""capture -b $$quoted --format vt </dev/null 2>/dev/null | tail -n "${n:-40}""""))
        val recent = Rex.read(block, lines = 400)
        assertTrue(recent, recent.contains("--unwrap") && recent.contains("+ 400"))

        val send = Rex.send(block, "it's \"done\"\nnext")
        assertTrue(send, send.contains("""--args '\''{"text":"it'\''\'\'''\''s \"done\"\nnext"}'\''"""))
        assertTrue(send, send.contains("sleep 0.3; xf_rex send-key -b $quoted enter"))
        assertTrue("no Enter after a refused paste: $send", send.contains($$"""case $xp in *'\''"error"'\''*) ;;"""))

        val keys = Rex.keys(block, listOf("esc", "shift+tab", "1"))
        assertTrue(keys, keys.contains($$"""xf_rex send-key -b $$quoted '\''esc'\'' '\''shift+tab'\'' '\''1'\''"""))

        val open = Rex.open("xf-abc", "code", "/home/xfiles/code", "claude '--resume' 'abc'\r")
        assertTrue(open, open.contains("\"name\":\"xf-abc\"") && open.contains("\"label\":\"code\""))
        assertFalse("no session of its own: the person's first one: $open", open.contains("\"session\":"))
        assertTrue(open, open.contains("local first = sessions[1]") && open.contains("rex.call(\"session.create\", { initial_windows"))
        assertTrue("the desk keeps its window: $open", open.contains("window_label = a.label, focus = false"))
        assertEquals("the same script as Swift's", OPEN_SCRIPT, Rex.OPEN_SCRIPT)
        val input = "\"input\":\"" + """claude '\''\'\'''\''--resume'\''\'\'''\'' '\''\'\'''\''abc'\''\'\'''\''\r""" + "\""
        assertTrue(open, open.contains(input))
        assertFalse("a start may start Rex's server, where `rex` would", open.contains($$"""REX_AUTOSTART=0 "$rx" do"""))

        val agent = HerdrAgent(paneId = block, agent = "claude", session = Rex.SESSION)
        val pane = HerdrAgent(paneId = "w1:p1", agent = "claude", session = "default")
        val closing = HerdrCLI.closePanes(listOf(agent))
        val closeLine = $$"""[ -n "$rx" ] && xf_rex block close $$quoted >/dev/null && echo '\''xf-closed @rex/block:01a24b68-75cb-7185-9300-966b1d10554c'\''"""
        assertTrue(closing, closing.contains(closeLine))
        assertFalse("no Herdr needed: $closing", closing.contains("command -v herdr >"))
        val bottoms = HerdrCLI.screenBottoms(listOf(agent, pane), ansi = true)
        assertTrue(bottoms, bottoms.contains($$"""capture -b $$quoted --format vt </dev/null 2>/dev/null | tail -n 24 | tr -d '\''\r'\''"""))
        assertTrue(bottoms, bottoms.contains("w1:p1"))
        assertNotNull(HerdrReply.screenBottoms("xf-screen ${agent.id}\n❯ \nxf-done")[agent.id])
    }

    /** The lines of the live command that ask Rex, byte for byte as the Swift client builds them. */
    @Test
    fun listLines() {
        assertEquals(LIST_LINES, Rex.LIST_LINES)
        assertFalse("XFiles' terminal check is one single-quoted argument", RESOLVE.contains("'"))
    }

    @Test
    fun theProbeFindsRex() {
        val found = AgentProbe.parseServer("xf-agent claude /home/x/.claude\nxf-rex\nxf-done")!!
        assertTrue(found.rex)
        assertEquals(listOf(AgentKind.CLAUDE), found.homes.map { it.kind })
        assertEquals(false, AgentProbe.parseServer("xf-agent claude /home/x/.claude\nxf-done")?.rex)
        assertNull("a cut-off check says nothing", AgentProbe.parseServer("xf-rex"))
        assertTrue(AgentProbe.command().contains("echo xf-rex"))
    }

    companion object {
        /**
         * The list script's reply: the stand-in `claude` started at the desk (a bash script,
         * so Rex names only its interpreter; it reports itself), and a shell in a second
         * window, whose empty record list comes back from Lua as `{}`.
         */
        const val LIST = $$"""{"blocks":[{"block":"block:01a24b68-75cb-7185-9300-966b1d10554c","foreground":{"argv0":"/bin/bash","cwd":"/home/xfiles/code","name":"bash","path":"/bin/bash","pid":576,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":[{"app":"claude-code","effective_app":"claude-code","owner":{"name":"bash","pid":576},"state":"idle","updated_at":"2026-12-06T12:51:06.908562423Z"}]},"title":"","window":"window:01a24b68-75ce-75a9-be12-e47a03782a4f"},{"block":"block:01a24b68-762e-70cc-b61d-3365f50a67f0","foreground":{"argv0":"-bash","cwd":"/home/xfiles/notes","invoked_path":"/bin/bash","name":"bash","path":"/bin/bash","pid":601,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":{}},"title":"","window":"window:01a24b68-762f-7dbd-9c3a-675ad4e16a7f"}],"rex":1}"""
        const val DESK = $$"""{"block":{"block":"block:01a24b68-75cb-7185-9300-966b1d10554c","foreground":{"argv0":"/bin/bash","cwd":"/home/xfiles/code","name":"bash","path":"/bin/bash","pid":576,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":[{"app":"claude-code","effective_app":"claude-code","owner":{"name":"bash","pid":576},"state":"idle","updated_at":"2026-12-06T12:51:06.908562423Z"}]},"title":"","window":"window:01a24b68-75ce-75a9-be12-e47a03782a4f"},"rex":1}"""
        const val SHELL = $$"""{"block":{"block":"block:01a24b68-762e-70cc-b61d-3365f50a67f0","foreground":{"argv0":"-bash","cwd":"/home/xfiles/notes","invoked_path":"/bin/bash","name":"bash","path":"/bin/bash","pid":601,"user":"xfiles","user_id":1000},"label":"shell","session":"session:01a24b68-75ca-7bb4-9202-03f35779416f","status":{"records":{}},"title":"","window":"window:01a24b68-762f-7dbd-9c3a-675ad4e16a7f"},"rex":1}"""
        const val GONE = $$"""xf-rex-error 3 Error: block target "block:01a24b68-0000-7000-8000-000000000000" not found: session scope: no open block has ID "block:01a24b68-0000-7000-8000-000000000000" """
        const val NO_SERVER = "xf-rex-error 4 Error: no Rex server is running at /tmp/nowhere.sock, and REX_AUTOSTART=0 turns autostart off "

        const val RESOLVE = $$"""rx=; for c in "$(command -v rex 2>/dev/null)" "$HOME/.local/bin/rex" "/usr/local/bin/rex" "/usr/bin/rex" "/Applications/Rex.app/Contents/Helpers/Rex Server.rex/Contents/MacOS/rex" "$HOME/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex"; do [ -n "$c" ] && [ -x "$c" ] && [ "$(head -c 2 "$c" 2>/dev/null)" != "#!" ] && REX_AUTOSTART=0 "$c" version </dev/null 2>/dev/null | grep -q "^api: revision" && { rx=$c; break; }; done"""
        const val CALL = $$"""xf_rex() { xo=$(REX_AUTOSTART=0 "$rx" "$@" </dev/null 2>&1); xs=$?; if [ $xs -eq 0 ]; then [ -z "$xo" ] || printf '%s\n' "$xo"; else printf 'xf-rex-error %s %s\n' "$xs" "$(printf '%s' "$xo" | tr '\n' ' ')"; fi; return $xs; }"""
        private const val OPEN_SCRIPT = """local a = rex.args local layout = { block = { flavor = "com.superlogical.terminal.shell", label = a.name, options = { cwd = a.cwd, initial_input = a.input } } } local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local sessions = list.sessions or {} for _, s in ipairs(sessions) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.label == a.name and b.creator_name == "com.superlogical.terminal" and (host == nil or b.host_id == nil or b.host_id == host) then return { rex = 1, session = sid, block = b.block_id, window = b.window_id, existing = true } end end rex.call("session.detach", { session_id = sid }) end end local first = sessions[1] if first == nil then local made, cerr = rex.call("session.create", { initial_windows = { { layout = layout, window_label = a.label } } }) if cerr ~= nil then error(cerr, 0) end local w = made.initial_windows[1] return { rex = 1, session = made.session_id, block = w.block_ids[1], window = w.window_id } end local sid = first.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr ~= nil then error(aerr, 0) end local made, werr = rex.call("session.new_window", { session_id = sid, layout = layout, window_label = a.label, focus = false }) if werr ~= nil then error(werr, 0) end return { rex = 1, session = sid, block = made.block_ids[1], window = made.window_id }"""
        private const val SCRIPT = $$"""local function xf_block(sid, b) local function m(name) return (rex.call("block.method", { session_id = sid, block_id = b.block_id, method = name })) end local p = m("process") or {} local t = m("title") or {} return { session = sid, block = b.block_id, label = b.label, window = b.window_id, foreground = p.foreground, status = m("program_status"), title = t.title } end local me = rex.call("server.status", {}) local host = me and me.host_id local list, err = rex.call("session.list", {}) if err ~= nil then error(err, 0) end local out = {} for _, s in ipairs(list.sessions or {}) do local sid = s.session_id local _, aerr = rex.call("session.attach", { session_id = sid }) if aerr == nil then local got = rex.call("session.list_blocks", { session_id = sid }) for _, b in ipairs((got and got.blocks) or {}) do if b.creator_name == "com.superlogical.terminal" and b.block_id ~= nil and (host == nil or b.host_id == nil or b.host_id == host) then out[#out + 1] = xf_block(sid, b) end end rex.call("session.detach", { session_id = sid }) end end return { rex = 1, blocks = out }"""

        /** The same literals pin the Swift test (`RexTests.testListLines`). */
        val LIST_LINES = listOf(
            RESOLVE,
            CALL,
            $$"""if [ -z "$rx" ]; then echo xf-no-rex; else xl=$(xf_rex do -e '""" + SCRIPT +
                $$"""'); if [ $? -eq 4 ]; then echo xf-rex-stopped; else echo xf-rex; printf '%s\n' "$xl"; fi; fi""",
        )
    }
}
