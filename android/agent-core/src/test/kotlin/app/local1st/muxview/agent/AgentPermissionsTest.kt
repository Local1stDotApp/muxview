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
        // A value that happens to look like a separator is left alone. (The Swift checks
        // this on the helper that rewrites Foundation's `"key" : value`; the port writes
        // `"key": value` itself, so the same line goes through a save here.)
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
        assertEquals("{\n\n}\n", text(permissions.applying(to = "\n".toByteArray())))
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

    // Kotlin only: the reader and writer that stand in for Foundation's JSONSerialization.
    // Every expected text below is what the Swift original writes for the same file.

    private fun resaved(file: String): String = text(AgentPermissions(settings = file.toByteArray()).applying(to = file.toByteArray()))

    @Test
    fun aSavedFileIsLaidOutAsOnIos() {
        val permissions = AgentPermissions(
            mode = "acceptEdits",
            allow = listOf("Bash(swift test:*)", "Bash(git log:*)", "Bash(npm run lint)"),
        )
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
              "model": "opus",
              "permissions": {
                "additionalDirectories": [
                  "../shared"
                ],
                "allow": [
                  "Bash(swift test:*)",
                  "Bash(git log:*)",
                  "Bash(npm run lint)"
                ],
                "defaultMode": "acceptEdits"
              }
            }
        """.trimIndent() + "\n"
        assertEquals(expected, text(permissions.applying(to = settings)))
    }

    @Test
    fun emptyObjectsAndListsKeepFoundationsBlankLine() {
        assertEquals(
            listOf(
                "{",
                "  \"a\": {",
                "",
                "  },",
                "  \"b\": [",
                "",
                "  ],",
                "  \"c\": {",
                "    \"d\": {",
                "",
                "    },",
                "    \"e\": [",
                "",
                "    ]",
                "  },",
                "  \"f\": [",
                "    [",
                "",
                "    ],",
                "    {",
                "",
                "    }",
                "  ]",
                "}",
                "",
            ).joinToString("\n"),
            resaved("""{"a":{},"b":[],"c":{"d":{},"e":[]},"f":[[],{}]}"""),
        )
        // The form's own empty lists and an emptied block are left out instead.
        assertEquals("{\n  \"permissions\": {\n    \"other\": {\n\n    }\n  }\n}\n", resaved("""{"permissions":{"allow":[],"deny":[],"other":{}}}"""))
        assertEquals("{\n\n}\n", resaved("""{"permissions":{}}"""))
        assertEquals("{\n  \"a\": 1\n}\n", resaved("""{"permissions":"oops","a":1}"""))
    }

    @Test
    fun keysSortAsFoundationSortsThem() {
        val file = """{"b":1,"A":2,"a":3,"B":4,"item10":1,"item2":2,"Item2":3,"z":0,"_x":1,"${'$'}schema":"s","Z":1,"aa":1,"AA":2,"a1":1,"a01":2,"a001":3,"10":1,"9":2,"a b":1,"a-b":1,"a_b":2,"aB":1,"ab":2,"Ab":3,"AB":4,"http_proxy":1,"HTTPS_PROXY":2,"HTTP_PROXY":4,"PATH":3,"PreToolUse":1,"PostToolUse":2,"a.b":1,"a/b":1,"":0}"""
        val keys = resaved(file).lines().filter { it.startsWith("  \"") }.map { it.substring(3, it.lastIndexOf("\": ")) }
        assertEquals(
            listOf(
                "", "_x", "\$schema", "9", "10", "a", "A", "a b", "a_b", "a-b", "a.b", "a/b", "a1", "a01", "a001",
                "aa", "AA", "ab", "aB", "Ab", "AB", "b", "B", "http_proxy", "HTTP_PROXY", "HTTPS_PROXY",
                "item2", "Item2", "item10", "PATH", "PostToolUse", "PreToolUse", "z", "Z",
            ),
            keys,
        )
        // Nested objects are sorted the same way.
        val env = resaved("""{"env":{"HTTPS_PROXY":"x","HTTP_PROXY":"y","NO_PROXY":"z","no_proxy":"w","A1":"1","A_1":"2","A-1":"3"}}""")
        assertEquals(
            listOf("A_1", "A-1", "A1", "HTTP_PROXY", "HTTPS_PROXY", "no_proxy", "NO_PROXY"),
            env.lines().filter { it.startsWith("    \"") }.map { it.substring(5, it.lastIndexOf("\": ")) },
        )
    }

    @Test
    fun numbersAndOtherValuesAreCarriedThroughAsWritten() {
        assertEquals(
            listOf(
                "{",
                "  \"a\": 10,",
                "  \"big\": 18446744073709551615,",
                "  \"c\": 1.5,",
                "  \"e\": 0,",
                "  \"e2\": 0.30000000000000004,",
                "  \"h\": 123456789.123456789,",
                "  \"m\": true,",
                "  \"n\": false,",
                "  \"neg\": -9223372036854775808,",
                "  \"o\": null,",
                "  \"p\": 100000000000000000000000,",
                "  \"q\": -7",
                "}",
                "",
            ).joinToString("\n"),
            resaved("""{"a":10,"c":1.5,"e":0,"m":true,"n":false,"o":null,"p":100000000000000000000000,"q":-7,"big":18446744073709551615,"neg":-9223372036854775808,"h":123456789.123456789,"e2":0.30000000000000004}"""),
        )
        // Foundation would respell these (0.10000000000000001, 100000, 10); the port leaves a number alone.
        assertEquals("{\n  \"a\": 0.1,\n  \"b\": 1e5,\n  \"c\": 10.0\n}\n", resaved("""{"a":0.1,"b":1e5,"c":10.0}"""))
    }

    @Test
    fun textIsEscapedAsFoundationEscapesIt() {
        val file = "{\"a\":\"sl/ash \\/ q\\\" bs\\\\ nl\\n tab\\t cr\\r bs\\b ff\\f u1\\u0001 del\\u007f ls\\u2028 e\\u00e9 emoji\\ud83d\\ude00 raw😀 中 <>&' x1f\\u001f nul\\u0000\",\"k/ey\\n\":1}"
        assertEquals(
            "{\n  \"a\": \"sl/ash / q\\\" bs\\\\ nl\\n tab\\t cr\\r bs\\b ff\\f u1\\u0001 del\u007F ls  eé emoji😀 raw😀 中 <>&' x1f\\u001f nul\\u0000\",\n  \"k/ey\\n\": 1\n}\n",
            resaved(file),
        )
        val rule = "it's \"q\" \\ / é\n"
        val saved = AgentPermissions(deny = listOf(rule)).applying(to = ByteArray(0))
        assertEquals("{\n  \"permissions\": {\n    \"deny\": [\n      \"it's \\\"q\\\" \\\\ / é\\n\"\n    ]\n  }\n}\n", text(saved))
        assertEquals(listOf(rule), AgentPermissions(settings = saved).deny)
    }

    @Test
    fun whatFoundationReadsIsReadTheSameWay() {
        // The first of a repeated key wins.
        assertEquals("{\n  \"a\": 1,\n  \"b\": {\n    \"x\": 1\n  },\n  \"n\": null\n}\n", resaved("""{"a":1,"a":2,"b":{"x":1},"b":{"y":2},"n":null,"n":1}"""))
        // One comma before a closing bracket passes.
        assertEquals("{\n  \"a\": [\n    1,\n    2\n  ]\n}\n", resaved("""{"a":[1,2,],}"""))
        // A byte order mark is read and not written back.
        assertEquals("{\n  \"a\": 1\n}\n", resaved("﻿{\"a\":1}"))
        assertEquals("{\n  \"a\": 1\n}\n", resaved(" \n\t{ \"a\" : 1 }\n "))
        assertEquals("{\n\n}\n", resaved(" \t\r\n"))
        // Values of the wrong type are not rules.
        val odd = AgentPermissions(settings = """{"permissions":{"defaultMode":5,"allow":"x","deny":[1,"a",null,"b",["c"]]}}""".toByteArray())
        assertEquals(AgentPermissions(mode = null, allow = emptyList(), deny = listOf("a", "b")), odd)
    }

    @Test
    fun aFileFoundationRefusesIsRefused() {
        val broken = listOf(
            """{"a":1} x""", "{\"a\":\"x\ty\"}", """{"a":"\ud83d"}""", """{"a":"\ude00"}""", """{"a":"\ud83dA"}""",
            """{"a":01}""", """{"a":-01}""", """{"a":1.}""", """{"a":+1}""", """{"a":.5}""", """{"a":-}""", """{"a":1e}""",
            """{"a":True}""", """{,}""", """{"a":1,,}""", """{"a":[,]}""", """{,"a":1}""", """{'a':1}""", """{"a":1 /* c */}""",
            "{\u000C\"a\":1}", "{ \"a\":1}", """{"a":"\U0041"}""", """{a:1}""", """{"a" 1}""", """{"a":1 "b":2}""",
            """{"a":[1 2]}""", "{\"a\":1}\u0000", """{"a":"x""", """{"a":""", """{"a":"\u12"}""", """{"a":"\x"}""",
            """{"a":tru}""", """{"a":nulll}""", """{"a":[1,2""", """{"a":{"b":1}""", "5", "\"s\"", "null", "[]", """[{"permissions":{}}]""",
        )
        for (file in broken) {
            assertThrows(file, IOException::class.java) { AgentPermissions(settings = file.toByteArray()) }
            assertThrows(file, IOException::class.java) { AgentPermissions().applying(to = file.toByteArray()) }
        }
        // Bytes that are not UTF-8 must not come back as replacement characters.
        val notUtf8 = byteArrayOf(0x7B, 0x22, 0x61, 0x22, 0x3A, 0x22, 0xFF.toByte(), 0x22, 0x7D)
        assertThrows(IOException::class.java) { AgentPermissions().applying(to = notUtf8) }
    }
}
