package app.local1st.muxview.agent

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

/** Port of `AgentSetupTests` in `apple/Tests/MuxviewCoreTests/AgentDocumentTests.swift`. */
class AgentSetupTest {
    private fun text(data: ByteArray) = String(data, Charsets.UTF_8)

    @Test
    fun theSummaryCountsAndCarriesTheFiles() {
        val output = """
            xf-count skill 2
            xf-count synced 13
            xf-count subagent    1
            xf-count command 0
            xf-count rule 0
            xf-count memory 27
            xf-file settings
            {
              "model": "sonnet",
              "permissions": {"defaultMode": "acceptEdits"}
            }
            xf-file-end
            xf-none plugins
            xf-done
        """.trimIndent()
        val summary = AgentSetupSummary.parse(output)
        assertEquals(2, summary?.count(AgentDocumentKind.SKILL))
        assertEquals(13, summary?.syncedSkills)
        assertEquals("BSD wc pads its number", 1, summary?.count(AgentDocumentKind.SUBAGENT))
        assertEquals(27, summary?.count(AgentDocumentKind.MEMORY))
        assertNull(summary?.installedPlugins)
        val settings = AgentClaudeSettings(settings = summary?.settings ?: ByteArray(0))
        assertEquals("sonnet", settings.model)
        assertEquals("acceptEdits", settings.permissionMode)
        assertNull(AgentSetupSummary.parse("xf-count skill 2\n"))

        val claude = AgentSetupSummary.command(AgentHome(kind = AgentKind.CLAUDE, path = "/home/dev/.claude", binaryInstalled = true))
        assertTrue(claude.contains("installed_plugins.json") && claude.contains("settings.json"))
        val codex = AgentSetupSummary.command(AgentHome(kind = AgentKind.CODEX, path = "/home/dev/.codex", binaryInstalled = true))
        assertTrue(codex.contains("config.toml") && !codex.contains("installed_plugins"))
        // The Swift test prints these; here they are checked against what it prints.
        assertEquals(CLAUDE_COMMAND, claude)
        assertEquals(CODEX_COMMAND, codex)
    }

    @Test
    fun theModelPickerKeepsTheRestOfSettings() {
        val file = """{"model": "default", "theme": "dark", "temperature": 0.1, "enabledPlugins": {"a@m": true}}""".toByteArray()
        val settings = AgentClaudeSettings(settings = file)
        assertNull("default is the same as not set", settings.selectedModel)
        assertEquals(listOf(null, "opus", "sonnet", "haiku", "fable", "opusplan"), settings.offeredModels)
        assertEquals(mapOf("a@m" to true), settings.enabledPlugins)

        val opus = AgentClaudeSettings.applying("opus", file)
        val text = text(opus)
        assertTrue(text, text.contains("\"model\": \"opus\""))
        assertTrue(text, text.contains("\"temperature\": 0.1,"))
        assertTrue(text, text.contains("\"theme\": \"dark\""))
        val cleared = AgentClaudeSettings.applying(null, opus)
        assertNull(AgentClaudeSettings(settings = cleared).model)

        val custom = AgentClaudeSettings(settings = """{"model": "claude-opus-5-5"}""".toByteArray())
        assertEquals("claude-opus-5-5", custom.offeredModels.last())

        val off = AgentClaudeSettings.applyingPlugin("a@m", false, file)
        assertEquals(mapOf("a@m" to false), AgentClaudeSettings(settings = off).enabledPlugins)
        val added = AgentClaudeSettings.applyingPlugin("b@m", true, ByteArray(0))
        assertEquals(mapOf("b@m" to true), AgentClaudeSettings(settings = added).enabledPlugins)
    }

    @Test
    fun installedPluginsAreReadFromTheirRecord() {
        val record = """{"version": 2, "plugins": {"cloudflare@claude-plugins-official": [{"scope": "user"}], "a@local": []}}""".toByteArray()
        assertEquals(listOf("a@local", "cloudflare@claude-plugins-official"), AgentPlugins.installed(record))
        assertEquals("cloudflare", AgentPlugins.split("cloudflare@claude-plugins-official").first)
        assertEquals("claude-plugins-official", AgentPlugins.split("cloudflare@claude-plugins-official").second)
        assertNull(AgentPlugins.split("plain").second)
        assertEquals(emptyList<String>(), AgentPlugins.installed("not json".toByteArray()))
    }

    @Test
    fun codexConfigEditsOnlyTopLevelKeys() {
        val config = """
            # My Codex setup
            model = "gpt-5.2-codex"
            approval_policy = 'on-request' # ask first

            [profiles.fast]
            model = "gpt-5.2-mini"

            [mcp_servers.docs]
            command = "npx"
        """.trimIndent()
        assertEquals("gpt-5.2-codex", CodexConfigToml.value("model", config))
        assertEquals("on-request", CodexConfigToml.value("approval_policy", config))
        assertNull(CodexConfigToml.value("sandbox_mode", config))
        assertNull("Keys inside a table are not top level", CodexConfigToml.value("command", config))

        val sandbox = CodexConfigToml.setting("sandbox_mode", "workspace-write", config)
        assertTrue(
            sandbox,
            sandbox.contains("approval_policy = 'on-request' # ask first\nsandbox_mode = \"workspace-write\"\n\n[profiles.fast]\nmodel = \"gpt-5.2-mini\""),
        )
        val model = CodexConfigToml.setting("model", "gpt-5.2", sandbox)
        assertTrue(model.contains("model = \"gpt-5.2\"\n"))
        assertTrue("A profile's model is left alone", model.contains("[profiles.fast]\nmodel = \"gpt-5.2-mini\""))
        val cleared = CodexConfigToml.setting("approval_policy", null, model)
        assertFalse(cleared.contains("approval_policy"))
        assertTrue(cleared.contains("# My Codex setup\n"))

        assertEquals("model = \"gpt-5.2\"\n", CodexConfigToml.setting("model", "gpt-5.2", ""))
        assertEquals(
            "model = \"a\\\"b\"\n[tui]\nnotifications = true\n",
            CodexConfigToml.setting("model", "a\"b", "[tui]\nnotifications = true\n"),
        )
        assertNull("model_provider is not model", CodexConfigToml.value("model", "model_provider = \"x\"\n"))
        assertEquals("x", CodexConfigToml.value("model_provider", "model_provider = \"x\"\n"))
    }

    @Test
    fun codexSettingsSetAnotherWayAreLeftToTheFile() {
        assertTrue("missing: the form may add it", CodexConfigToml.editable("approval_policy", "model = \"x\"\n"))
        assertTrue(CodexConfigToml.editable("approval_policy", "approval_policy = \"never\"\n"))
        assertFalse(CodexConfigToml.editable("approval_policy", "approval_policy = { granular = { rules = true } }\n"))
        assertFalse(CodexConfigToml.editable("approval_policy", "model = \"x\"\n\n[approval_policy.granular]\nrules = true\n"))
        assertFalse("default_permissions wins", CodexConfigToml.editable("sandbox_mode", "default_permissions = \":workspace\"\n"))
        assertTrue(CodexConfigToml.editable("sandbox_mode", "[sandbox_workspace_write]\nnetwork_access = true\n"))
        assertEquals("untrusted stops Codex from loading", listOf("on-request", "never"), CodexConfigToml.APPROVAL_POLICIES)

        val summary = AgentSetupSummary.parse("xf-count skill 1\nxf-override\nxf-none settings\nxf-done\n")
        assertEquals(true, summary?.codexOverride)
    }

    // Kotlin only. Every expectation below is what the Swift original gives for the same input.

    private val permissionSettings = """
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

    @Test
    fun settingsAreWrittenByTheSameWriterAsPermissions() {
        val expected = """
            {
              "hooks": {
                "SessionStart": [
                  {
                    "hooks": [
                      {
                        "command": "bash '/home/dev/.claude/hooks/herdr-agent-state.sh' session",
                        "type": "command"
                      }
                    ]
                  }
                ]
              },
              "model": "sonnet",
              "permissions": {
                "additionalDirectories": [
                  "../shared"
                ],
                "allow": [
                  "Bash(swift test:*)",
                  "Bash(git log:*)"
                ],
                "defaultMode": "default",
                "deny": [
                  "Read(./.env)"
                ]
              }
            }
        """.trimIndent() + "\n"
        assertEquals(expected, text(AgentClaudeSettings.applying("sonnet", permissionSettings)))
        val plugin = text(AgentClaudeSettings.applyingPlugin("cloudflare@claude-plugins-official", true, permissionSettings))
        assertTrue(plugin, plugin.startsWith("{\n  \"enabledPlugins\": {\n    \"cloudflare@claude-plugins-official\": true\n  },\n  \"hooks\": {\n"))
        val saved = AgentPermissions(settings = permissionSettings).applying(to = permissionSettings)
        assertEquals("Either form saving the file gives the same text", text(saved), text(AgentClaudeSettings.applying("opus", saved)))
    }

    @Test
    fun aPluginSwitchReadsOneAndZeroAsFoundationDoes() {
        val settings = AgentClaudeSettings(settings = """{"enabledPlugins": {"one": 1, "zero": 0, "two": 2, "s": "true", "t": true}}""".toByteArray())
        assertEquals(mapOf("one" to true, "zero" to false, "t" to true), settings.enabledPlugins)
        assertEquals(AgentClaudeSettings(), AgentClaudeSettings(settings = " \n".toByteArray()))
        assertThrows(IOException::class.java) { AgentClaudeSettings(settings = "[1]".toByteArray()) }
        assertThrows(IOException::class.java) { AgentClaudeSettings.applying("opus", "{ not json".toByteArray()) }
        assertEquals(
            "{\n  \"enabledPlugins\": {\n    \"a\": true\n  }\n}\n",
            text(AgentClaudeSettings.applyingPlugin("a", true, """{"enabledPlugins": [1]}""".toByteArray())),
        )
    }

    @Test
    fun pluginsSortAndSplitAsOnIos() {
        val record = """{"plugins": {"z@m": [], "a@local": [], "A@b": [], "item10@x": [], "item2@x": []}}""".toByteArray()
        assertEquals(listOf("A@b", "a@local", "item2@x", "item10@x", "z@m"), AgentPlugins.installed(record))
        assertEquals("@lead" to null, AgentPlugins.split("@lead"))
        assertEquals("a@b" to "c", AgentPlugins.split("a@b@c"))
        assertEquals("a" to "", AgentPlugins.split("a@"))
    }

    @Test
    fun codexKeysAreMatchedAsSwiftMatchesThem() {
        assertEquals("tight", CodexConfigToml.value("model", "model=\"tight\""))
        assertEquals("tabs", CodexConfigToml.value("model", "model\t =\t 'tabs' # c\n"))
        assertNull("Not a key line: the = has a mark on it", CodexConfigToml.value("model", "model =\u0338 'x'\n"))
        assertNull(CodexConfigToml.value("model", "model = \"bad \\x41\"\n"))
        assertEquals("é\uD83D\uDE00", CodexConfigToml.value("model", "model = \"\\u00e9\\U0001F600\"\n"))
        assertEquals("model = \"x\"\r\n[t]\r\n", CodexConfigToml.setting("model", "x", "[t]\r\n"))
        assertEquals("model = \"\\u0001\"\n", CodexConfigToml.setting("model", "\u0001", "\n"))
    }

    @Test
    fun summaryEdgesMatchIos() {
        val summary = AgentSetupSummary.parse("xf-count skill +3\nxf-count rule 1 2\nxf-count memory x\nxf-count bogus 4\nxf-count  skill  5  \nxf-done")
        assertEquals(mapOf(AgentDocumentKind.SKILL to 5), summary?.counts)
        // The file comes back as written, its own last line break included.
        assertEquals("{\"a\":1}\n", AgentSetupSummary.parse("xf-file settings\n{\"a\":1}\n\nxf-file-end\nxf-done\n")?.settings?.let(::text))
        assertEquals(AgentSetupSummary(), AgentSetupSummary.parse("xf-done"))
        assertEquals(
            AgentSetupSummary(settings = "x".toByteArray()),
            AgentSetupSummary.parse("xf-file settings\nx\nxf-file-end\nxf-done"),
        )
    }

    private companion object {
        const val CLAUDE_COMMAND =
            $$"""exec /bin/sh -c 'r='\''/home/dev/.claude'\''; c() { n=0; for f in "$@"; do [ -f "$f" ] && n=$((n+1)); done; echo $n; }; echo "xf-count skill $(c "$r"/skills/*/SKILL.md)"; echo "xf-count synced $(c "$r"/skills/synced/*/*/SKILL.md)"; echo "xf-count subagent $(find "$r"/agents -type f -name '\''*.md'\'' 2>/dev/null | wc -l)"; echo "xf-count command $(find "$r"/commands -type f -name '\''*.md'\'' 2>/dev/null | wc -l)"; echo "xf-count rule $(find "$r"/rules -type f -name '\''*.md'\'' 2>/dev/null | wc -l)"; m=0; for f in "$r"/projects/*/memory/*.md; do [ -f "$f" ] || continue; case "$f" in */MEMORY.md) ;; *) m=$((m+1)) ;; esac; done; echo "xf-count memory $m"; if [ -f "$r"/settings.json ]; then echo "xf-file settings"; head -c 262144 "$r"/settings.json; echo; echo xf-file-end; else echo "xf-none settings"; fi; if [ -f "$r"/plugins/installed_plugins.json ]; then echo "xf-file plugins"; head -c 262144 "$r"/plugins/installed_plugins.json; echo; echo xf-file-end; else echo "xf-none plugins"; fi; echo xf-done'"""
        const val CODEX_COMMAND =
            $$"""exec /bin/sh -c 'r='\''/home/dev/.codex'\''; c() { n=0; for f in "$@"; do [ -f "$f" ] && n=$((n+1)); done; echo $n; }; echo "xf-count skill $(c "$r"/skills/*/SKILL.md)"; [ -s "$r"/AGENTS.override.md ] && echo xf-override; echo "xf-count memory $(find "$r"/memories -type f -name '\''*.md'\'' 2>/dev/null | wc -l)"; if [ -f "$r"/config.toml ]; then echo "xf-file settings"; head -c 262144 "$r"/config.toml; echo; echo xf-file-end; else echo "xf-none settings"; fi; for f in "$r"/plugins/cache/*/*/*/.codex-plugin/plugin.json; do [ -f "$f" ] || continue; echo "xf-plugin $f"; head -c 32768 "$f"; echo; echo xf-plugin-end; done; echo xf-done'"""
    }
}
