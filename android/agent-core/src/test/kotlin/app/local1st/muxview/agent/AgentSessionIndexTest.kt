package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Port of `apple/Tests/MuxviewCoreTests/AgentSessionIndexTests.swift`. */
class AgentSessionIndexTest {
    private val home = AgentHome(kind = AgentKind.CLAUDE, path = "/home/dev/.claude", binaryInstalled = true)
    private val codexHome = AgentHome(kind = AgentKind.CODEX, path = "/home/dev/.codex", binaryInstalled = true)

    @Test
    fun codexRolloutNamesCarryTheSessionId() {
        assertEquals(
            "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b",
            AgentSessionScan.sessionId(fileName = "rollout-2026-11-12T09-05-52-0199A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B.jsonl"),
        )
        assertNull(AgentSessionScan.sessionId(fileName = "history.jsonl"))
    }

    // Live

    // Codex

    @Test
    fun codexFileNamesGiveTheSessionId() {
        assertEquals(
            "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f",
            AgentSessionScan.sessionId(fileName = "rollout-2026-11-12T16-15-30-019A7C1E-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl"),
        )
        // After a revert the file carries the session's id, then the rollout's.
        assertEquals(
            "019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f",
            AgentSessionScan.sessionId(
                fileName = "rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f_019a7c20-0000-7000-8000-000000000001.jsonl",
            ),
        )
        assertNull(AgentSessionScan.sessionId(fileName = "rollout-2026-11-12T16-15-30-notes.jsonl"))
    }

    // Kotlin only: what Swift gets from Foundation is spelled out in the port.
    // Every expected value below is what the Swift original returns for the same input.

    @Test
    fun onlyAUuidWithTheRightShapeIsASessionId() {
        val id = "f52dbfce-0ad1-4d3e-8917-3f2ca95a152c"
        assertEquals(id, AgentSessionScan.sessionId(fileName = "$id.jsonl"))
        assertEquals(id, AgentSessionScan.sessionId(fileName = id))
        assertEquals(id, AgentSessionScan.sessionId(fileName = "${id.uppercase()}.jsonl"))
        assertNull(AgentSessionScan.sessionId(fileName = "agent-$id.jsonl"))
        assertNull(AgentSessionScan.sessionId(fileName = "$id."))
        assertNull(AgentSessionScan.sessionId(fileName = "${id.replace("-", "")}.jsonl"))
        assertNull(AgentSessionScan.sessionId(fileName = "g${id.drop(1)}.jsonl"))
        assertNull(AgentSessionScan.sessionId(fileName = "rollout-x-$id.j s"))
    }

    @Test
    fun projectNamesAndFoldersFollowThePath() {
        assertEquals("xfiles", AgentSessionScan.projectName(cwd = "/home/dev/code/xfiles", key = "k"))
        assertEquals("b", AgentSessionScan.projectName(cwd = "/a/b/", key = "k"))
        assertEquals("/", AgentSessionScan.projectName(cwd = "/", key = "k"))
        assertEquals("a-b", AgentSessionScan.projectName(cwd = "", key = "/x/-a-b/"))
        assertEquals("", AgentSessionScan.projectName(cwd = null, key = "-"))
        fun codex(path: String, cwd: String? = null) = AgentSession(
            id = "a", agent = AgentKind.CODEX, path = path, mtime = AgentSession.DISTANT_PAST, size = 1, cwd = cwd,
        )
        assertEquals("/a/b", codex("/a//b//r.jsonl").folder)
        assertEquals("/", codex("/r.jsonl").folder)
        assertEquals("", codex("r.jsonl").folder)
        assertEquals("/w", codex("/h/r.jsonl", cwd = "/w").projectKey)
        assertEquals(AgentSession.DISTANT_PAST, AgentProject(key = "k", cwd = null, name = "k", sessions = emptyList()).latest, 0.0)
    }

    private companion object {
        // Printed by the Swift tests (`XFCMD …`); both platforms send the same bytes.
        const val LIST_CLAUDE =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.claude'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then printf '\''%s\0'\'' projects/*/*.jsonl | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '\''%s\0'\'' projects/*/*.jsonl | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi; echo xf-done'"""
        const val LIST_CODEX =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then printf '\''%s\0'\'' sessions/*/*/*/*.jsonl | xargs -0 stat -c "xf-s %Y %s %n" 2>/dev/null; else printf '\''%s\0'\'' sessions/*/*/*/*.jsonl | xargs -0 stat -f "xf-s %m %z %N" 2>/dev/null; fi; echo xf-done'"""
        const val DETAIL_CODEX =
            $$"""exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; for f in '\''/home/dev/.codex/sessions/2026/11/12/rollout-2026-11-12T16-15-30-019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6f.jsonl'\''; do echo "xf-f $f"; head -n 210 "$f" 2>/dev/null | LC_ALL=C grep -E -o -m 1 '\''"type":"(user_message",("client_id":"[^"]*",)?"message"|UserMessage",("[A-Za-z_]+":"[^"]*",)*"content":\[\{"type":"text","text"): ?"(\\.|[^"\\])*"'\'' | sed -E -e '\''s/^.*"(message|text)": ?"/"firstPrompt":"/'\'' -e '\''s/^"firstPrompt":".*## My request( for Codex)?:( |\\n)*/"firstPrompt":"/'\'' | cut -c1-600; LC_ALL=C grep -E -o -m 1 '\''"cwd": ?"(\\.|[^"\\])*"'\'' "$f" 2>/dev/null | cut -c1-1200; done; echo xf-done'"""
        const val FIND_CODEX =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c_*.jsonl 2>/dev/null; else stat -f "xf-s %m %z %N" sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c.jsonl sessions/*/*/*/rollout-*-f52dbfce-0ad1-4d3e-8917-3f2ca95a152c_*.jsonl 2>/dev/null; fi; echo xf-done'"""
        const val FIND_UNSAFE =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.claude'\'' 2>/dev/null || { echo xf-done; exit 0; }; if stat -c %Y . >/dev/null 2>&1; then stat -c "xf-s %Y %s %n" projects/*/019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6frm-rf.jsonl 2>/dev/null; else stat -f "xf-s %m %z %N" projects/*/019a7c1e-5b2a-7c43-9f0e-3d2b1a4c5e6frm-rf.jsonl 2>/dev/null; fi; echo xf-done'"""
        const val CODEX_INDEX =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; find sessions -type f -name '\''rollout-*.jsonl'\'' -exec head -n 1 /dev/null {} + 2>/dev/null | LC_ALL=C grep -E -o '\''^==> .* <==$|"cwd": ?"(\\.|[^"\\])*"|"source": ?\{"subagent"'\'' | cut -c1-1200; echo xf-names; tail -n 4000 session_index.jsonl 2>/dev/null | cut -c1-1000; echo xf-done'"""
        const val CODEX_NAME =
            $$"""exec /bin/sh -c 'cd '\''/home/dev/.codex'\'' 2>/dev/null || { echo xf-done; exit 0; }; echo xf-names; grep -F '\''"01a0ad28-417e-7c71-a09e-5f3b2596cab6"'\'' session_index.jsonl 2>/dev/null | tail -n 1 | cut -c1-1000; echo xf-done'"""

        const val LOGIN =
            $$"""exec ${SHELL:-/bin/sh} -lc 'export PATH="$HOME/bin:/opt/homebrew/bin:/usr/local/bin:$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin"; """
    }
}
