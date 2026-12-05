package app.local1st.muxview.agent

import java.util.Locale

/**
 * A Markdown file with YAML front matter: how skills, subagents, commands
 * and memory notes are written. Only single-value keys are read and written;
 * everything else in the front matter stays exactly as written.
 *
 * The Swift original is a value type; [copy] gives an independent document.
 */
class AgentFrontmatterDocument {
    /** The lines between the two `---` fences, as written; null when the file has none. */
    var header: List<String>?

    /**
     * The blank lines between the front matter and the text, as written. A
     * form shows [body] without them, and they are written back unchanged.
     */
    var gap: String
    var body: String

    /** The file's lines end in CRLF; new lines follow suit. */
    private var crlf: Boolean

    constructor(header: List<String>? = null, gap: String = "", body: String = "") {
        this.header = header
        this.gap = gap
        this.body = body
        crlf = false
    }

    constructor(text: String) {
        // Foundation's `components(separatedBy: "\n")`: the "\n" of a CRLF splits too.
        val lines = text.split("\n")
        crlf = lines.first().endsWith('\r')
        val close = if (isFence(lines.first())) (1 until lines.size).firstOrNull { isFence(lines[it]) } else null
        val rest: String
        if (close == null) {
            header = null
            rest = text
        } else {
            header = lines.subList(1, close).toList()
            rest = lines.subList(close + 1, lines.size).joinToString("\n")
        }
        val (gap, body) = splitGap(rest)
        this.gap = gap
        this.body = body
    }

    private constructor(header: List<String>?, gap: String, body: String, crlf: Boolean) {
        this.header = header
        this.gap = gap
        this.body = body
        this.crlf = crlf
    }

    /** The file as it is written back. */
    val text: String
        get() {
            val header = header ?: return gap + body
            val fence = if (crlf) "---\r" else "---"
            return (listOf(fence) + header + fence).joinToString("\n") + "\n" + gap + body
        }

    fun copy(): AgentFrontmatterDocument = AgentFrontmatterDocument(header, gap, body, crlf)

    // Keys

    /**
     * A key's value when it is a single string: plain, quoted, folded or
     * literal. Null when the key is missing or holds a list or a map.
     */
    fun value(key: String): String? {
        val header = header ?: return null
        val range = entryRange(key, header) ?: return null
        val first = stripCR(header[range.first])
        var rest = AgentText.trimSpaces(first.substring(AgentText.prefixEnd(first, "$key:")))
        val more = header.subList(range.first + 1, range.last + 1).map(::stripCR)

        val indicator = AgentText.first(rest)
        if (AgentText.same(indicator, "|") || AgentText.same(indicator, ">")) {
            return block(more, folded = AgentText.same(indicator, ">"))
        }
        if (AgentText.hasPrefix(rest, "\"") || AgentText.hasPrefix(rest, "'")) {
            // A quoted scalar may run over several lines; YAML folds them with spaces.
            val joined = (listOf(rest) + more.map(AgentText::trimSpaces))
                .filter { it.isNotEmpty() }
                .joinToString(" ")
            return if (AgentText.hasPrefix(rest, "\"")) doubleQuoted(joined) else singleQuoted(joined)
        }
        val continued = more.map(AgentText::trimSpaces).filter { it.isNotEmpty() }
        if (rest.isEmpty()) {
            // `key:` then indented lines: a list or a map, unless it reads as text.
            val next = continued.firstOrNull() ?: return null
            if (AgentText.hasPrefix(next, "- ") || AgentText.same(next, "-") || startsWithKey(next)) return null
        }
        rest = withoutComment(rest)
        val words = (listOf(rest) + continued.map(::withoutComment)).filter { it.isNotEmpty() }
        return if (words.isEmpty()) null else words.joinToString(" ")
    }

    /**
     * Sets a single-line value, or removes the key when [value] is null.
     * `name` leads the front matter and `description` follows it.
     */
    fun set(key: String, value: String?) {
        val lines = (header ?: emptyList()).toMutableList()
        val eol = if (crlf) "\r" else ""
        val line = value?.let { "$key: ${encode(it)}$eol" }
        val range = entryRange(key, lines)
        if (range != null) {
            lines.subList(range.first, range.last + 1).clear()
            if (line != null) lines.add(range.first, line)
        } else if (line != null) {
            when (key) {
                "name" -> lines.add(0, line)
                "description" -> lines.add(entryRange("name", lines)?.let { it.last + 1 } ?: 0, line)
                else -> lines.add(line)
            }
        } else {
            return
        }
        header = lines
    }

    override fun equals(other: Any?): Boolean =
        other is AgentFrontmatterDocument && other.header == header && other.gap == gap && other.body == body && other.crlf == crlf

    override fun hashCode(): Int = ((header.hashCode() * 31 + gap.hashCode()) * 31 + body.hashCode()) * 31 + crlf.hashCode()

    override fun toString(): String = "AgentFrontmatterDocument(header=$header, gap=$gap, body=$body, crlf=$crlf)"

    companion object {
        /** The blank lines the text starts with, each with its newline, and the rest. */
        internal fun splitGap(text: String): Pair<String, String> {
            var cut = 0
            for ((index, char) in text.withIndex()) {
                when (char) {
                    '\n' -> cut = index + 1
                    ' ', '\t', '\r' -> Unit
                    else -> break
                }
            }
            return text.substring(0, cut) to text.substring(cut)
        }

        /** The key's line and the indented lines that continue it. */
        internal fun entryRange(key: String, lines: List<String>): IntRange? {
            val start = lines.indexOfFirst { AgentText.hasPrefix(stripCR(it), "$key:") }
            if (start < 0) return null
            var end = start + 1
            var lastContent = start + 1
            while (end < lines.size) {
                val line = stripCR(lines[end])
                if (AgentText.trimSpaces(line).isEmpty()) {
                    end += 1
                    continue
                }
                val first = AgentText.first(line)
                if (first != " " && first != "\t") break
                end += 1
                lastContent = end
            }
            // Blank lines after the entry belong to the file, not to the key.
            return start until lastContent
        }

        /** Plain when YAML reads it back unchanged, double-quoted otherwise. */
        internal fun encode(value: String): String {
            if (isPlainSafe(value)) return value
            val out = StringBuilder("\"")
            value.codePoints().forEach { scalar ->
                when (scalar) {
                    '"'.code -> out.append("\\\"")
                    '\\'.code -> out.append("\\\\")
                    '\n'.code -> out.append("\\n")
                    '\t'.code -> out.append("\\t")
                    '\r'.code -> out.append("\\r")
                    else -> if (scalar < 0x20 || scalar == 0x7F) {
                        out.append("\\x").append(scalar.toString(16).uppercase(Locale.ROOT).padStart(2, '0'))
                    } else {
                        out.appendCodePoint(scalar)
                    }
                }
            }
            return out.append('"').toString()
        }

        /**
         * Swift's `Double(text) != nil || Int(text) != nil`: a decimal or
         * `0x` hexadecimal number, `inf`, `infinity`, or `nan` and `snan` with
         * an optional `(digits)` or `(0xhex)` payload; any case for the words,
         * an optional sign, and nothing around it.
         */
        internal fun readsAsNumber(text: String): Boolean {
            val rest = if (text.startsWith("+") || text.startsWith("-")) text.substring(1) else text
            if (equalsIgnoringAsciiCase(rest, "inf") || equalsIgnoringAsciiCase(rest, "infinity")) return true
            val word = when {
                startsIgnoringAsciiCase(rest, "snan") -> 4
                startsIgnoringAsciiCase(rest, "nan") -> 3
                else -> 0
            }
            if (word > 0) {
                val payload = rest.substring(word)
                if (payload.isEmpty()) return true
                if (payload.length < 2 || !payload.startsWith("(") || !payload.endsWith(")")) return false
                val inner = payload.substring(1, payload.length - 1)
                return if (inner.startsWith("0x")) inner.substring(2).all(::isHexDigit) else inner.all { it in '0'..'9' }
            }
            val hex = rest.startsWith("0x")
            val digit: (Char) -> Boolean = if (hex) ::isHexDigit else { ch -> ch in '0'..'9' }
            var at = if (hex) 2 else 0
            var digits = 0
            while (at < rest.length && digit(rest[at])) {
                at += 1
                digits += 1
            }
            if (at < rest.length && rest[at] == '.') {
                at += 1
                while (at < rest.length && digit(rest[at])) {
                    at += 1
                    digits += 1
                }
            }
            if (digits == 0) return false
            val exponent = if (hex) "pP" else "eE"
            if (at < rest.length && rest[at] in exponent) {
                at += 1
                if (at < rest.length && (rest[at] == '+' || rest[at] == '-')) at += 1
                val start = at
                while (at < rest.length && rest[at] in '0'..'9') at += 1
                if (at == start) return false
            }
            return at == rest.length
        }

        private fun isHexDigit(ch: Char): Boolean = ch in '0'..'9' || ch in 'a'..'f' || ch in 'A'..'F'

        private fun startsIgnoringAsciiCase(text: String, word: String): Boolean =
            text.length >= word.length && word.indices.all { asciiLower(text[it]) == word[it] }

        private fun equalsIgnoringAsciiCase(text: String, word: String): Boolean =
            text.length == word.length && startsIgnoringAsciiCase(text, word)

        private fun asciiLower(ch: Char): Char = if (ch in 'A'..'Z') ch + ('a' - 'A') else ch

        private const val INDICATORS = "-?:,[]{}#&*!|>'\"%@`"
        private val RESERVED = setOf("true", "false", "yes", "no", "on", "off", "null", "~", "y", "n")

        private fun isPlainSafe(value: String): Boolean {
            if (value.isEmpty()) return false
            val first = AgentText.first(value)
            if (isWhitespace(first) || isWhitespace(AgentText.last(value))) return false
            if (INDICATORS.any { AgentText.same(first, it.toString()) }) return false
            if (AgentText.contains(value, ": ") || AgentText.contains(value, " #") || AgentText.hasSuffix(value, ":")) return false
            if (value.any { it.code < 0x20 || it.code == 0x7F }) return false
            if (value.lowercase(Locale.ROOT) in RESERVED) return false
            return !readsAsNumber(value)
        }

        /** Swift's `Character.isWhitespace`, which goes by the first scalar. */
        private fun isWhitespace(character: String): Boolean = character.isNotEmpty() && AgentText.isWhitespace(character[0])

        private fun isFence(line: String): Boolean = line.trim { it == ' ' || it == '\t' || it == '\r' } == "---"

        private fun stripCR(line: String): String = if (line.endsWith('\r')) line.dropLast(1) else line

        private fun withoutComment(text: String): String {
            val at = AgentText.indexOf(text, " #")
            return if (at < 0) text else AgentText.trimSpaces(text.substring(0, at))
        }

        /**
         * Swift's `^[^\s:]+:(\s|$)`. Swift's regular expressions match whole
         * characters, so a colon with an accent on it is not a colon.
         */
        private fun startsWithKey(text: String): Boolean {
            val characters = AgentText.characters(text)
            var index = 0
            while (index < characters.size && !isWhitespace(characters[index]) && !AgentText.same(characters[index], ":")) {
                index += 1
            }
            if (index == 0 || index == characters.size || !AgentText.same(characters[index], ":")) return false
            return index + 1 == characters.size || isWhitespace(characters[index + 1])
        }

        /** `|` keeps line breaks, `>` folds lines into one paragraph. */
        private fun block(lines: List<String>, folded: Boolean): String {
            val indent = lines.firstOrNull { AgentText.trimSpaces(it).isNotEmpty() }?.let(AgentText::indentCount) ?: 0
            val trimmed = lines.map { it.substring(minOf(indent, AgentText.indentCount(it))) }.toMutableList()
            while (trimmed.isNotEmpty() && AgentText.trimSpaces(trimmed.last()).isEmpty()) trimmed.removeAt(trimmed.lastIndex)
            if (!folded) return trimmed.joinToString("\n")
            val out = StringBuilder()
            var previousBlank = true
            for (line in trimmed) {
                if (AgentText.trimSpaces(line).isEmpty()) {
                    out.append('\n')
                    previousBlank = true
                } else {
                    if (!previousBlank) out.append(' ')
                    out.append(line)
                    previousBlank = false
                }
            }
            return out.toString()
        }

        private fun doubleQuoted(text: String): String {
            val scalars = text.codePoints().toArray()
            val out = StringBuilder()
            var index = 1
            fun next(): Int? = if (index < scalars.size) scalars[index++] else null
            while (true) {
                val scalar = next() ?: break
                when (scalar) {
                    '"'.code -> return out.toString()
                    '\\'.code -> {
                        val escaped = next() ?: return out.toString()
                        when (escaped) {
                            'n'.code -> out.append('\n')
                            't'.code -> out.append('\t')
                            'r'.code -> out.append('\r')
                            '0'.code -> out.append('\u0000')
                            '"'.code, '\\'.code, '/'.code, ' '.code -> out.appendCodePoint(escaped)
                            'x'.code, 'u'.code, 'U'.code -> {
                                val count = when (escaped) {
                                    'x'.code -> 2
                                    'u'.code -> 4
                                    else -> 8
                                }
                                val hex = StringBuilder()
                                repeat(count) { next()?.let(hex::appendCodePoint) }
                                AgentText.scalar(hex.toString())?.let(out::appendCodePoint)
                            }
                            else -> out.appendCodePoint(escaped)
                        }
                    }
                    else -> out.appendCodePoint(scalar)
                }
            }
            // No closing quote: what was written, read as text.
            return out.toString()
        }

        private fun singleQuoted(text: String): String {
            val characters = AgentText.characters(text).drop(1)
            val out = StringBuilder()
            var index = 0
            while (index < characters.size) {
                if (AgentText.same(characters[index], "'")) {
                    if (index + 1 < characters.size && AgentText.same(characters[index + 1], "'")) {
                        out.append('\'')
                        index += 2
                        continue
                    }
                    return out.toString()
                }
                out.append(characters[index])
                index += 1
            }
            return out.toString()
        }
    }
}

// The kinds of documents

/** Front-matter files under an agent's folder that the Setup tab edits as forms. */
enum class AgentDocumentKind(val rawValue: String) {
    /** `skills/<name>/SKILL.md` */
    SKILL("skill"),

    /** `agents/<name>.md` (Claude Code) */
    SUBAGENT("subagent"),

    /** `commands/**/<name>.md` (Claude Code, the older form of a skill) */
    COMMAND("command"),

    /**
     * `projects/<project>/memory/<note>.md` (Claude Code's auto memory);
     * `memories/**/*.md` (the memories Codex writes from past threads)
     */
    MEMORY("memory"),

    /** `rules/**/<name>.md` (Claude Code) */
    RULE("rule"),
    ;

    /** Folder under the agent's home. */
    fun folder(agent: AgentKind): String = if (this == MEMORY && agent == AgentKind.CODEX) "memories" else folder

    /** Folder under Claude Code's home. */
    val folder: String
        get() = when (this) {
            SKILL -> "skills"
            SUBAGENT -> "agents"
            COMMAND -> "commands"
            MEMORY -> "projects"
            RULE -> "rules"
        }

    /**
     * New ones can be made from the app. Commands became skills, and
     * memory notes and rules are Claude Code's to write.
     */
    val canCreate: Boolean get() = this == SKILL || this == SUBAGENT

    /** The front matter carries the name and the file is named after it. */
    val namesFile: Boolean get() = this == SKILL || this == SUBAGENT

    fun available(agent: AgentKind): Boolean = when (agent) {
        AgentKind.CLAUDE -> true
        AgentKind.CODEX -> this == SKILL || this == MEMORY
        // Grok Build reads `agents/<name>.md` and `rules/*.md` as Claude Code does.
        AgentKind.GROK -> this == SKILL || this == SUBAGENT || this == RULE
        AgentKind.AGY -> this == SKILL
    }

    companion object {
        fun fromRawValue(raw: String): AgentDocumentKind? = entries.firstOrNull { it.rawValue == raw }
    }
}

/** One document as the lists show it. */
data class AgentDocumentSummary(
    val kind: AgentDocumentKind,
    /** The Markdown file. */
    val path: String,
    val name: String,
    val description: String?,
    /** The first lines of the text, for files without a description. */
    val excerpt: String?,
    /** Kept in step from elsewhere (a skill synced from the account); shown, not edited. */
    val readOnly: Boolean,
    /** Memory: the project folder the note belongs to. Commands: the namespace. */
    val group: String?,
) {
    val id: String get() = path

    /** What the item is on disk: a skill is its folder, the rest their file. */
    val itemPath: String get() = if (kind == AgentDocumentKind.SKILL) AgentPath.deletingLastComponent(path) else path
}

object AgentDocuments {
    const val DONE_MARKER = "xf-done"

    /** Front matter and a few lines of text per file are enough for a list. */
    internal const val HEAD_BYTES = 8 * 1024

    /** Prints, per file, its path, its front matter and its first three non-blank lines. */
    fun listCommand(kind: AgentDocumentKind, home: AgentHome): String {
        val root = AgentShell.quote(AgentPath.appending(home.path, kind.folder(home.kind)))
        val files = when (kind) {
            // Skills synced from the account sit one level deeper, under `synced/<account>/`.
            AgentDocumentKind.SKILL -> $$"""for f in "$r"/*/SKILL.md "$r"/synced/*/*/SKILL.md; do"""
            // MEMORY.md, memory_summary.md, raw_memories.md, rollout_summaries/…
            AgentDocumentKind.MEMORY -> if (home.kind == AgentKind.CODEX) {
                $$"""find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"""
            } else {
                $$"""for f in "$r"/*/memory/*.md; do"""
            }
            AgentDocumentKind.SUBAGENT, AgentDocumentKind.COMMAND, AgentDocumentKind.RULE ->
                $$"""find "$r" -type f -name '*.md' 2>/dev/null | sort | while IFS= read -r f; do"""
        }
        val head = $$"""awk 'NR==1 { if ($0 ~ /^---[ \t\r]*$/) { fm=1; next } } fm==1 && /^---[ \t\r]*$/ { fm=2; print "xf-body"; next } fm==1 { print; next } fm==0 { fm=2; print "xf-body" } fm==2 && NF>0 { print; n++; if (n>=3) exit }' "$f" 2>/dev/null | head -c $${HEAD_BYTES}"""
        return AgentShell.posix(
            listOf(
                "r=$root",
                files + $$""" [ -f "$f" ] || continue; echo "xf-doc $f"; """ + head + "; echo; echo xf-end; done",
                "echo $DONE_MARKER",
            ),
        )
    }

    /** Null when the output never reached the end marker. */
    fun parseList(output: String, kind: AgentDocumentKind, home: AgentHome): List<AgentDocumentSummary>? {
        val out = ArrayList<AgentDocumentSummary>()
        var path: String? = null
        var header = ArrayList<String>()
        var bodyLines = ArrayList<String>()
        var inBody = false
        var complete = false
        val root = AgentPath.appending(home.path, kind.folder(home.kind))

        fun finish() {
            val file = path ?: return
            path = null
            val name = AgentPath.lastComponent(file)
            // Claude Code's MEMORY.md indexes the notes beside it; Codex's is one of its memories.
            if (kind == AgentDocumentKind.MEMORY && home.kind == AgentKind.CLAUDE && name == "MEMORY.md") return
            val document = AgentFrontmatterDocument(header = header.toList(), body = "")
            out.add(
                summarize(
                    kind = kind,
                    agent = home.kind,
                    root = root,
                    path = file,
                    document = document,
                    excerpt = bodyLines.map(AgentText::trimSpaces).filter { it.isNotEmpty() },
                ),
            )
        }

        // Swift splits by character, so the "\n" of a CRLF does not end a line.
        // Every "\n" ends a line, CRLF included (as on iOS since it split by scalar).
        for (raw in output.split("\n")) {
            val line = if (raw.endsWith('\r')) raw.dropLast(1) else raw
            if (line == DONE_MARKER && path == null) {
                complete = true
            } else if (AgentText.hasPrefix(line, "xf-doc ")) {
                finish()
                path = line.substring(AgentText.prefixEnd(line, "xf-doc "))
                header = ArrayList()
                bodyLines = ArrayList()
                inBody = false
            } else if (line == "xf-end" && path != null) {
                finish()
            } else if (path != null) {
                if (line == "xf-body" && !inBody) {
                    inBody = true
                } else if (inBody) {
                    bodyLines.add(line)
                } else {
                    header.add(line)
                }
            }
        }
        if (!complete) return null
        return sorted(out)
    }

    internal fun summarize(
        kind: AgentDocumentKind,
        agent: AgentKind = AgentKind.CLAUDE,
        root: String,
        path: String,
        document: AgentFrontmatterDocument,
        excerpt: List<String>,
    ): AgentDocumentSummary {
        val file = AgentPath.lastComponent(path)
        val stem = AgentPath.deletingExtension(file)
        val folderName = AgentPath.lastComponent(AgentPath.deletingLastComponent(path))
        val inRoot = AgentText.prefixEnd(path, "$root/")
        val relative = if (inRoot >= 0) path.substring(inRoot) else file
        val given = document.value("name")?.takeIf { it.isNotEmpty() }
        var name: String
        var group: String? = null
        var readOnly = false
        when (kind) {
            AgentDocumentKind.SKILL -> {
                // A skill without a name is called after its folder.
                name = given ?: folderName
                readOnly = AgentText.hasPrefix(relative, "synced/")
            }
            AgentDocumentKind.SUBAGENT -> name = given ?: stem
            AgentDocumentKind.COMMAND, AgentDocumentKind.RULE -> {
                // A command is invoked by its file name; subfolders are namespaces.
                val parts = AgentText.split(AgentPath.deletingExtension(relative), '/')
                name = parts.joinToString(":")
                group = if (parts.size > 1) parts.dropLast(1).joinToString(":") else null
            }
            AgentDocumentKind.MEMORY -> if (agent == AgentKind.CODEX) {
                // memories/<file>.md, or a subfolder of them (rollout_summaries/…).
                name = given ?: stem
                val folders = AgentText.split(relative, '/').dropLast(1)
                group = if (folders.isEmpty()) null else folders.joinToString("/")
            } else {
                name = given ?: stem
                // projects/<project>/memory/<note>.md
                group = AgentText.split(relative, '/').firstOrNull()
            }
        }
        if (name.isEmpty()) name = stem
        val description = document.value("description")?.takeIf { it.isNotEmpty() }
        val firstLines = excerpt
            .map { if (AgentText.hasPrefix(it, "#")) AgentText.trimSpaces(AgentText.dropLeading(it, '#')) else it }
            .filter { it.isNotEmpty() }
        return AgentDocumentSummary(
            kind = kind,
            path = path,
            name = name,
            description = description,
            excerpt = firstLines.firstOrNull(),
            readOnly = readOnly,
            group = group,
        )
    }

    /**
     * The person's own first, then by group and name, in the order of
     * Foundation's `localizedStandardCompare` (case aside, numbers by value).
     */
    internal fun sorted(items: List<AgentDocumentSummary>): List<AgentDocumentSummary> =
        items.sortedWith { a, b ->
            when {
                a.readOnly != b.readOnly -> if (!a.readOnly) -1 else 1
                (a.group ?: "") != (b.group ?: "") -> AgentSettingsJson.KeyOrder.compare(a.group ?: "", b.group ?: "")
                else -> AgentSettingsJson.KeyOrder.compare(a.name, b.name)
            }
        }

    // Names

    /**
     * Why [name] cannot be a new skill's or subagent's name, as a string
     * resource name; null when it can. Lowercase letters, digits and hyphens:
     * what both Claude Code and Codex accept, and what makes a safe folder or
     * file name on any server.
     */
    fun nameProblem(name: String, kind: AgentDocumentKind): String? {
        if (name.isEmpty()) return "agent_name_required"
        val simple = name.length <= 64 &&
            (name[0] in 'a'..'z' || name[0] in '0'..'9') &&
            name.all { it in 'a'..'z' || it in '0'..'9' || it == '-' }
        if (!simple) return "agent_name_rule"
        if (kind == AgentDocumentKind.SKILL &&
            (name == "synced" || name.startsWith("anthropic-skills"))
        ) {
            return "agent_name_reserved"
        }
        return null
    }

    /** Where a new document goes: the folder to create and the file in it. */
    data class Location(val folder: String, val file: String)

    fun newLocation(kind: AgentDocumentKind, home: AgentHome, name: String): Location {
        val root = AgentPath.appending(home.path, kind.folder(home.kind))
        return when (kind) {
            AgentDocumentKind.SKILL -> Location(AgentPath.appending(root, name), "SKILL.md")
            else -> Location(root, "$name.md")
        }
    }

    /** The text of a new skill or subagent. */
    fun newText(kind: AgentDocumentKind, name: String, description: String, body: String): String {
        val document = AgentFrontmatterDocument(
            header = emptyList(),
            // A blank line after the front matter, as Claude Code's own examples have it.
            gap = if (body.isEmpty()) "" else "\n",
            // A body ending in "\r\n" already ends in a newline.
            body = if (body.isEmpty() || body.endsWith("\n")) body else body + "\n",
        )
        document.set("name", name)
        document.set("description", description)
        return document.text
    }
}
