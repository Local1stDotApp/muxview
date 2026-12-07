package app.local1st.muxview.agent

import java.io.IOException

/**
 * Completion in the message box, as the CLIs complete what is typed into
 * their own: `/` at the start of a message offers the agent's commands, and
 * `@` before a word offers files and folders in the session's folder.
 * Mirrors `AgentCompletion` on iOS; spec/completion/cases.json holds the
 * samples both run.
 *
 * The CLI's own box is never typed into to ask it: the person's half-typed
 * words would show at the desk, and every key would cost a round trip. The
 * candidates come from where the CLI takes them: its built-in list
 * (spec/completion/commands.json) and the files on the server.
 *
 * Positions are UTF-16 offsets, as Android's text fields, iOS's `NSRange`
 * and the web page count them.
 */
object AgentCompletion {
    /** The most rows a list shows; a longer word narrows it. */
    const val LIMIT = 50

    /**
     * The word at [cursor] that would complete, or null. A command is the
     * first word of a message that starts with `/`, while the cursor is in
     * it; a file is a word that starts with `@`, from just after the `@`.
     */
    fun token(text: String, cursor: Int): AgentCompletionToken? {
        if (cursor < 0 || cursor > text.length) return null
        if (text.startsWith("/")) {
            val firstEnd = text.indexOfFirst { it.isWhitespace() }.let { if (it < 0) text.length else it }
            if (cursor in 1..firstEnd) {
                val query = text.substring(1, cursor)
                // `/usr/lib` is a path, not a command.
                if (!query.contains('/')) return AgentCompletionToken(AgentCompletionKind.COMMAND, 0, firstEnd, query)
            }
        }
        var start = cursor
        while (start > 0 && !text[start - 1].isWhitespace()) start--
        if (start < cursor && text[start] == '@') {
            var end = cursor
            while (end < text.length && !text[end].isWhitespace()) end++
            return AgentCompletionToken(AgentCompletionKind.FILE, start, end, text.substring(start + 1, cursor))
        }
        return null
    }

    /** The commands [kind]'s CLI offers by itself, in its menu's order. */
    fun builtIn(kind: AgentKind): List<AgentCommand> = when (kind) {
        AgentKind.CLAUDE -> AgentCommandList.claude
        AgentKind.CODEX -> AgentCommandList.codex
        AgentKind.GROK -> AgentCommandList.grok
        AgentKind.AGY -> AgentCommandList.agy
    }

    /**
     * The CLI's own commands, then those from files: the project's, the
     * person's, the plugins'. A name comes once, the first one found, as the
     * CLI runs one command per name.
     */
    fun merged(kind: AgentKind, custom: List<AgentCommand>): List<AgentCommand> {
        val seen = HashSet<String>()
        val order = listOf(AgentCommandSource.PROJECT, AgentCommandSource.USER, AgentCommandSource.PLUGIN)
        val files = custom.sortedBy { order.indexOf(it.source) }
        return (builtIn(kind) + files).filter { seen.add(it.name.lowercase()) }
    }

    /**
     * The commands that match [query] (the word after the `/`), best first,
     * ranked the way Claude Code 2.1.337 ranks its menu: the name itself, an
     * alias itself, then names that start with it (shorter first, so `mo`
     * puts `/model` before `/mobile`), aliases that do, near matches in a
     * name, its parts or its aliases (`stats` also finds `/status`), and last
     * the commands with a word in their description that starts with it.
     * Codex 0.172 keeps its menu's order and only takes names that start with
     * what is typed. Grok Build and the Antigravity CLI are ranked like
     * Claude Code, without the descriptions.
     */
    fun commandItems(commands: List<AgentCommand>, query: String, kind: AgentKind, limit: Int = LIMIT): List<AgentCompletionItem> {
        val q = query.trim().lowercase()
        if (q.isEmpty()) return commands.take(limit).map { item(it, null) }
        if (kind == AgentKind.CODEX) {
            return commands.filter { it.name.lowercase().startsWith(q) }.take(limit).map { item(it, null) }
        }
        val word = q.filter(::isWordChar)
        val ranked = ArrayList<Pair<List<Double>, AgentCompletionItem>>()
        commands.forEachIndexed { index, command ->
            val name = command.name.lowercase()
            val aliases = command.aliases.map { it.lowercase() }
            val parts = name.split(':', '_', '-').filter { it.isNotEmpty() }
            val keys = listOf(name) + (if (parts.size > 1) parts else emptyList()) + aliases
            val near = keys.mapNotNull { nearScore(q, it) }.minOrNull()
            var hits = 0
            if (near == null) {
                if (kind != AgentKind.CLAUDE || word.isEmpty()) return@forEachIndexed
                hits = descriptionHits(command.description, word)
                if (hits == 0) return@forEachIndexed
            }
            val prefixAlias = aliases.firstOrNull { it.startsWith(q) }
            val key = listOf(
                if (name == q) 0.0 else 1.0,
                if (q in aliases) 0.0 else 1.0,
                if (name.startsWith(q)) name.length.toDouble() else Double.MAX_VALUE,
                prefixAlias?.length?.toDouble() ?: Double.MAX_VALUE,
                near ?: 10.0,
                -hits.toDouble(),
                index.toDouble(),
            )
            val shownAlias = if (!name.startsWith(q)) prefixAlias else null
            ranked += key to item(command, shownAlias?.let { command.aliases[aliases.indexOf(it)] })
        }
        val order = Comparator<List<Double>> { a, b ->
            a.indices.firstOrNull { a[it] != b[it] }?.let { a[it].compareTo(b[it]) } ?: 0
        }
        return ranked.sortedWith(compareBy(order) { it.first }).take(limit).map { it.second }
    }

    /**
     * How well [query] appears in [text], as the fuzzy search Claude Code
     * uses scores it: the typos per letter plus a hundredth for each
     * character before the match; null past 0.3. Up to three letters must
     * appear as typed.
     */
    internal fun nearScore(query: String, text: String): Double? {
        val m = query.length
        val n = text.length
        if (m == 0) return 0.0
        val most = (0.3 * m).toInt()
        // Edit distance from the query to a part of the text that may start
        // anywhere, keeping where the best match starts.
        var cost = IntArray(n + 1)
        var from = IntArray(n + 1) { it }
        for (i in 1..m) {
            val next = IntArray(n + 1)
            val nextFrom = IntArray(n + 1)
            next[0] = i
            nextFrom[0] = 0
            for (j in 1..n) {
                val same = query[i - 1] == text[j - 1]
                var best = cost[j - 1] + if (same) 0 else 1
                var start = from[j - 1]
                if (cost[j] + 1 < best || (cost[j] + 1 == best && from[j] < start)) {
                    best = cost[j] + 1
                    start = from[j]
                }
                if (next[j - 1] + 1 < best || (next[j - 1] + 1 == best && nextFrom[j - 1] < start)) {
                    best = next[j - 1] + 1
                    start = nextFrom[j - 1]
                }
                next[j] = best
                nextFrom[j] = start
            }
            cost = next
            from = nextFrom
        }
        var score: Double? = null
        for (j in 0..n) {
            if (cost[j] > most) continue
            val value = cost[j].toDouble() / m + from[j] / 100.0
            if (value <= 0.3 && (score == null || value < score)) score = value
        }
        return score
    }

    /**
     * The words of [description] that start with [word], counted once each,
     * with words such as `claude.md` also read without their dots.
     */
    internal fun descriptionHits(description: String, word: String): Int {
        val lower = description.lowercase()
        val text = StringBuilder(lower)
        for (match in COMPOUND.findAll(lower)) text.append(' ').append(match.value.filter(::isWordChar))
        val found = HashSet<String>()
        var at = text.indexOf(word)
        while (at >= 0) {
            var end = at + word.length
            while (end < text.length && isWordChar(text[end])) end++
            if (at == 0 || !isWordChar(text[at - 1])) found += text.substring(at, end)
            at = text.indexOf(word, end)
        }
        return found.size
    }

    private val COMPOUND = Regex("(?:^|[^a-z0-9])[a-z0-9]+(?:[^a-z0-9\\s]+[a-z0-9]+)+")

    private fun isWordChar(char: Char): Boolean = char in 'a'..'z' || char in '0'..'9'

    /**
     * Files and folders under the session's folder that match [query] (the
     * word after the `@`), best first: a name that starts with it, a path that
     * starts with it, a name or path that holds it, then the letters in order
     * (`btn` finds `Button.tsx`), as the CLIs search. Shallower paths
     * first, folders before files, then shorter ones. [paths] are relative, a folder with a `/` after it; the
     * folders around each file are offered too. An empty query lists the top
     * of the folder, folders first.
     */
    fun fileItems(paths: List<String>, query: String, kind: AgentKind, limit: Int = LIMIT): List<AgentCompletionItem> {
        val candidates = LinkedHashSet<String>()
        for (raw in paths) {
            val path = raw.removePrefix("./")
            if (path.isEmpty() || path == "/") continue
            candidates += path
            // Every folder above a file: `src/`, `src/components/`.
            var slash = path.indexOf('/')
            while (slash in 0 until path.length - 1) {
                candidates += path.substring(0, slash + 1)
                slash = path.indexOf('/', slash + 1)
            }
        }
        val q = query.lowercase()
        if (q.isEmpty()) {
            val top = candidates.filter { it.trimEnd('/').indexOf('/') < 0 }
            val sorted = top.sortedWith(
                compareBy<String>({ it.startsWith(".") }, { !it.endsWith("/") }, { it.lowercase() }),
            )
            return sorted.take(limit).map { fileItem(it, kind) }
        }
        val scored = ArrayList<Pair<Int, String>>()
        for (path in candidates) {
            val lower = path.lowercase()
            // `@src/` lists what is in the folder, not the folder again.
            if (q.endsWith("/") && lower == q) continue
            val bare = lower.trimEnd('/')
            val base = bare.substringAfterLast('/')
            val tier = when {
                bare == q.trimEnd('/') -> 0
                !q.contains('/') && base.startsWith(q) -> 1
                lower.startsWith(q) -> 1
                base.contains(q) -> 2
                lower.contains(q) -> 3
                inOrder(q, lower) -> 4
                else -> continue
            }
            scored += tier to path
        }
        return scored
            .sortedWith(
                compareBy<Pair<Int, String>>(
                    { it.first },
                    { it.second.trimEnd('/').count { c -> c == '/' } },
                    { !it.second.endsWith("/") },
                    { it.second.length },
                    { it.second.lowercase() },
                ),
            )
            .take(limit)
            .map { fileItem(it.second, kind) }
    }

    /**
     * The text with [item] in place of [token], and where the cursor goes:
     * after the item and the space that ends it. A space already after the
     * word is not doubled.
     */
    fun apply(text: String, token: AgentCompletionToken, item: AgentCompletionItem): AgentCompletionEdit {
        val end = token.end.coerceIn(0, text.length)
        val head = text.substring(0, token.start.coerceIn(0, end))
        val tail = text.substring(end)
        var insert = item.insert
        var step = 0
        if (insert.endsWith(" ") && tail.firstOrNull()?.isWhitespace() == true) {
            insert = insert.dropLast(1)
            step = 1
        }
        return AgentCompletionEdit(head + insert + tail, head.length + insert.length + step)
    }

    private fun item(command: AgentCommand, alias: String?): AgentCompletionItem = AgentCompletionItem(
        label = "/" + command.name + (alias?.let { " ($it)" } ?: ""),
        detail = command.description,
        insert = "/" + command.name + " ",
        kind = AgentCompletionItem.Kind.COMMAND,
        tag = when (command.source) {
            AgentCommandSource.BUILT_IN -> null
            AgentCommandSource.PROJECT -> "project"
            AgentCommandSource.USER -> "user"
            AgentCommandSource.PLUGIN -> command.plugin
        },
        hint = command.hint,
    )

    /**
     * What a pick inserts. Claude Code, Grok and the Antigravity CLI keep the
     * `@`; Codex puts the bare path in its place. A Claude Code folder keeps
     * its `/` and the list goes on inside it; Codex ends the word there.
     */
    private fun fileItem(path: String, kind: AgentKind): AgentCompletionItem {
        val folder = path.endsWith("/")
        val insert = when {
            kind == AgentKind.CODEX -> path.trimEnd('/') + " "
            folder -> "@$path"
            else -> "@$path "
        }
        return AgentCompletionItem(
            label = path,
            detail = "",
            insert = insert,
            kind = if (folder) AgentCompletionItem.Kind.FOLDER else AgentCompletionItem.Kind.FILE,
        )
    }

    /** A word in [text] starts with [query]. */
    private fun wordStarts(text: String, query: String): Boolean {
        var index = text.indexOf(query)
        while (index >= 0) {
            if (index == 0 || !text[index - 1].isLetterOrDigit()) return true
            index = text.indexOf(query, index + 1)
        }
        return false
    }

    /** The characters of [query] appear in [text] in order. */
    private fun inOrder(query: String, text: String): Boolean {
        var at = 0
        for (char in query) {
            at = text.indexOf(char, at)
            if (at < 0) return false
            at += 1
        }
        return true
    }
}

/** Where a slash command comes from. */
enum class AgentCommandSource { BUILT_IN, PROJECT, USER, PLUGIN }

/** One slash command an agent's CLI offers. */
data class AgentCommand(
    /** Without the `/`; a plugin's carries its name (`cloudflare:cf-cli`). */
    val name: String,
    val description: String,
    /** What follows the command, as the CLI shows it (`<question>`); null when nothing does. */
    val hint: String? = null,
    /** Other names the CLI also takes (Claude Code's `/review` for `/code-review`). */
    val aliases: List<String> = emptyList(),
    val source: AgentCommandSource = AgentCommandSource.BUILT_IN,
    /** The plugin that adds it. */
    val plugin: String? = null,
)

enum class AgentCompletionKind { COMMAND, FILE }

/** The word that would complete: `[start, end)` in the text, and what is typed of it before the cursor. */
data class AgentCompletionToken(
    val kind: AgentCompletionKind,
    val start: Int,
    val end: Int,
    val query: String,
)

/** One row of the list. */
data class AgentCompletionItem(
    /** `/model`, `src/app.ts`, `src/` */
    val label: String,
    /** A command's description; empty for a file. */
    val detail: String,
    /** What replaces the word. */
    val insert: String,
    val kind: Kind,
    /** Who added a command: `user`, `project` or a plugin's name; null for the CLI's own. */
    val tag: String? = null,
    /** What follows a command, as the CLI shows it (`[name]`, `<path>`). */
    val hint: String? = null,
) {
    enum class Kind { COMMAND, FILE, FOLDER }

    /**
     * Enter on this row sends the message as well, as Claude Code and Codex
     * run a command picked from their menus with Enter; on a file Enter only
     * completes.
     */
    val enterSends: Boolean get() = kind == Kind.COMMAND

    /** A folder that keeps the list open inside it. */
    val opensFolder: Boolean get() = kind == Kind.FOLDER && !insert.endsWith(" ")
}

data class AgentCompletionEdit(val text: String, val cursor: Int)

/**
 * Commands that come from files on the server: the person's and the
 * project's commands and skills, and Claude Code's enabled plugins. One
 * `exec` lists them all; nothing is written.
 */
object AgentCommandFiles {
    const val DONE_MARKER = "xf-done"

    /** A folder the CLI reads commands from. */
    data class Root(val path: String, val documents: AgentDocumentKind, val source: AgentCommandSource)

    /**
     * Where [home]'s CLI looks. Claude Code: its folder's `commands/` and
     * `skills/`, and the project's `.claude/`. Grok Build also reads the
     * person's `~/.claude` and `~/.agents/skills` (checked with Grok Build
     * 1.0.92). Codex 0.172 and the Antigravity CLI 1.5 offer none.
     */
    fun roots(home: AgentHome, cwd: String?): List<Root> {
        val folder = home.path.trimEnd('/')
        val login = AgentPath.deletingLastComponent(folder)
        // A session started in the home folder has no project folder of its own.
        val project = cwd?.trimEnd('/')?.takeIf { it.isNotEmpty() && "$it/.claude" != folder && "$it/.grok" != folder }
        val roots = ArrayList<Root>()
        fun add(path: String, documents: AgentDocumentKind, source: AgentCommandSource) {
            if (roots.none { it.path == path && it.documents == documents }) roots += Root(path, documents, source)
        }
        when (home.kind) {
            AgentKind.CLAUDE -> {
                if (project != null) {
                    add("$project/.claude/commands", AgentDocumentKind.COMMAND, AgentCommandSource.PROJECT)
                    add("$project/.claude/skills", AgentDocumentKind.SKILL, AgentCommandSource.PROJECT)
                }
                add("$folder/commands", AgentDocumentKind.COMMAND, AgentCommandSource.USER)
                add("$folder/skills", AgentDocumentKind.SKILL, AgentCommandSource.USER)
            }
            AgentKind.GROK -> {
                if (project != null) {
                    add("$project/.claude/commands", AgentDocumentKind.COMMAND, AgentCommandSource.PROJECT)
                    add("$project/.claude/skills", AgentDocumentKind.SKILL, AgentCommandSource.PROJECT)
                }
                add("$folder/commands", AgentDocumentKind.COMMAND, AgentCommandSource.USER)
                add("$folder/skills", AgentDocumentKind.SKILL, AgentCommandSource.USER)
                add("$login/.claude/commands", AgentDocumentKind.COMMAND, AgentCommandSource.USER)
                add("$login/.claude/skills", AgentDocumentKind.SKILL, AgentCommandSource.USER)
                add("$login/.agents/skills", AgentDocumentKind.SKILL, AgentCommandSource.USER)
            }
            AgentKind.CODEX, AgentKind.AGY -> Unit
        }
        return roots
    }

    /** Prints each file's front matter and first lines, and Claude Code's plugin records. Null when there is nothing to list. */
    fun listCommand(home: AgentHome, cwd: String?): String? {
        val roots = roots(home, cwd)
        if (roots.isEmpty()) return null
        val lines = ArrayList<String>()
        roots.forEachIndexed { index, root ->
            lines += "r=" + AgentShell.quote(root.path)
            lines += loop(root.documents) + $$""" [ -f "$f" ] || continue; echo "xf-doc $$index $f"; """ + HEAD + "; echo; echo xf-end; done"
        }
        if (home.kind == AgentKind.CLAUDE) {
            val folder = home.path.trimEnd('/')
            lines += "h=" + AgentShell.quote(folder)
            lines += $$"""if [ -f "$h/settings.json" ]; then echo xf-settings; head -c 65536 "$h/settings.json"; echo; echo xf-settings-end; fi"""
            // Each plugin's folder, from Claude Code's record of what is installed.
            lines += $$"""if [ -f "$h/plugins/installed_plugins.json" ]; then sed -n 's/.*"installPath"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$h/plugins/installed_plugins.json" | while IFS= read -r p; do echo "xf-plugin $p"; for f in "$p"/commands/*.md "$p"/skills/*/SKILL.md; do [ -f "$f" ] || continue; echo "xf-doc p $f"; """ +
                HEAD + "; echo; echo xf-end; done; done; fi"
        }
        lines += "echo $DONE_MARKER"
        return AgentShell.posix(lines)
    }

    /** Null when the output never reached the end marker. */
    fun parse(output: String, home: AgentHome, cwd: String?): List<AgentCommand>? {
        val roots = roots(home, cwd)
        val out = ArrayList<AgentCommand>()
        var settings: String? = null
        val settingsLines = ArrayList<String>()
        var inSettings = false
        var plugin: String? = null
        var doc: Pair<String, String>? = null // root index or "p", path
        var header = ArrayList<String>()
        var body = ArrayList<String>()
        var inBody = false
        var complete = false
        val pending = ArrayList<Triple<String, AgentCommand, String?>>() // plugin key, command, plugin folder

        fun finish() {
            val (rootKey, path) = doc ?: return
            doc = null
            val document = AgentFrontmatterDocument(header = header.toList(), body = "")
            val excerpt = body.map(AgentText::trimSpaces).filter { it.isNotEmpty() }
            if (rootKey == "p") {
                val folder = plugin ?: return
                val skill = AgentPath.lastComponent(path) == "SKILL.md"
                if (skill && document.value("user-invocable")?.lowercase() == "false") return
                val kind = if (skill) AgentDocumentKind.SKILL else AgentDocumentKind.COMMAND
                val root = if (skill) "$folder/skills" else "$folder/commands"
                val summary = AgentDocuments.summarize(kind, home.kind, root, path, document, excerpt)
                val (name, key) = pluginName(folder)
                val command = AgentCommand(
                    name = "$name:${summary.name}",
                    description = summary.description ?: summary.excerpt.orEmpty(),
                    hint = document.value("argument-hint")?.takeIf { it.isNotEmpty() },
                    source = AgentCommandSource.PLUGIN,
                    plugin = name,
                )
                pending += Triple(key, command, folder)
                return
            }
            val root = roots.getOrNull(rootKey.toIntOrNull() ?: return) ?: return
            if (root.documents == AgentDocumentKind.SKILL && document.value("user-invocable")?.lowercase() == "false") return
            val summary = AgentDocuments.summarize(root.documents, home.kind, root.path, path, document, excerpt)
            out += AgentCommand(
                name = summary.name,
                description = summary.description ?: summary.excerpt.orEmpty(),
                hint = document.value("argument-hint")?.takeIf { it.isNotEmpty() },
                source = root.source,
            )
        }

        for (raw in output.split("\n")) {
            val line = if (raw.endsWith('\r')) raw.dropLast(1) else raw
            if (inSettings) {
                if (line == "xf-settings-end") {
                    inSettings = false
                    settings = settingsLines.joinToString("\n")
                } else {
                    settingsLines += line
                }
                continue
            }
            when {
                line == DONE_MARKER && doc == null -> complete = true
                line == "xf-settings" && doc == null -> inSettings = true
                AgentText.hasPrefix(line, "xf-plugin ") && doc == null -> plugin = line.substring(AgentText.prefixEnd(line, "xf-plugin "))
                AgentText.hasPrefix(line, "xf-doc ") -> {
                    finish()
                    val rest = line.substring(AgentText.prefixEnd(line, "xf-doc "))
                    val space = rest.indexOf(' ')
                    if (space > 0) doc = rest.substring(0, space) to rest.substring(space + 1)
                    header = ArrayList()
                    body = ArrayList()
                    inBody = false
                }
                line == "xf-end" && doc != null -> finish()
                doc != null -> if (line == "xf-body" && !inBody) inBody = true else if (inBody) body += line else header += line
            }
        }
        if (!complete) return null
        val enabled = enabledPlugins(settings)
        for ((key, command, _) in pending) if (key in enabled) out += command
        return out
    }

    /**
     * A plugin's name and its key in `enabledPlugins` (`name@marketplace`),
     * from where Claude Code put it: `plugins/cache/<marketplace>/<name>/<version>`.
     */
    internal fun pluginName(folder: String): Pair<String, String> {
        val parts = AgentText.split(folder.trimEnd('/'), '/')
        val name = parts.getOrNull(parts.size - 2) ?: parts.lastOrNull().orEmpty()
        val marketplace = parts.getOrNull(parts.size - 3).orEmpty()
        return name to "$name@$marketplace"
    }

    /** The plugins `settings.json` turns on. */
    internal fun enabledPlugins(settings: String?): Set<String> {
        val text = settings ?: return emptySet()
        val root = try {
            AgentSettingsJson.read(text.toByteArray(Charsets.UTF_8))
        } catch (_: IOException) {
            return emptySet()
        }
        val map = root["enabledPlugins"] as? Map<*, *> ?: return emptySet()
        return map.filter { (_, on) -> AgentSettingsJson.bool(on) == true }.keys.mapNotNull { it as? String }.toSet()
    }

    private fun loop(documents: AgentDocumentKind): String = when (documents) {
        // Skills synced from the account sit one level deeper, under `synced/<account>/`.
        AgentDocumentKind.SKILL -> $$"""for f in "$r"/*/SKILL.md "$r"/synced/*/*/SKILL.md; do"""
        else -> $$"""find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"""
    }

    /** The front matter and the first lines of `$f`, as the Setup lists read them. */
    private val HEAD =
        $$"""awk 'NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=1) exit }' "$f" 2>/dev/null | head -c 8192"""
}

/**
 * The files `@` offers, from the session's folder on the server: Git's list
 * where the folder is in a repository (tracked files and new ones it doesn't
 * ignore), else ripgrep's, else `find`, filtered there by the letters typed
 * so only a short list comes back. An empty word lists the folder itself.
 */
object AgentFileSearch {
    const val DONE_MARKER = "xf-done"

    /** The most lines the server sends back for one word. */
    const val MOST = 3000

    fun command(cwd: String, query: String): String {
        val lines = ArrayList<String>()
        lines += AgentShell.PATH_EXPORT
        lines += "cd " + AgentShell.quote(cwd) + " 2>/dev/null || { echo $DONE_MARKER; exit 0; }"
        if (query.isEmpty()) {
            lines += "ls -1Ap 2>/dev/null | head -n $MOST"
        } else {
            lines += "{ if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then git ls-files -co --exclude-standard 2>/dev/null; " +
                "elif command -v rg >/dev/null 2>&1; then rg --files --hidden --max-depth 8 -g '!.git' 2>/dev/null; " +
                "else find . -maxdepth 8 -type f ! -path '*/.git/*' 2>/dev/null | sed 's|^\\./||'; fi; } | " +
                "grep -i -e " + AgentShell.quote(pattern(query)) + " | head -n $MOST"
        }
        lines += "echo $DONE_MARKER"
        return AgentShell.posix(lines)
    }

    /** The paths, relative to the folder; null when the output never reached the end marker. */
    fun parse(output: String): List<String>? {
        val lines = output.split("\n").map { if (it.endsWith('\r')) it.dropLast(1) else it }
        val end = lines.lastIndexOf(DONE_MARKER)
        if (end < 0) return null
        return lines.subList(0, end).filter { it.isNotEmpty() }
    }

    /**
     * The paths for [query] out of what the server listed for [listedFor], or
     * null when that listing can't tell and the server is asked again. A word
     * typed on from one listed whole holds its letters in order in what the
     * shorter word's held, as `grep -i` takes them. The empty word lists only
     * the folder's top level, and a listing cut at [MOST] lines may lack some.
     */
    fun narrowed(listedFor: String, paths: List<String>, query: String): List<String>? {
        if (listedFor == query) return paths
        if (listedFor.isEmpty() || !query.startsWith(listedFor) || paths.size >= MOST) return null
        val letters = query.lowercase()
        return paths.filter { path ->
            val text = path.lowercase()
            var at = 0
            letters.all { char ->
                at = text.indexOf(char, at)
                if (at < 0) false else { at += 1; true }
            }
        }
    }

    /**
     * A basic regular expression for the letters of [query] in order, with
     * anything between them (`a.b` becomes `a.*\..*b`).
     */
    internal fun pattern(query: String): String = query.codePoints().toArray().joinToString(".*") { point ->
        val char = String(Character.toChars(point))
        if (char.length == 1 && char[0] in ".[]*^$\\") "\\$char" else char
    }
}
