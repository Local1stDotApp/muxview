package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Port of `apple/Tests/MuxviewCoreTests/AgentSessionSearchTests.swift`. */
class AgentSessionSearchTest {
    private fun session(id: String, size: Long, title: String? = null, earlier: List<String> = emptyList()) =
        AgentSession(id, AgentKind.CLAUDE, "/h/$id.jsonl", 0.0, size, title = title, earlierParts = earlier)

    @Test
    fun theTextIsLookedForAsTheLogSpellsIt() {
        assertEquals("""say \"hi\" \\ now""", AgentSessionSearch.jsonEscaped("""say "hi" \ now"""))
        assertEquals("""a\tb\nc""", AgentSessionSearch.jsonEscaped("a\tb\nc"))
        assertEquals("分页加载", AgentSessionSearch.jsonEscaped("分页加载"))
        assertTrue(AgentSessionSearch.ignoresCase("Herdr"))
        assertFalse(AgentSessionSearch.ignoresCase("分页 2"))
    }

    @Test
    fun shortQueriesWaitExceptOneCharacterOfChinese() {
        assertFalse(AgentSessionSearch.isSearchable(" a "))
        assertTrue(AgentSessionSearch.isSearchable("ab"))
        assertTrue(AgentSessionSearch.isSearchable("页"))
    }

    @Test
    fun theScriptQuotesTheTextAndTheFiles() {
        val script = AgentSessionSearch.script(" it's ", listOf("/h/a b.jsonl", "/h/c.jsonl"))
        assertTrue(script[3], script[3].contains("XFI=1 perl"))
        assertTrue(script[4], script[4].startsWith("xf_find '/h/a b.jsonl' '/h/c.jsonl' | while"))
        assertEquals("echo xf-done", script.last())
        assertFalse(AgentSessionSearch.script("分页", listOf("/x"))[3].contains(" -i"))
        assertTrue(AgentSessionSearch.script("分页", listOf("/x"))[3].contains("XFI= perl"))
        // Byte for byte as on iOS.
        assertEquals(
            """q='it'\''s'; v='!(/^\{"type":"(api-request|file-history-|last-prompt|session-owner|frame-link|atis-latch|cost-state|mode")/ || (/"isMeta":true/ && !/"origin":\{"kind":"peer"/) || /"isSidechain":true|"type":"(queue-operation|session_meta|turn_context)"/ || (/"type":"attachment"/ && !/"type":"(queued_command|file|already_read_file|directory|compact_file_reference|pdf_reference|nested_memory|invoked_skills|skill_listing|agent_listing_delta|plan_file_reference|mcp_resource|task_status|goal_status|hook_blocking_error|hook_non_blocking_error|hook_error_during_execution|hook_stopped_continuation|hook_cancelled|hook_system_message|hook_permission_decision)"/) || (/"origin":\{"kind":"/ && !/"origin":\{"kind":"(human|peer|task-notification)"/)) && length(${'$'}0) <= 262144 { if (/"tool_use_id":"|"type":"(tool_use|function_call|function_call_output|custom_tool_call|custom_tool_call_output|local_shell_call)"/) t[nt++ % 3] = ${'$'}0; else m[nm++ % 3] = ${'$'}0 } END { for (i = (nm > 3 ? nm - 3 : 0); i < nm; i++) print "xf-line " m[i % 3]; for (i = (nt > 3 ? nt - 3 : 0); i < nt; i++) print "xf-tool " t[i % 3] }'""",
            script[2],
        )
        assertEquals(
            """if ${'$'}g --version 2>/dev/null | head -n 1 | grep -q GNU || ! command -v perl >/dev/null 2>&1; then xf_find() { LC_ALL=C ${'$'}g -l -F -i -e "${'$'}q" -- "${'$'}@" 2>/dev/null; }; xf_lines() { LC_ALL=C ${'$'}g -F -i -e "${'$'}q" < "${'$'}1" 2>/dev/null; }; else xf_find() { XFQ="${'$'}q" XFI=1 perl -e 'my ${'$'}q = quotemeta ${'$'}ENV{XFQ}; my ${'$'}re = ${'$'}ENV{XFI} ? qr/${'$'}q/i : qr/${'$'}q/; for my ${'$'}f (@ARGV) { open(my ${'$'}h, "<", ${'$'}f) or next; while (my ${'$'}l = <${'$'}h>) { if (${'$'}l =~ ${'$'}re) { print "${'$'}f\n"; last } } close ${'$'}h }' -- "${'$'}@" 2>/dev/null; }; xf_lines() { XFQ="${'$'}q" XFI=1 perl -e 'my ${'$'}q = quotemeta ${'$'}ENV{XFQ}; my ${'$'}re = ${'$'}ENV{XFI} ? qr/${'$'}q/i : qr/${'$'}q/; while (my ${'$'}l = <STDIN>) { print ${'$'}l if ${'$'}l =~ ${'$'}re }' < "${'$'}1" 2>/dev/null; }; fi""",
            script[3],
        )
        assertEquals(
            """xf_find '/h/a b.jsonl' '/h/c.jsonl' | while IFS= read -r f; do l=${'$'}(xf_lines "${'$'}f" | LC_ALL=C sed -E -e 's/"(data|signature|base64|encrypted_content)":"[A-Za-z0-9+\/=_-]{64,}"/"\1":""/g' -e 's/"image_url":"data:[^"]*"/"image_url":""/g' | LC_ALL=C ${'$'}g -F -i -e "${'$'}q" | LC_ALL=C awk "${'$'}v"); [ -n "${'$'}l" ] && printf 'xf-hit %s\n%s\n' "${'$'}f" "${'$'}l"; done""",
            script[4],
        )
    }

    /** The server leaves out the lines the transcript never shows; thinking shows, so it counts. */
    @Test
    fun theServerKeepsOnlyLinesTheTranscriptMayShow() {
        val program = AgentSessionSearch.shownLines
        for (hidden in listOf("queue-operation", "session_meta", "turn_context")) assertTrue(hidden, hidden in program)
        // Thinking and Codex's reasoning show on the session screen, so Find counts them.
        assertFalse(program, "thinking" in program)
        assertFalse(program, "reasoning" in program)
        assertTrue(program, """"isMeta":true""" in program)
        assertTrue(program, "(human|peer|task-notification)" in program)
        // A file read in shows as "Read …"; reminders for the model do not.
        assertTrue(program, "|file|" in program)
        assertFalse(program, "total_tokens_reminder" in program)
    }

    @Test
    fun hitsAndTheirLinesAreRead() {
        val output = listOf(
            "xf-hit /h/a.jsonl",
            """xf-line {"type":"user","n":1}""",
            """xf-line {"type":"user","n":2}""",
            """xf-tool {"type":"user","tool_use_id":"t"}""",
            "xf-hit /h/b c.jsonl",
            """xf-line {"type":"assistant"}""",
            "xf-done",
        ).joinToString("\n")
        val (hits, complete) = AgentSessionSearch.parse(output)
        assertTrue(complete)
        assertEquals(
            listOf(
                AgentSessionSearch.Hit(
                    "/h/a.jsonl",
                    lines = listOf("""{"type":"user","n":1}""", """{"type":"user","n":2}"""),
                    toolLines = listOf("""{"type":"user","tool_use_id":"t"}"""),
                ),
                AgentSessionSearch.Hit("/h/b c.jsonl", lines = listOf("""{"type":"assistant"}""")),
            ),
            hits,
        )
        assertFalse(AgentSessionSearch.parse("xf-hit /h/a.jsonl\n").second)
    }

    /**
     * A search for 危险 opened a session whose only mention was in a
     * tool's output, cut short on screen: Find said no matches (11-15).
     */
    @Test
    fun onlyWordsTheConversationShowsCount() {
        val typed = """{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧"}}"""
        val answer = """{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Writing to their files is **dangerous**, so it asks first."}]}}"""
        val reminder = """{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"Go on<system-reminder>危险 hidden note</system-reminder>"}}"""
        val peer = """{"type":"user","origin":{"kind":"peer"},"message":{"role":"user","content":"<cross-session-message>危险</cross-session-message>"}}"""
        val title = """{"type":"ai-title","aiTitle":"危险删除确认","sessionId":"s"}"""
        val summary = """{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"Summary: the user said deleting is 危险"}}"""
        val shortOutput = """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"error: 危险 path refused"}]}}"""
        val longOutput = """{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"""" +
            "line of output\\n".repeat(200) + """危险"}]}}"""
        fun verify(lines: List<String> = emptyList(), tools: List<String> = emptyList(), query: String = "危险") =
            AgentSessionSearch.verify(AgentSessionSearch.Hit("/a", lines, tools), query)

        assertEquals("迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧", verify(listOf(typed)))
        assertEquals("Writing to their files is **dangerous**, so it asks first.", verify(listOf(answer), query = "DANGEROUS"))
        assertNull(verify(listOf(reminder)))
        // Another session's message shows, as the screen labels it.
        assertEquals("危险", verify(listOf(peer)))
        assertEquals("危险删除确认", verify(listOf(title)))
        assertEquals("the user said deleting is 危险", verify(listOf(summary)))
        assertEquals("error: 危险 path refused", verify(tools = listOf(shortOutput)))
        // A tool's output counts all through: the screen opens it in full at the match.
        assertEquals("of output line of output line of output 危险", verify(tools = listOf(longOutput)))
        // A request dump is still not the conversation.
        assertNull(verify(tools = listOf("""{"type":"api-request","body":"危险"}""")))
        assertEquals("迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧", verify(listOf(typed), listOf(shortOutput)))
        assertEquals("迁移脚本直接跑在线上库很危险。先在测试库上试一遍吧", verify(listOf(typed, reminder)))
    }

    @Test
    fun theWordsAroundAMatchKeepWholeCharacters() {
        val text = "😀".repeat(60) + " the match " + "中".repeat(120)
        val words = AgentSessionSearch.snippet("MATCH", text)!!
        assertTrue(words, "the match" in words)
        assertFalse(words.contains('\uFFFD'))
        assertFalse(Character.isLowSurrogate(words.first()))
    }

    @Test
    fun batchesGoNewestFirstAndStartSmall() {
        val sessions = (0 until 10).map { session("s$it", 40L shl 20) }
        val batches = AgentSessionSearch.batches(sessions, listOf(100L shl 20, 200L shl 20), 150)
        assertEquals(listOf(3, 5, 2), batches.map { it.size })
        assertEquals("/h/s0.jsonl", batches.first().first())
        val codex = session("t", 1, earlier = listOf("/h/t-1.jsonl"))
        assertEquals(listOf(listOf("/h/t.jsonl", "/h/t-1.jsonl")), AgentSessionSearch.batches(listOf(codex)))
    }

    @Test
    fun titlesMatchWithoutRegardToCase() {
        assertTrue(AgentSessionSearch.titleMatches(session("a", 1, "Paged session list"), "paged"))
        assertFalse(AgentSessionSearch.titleMatches(session("a", 1, "Paged"), "search"))
    }
}
