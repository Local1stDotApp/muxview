package app.local1st.muxview.agent

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import kotlin.io.path.createTempDirectory

/** The samples in spec/completion/cases.json, which iOS runs too, and the generated lists. */
class AgentCompletionTest {
    private val spec: File by lazy {
        var dir: File? = File(System.getProperty("user.dir")).absoluteFile
        // Muxview's root: muxview/ inside XFiles, or the repository itself.
        while (dir != null && !File(dir, "spec/completion/cases.json").isFile) dir = dir.parentFile
        File(requireNotNull(dir) { "spec/completion not found above the test's folder" }, "spec/completion")
    }

    private val cases: JsonVal by lazy { Json.parse(File(spec, "cases.json").readText()) }

    private fun kind(name: String): AgentKind = when (name) {
        "claude" -> AgentKind.CLAUDE
        "codex" -> AgentKind.CODEX
        "grok" -> AgentKind.GROK
        "agy" -> AgentKind.AGY
        else -> error("unknown agent $name")
    }

    private fun token(value: JsonVal?): AgentCompletionToken? {
        val parts = value?.arr()?.takeIf { it.isNotEmpty() } ?: return null
        val kind = if (parts[0].str() == "command") AgentCompletionKind.COMMAND else AgentCompletionKind.FILE
        return AgentCompletionToken(kind, parts[1].long().toInt(), parts[2].long().toInt(), parts[3].str())
    }

    private fun source(tag: String): AgentCommandSource = when (tag) {
        "user" -> AgentCommandSource.USER
        "project" -> AgentCommandSource.PROJECT
        "builtIn" -> AgentCommandSource.BUILT_IN
        else -> AgentCommandSource.PLUGIN
    }

    @Test
    fun tokens() {
        for (sample in cases["tokens"]!!.arr()) {
            val text = sample["text"]!!.str()
            val cursor = sample["cursor"]!!.long().toInt()
            assertEquals("$text @ $cursor", token(sample["token"]), AgentCompletion.token(text, cursor))
        }
    }

    @Test
    fun commands() {
        for (sample in cases["commands"]!!.arr()) {
            val kind = kind(sample["agent"]!!.str())
            val custom = sample["custom"]?.arr().orEmpty().map { row ->
                val r = row.arr()
                AgentCommand(r[0].str(), r[1].str(), source = source(r[2].str()))
            }
            val query = sample["query"]!!.str()
            val items = AgentCompletion.commandItems(AgentCompletion.merged(kind, custom), query, kind)
            val labels = items.map { it.label }
            val name = "${sample["agent"]!!.str()} /$query"
            sample["all"]?.let { all -> assertEquals(name, all.arr().map { it.str() }, labels) }
            sample["first"]?.let { first ->
                val wanted = first.arr().map { it.str() }
                assertEquals(name, wanted, labels.take(wanted.size))
            }
            sample["hints"]?.obj()?.forEach { (label, hint) ->
                assertEquals("$name $label", hint.str(), items.first { it.label == label }.hint)
            }
            for (item in items) assertTrue(name, item.insert.startsWith("/") && item.insert.endsWith(" "))
        }
    }

    @Test
    fun files() {
        for (sample in cases["files"]!!.arr()) {
            val kind = kind(sample["agent"]!!.str())
            val paths = sample["paths"]!!.arr().map { it.str() }
            val query = sample["query"]!!.str()
            val got = AgentCompletion.fileItems(paths, query, kind).map { listOf(it.label, it.insert) }
            val name = "${sample["agent"]!!.str()} @$query"
            sample["all"]?.let { all -> assertEquals(name, all.arr().map { p -> p.arr().map { it.str() } }, got) }
            sample["first"]?.let { first ->
                val wanted = first.arr().map { p -> p.arr().map { it.str() } }
                assertEquals(name, wanted, got.take(wanted.size))
            }
        }
    }

    @Test
    fun apply() {
        for (sample in cases["apply"]!!.arr()) {
            val token = token(sample["token"])!!
            val insert = sample["insert"]!!.str()
            val kind = if (token.kind == AgentCompletionKind.COMMAND) AgentCompletionItem.Kind.COMMAND else AgentCompletionItem.Kind.FILE
            val edit = AgentCompletion.apply(sample["text"]!!.str(), token, AgentCompletionItem(insert.trim(), "", insert, kind))
            assertEquals(sample["text"]!!.str(), AgentCompletionEdit(sample["result"]!!.str(), sample["cursor"]!!.long().toInt()), edit)
        }
    }

    @Test
    fun patterns() {
        for (pair in cases["patterns"]!!.arr()) {
            val (query, pattern) = pair.arr().map { it.str() }
            assertEquals(query, pattern, AgentFileSearch.pattern(query))
        }
    }

    @Test
    fun narrowed() {
        for (sample in cases["narrowed"]!!.arr()) {
            val name = sample["name"]!!.str()
            val paths = sample["paths"]!!.arr().map { it.str() }
            val want = sample["narrowed"]!!.let { if (it is JsonVal.Null) null else it.arr().map { path -> path.str() } }
            assertEquals(name, want, AgentFileSearch.narrowed(sample["listedFor"]!!.str(), paths, sample["query"]!!.str()))
        }
        // A listing the server cut short may lack what the longer word wants.
        assertEquals(null, AgentFileSearch.narrowed("a", List(AgentFileSearch.MOST) { "a$it" }, "ab"))
    }

    @Test
    fun suggestions() {
        for (sample in cases["suggestions"]!!.arr()) {
            val name = sample["name"]!!.str()
            val box = ClaudeInputBox.parse(sample["screen"]!!.arr().joinToString("\n") { it.str() })
            assertEquals(name, sample["suggestion"]?.takeIf { it !is JsonVal.Null }?.str(), box?.suggestion)
            assertEquals(name, sample["text"]?.str() ?: "", box?.text)
        }
    }

    @Test
    fun customCommands() {
        for (sample in cases["customCommands"]!!.arr()) {
            val home = AgentHome(kind(sample["agent"]!!.str()), sample["home"]!!.str(), true)
            val cwd = sample["cwd"]?.str()
            val output = sample["output"]!!.arr().joinToString("\n") { it.str() }
            val got = AgentCommandFiles.parse(output, home, cwd)
            val wanted = sample["commands"]
            if (wanted == null || wanted is JsonVal.Null) {
                assertNull(got)
                continue
            }
            val rows = got!!.map { listOf(it.name, it.description, it.plugin ?: it.source.tag(), it.hint) }
            val expected = wanted.arr().map { r -> r.arr().map { v -> if (v is JsonVal.Null) null else v.str() } }
            assertEquals(expected, rows)
        }
    }

    private fun AgentCommandSource.tag(): String = when (this) {
        AgentCommandSource.USER -> "user"
        AgentCommandSource.PROJECT -> "project"
        AgentCommandSource.BUILT_IN -> "builtIn"
        AgentCommandSource.PLUGIN -> "plugin"
    }

    /** The compiled lists are commands.json's (run spec/completion/generate.py). */
    @Test
    fun compiledListsMatchTheJson() {
        val json = Json.parse(File(spec, "commands.json").readText())
        for ((name, kind) in listOf("claude" to AgentKind.CLAUDE, "codex" to AgentKind.CODEX, "grok" to AgentKind.GROK, "agy" to AgentKind.AGY)) {
            val wanted = json[name]!!["commands"]!!.arr().map { c ->
                AgentCommand(
                    c["name"]!!.str(),
                    c["description"]!!.str(),
                    hint = c["hint"]?.str(),
                    aliases = c["aliases"]?.arr()?.map { it.str() }.orEmpty(),
                )
            }
            assertEquals(name, wanted, AgentCompletion.builtIn(kind))
        }
    }

    @Test
    fun customCommandsReachEveryRoot() {
        val claude = AgentCommandFiles.roots(AgentHome(AgentKind.CLAUDE, "/home/dev/.claude", true), "/home/dev/code/atlas").map { it.path }
        assertEquals(
            listOf(
                "/home/dev/code/atlas/.claude/commands",
                "/home/dev/code/atlas/.claude/skills",
                "/home/dev/.claude/commands",
                "/home/dev/.claude/skills",
            ),
            claude,
        )
        val grok = AgentCommandFiles.roots(AgentHome(AgentKind.GROK, "/home/dev/.grok", true), null).map { it.path }
        assertEquals(
            listOf("/home/dev/.grok/commands", "/home/dev/.grok/skills", "/home/dev/.claude/commands", "/home/dev/.claude/skills", "/home/dev/.agents/skills"),
            grok,
        )
        assertNull(AgentCommandFiles.listCommand(AgentHome(AgentKind.CODEX, "/home/dev/.codex", true), "/home/dev/code"))
        // A session in the home folder reads the person's files as theirs.
        val nested = AgentCommandFiles.roots(AgentHome(AgentKind.CLAUDE, "/home/dev/.claude", true), "/home/dev")
        assertEquals(listOf(AgentCommandSource.USER, AgentCommandSource.USER), nested.map { it.source })
    }

    @Test
    fun nearScoreFollowsTheFuzzySearch() {
        assertEquals(0.0, AgentCompletion.nearScore("mod", "model")!!, 1e-9)
        assertEquals(0.05, AgentCompletion.nearScore("rev", "ultrareview")!!, 1e-9)
        assertEquals(0.2, AgentCompletion.nearScore("stats", "status")!!, 1e-9)
        assertNull(AgentCompletion.nearScore("mdl", "model"))
        assertNull(AgentCompletion.nearScore("xyz", "model"))
    }

    @Test
    fun fileSearchParsesToTheEndMarker() {
        assertEquals(listOf("a.md", "src/b.ts"), AgentFileSearch.parse("a.md\nsrc/b.ts\nxf-done\n"))
        assertNull(AgentFileSearch.parse("a.md\n"))
    }

    /** The scripts are the same on iOS (cases.json holds what both print). */
    @Test
    fun scriptsMatchTheSamples() {
        val scripts = cases["scripts"]!!
        val files = scripts["fileSearch"]!!
        for (sample in files.arr()) {
            assertEquals(
                sample["command"]!!.str(),
                AgentFileSearch.command(sample["cwd"]!!.str(), sample["query"]!!.str()),
            )
        }
        val commands = scripts["commandFiles"]!!
        for (sample in commands.arr()) {
            val home = AgentHome(kind(sample["agent"]!!.str()), sample["home"]!!.str(), true)
            assertEquals(sample["command"]!!.str(), AgentCommandFiles.listCommand(home, sample["cwd"]?.str()))
        }
    }

    // ---- The scripts, run here by /bin/sh on made-up folders ----

    private fun sh(command: String): String {
        val process = ProcessBuilder("/bin/sh", "-c", command).redirectErrorStream(false).start()
        val out = process.inputStream.readBytes().toString(Charsets.UTF_8)
        process.waitFor()
        return out
    }

    private fun write(file: File, text: String) {
        file.parentFile.mkdirs()
        file.writeText(text)
    }

    @Test
    fun fileSearchRunsInAFolder() {
        val dir = createTempDirectory("muxview-files").toFile()
        try {
            write(File(dir, "src/components/Button.tsx"), "x")
            write(File(dir, "src/main.ts"), "x")
            write(File(dir, "README.md"), "x")
            write(File(dir, ".hidden/notes.md"), "x")
            write(File(dir, "it's here.txt"), "x")
            val top = AgentFileSearch.parse(sh(AgentFileSearch.command(dir.path, "")))!!
            assertEquals(setOf(".hidden/", "README.md", "it's here.txt", "src/"), top.toSet())
            val found = AgentFileSearch.parse(sh(AgentFileSearch.command(dir.path, "btn")))!!
            assertEquals(listOf("src/components/Button.tsx"), found)
            assertEquals(listOf("it's here.txt"), AgentFileSearch.parse(sh(AgentFileSearch.command(dir.path, "t's"))))
            val items = AgentCompletion.fileItems(AgentFileSearch.parse(sh(AgentFileSearch.command(dir.path, "src/")))!!, "src/", AgentKind.CLAUDE)
            assertEquals(listOf("src/components/", "src/main.ts", "src/components/Button.tsx"), items.map { it.label })
            // A folder that is gone lists nothing, and still ends.
            assertEquals(emptyList<String>(), AgentFileSearch.parse(sh(AgentFileSearch.command(dir.path + "/gone", "a"))))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun fileSearchKeepsToGitsList() {
        if (sh("command -v git").isBlank()) return
        val dir = createTempDirectory("muxview-git").toFile()
        try {
            write(File(dir, ".gitignore"), "build/\n")
            write(File(dir, "build/out.js"), "x")
            write(File(dir, "lib/tool.js"), "x")
            sh("cd '${dir.path}' && git init -q . && git add lib/tool.js .gitignore")
            write(File(dir, "lib/new.js"), "x")
            val found = AgentFileSearch.parse(sh(AgentFileSearch.command(dir.path, "js")))!!
            assertEquals(setOf("lib/tool.js", "lib/new.js"), found.toSet())
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun commandFilesRunInAHome() {
        val root = createTempDirectory("muxview-home").toFile()
        try {
            val home = File(root, ".claude")
            val project = File(root, "code/atlas")
            write(File(project, ".claude/commands/deploy.md"), "---\ndescription: Deploy the site\nargument-hint: [env]\n---\n\nDeploy to \$1\n")
            write(File(home, "commands/frontend/component.md"), "---\ndescription: Make a component\n---\nMake it.\n")
            write(File(home, "commands/plain.md"), "# Explain the build\n\nMore words.\n")
            write(File(home, "skills/notes-helper/SKILL.md"), "---\nname: notes-helper\ndescription: Keep notes tidy\n---\nBody\n")
            write(File(home, "skills/hidden/SKILL.md"), "---\nname: hidden\ndescription: Only for the model\nuser-invocable: false\n---\nBody\n")
            write(File(home, "skills/synced/acct/shared/SKILL.md"), "---\nname: shared\ndescription: From the account\n---\n")
            val plugin = File(home, "plugins/cache/demo-market/tiles/1.0.0")
            write(File(plugin, "skills/tile-cache/SKILL.md"), "---\nname: tile-cache\ndescription: Tune the tile cache\n---\n")
            write(File(plugin, "commands/tiles-help.md"), "---\ndescription: Tile help\n---\n")
            val quiet = File(home, "plugins/cache/demo-market/quiet/2.0.0")
            write(File(quiet, "commands/hush.md"), "---\ndescription: Should not show\n---\n")
            write(
                File(home, "plugins/installed_plugins.json"),
                "{\n  \"version\": 2,\n  \"plugins\": {\n    \"tiles@demo-market\": [\n      {\n        \"scope\": \"user\",\n        \"installPath\": \"${plugin.path}\"\n      }\n    ],\n" +
                    "    \"quiet@demo-market\": [\n      {\n        \"installPath\": \"${quiet.path}\"\n      }\n    ]\n  }\n}\n",
            )
            write(File(home, "settings.json"), "{\n  \"enabledPlugins\": { \"tiles@demo-market\": true, \"quiet@demo-market\": false }\n}\n")
            val agent = AgentHome(AgentKind.CLAUDE, home.path, true)
            val listed = AgentCommandFiles.parse(sh(AgentCommandFiles.listCommand(agent, project.path)!!), agent, project.path)!!
            assertEquals(
                listOf(
                    listOf("deploy", "Deploy the site", "project", "[env]"),
                    listOf("frontend:component", "Make a component", "user", null),
                    listOf("plain", "Explain the build", "user", null),
                    listOf("notes-helper", "Keep notes tidy", "user", null),
                    listOf("shared", "From the account", "user", null),
                    listOf("tiles:tiles-help", "Tile help", "tiles", null),
                    listOf("tiles:tile-cache", "Tune the tile cache", "tiles", null),
                ),
                listed.map { listOf(it.name, it.description, it.plugin ?: it.source.tag(), it.hint) },
            )
            val merged = AgentCompletion.merged(AgentKind.CLAUDE, listed)
            assertEquals("/deploy", AgentCompletion.commandItems(merged, "dep", AgentKind.CLAUDE).first().label)
            assertEquals("project", AgentCompletion.commandItems(merged, "dep", AgentKind.CLAUDE).first().tag)
        } finally {
            root.deleteRecursively()
        }
    }
}
