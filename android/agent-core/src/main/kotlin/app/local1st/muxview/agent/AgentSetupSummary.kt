package app.local1st.muxview.agent

import java.util.Locale

/**
 * What the Setup tab shows next to its rows, read with one `exec`: how many
 * skills, subagents, commands, notes and rules there are, the settings file,
 * and the installed plugins.
 */
data class AgentSetupSummary(
    val counts: Map<AgentDocumentKind, Int> = emptyMap(),
    /** Skills synced from the account (Claude Code), counted apart: they are read only. */
    val syncedSkills: Int = 0,
    /** `settings.json` (Claude Code) or `config.toml` (Codex), as written. */
    val settings: ByteArray? = null,
    /** `plugins/installed_plugins.json` (Claude Code). */
    val installedPlugins: ByteArray? = null,
    /** Codex reads `AGENTS.override.md` instead of `AGENTS.md` when it has text. */
    val codexOverride: Boolean = false,
    /** Codex's plugins, as installed under `plugins/cache`. */
    val codexPlugins: List<CodexPlugin> = emptyList(),
) {
    fun count(kind: AgentDocumentKind): Int = counts[kind] ?: 0

    override fun equals(other: Any?): Boolean =
        other is AgentSetupSummary &&
            other.counts == counts &&
            other.syncedSkills == syncedSkills &&
            other.settings contentEquals settings &&
            other.installedPlugins contentEquals installedPlugins &&
            other.codexOverride == codexOverride &&
            other.codexPlugins == codexPlugins

    override fun hashCode(): Int {
        var result = counts.hashCode()
        result = 31 * result + syncedSkills
        result = 31 * result + settings.contentHashCode()
        result = 31 * result + installedPlugins.contentHashCode()
        result = 31 * result + codexOverride.hashCode()
        return 31 * result + codexPlugins.hashCode()
    }

    override fun toString(): String =
        "AgentSetupSummary(counts=$counts, syncedSkills=$syncedSkills, " +
            "settings=${settings?.toString(Charsets.UTF_8)}, installedPlugins=${installedPlugins?.toString(Charsets.UTF_8)}, " +
            "codexOverride=$codexOverride, codexPlugins=$codexPlugins)"

    companion object {
        internal const val DONE_MARKER = "xf-done"

        /** Settings files are small; this only bounds a broken one. */
        internal const val FILE_BYTES = 256 * 1024
        internal const val PLUGIN_BYTES = 32 * 1024

        fun command(home: AgentHome): String {
            val root = AgentShell.quote(home.path)
            val lines = mutableListOf(
                "r=$root",
                // Globs that match nothing stay literal; `[ -f ]` drops them.
                $$"""c() { n=0; for f in "$@"; do [ -f "$f" ] && n=$((n+1)); done; echo $n; }""",
                $$"""echo "xf-count skill $(c "$r"/skills/*/SKILL.md)"""",
            )
            when (home.kind) {
                AgentKind.CLAUDE -> lines += listOf(
                    $$"""echo "xf-count synced $(c "$r"/skills/synced/*/*/SKILL.md)"""",
                    $$"""echo "xf-count subagent $(find "$r"/agents -type f -name '*.md' 2>/dev/null | wc -l)"""",
                    $$"""echo "xf-count command $(find "$r"/commands -type f -name '*.md' 2>/dev/null | wc -l)"""",
                    $$"""echo "xf-count rule $(find "$r"/rules -type f -name '*.md' 2>/dev/null | wc -l)"""",
                    // MEMORY.md is the index of the notes beside it, not a note.
                    $$"""m=0; for f in "$r"/projects/*/memory/*.md; do [ -f "$f" ] || continue; case "$f" in */MEMORY.md) ;; *) m=$((m+1)) ;; esac; done; echo "xf-count memory $m"""",
                    file("settings", "\"\$r\"/settings.json"),
                    file("plugins", "\"\$r\"/plugins/installed_plugins.json"),
                )
                AgentKind.GROK -> lines += listOf(
                    $$"""echo "xf-count subagent $(c "$r"/agents/*.md)"""",
                    $$"""echo "xf-count rule $(find "$r"/rules -type f -name '*.md' 2>/dev/null | wc -l)"""",
                    file("settings", "\"\$r\"/config.toml"),
                )
                AgentKind.AGY -> lines += file("settings", "\"\$r\"/settings.json")
                AgentKind.CODEX -> {
                    // A non-empty AGENTS.override.md is read instead of AGENTS.md.
                    lines += $$"""[ -s "$r"/AGENTS.override.md ] && echo xf-override"""
                    // Codex's memories: Markdown it writes from past threads.
                    lines += $$"""echo "xf-count memory $(find "$r"/memories -type f -name '*.md' 2>/dev/null | wc -l)""""
                    lines += file("settings", "\"\$r\"/config.toml")
                    // plugins/cache/<marketplace>/<plugin>/<version>/.codex-plugin/plugin.json
                    lines += $$"""for f in "$r"/plugins/cache/*/*/*/.codex-plugin/plugin.json; do [ -f "$f" ] || continue; echo "xf-plugin $f"; head -c $${PLUGIN_BYTES} "$f"; echo; echo xf-plugin-end; done"""
                }
            }
            lines += "echo $DONE_MARKER"
            return AgentShell.posix(lines)
        }

        /** The file between markers; `xf-none` when it does not exist. */
        private fun file(name: String, path: String): String =
            $$"""if [ -f $$path ]; then echo "xf-file $$name"; head -c $${FILE_BYTES} $$path; echo; echo xf-file-end; else echo "xf-none $$name"; fi"""

        /** Null when the output never reached the end marker. */
        fun parse(output: String): AgentSetupSummary? {
            val counts = LinkedHashMap<AgentDocumentKind, Int>()
            var syncedSkills = 0
            var settings: ByteArray? = null
            var installedPlugins: ByteArray? = null
            var codexOverride = false
            var complete = false
            var file: String? = null
            var plugin: String? = null
            val plugins = ArrayList<CodexPlugin>()
            val collected = ArrayList<String>()
            // Every "\n" ends a line, CRLF included (as on iOS since it split by scalar).
            for (raw in output.split("\n")) {
                val path = plugin
                if (path != null) {
                    if (raw == "xf-plugin-end" || raw == "xf-plugin-end\r") {
                        CodexPlugin.fromManifest(collected.joinToString("\n"), path)?.let(plugins::add)
                        plugin = null
                        collected.clear()
                    } else {
                        collected.add(raw)
                    }
                    continue
                }
                val name = file
                if (name != null) {
                    if (raw == "xf-file-end" || raw == "xf-file-end\r") {
                        // The newline `echo` adds after the file is the one this split
                        // consumed; what was collected is the file as written.
                        val data = collected.joinToString("\n").toByteArray(Charsets.UTF_8)
                        if (name == "settings") settings = data
                        if (name == "plugins") installedPlugins = data
                        file = null
                        collected.clear()
                    } else {
                        collected.add(raw)
                    }
                    continue
                }
                val line = raw.trim(AgentText::isSpaceOrNewline)
                if (line == DONE_MARKER) {
                    complete = true
                } else if (line == "xf-override") {
                    codexOverride = true
                } else if (AgentText.hasPrefix(line, "xf-plugin ")) {
                    plugin = line.substring(AgentText.prefixEnd(line, "xf-plugin "))
                } else if (AgentText.hasPrefix(line, "xf-file ")) {
                    file = line.substring(AgentText.prefixEnd(line, "xf-file "))
                } else if (AgentText.hasPrefix(line, "xf-count ")) {
                    val parts = AgentText.split(line, ' ')
                    if (parts.size != 3) continue
                    // Swift's Int is 64 bits; a count past Int.MAX_VALUE is dropped here.
                    val count = AgentText.integer(parts[2])?.takeIf { it in Int.MIN_VALUE..Int.MAX_VALUE }?.toInt() ?: continue
                    if (parts[1] == "synced") {
                        syncedSkills = count
                    } else {
                        AgentDocumentKind.fromRawValue(parts[1])?.let { counts[it] = count }
                    }
                }
            }
            if (!complete) return null
            return AgentSetupSummary(
                counts = counts,
                syncedSkills = syncedSkills,
                settings = settings,
                installedPlugins = installedPlugins,
                codexOverride = codexOverride,
                codexPlugins = CodexPlugin.newest(plugins),
            )
        }
    }
}

/**
 * A plugin Codex installed, from its `.codex-plugin/plugin.json`. Codex manages
 * them itself (`/plugins`); the Setup tab lists them. Mirrors `CodexPlugin` on iOS.
 */
data class CodexPlugin(
    /** `name` in the manifest. */
    val name: String,
    /** `interface.displayName`, else the name. */
    val displayName: String,
    /** `interface.shortDescription`, else `description`. */
    val summary: String?,
    val version: String?,
    /** The marketplace folder it came from (`openai-curated-remote`). */
    val marketplace: String,
    /** The plugin's folder, the version's one. */
    val folder: String,
) {
    companion object {
        /** [path] is `…/plugins/cache/<marketplace>/<plugin>/<version>/.codex-plugin/plugin.json`. */
        internal fun fromManifest(manifest: String, path: String): CodexPlugin? {
            val root = runCatching { app.local1st.muxview.json.Json.parse(manifest) }.getOrNull()
                as? app.local1st.muxview.json.JsonVal.Obj ?: return null
            val parts = path.split("/").filter { it.isNotEmpty() }
            if (parts.size < 5) return null
            fun text(value: app.local1st.muxview.json.JsonVal?): String? =
                (value as? app.local1st.muxview.json.JsonVal.Str)?.value?.trim()?.takeIf { it.isNotEmpty() }
            val folder = path.substringBeforeLast("/").substringBeforeLast("/")
            val name = text(root["name"]) ?: parts[parts.size - 4]
            val face = root["interface"]
            return CodexPlugin(
                name = name,
                displayName = text(face?.get("displayName")) ?: name,
                summary = text(face?.get("shortDescription")) ?: text(root["description"]),
                version = text(root["version"]) ?: parts[parts.size - 3],
                marketplace = parts[parts.size - 5],
                folder = folder,
            )
        }

        /** One per plugin: the cache may keep an older version beside the new one. */
        internal fun newest(plugins: List<CodexPlugin>): List<CodexPlugin> {
            val best = LinkedHashMap<String, CodexPlugin>()
            for (plugin in plugins) {
                val key = plugin.marketplace + "/" + plugin.name
                val kept = best[key]
                if (kept != null && compareVersions(kept.version.orEmpty(), plugin.version.orEmpty()) >= 0) continue
                best[key] = plugin
            }
            return best.values.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.displayName })
        }

        /** As Swift's `.numeric` compare: runs of digits by their value. */
        internal fun compareVersions(a: String, b: String): Int {
            val pa = Regex("\\d+|\\D+").findAll(a).map { it.value }.toList()
            val pb = Regex("\\d+|\\D+").findAll(b).map { it.value }.toList()
            for (i in 0 until minOf(pa.size, pb.size)) {
                val x = pa[i]
                val y = pb[i]
                val c = if (x[0].isDigit() && y[0].isDigit()) {
                    x.trimStart('0').length.compareTo(y.trimStart('0').length).takeIf { it != 0 } ?: x.trimStart('0').compareTo(y.trimStart('0'))
                } else {
                    x.compareTo(y)
                }
                if (c != 0) return c
            }
            return pa.size.compareTo(pb.size)
        }
    }
}

/**
 * The top-level keys of Codex's `config.toml` that the Setup tab edits:
 * `model`, `approval_policy` and `sandbox_mode`. Only the key's own line is
 * touched; tables, comments and every other key stay as written.
 */
object CodexConfigToml {
    const val MODEL = "model"
    const val APPROVAL_POLICY = "approval_policy"
    const val SANDBOX_MODE = "sandbox_mode"

    /**
     * `approval_policy` values Codex loads. `untrusted` stops Codex from
     * loading its config, and `on-failure` is read as `on-request`.
     */
    val APPROVAL_POLICIES: List<String> = listOf("on-request", "never")

    /** `sandbox_mode` values, as Codex writes them. */
    val SANDBOX_MODES: List<String> = listOf("read-only", "workspace-write", "danger-full-access")

    /**
     * The form may set this key: it is missing or a plain string, no
     * `[key]` table spells it out, and (for the sandbox) no
     * `default_permissions` overrides it.
     */
    fun editable(key: String, text: String): Boolean {
        val lines = text.split("\n")
        val tables = lines.map(AgentText::trimSpaces).filter { AgentText.hasPrefix(it, "[") }
        if (tables.any { AgentText.hasPrefix(it, "[$key]") || AgentText.hasPrefix(it, "[$key.") }) return false
        if (key == SANDBOX_MODE && keyLine("default_permissions", lines) != null) return false
        if (keyLine(key, lines) == null) return true
        return value(key, text) != null
    }

    /** A top-level string value; null when the key is missing or not a plain string. */
    fun value(key: String, text: String): String? {
        val lines = text.split("\n")
        val index = keyLine(key, lines) ?: return null
        val line = lines[index]
        val equals = AgentText.firstIndex(line, '=')
        if (equals < 0) return null
        return parseString(line.substring(equals + 1))
    }

    /**
     * Sets a top-level key to a string, or removes it when [value] is null.
     * A new key goes after the last top-level line, before the first table.
     */
    fun setting(key: String, value: String?, text: String): String {
        // Foundation's `components(separatedBy: "\n")`: the "\n" of a CRLF splits too.
        val lines = text.split("\n").toMutableList()
        val crlf = lines.first().endsWith('\r')
        val line = value?.let { "$key = ${encode(it)}" + (if (crlf) "\r" else "") }
        val index = keyLine(key, lines)
        if (index != null) {
            if (line != null) {
                lines[index] = line
            } else {
                lines.removeAt(index)
            }
            return lines.joinToString("\n")
        }
        if (line == null) return text
        if (text.trim(AgentText::isSpaceOrNewline).isEmpty()) return line + "\n"
        // After the last top-level key, before the first table; a comment that
        // introduces the first table stays with it.
        val tableStart = lines.indexOfFirst(::isTableHeader).let { if (it < 0) lines.size else it }
        var insertAt = 0
        for (at in 0 until tableStart) {
            // With newlines: a CRLF file's blank lines are a lone "\r".
            val trimmed = lines[at].trim(AgentText::isSpaceOrNewline)
            if (trimmed.isNotEmpty() && !AgentText.hasPrefix(trimmed, "#")) insertAt = at + 1
        }
        lines.add(insertAt, line)
        return lines.joinToString("\n")
    }

    /** The line of a top-level `key = …`, before any `[table]`. */
    internal fun keyLine(key: String, lines: List<String>): Int? {
        for ((index, raw) in lines.withIndex()) {
            if (isTableHeader(raw)) return null
            val line = AgentText.trimSpaces(raw)
            val end = AgentText.prefixEnd(line, key)
            if (end < 0) continue
            val rest = line.substring(end)
            val after = rest.substring(AgentText.indentCount(rest))
            if (AgentText.same(AgentText.first(after), "=")) return index
            // A quoted key, `"model" = …`, is rare; leave it to the file.
        }
        return null
    }

    private fun isTableHeader(line: String): Boolean = AgentText.hasPrefix(AgentText.trimSpaces(line), "[")

    /** `"basic"` or `'literal'`, with a trailing `# comment` allowed. */
    internal fun parseString(raw: String): String? {
        val text = AgentText.trimSpaces(raw)
        if (AgentText.hasPrefix(text, "'''") || AgentText.hasPrefix(text, "\"\"\"")) return null
        if (AgentText.hasPrefix(text, "'")) {
            val rest = text.substring(AgentText.prefixEnd(text, "'"))
            val end = AgentText.firstIndex(rest, '\'')
            if (end < 0) return null
            return rest.substring(0, end)
        }
        if (!AgentText.hasPrefix(text, "\"")) return null
        val scalars = text.codePoints().toArray()
        val out = StringBuilder()
        var index = 1
        fun next(): Int? = if (index < scalars.size) scalars[index++] else null
        while (true) {
            val scalar = next() ?: break
            when (scalar) {
                '"'.code -> return out.toString()
                '\\'.code -> {
                    val escaped = next() ?: return null
                    when (escaped) {
                        'n'.code -> out.append('\n')
                        't'.code -> out.append('\t')
                        'r'.code -> out.append('\r')
                        '"'.code -> out.append('"')
                        '\\'.code -> out.append('\\')
                        'b'.code -> out.append('\b')
                        'f'.code -> out.append('\u000C')
                        'u'.code, 'U'.code -> {
                            val hex = StringBuilder()
                            repeat(if (escaped == 'u'.code) 4 else 8) { next()?.let(hex::appendCodePoint) }
                            out.appendCodePoint(AgentText.scalar(hex.toString()) ?: return null)
                        }
                        else -> return null
                    }
                }
                else -> out.appendCodePoint(scalar)
            }
        }
        return null
    }

    internal fun encode(value: String): String {
        val out = StringBuilder("\"")
        value.codePoints().forEach { scalar ->
            when (scalar) {
                '"'.code -> out.append("\\\"")
                '\\'.code -> out.append("\\\\")
                '\n'.code -> out.append("\\n")
                '\t'.code -> out.append("\\t")
                '\r'.code -> out.append("\\r")
                else -> if (scalar < 0x20 || scalar == 0x7F) {
                    out.append("\\u").append(scalar.toString(16).uppercase(Locale.ROOT).padStart(4, '0'))
                } else {
                    out.appendCodePoint(scalar)
                }
            }
        }
        return out.append('"').toString()
    }
}
