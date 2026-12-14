package app.local1st.muxview.agent

import app.local1st.muxview.ffi.FfiAgentKind
import app.local1st.muxview.ffi.completionApply
import app.local1st.muxview.ffi.completionBuiltIn
import app.local1st.muxview.ffi.completionCommandItems
import app.local1st.muxview.ffi.completionFileItems
import app.local1st.muxview.ffi.completionLimit
import app.local1st.muxview.ffi.completionMerged
import app.local1st.muxview.ffi.completionNearScore
import app.local1st.muxview.ffi.completionToken
import java.io.IOException
import app.local1st.muxview.ffi.AgentCommand as FfiAgentCommand
import app.local1st.muxview.ffi.AgentCommandSource as FfiAgentCommandSource
import app.local1st.muxview.ffi.AgentCompletionItem as FfiAgentCompletionItem
import app.local1st.muxview.ffi.AgentCompletionItemKind as FfiAgentCompletionItemKind
import app.local1st.muxview.ffi.AgentCompletionKind as FfiAgentCompletionKind
import app.local1st.muxview.ffi.AgentCompletionToken as FfiAgentCompletionToken

/**
 * Completion in the message box, as the CLIs complete what is typed into
 * their own: `/` at the start of a message offers the agent's commands, and
 * `@` before a word offers files and folders in the session's folder.
 * spec/completion/cases.json holds the samples every client runs.
 *
 * The CLI's own box is never typed into to ask it: the person's half-typed
 * words would show at the desk, and every key would cost a round trip. The
 * candidates come from where the CLI takes them: its built-in list
 * (spec/completion/commands.json) and the files on the server.
 *
 * Positions are UTF-16 offsets, as Android's text fields, iOS's `NSRange`
 * and the web page count them. The completing is Muxview's Rust core
 * (`AgentCompletion`).
 */
object AgentCompletion {
    /** The most rows a list shows; a longer word narrows it. */
    val LIMIT: Int by lazy { completionLimit() }

    /**
     * The word at [cursor] that would complete, or null. A command is the
     * first word of a message that starts with `/`, while the cursor is in
     * it; a file is a word that starts with `@`, from just after the `@`.
     */
    fun token(text: String, cursor: Int): AgentCompletionToken? = completionToken(text, cursor)?.toToken()

    /** The agent's own commands, as its CLI lists them. */
    fun builtIn(kind: AgentKind): List<AgentCommand> = completionBuiltIn(kind.toFfi()).map { it.toCommand() }

    /** The agent's commands with the server's own ([custom]) among them. */
    fun merged(kind: AgentKind, custom: List<AgentCommand>): List<AgentCommand> =
        completionMerged(kind.toFfi(), custom.map { it.toFfi() }).map { it.toCommand() }

    /** The commands that match [query], best first. */
    fun commandItems(commands: List<AgentCommand>, query: String, kind: AgentKind, limit: Int = LIMIT): List<AgentCompletionItem> =
        completionCommandItems(commands.map { it.toFfi() }, query, kind.toFfi(), limit).map { it.toItem() }

    /** The files and folders that match [query], best first. */
    fun fileItems(paths: List<String>, query: String, kind: AgentKind, limit: Int = LIMIT): List<AgentCompletionItem> =
        completionFileItems(paths, query, kind.toFfi(), limit).map { it.toItem() }

    /**
     * How near [text] is to [query] when the letters are in order but apart;
     * null when they aren't all there.
     */
    internal fun nearScore(query: String, text: String): Double? = completionNearScore(query, text)

    /** The text with [item] in place of [token], and where the cursor goes. */
    fun apply(text: String, token: AgentCompletionToken, item: AgentCompletionItem): AgentCompletionEdit =
        completionApply(text, token.toFfi(), item.toFfi()).let { AgentCompletionEdit(it.text, it.cursor) }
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

// The completion records as they cross to the Rust core and back.

internal fun AgentKind.toFfi(): FfiAgentKind = when (this) {
    AgentKind.CLAUDE -> FfiAgentKind.CLAUDE
    AgentKind.CODEX -> FfiAgentKind.CODEX
    AgentKind.GROK -> FfiAgentKind.GROK
    AgentKind.AGY -> FfiAgentKind.AGY
}

private fun AgentCommand.toFfi() = FfiAgentCommand(
    name = name,
    description = description,
    hint = hint,
    aliases = aliases,
    source = when (source) {
        AgentCommandSource.BUILT_IN -> FfiAgentCommandSource.BUILT_IN
        AgentCommandSource.PROJECT -> FfiAgentCommandSource.PROJECT
        AgentCommandSource.USER -> FfiAgentCommandSource.USER
        AgentCommandSource.PLUGIN -> FfiAgentCommandSource.PLUGIN
    },
    plugin = plugin,
)

internal fun FfiAgentCommand.toCommand() = AgentCommand(
    name = name,
    description = description,
    hint = hint,
    aliases = aliases,
    source = when (source) {
        FfiAgentCommandSource.BUILT_IN -> AgentCommandSource.BUILT_IN
        FfiAgentCommandSource.PROJECT -> AgentCommandSource.PROJECT
        FfiAgentCommandSource.USER -> AgentCommandSource.USER
        FfiAgentCommandSource.PLUGIN -> AgentCommandSource.PLUGIN
    },
    plugin = plugin,
)

private fun AgentCompletionToken.toFfi() = FfiAgentCompletionToken(
    kind = if (kind == AgentCompletionKind.COMMAND) FfiAgentCompletionKind.COMMAND else FfiAgentCompletionKind.FILE,
    start = start,
    end = end,
    query = query,
)

private fun FfiAgentCompletionToken.toToken() = AgentCompletionToken(
    kind = if (kind == FfiAgentCompletionKind.COMMAND) AgentCompletionKind.COMMAND else AgentCompletionKind.FILE,
    start = start,
    end = end,
    query = query,
)

private fun AgentCompletionItem.toFfi() = FfiAgentCompletionItem(
    label = label,
    detail = detail,
    insert = insert,
    kind = when (kind) {
        AgentCompletionItem.Kind.COMMAND -> FfiAgentCompletionItemKind.COMMAND
        AgentCompletionItem.Kind.FILE -> FfiAgentCompletionItemKind.FILE
        AgentCompletionItem.Kind.FOLDER -> FfiAgentCompletionItemKind.FOLDER
    },
    tag = tag,
    hint = hint,
)

private fun FfiAgentCompletionItem.toItem() = AgentCompletionItem(
    label = label,
    detail = detail,
    insert = insert,
    kind = when (kind) {
        FfiAgentCompletionItemKind.COMMAND -> AgentCompletionItem.Kind.COMMAND
        FfiAgentCompletionItemKind.FILE -> AgentCompletionItem.Kind.FILE
        FfiAgentCompletionItemKind.FOLDER -> AgentCompletionItem.Kind.FOLDER
    },
    tag = tag,
    hint = hint,
)
