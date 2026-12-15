package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

/** Port of `apple/Tests/MuxviewCoreTests/AgentPermissionsTests.swift`. */
class AgentPermissionsTest {
    private val settings = """
        {
          "model": "opus",
          "permissions": {
            "defaultMode": "default",
            "allow": ["Bash(swift test:*)", "Bash(git log:*)"],
            "deny": ["Read(./.env)"],
            "additionalDirectories": ["../shared"]
          },
          "hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "bash '/home/dev/.claude/hooks/herdr-agent-state.sh' session"}]}]}
        }
    """.trimIndent().toByteArray()

    private fun text(data: ByteArray) = String(data, Charsets.UTF_8)

    private fun strings(value: JsonVal?) = value?.arr()?.map { (it as JsonVal.Str).value }

    @Test
    fun readsModeAndRules() {
        val permissions = AgentPermissions(settings = settings)
        assertEquals("default", permissions.mode)
        assertEquals(listOf("Bash(swift test:*)", "Bash(git log:*)"), permissions.allow)
        assertEquals(listOf("Read(./.env)"), permissions.deny)
        assertEquals(listOf(null, "default", "acceptEdits", "plan", "auto"), permissions.offeredModes)
        assertEquals("default", permissions.selectedMode)
    }

    @Test
    fun savingKeepsEverythingTheFormDoesNotShow() {
        var permissions = AgentPermissions(settings = settings)
        permissions = permissions.copy(
            mode = "acceptEdits",
            allow = permissions.allow + "Bash(npm run lint)",
            deny = emptyList(),
        )
        val saved = permissions.applying(to = settings)
        val root = Json.parse(text(saved))
        assertEquals("opus", (root["model"] as? JsonVal.Str)?.value)
        assertNotNull("The Herdr hook lives in the same file", root["hooks"])
        val block = root["permissions"] as JsonVal.Obj
        assertEquals("acceptEdits", (block["defaultMode"] as? JsonVal.Str)?.value)
        assertEquals(listOf("Bash(swift test:*)", "Bash(git log:*)", "Bash(npm run lint)"), strings(block["allow"]))
        assertNull("An empty list is left out", block["deny"])
        assertEquals(listOf("../shared"), strings(block["additionalDirectories"]))
        assertEquals(permissions, AgentPermissions(settings = saved))
        assertArrayEquals("Saving again changes nothing", saved, permissions.applying(to = saved))
        assertTrue("Slashes stay readable", text(saved).contains("bash '/home/dev/.claude/hooks"))
        val text = text(saved)
        assertTrue(text, text.contains("\"defaultMode\": \"acceptEdits\""))
        assertFalse("Keys are written the usual way", text.contains("\" : "))
        // A value that happens to look like a separator is left alone.
        assertEquals(
            "{\n  \"a\": \"x\\\" : y\"\n}\n",
            text(AgentPermissions().applying(to = "{\n  \"a\" : \"x\\\" : y\"\n}".toByteArray())),
        )
    }

    @Test
    fun anEmptyOrMissingFileIsAnEmptyForm() {
        val permissions = AgentPermissions(settings = ByteArray(0))
        assertEquals(AgentPermissions(), permissions)
        assertNull("Not set is its own row: Claude Code's default depends on its version", permissions.selectedMode)
        assertEquals("{}\n", text(permissions.applying(to = "\n".toByteArray())))
        val one = permissions.copy(deny = listOf("Read(./.env)"))
        val saved = one.applying(to = ByteArray(0))
        assertEquals(listOf("Read(./.env)"), AgentPermissions(settings = saved).deny)
    }

    @Test
    fun aModeTheFormDoesNotKnowIsKeptAndOffered() {
        val file = """{"permissions":{"defaultMode":"dontAsk"}}""".toByteArray()
        val permissions = AgentPermissions(settings = file)
        assertEquals("dontAsk", permissions.offeredModes.last())
        assertEquals("dontAsk", permissions.selectedMode)
        assertEquals("dontAsk", AgentPermissions(settings = permissions.applying(to = file)).mode)
    }

    @Test
    fun manualIsClaudeCodesOtherNameForDefault() {
        val file = """{"permissions":{"defaultMode":"manual"}}""".toByteArray()
        val permissions = AgentPermissions(settings = file)
        assertEquals("default", permissions.selectedMode)
        assertEquals(
            "No extra row for the alias",
            listOf(null, "default", "acceptEdits", "plan", "auto"),
            permissions.offeredModes,
        )
        val saved = text(permissions.applying(to = file))
        assertTrue("Untouched, the file keeps its own spelling", saved.contains("\"defaultMode\": \"manual\""))
    }

    @Test
    fun choosingNotSetRemovesTheKey() {
        val permissions = AgentPermissions(settings = settings).copy(mode = null)
        val root = Json.parse(text(permissions.applying(to = settings)))
        assertNotNull(root["permissions"])
        assertNull(root["permissions"]?.get("defaultMode"))
    }

    @Test
    fun brokenJsonThrowsInsteadOfOverwriting() {
        assertThrows(IOException::class.java) { AgentPermissions(settings = "{ not json".toByteArray()) }
        val notAnObject = assertThrows(IOException::class.java) { AgentPermissions().applying(to = "[1, 2]".toByteArray()) }
        assertEquals("settings.json is not a JSON object", notAnObject.message)
    }

    @Test
    fun rulesAreTrimmedAndNotRepeated() {
        assertEquals("Bash(ls)", AgentPermissions.cleaned("  Bash(ls)  \n", existing = emptyList()))
        assertNull(AgentPermissions.cleaned("Bash(ls)", existing = listOf("Bash(ls)")))
        assertNull(AgentPermissions.cleaned("   ", existing = emptyList()))
    }
}
