package app.local1st.muxview.agent

import java.text.BreakIterator
import java.text.Normalizer
import java.util.Locale

/**
 * A coding agent whose home folder XFiles opens as an app instead of a tree
 * of files.
 */
enum class AgentKind(val rawValue: String) {
    CLAUDE("claude"),
    CODEX("codex"),

    /** xAI's Grok Build CLI (`grok`). */
    GROK("grok"),

    /** Google's Antigravity CLI (`agy`). */
    AGY("agy"),
    ;

    /**
     * The agent's own folder, relative to the login's home directory. The
     * Antigravity CLI keeps its own inside `~/.gemini`, which it shares with
     * Google's other tools.
     */
    val folderName: String
        get() = when (this) {
            CLAUDE -> ".claude"
            CODEX -> ".codex"
            GROK -> ".grok"
            AGY -> ".gemini/antigravity-cli"
        }

    /** The folder's own name, the last part of [folderName]. */
    val folderLeafName: String get() = folderName.substringAfterLast('/')

    /** Product name; not translated. */
    val displayName: String
        get() = when (this) {
            CLAUDE -> "Claude Code"
            CODEX -> "Codex"
            GROK -> "Grok Build"
            AGY -> "Antigravity CLI"
        }

    /** Who speaks in a conversation; not translated. */
    val speakerName: String
        get() = when (this) {
            CLAUDE -> "Claude"
            CODEX -> "Codex"
            GROK -> "Grok"
            AGY -> "Antigravity"
        }

    /** `herdr agent start --kind`, and the label Herdr reports for a pane. */
    val herdrKind: String get() = rawValue

    /**
     * The source name the agent's Herdr integration hook reports a session
     * under; Herdr takes a session only from it.
     */
    val herdrSource: String get() = if (this == AGY) "herdr:antigravity_cli" else "herdr:$herdrKind"

    /** The command that starts the agent. */
    val binaryName: String get() = rawValue

    /**
     * Folders that hold session logs, as a glob under the home folder.
     * Claude Code keeps one folder per project; Codex one per day; Grok one
     * per session inside one per working folder; the Antigravity CLI one per
     * conversation.
     */
    internal val sessionDirGlob: String
        get() = when (this) {
            CLAUDE -> "projects/*/"
            CODEX -> "sessions/*/*/*/"
            GROK -> "sessions/*/*/"
            AGY -> "brain/*/.system_generated/logs/"
        }

    /**
     * The log file in each of those folders, as a glob: every `.jsonl` for
     * Claude Code and Codex, the one conversation file for Grok and the
     * Antigravity CLI (their folders also hold event logs).
     */
    internal val sessionFileGlob: String
        get() = when (this) {
            CLAUDE, CODEX -> "*.jsonl"
            GROK -> "chat_history.jsonl"
            AGY -> "transcript_full.jsonl"
        }

    /** The agent's own instructions file in its home folder. */
    val instructionsFileName: String
        get() = when (this) {
            CLAUDE -> "CLAUDE.md"
            CODEX, GROK -> "AGENTS.md"
            AGY -> "GEMINI.md"
        }

    /**
     * Where the instructions file is, for the agent at [home]. The
     * Antigravity CLI reads `~/.gemini/GEMINI.md`, next to its folder, as the
     * Antigravity app does.
     */
    fun instructionsPath(home: String): String {
        val folder = if (this == AGY) home.trimEnd('/').substringBeforeLast('/') else home.trimEnd('/')
        return "$folder/$instructionsFileName"
    }

    val settingsFileName: String
        get() = when (this) {
            CLAUDE, AGY -> "settings.json"
            CODEX, GROK -> "config.toml"
        }

    /**
     * Whether a new session takes its id from XFiles at start
     * (`--session-id`), so its log is known before it is written. Codex and
     * the Antigravity CLI pick their own.
     */
    val takesSessionId: Boolean get() = this == CLAUDE || this == GROK

    companion object {
        fun fromRawValue(rawValue: String): AgentKind? = entries.firstOrNull { it.rawValue == rawValue }

        /**
         * The kind whose folder is named [forFolderName], the folder's own
         * name (not a path). A cheap first check; the store says whether the
         * folder at that path is the agent's.
         */
        fun kind(forFolderName: String): AgentKind? = entries.firstOrNull { it.folderLeafName == forFolderName }
    }
}

/** Where an agent lives on one server. */
data class AgentHome(
    val kind: AgentKind,
    /** Absolute path of the folder, e.g. `/home/dev/.claude`. */
    val path: String,
    /** Whether the agent's command is on PATH, so a new session can start. */
    val binaryInstalled: Boolean,
)

/** One `exec` that finds the agents' folders on a server. */
/** What the agent check found on a server. */
data class AgentServer(
    /** The agents' folders. */
    val homes: List<AgentHome>,
    /** Rex is installed, so its terminals' agents can be reached without Herdr. */
    val rex: Boolean,
)

object AgentProbe {
    const val DONE_MARKER = "xf-done"
    internal const val REX_MARKER = "xf-rex"

    fun command(): String {
        // `kind:folder` pairs; a folder never holds a colon or a space.
        val pairs = AgentKind.entries.joinToString(" ") { "${it.rawValue}:${it.folderName}" }
        // A new session starts in a Herdr pane, which runs the person's
        // interactive shell. Tools installed through nvm or a line in .zshrc
        // are only on that shell's PATH, so it is asked too (for at most a
        // few seconds: an rc file may start something that never returns).
        val has = $$"""has() { command -v "$1" >/dev/null 2>&1 && return 0; """ +
            $$"""${SHELL:-/bin/sh} -ic "command -v $1" >/dev/null 2>&1 </dev/null & p=$!; """ +
            $$"""(sleep 5; kill $p 2>/dev/null) >/dev/null 2>&1 & k=$!; """ +
            $$"""wait $p; r=$?; kill $k 2>/dev/null; return $r; }"""
        return AgentShell.login(
            listOf(
                has,
                $$"""for p in $${pairs}; do a=${p%%:*}; d=${p#*:}; [ -d "$HOME/$d" ] && echo "xf-agent $a $HOME/$d" && has $a && echo "xf-bin $a"; done""",
                Rex.RESOLVE,
                $$"""[ -n "$rx" ] && echo $$REX_MARKER""",
                "echo $DONE_MARKER",
            ),
        )
    }

    /** The folders and Rex, or null as [parse] says. */
    fun parseServer(output: String): AgentServer? {
        val homes = parse(output) ?: return null
        return AgentServer(homes, AgentText.lines(output).any { AgentText.trimSpaces(it) == REX_MARKER })
    }

    /**
     * Null when the output never reached the end marker (a failed exec must
     * not read as "no agents here").
     */
    fun parse(output: String): List<AgentHome>? {
        val paths = HashMap<AgentKind, String>()
        val binaries = HashSet<AgentKind>()
        var complete = false
        for (raw in AgentText.lines(output)) {
            val line = AgentText.trimSpaces(raw)
            if (line == DONE_MARKER) {
                complete = true
            } else if (line.startsWith("xf-agent ")) {
                val rest = line.substring("xf-agent ".length)
                val space = rest.indexOf(' ')
                if (space < 0) continue
                val kind = AgentKind.fromRawValue(rest.substring(0, space)) ?: continue
                val path = AgentText.trimSpaces(rest.substring(space + 1))
                if (path.startsWith("/")) paths[kind] = path
            } else if (line.startsWith("xf-bin ")) {
                AgentKind.fromRawValue(line.substring("xf-bin ".length))?.let { binaries.add(it) }
            }
        }
        if (!complete) return null
        return AgentKind.entries.mapNotNull { kind ->
            paths[kind]?.let { AgentHome(kind = kind, path = it, binaryInstalled = kind in binaries) }
        }
    }
}

/**
 * Wraps a script for SSH `exec` the way the terminal attach does: the login
 * shell with the same PATH, so "found" here means the terminal finds it too.
 */
object AgentShell {
    /**
     * The same as `AgentShell.pathExport` in
     * `apple/Sources/MuxviewCore/Agents/AgentKind.swift`; keep the two the same.
     */
    const val PATH_EXPORT =
        "export PATH=\"\$HOME/bin:/opt/homebrew/bin:/usr/local/bin:\$PATH:\$HOME/.local/bin:" +
            "\$HOME/.cargo/bin:\$HOME/.nix-profile/bin:/home/linuxbrew/.linuxbrew/bin:/snap/bin\""

    fun quote(text: String): String = "'" + text.replace("'", "'\\''") + "'"

    fun login(lines: List<String>): String {
        val script = (listOf(PATH_EXPORT) + lines).joinToString("; ")
        return $$"exec ${SHELL:-/bin/sh} -lc " + quote(script)
    }

    /**
     * For scripts that only read files with `find`, `awk` and `head`: plain
     * POSIX `sh`, whatever the login shell. zsh, a common login shell, stops
     * a whole script when a `for` loop's glob matches nothing.
     */
    fun posix(lines: List<String>): String = "exec /bin/sh -c " + quote(lines.joinToString("; "))
}

/** How the agent screens show a path. */
object AgentDisplay {
    /**
     * The path between Unicode left-to-right isolate marks. A path reads left
     * to right in every language; without them, an Arabic or Hebrew line moves
     * the leading "~/." to its far end ("claude./~").
     */
    fun path(path: String): String = "\u2066" + path + "\u2069"
}

/**
 * Text handling the Swift original gets from Foundation, spelled out so both
 * platforms read a server's output the same way.
 */
internal object AgentText {
    private val newline = Regex("\r\n|[\n\u000B\u000C\r\u0085  ]")

    /** Swift's `split(whereSeparator: \.isNewline)`: every Unicode line break, CRLF as one. */
    fun lines(text: String, omitEmpty: Boolean = true): List<String> {
        val parts = text.split(newline)
        return if (omitEmpty) parts.filter { it.isNotEmpty() } else parts
    }

    /**
     * `CharacterSet.whitespaces`: spaces and tabs, not line breaks. Foundation
     * still counts the zero-width space, which Unicode no longer calls a space.
     */
    fun isSpace(ch: Char): Boolean = ch == '\t' || ch == '\u200B' || ch.category == CharCategory.SPACE_SEPARATOR

    /** `CharacterSet.whitespacesAndNewlines`. */
    fun isSpaceOrNewline(ch: Char): Boolean = isSpace(ch) || isNewline(ch)

    /** Swift's `Character.isWhitespace`, which leaves the zero-width space alone. */
    fun isWhitespace(ch: Char): Boolean = ch != '\u200B' && isSpaceOrNewline(ch)

    private fun isNewline(ch: Char): Boolean = ch in '\n'..'\r' || ch == '\u0085' || ch == '\u2028' || ch == '\u2029'

    fun trimSpaces(text: String): String = text.trim(::isSpace)

    /**
     * User-perceived characters, which is what Swift counts. Cutting by
     * UTF-16 unit instead would split an emoji in two.
     */
    fun characters(text: String): List<String> {
        val bounds = bounds(text)
        return List(bounds.size - 1) { text.substring(bounds[it], bounds[it + 1]) }
    }

    // Swift's String API works on those characters, and compares them by
    // canonical equivalence: "\r\n" is one character, a space followed by a
    // combining accent is not a space, and "é" equals "e" + U+0301. The
    // helpers below give the same answers, by UTF-16 offset.

    /** Where each character starts, then the text's length. */
    private fun bounds(text: String): IntArray {
        if (isAscii(text)) {
            val out = IntArray(text.length + 1)
            var count = 0
            for (index in text.indices) {
                if (index == 0 || text[index - 1] != '\r' || text[index] != '\n') out[count++] = index
            }
            out[count++] = text.length
            return out.copyOf(count)
        }
        val breaks = BreakIterator.getCharacterInstance(Locale.ROOT)
        breaks.setText(text)
        val out = ArrayList<Int>()
        var at = breaks.first()
        while (at != BreakIterator.DONE) {
            out.add(at)
            at = breaks.next()
        }
        return out.toIntArray()
    }

    private fun isAscii(text: String): Boolean = text.all { it.code < 0x80 }

    /** A character starts or ends at this UTF-16 offset. */
    fun isBoundary(text: String, index: Int): Boolean {
        if (index <= 0 || index >= text.length) return true
        val before = text[index - 1]
        val after = text[index]
        if (before.code < 0x80 && after.code < 0x80) return before != '\r' || after != '\n'
        val breaks = BreakIterator.getCharacterInstance(Locale.ROOT)
        breaks.setText(text)
        return breaks.isBoundary(index)
    }

    /** Swift's `==` on strings: canonical equivalence. */
    fun same(a: String, b: String): Boolean {
        if (a == b) return true
        if (isAscii(a) && isAscii(b)) return false
        return Normalizer.normalize(a, Normalizer.Form.NFC) == Normalizer.normalize(b, Normalizer.Form.NFC)
    }

    /** The character between two bounds is `ch`. */
    private fun isCharacter(text: String, start: Int, end: Int, ch: Char): Boolean =
        if (end - start == 1 && text[start] == ch) true else text[start].code >= 0x80 && same(text.substring(start, end), ch.toString())

    /** Swift's `hasPrefix`: the UTF-16 offset in `text` just after the prefix, or -1. */
    fun prefixEnd(text: String, prefix: String): Int {
        if (prefix.isEmpty()) return 0
        if (text.startsWith(prefix)) return if (isBoundary(text, prefix.length)) prefix.length else -1
        if (text.isEmpty()) return -1
        // A character that starts with an ASCII character only equals one that starts with the same one.
        if (text[0].code < 0x80 && prefix[0].code < 0x80 && text[0] != prefix[0]) return -1
        if (isAscii(text) && isAscii(prefix)) return -1
        val b = bounds(prefix)
        val breaks = BreakIterator.getCharacterInstance(Locale.ROOT)
        breaks.setText(text)
        var start = breaks.first()
        for (k in 0 until b.size - 1) {
            val end = breaks.next()
            if (end == BreakIterator.DONE || !same(text.substring(start, end), prefix.substring(b[k], b[k + 1]))) return -1
            start = end
        }
        return start
    }

    fun hasPrefix(text: String, prefix: String): Boolean = prefixEnd(text, prefix) >= 0

    /** Swift's `hasSuffix`. */
    fun hasSuffix(text: String, suffix: String): Boolean {
        if (suffix.isEmpty()) return true
        if (text.endsWith(suffix)) return isBoundary(text, text.length - suffix.length)
        if (text.isEmpty()) return false
        if (text.last().code < 0x80 && suffix.last().code < 0x80 && text.last() != suffix.last()) return false
        if (isAscii(text) && isAscii(suffix)) return false
        val a = bounds(text)
        val b = bounds(suffix)
        val count = b.size - 1
        val total = a.size - 1
        if (count > total) return false
        for (k in 0 until count) {
            val at = total - count + k
            if (!same(text.substring(a[at], a[at + 1]), suffix.substring(b[k], b[k + 1]))) return false
        }
        return true
    }

    /** Swift's `range(of:)` and `contains(_:)` for a non-empty string: whole characters only. */
    fun indexOf(text: String, needle: String): Int {
        require(needle.isNotEmpty())
        if (isAscii(text) && isAscii(needle)) {
            var from = 0
            while (true) {
                val at = text.indexOf(needle, from)
                if (at < 0) return -1
                if (isBoundary(text, at) && isBoundary(text, at + needle.length)) return at
                from = at + 1
            }
        }
        val a = bounds(text)
        val b = bounds(needle)
        val count = b.size - 1
        for (start in 0..a.size - 1 - count) {
            val matches = (0 until count).all { k ->
                same(text.substring(a[start + k], a[start + k + 1]), needle.substring(b[k], b[k + 1]))
            }
            if (matches) return a[start]
        }
        return -1
    }

    fun contains(text: String, needle: String): Boolean = indexOf(text, needle) >= 0

    /** Swift's `firstIndex(of:)` for a character: a UTF-16 offset, or -1. */
    fun firstIndex(text: String, ch: Char): Int {
        val bounds = bounds(text)
        for (k in 0 until bounds.size - 1) {
            if (isCharacter(text, bounds[k], bounds[k + 1], ch)) return bounds[k]
        }
        return -1
    }

    /** Swift's `lastIndex(of:)` for a character: a UTF-16 offset, or -1. */
    fun lastIndex(text: String, ch: Char): Int {
        val bounds = bounds(text)
        for (k in bounds.size - 2 downTo 0) {
            if (isCharacter(text, bounds[k], bounds[k + 1], ch)) return bounds[k]
        }
        return -1
    }

    /** Swift's `split(separator:omittingEmptySubsequences:)` on a character. */
    fun split(text: String, separator: Char, omitEmpty: Boolean = true): List<String> {
        val bounds = bounds(text)
        val out = ArrayList<String>()
        var start = 0
        for (k in 0 until bounds.size - 1) {
            if (!isCharacter(text, bounds[k], bounds[k + 1], separator)) continue
            val piece = text.substring(start, bounds[k])
            if (!omitEmpty || piece.isNotEmpty()) out.add(piece)
            start = bounds[k + 1]
        }
        val last = text.substring(start)
        if (!omitEmpty || last.isNotEmpty()) out.add(last)
        return out
    }


    /** Swift's `drop(while:)` on the characters `ch`. */
    fun dropLeading(text: String, ch: Char): String {
        val bounds = bounds(text)
        var k = 0
        while (k < bounds.size - 1 && isCharacter(text, bounds[k], bounds[k + 1], ch)) k += 1
        return text.substring(bounds[k])
    }

    /** How many characters at the start are a space or a tab, each on its own. */
    fun indentCount(text: String): Int {
        var count = 0
        while (count < text.length && (text[count] == '\t' || text[count] == ' ') && isBoundary(text, count + 1)) count += 1
        return count
    }

    /**
     * Swift's `UInt32(text, radix: 16)` then `Unicode.Scalar(_:)`: an
     * optional sign and ASCII hex digits, a code point that is not a surrogate.
     */
    fun scalar(hex: String): Int? {
        val negative = hex.startsWith("-")
        var index = if (negative || hex.startsWith("+")) 1 else 0
        if (index == hex.length) return null
        var value = 0L
        while (index < hex.length) {
            val digit = Character.digit(hex[index], 16)
            if (digit < 0 || hex[index].code >= 0x80) return null
            value = value * 16 + digit
            if (value > 0xFFFF_FFFFL) return null
            index += 1
        }
        if (negative && value != 0L) return null
        return if (value < 0xD800 || value in 0xE000..0x10FFFF) value.toInt() else null
    }

    /** Swift's `Int(text)`: an optional sign and ASCII digits, nothing else. */
    fun integer(text: String): Long? {
        val start = if (text.startsWith("+") || text.startsWith("-")) 1 else 0
        if (start == text.length || (start until text.length).any { text[it] !in '0'..'9' }) return null
        return text.toLongOrNull()
    }

    /** The first character; empty for empty text. */
    fun first(text: String): String {
        if (text.isEmpty()) return text
        val bounds = bounds(text)
        return text.substring(0, bounds[1])
    }

    /** The last character; empty for empty text. */
    fun last(text: String): String {
        if (text.isEmpty()) return text
        val bounds = bounds(text)
        return text.substring(bounds[bounds.size - 2])
    }

    fun prefix(text: String, count: Int): String {
        if (text.length <= count) return text
        val characters = characters(text)
        return if (characters.size <= count) text else characters.subList(0, count).joinToString("")
    }

    fun dropLast(text: String): String {
        if (text.isEmpty()) return text
        val breaks = BreakIterator.getCharacterInstance(Locale.ROOT)
        breaks.setText(text)
        breaks.last()
        val start = breaks.previous()
        return if (start == BreakIterator.DONE) "" else text.substring(0, start)
    }

    /** One ASCII letter or digit, as Swift's `isASCII && (isLetter || isNumber)`. */
    fun isAsciiAlphanumeric(character: String): Boolean =
        character.length == 1 && (character[0] in 'a'..'z' || character[0] in 'A'..'Z' || character[0] in '0'..'9')
}
