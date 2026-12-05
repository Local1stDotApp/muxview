package app.local1st.muxview.agent

import java.io.IOException
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.CodingErrorAction

/**
 * What the Setup tab shows from Claude Code's `settings.json`, and the
 * single-key changes its pickers and switches make.
 */
data class AgentClaudeSettings(
    /** `model` as written; null when the file leaves it to Claude Code. */
    val model: String? = null,
    /** `permissions.defaultMode` as written. */
    val permissionMode: String? = null,
    /** `enabledPlugins`: `"name@marketplace": true | false`. */
    val enabledPlugins: Map<String, Boolean> = emptyMap(),
) {
    /** Reads the fields. An empty file is an empty settings object. */
    @Throws(IOException::class)
    constructor(settings: ByteArray) : this(root = AgentSettingsJson.read(settings))

    private constructor(root: Map<String, Any?>) : this(
        model = (root["model"] as? String)?.takeIf { it.isNotEmpty() },
        permissionMode = (root["permissions"] as? Map<*, *>)?.get("defaultMode") as? String,
        enabledPlugins = LinkedHashMap<String, Boolean>().also { plugins ->
            (root["enabledPlugins"] as? Map<*, *>)?.forEach { (key, value) ->
                AgentSettingsJson.bool(value)?.let { plugins[key as String] = it }
            }
        },
    )

    /** The row that stands for the file's model: "default" is the same as none. */
    val selectedModel: String? get() = if (model == "default") null else model

    /** The rows to offer: not set, the known aliases, and the file's own value when it is another. */
    val offeredModels: List<String?>
        get() {
            val known = listOf<String?>(null) + KNOWN_MODELS
            val selected = selectedModel
            return if (selected == null || selected in KNOWN_MODELS) known else known + selected
        }

    companion object {
        /** Models the picker offers. The raw values are Claude Code's aliases. */
        val KNOWN_MODELS: List<String> = listOf("opus", "sonnet", "haiku", "fable", "opusplan")

        /** Sets or clears `model`, keeping the rest of the file. */
        @Throws(IOException::class)
        fun applying(model: String?, settings: ByteArray): ByteArray {
            val root = AgentSettingsJson.read(settings)
            if (!model.isNullOrEmpty()) {
                root["model"] = model
            } else {
                root.remove("model")
            }
            return AgentSettingsJson.data(root)
        }

        /** Turns one plugin on or off, keeping the rest of the file. */
        @Throws(IOException::class)
        fun applyingPlugin(key: String, enabled: Boolean, settings: ByteArray): ByteArray {
            val root = AgentSettingsJson.read(settings)
            val plugins = LinkedHashMap<String, Any?>()
            (root["enabledPlugins"] as? Map<*, *>)?.forEach { (name, value) -> plugins[name as String] = value }
            plugins[key] = enabled
            root["enabledPlugins"] = plugins
            return AgentSettingsJson.data(root)
        }
    }
}

/**
 * Plugins Claude Code installed, from `plugins/installed_plugins.json`
 * (`{"version": 2, "plugins": {"name@marketplace": [...]}}`).
 */
object AgentPlugins {
    fun installed(data: ByteArray): List<String> {
        val root = try {
            AgentSettingsJson.read(data)
        } catch (_: IOException) {
            return emptyList()
        }
        val plugins = root["plugins"] as? Map<*, *> ?: return emptyList()
        return plugins.keys.map { it as String }.sortedWith(AgentSettingsJson.KeyOrder)
    }

    /** `name@marketplace` split for display; a key without `@` is all name. */
    fun split(key: String): Pair<String, String?> {
        val at = AgentText.lastIndex(key, '@')
        if (at <= 0) return key to null
        return key.substring(0, at) to key.substring(at + 1)
    }
}

/**
 * Reads and writes `settings.json` the way Foundation's `JSONSerialization`
 * does on iOS, so the same file saved from either platform comes out the same:
 * two-space indent, `"key": value`, sorted keys, `/` not escaped, an empty
 * object as an open and a close brace with a blank line between. Everything
 * a form does not touch goes through unchanged.
 *
 * The module's `Json` codec is not used here because it turns every number
 * into a `Double` and prints compact text. Numbers are kept as written.
 */
internal object AgentSettingsJson {
    /** A number exactly as the file spells it. */
    class Numeral(val text: String)

    /** The root object. An empty or blank file is an empty settings object. */
    @Throws(IOException::class)
    fun read(data: ByteArray): LinkedHashMap<String, Any?> {
        if (data.all { it == 0x20.toByte() || it == 0x0A.toByte() || it == 0x0D.toByte() || it == 0x09.toByte() }) {
            return LinkedHashMap()
        }
        val root = Reader(decode(data)).document()
        if (root !is Map<*, *>) throw IOException("settings.json is not a JSON object")
        val result = LinkedHashMap<String, Any?>()
        root.forEach { (key, value) -> result[key as String] = value }
        return result
    }

    /** The file's text, with the line break it ends in. */
    @Throws(IOException::class)
    fun data(root: Map<String, Any?>): ByteArray = (write(root) + "\n").toByteArray(Charsets.UTF_8)

    fun write(root: Map<String, Any?>): String = StringBuilder().also { write(root, 0, it) }.toString()

    /**
     * Foundation's `as? Bool` on a value it read: true and false, and also a
     * number equal to 1 or 0 (`"x": 1` reads as on).
     */
    fun bool(value: Any?): Boolean? = when (value) {
        is Boolean -> value
        is Numeral -> {
            val number = value.text.toDouble()
            if (number == 1.0) true else if (number == 0.0) false else null
        }
        else -> null
    }

    private fun decode(data: ByteArray): String {
        val bom = data.size >= 3 && data[0] == 0xEF.toByte() && data[1] == 0xBB.toByte() && data[2] == 0xBF.toByte()
        val start = if (bom) 3 else 0
        val decoder = Charsets.UTF_8.newDecoder()
            .onMalformedInput(CodingErrorAction.REPORT)
            .onUnmappableCharacter(CodingErrorAction.REPORT)
        return try {
            decoder.decode(ByteBuffer.wrap(data, start, data.size - start)).toString()
        } catch (_: CharacterCodingException) {
            // Decoding leniently would write replacement characters back into the file.
            throw IOException("settings.json is not valid UTF-8")
        }
    }

    private class Reader(private val text: String) {
        private var at = 0

        fun document(): Any? {
            skipSpace()
            val value = value()
            skipSpace()
            if (at != text.length) fail()
            return value
        }

        private fun value(): Any? = when (peek()) {
            '{' -> obj()
            '[' -> array()
            '"' -> string()
            't' -> word("true", true)
            'f' -> word("false", false)
            'n' -> word("null", null)
            else -> number()
        }

        private fun obj(): Map<String, Any?> {
            val map = LinkedHashMap<String, Any?>()
            at += 1
            skipSpace()
            if (peek() == '}') {
                at += 1
                return map
            }
            while (true) {
                if (peek() != '"') fail()
                val key = string()
                skipSpace()
                if (peek() != ':') fail()
                at += 1
                skipSpace()
                val value = value()
                // Foundation keeps the first of a repeated key.
                if (key !in map) map[key] = value
                if (closes('}')) return map
            }
        }

        private fun array(): List<Any?> {
            val items = ArrayList<Any?>()
            at += 1
            skipSpace()
            if (peek() == ']') {
                at += 1
                return items
            }
            while (true) {
                items.add(value())
                if (closes(']')) return items
            }
        }

        /** After a value: true at the closing bracket, false when another value follows. */
        private fun closes(bracket: Char): Boolean {
            skipSpace()
            when (peek()) {
                bracket -> at += 1
                ',' -> {
                    at += 1
                    skipSpace()
                    // Foundation lets one comma before the closing bracket pass.
                    if (peek() != bracket) return false
                    at += 1
                }
                else -> fail()
            }
            return true
        }

        private fun string(): String {
            val out = StringBuilder()
            at += 1
            while (true) {
                val ch = peek()
                at += 1
                when {
                    ch == '"' -> return out.toString()
                    ch == '\\' -> escape(out)
                    ch < ' ' -> fail()
                    else -> out.append(ch)
                }
            }
        }

        private fun escape(out: StringBuilder) {
            val ch = peek()
            at += 1
            when (ch) {
                '"', '\\', '/' -> out.append(ch)
                'b' -> out.append('\b')
                'f' -> out.append('\u000C')
                'n' -> out.append('\n')
                'r' -> out.append('\r')
                't' -> out.append('\t')
                'u' -> {
                    val unit = hex()
                    if (unit.isLowSurrogate()) fail()
                    out.append(unit)
                    if (unit.isHighSurrogate()) {
                        if (!text.startsWith("\\u", at)) fail()
                        at += 2
                        val low = hex()
                        if (!low.isLowSurrogate()) fail()
                        out.append(low)
                    }
                }
                else -> fail()
            }
        }

        private fun hex(): Char {
            if (at + 4 > text.length) fail()
            var code = 0
            repeat(4) {
                val digit = Character.digit(text[at], 16)
                if (digit < 0 || text[at].code > 0x7F) fail()
                code = code * 16 + digit
                at += 1
            }
            return code.toChar()
        }

        private fun number(): Numeral {
            val start = at
            if (peek() == '-') at += 1
            val whole = digits()
            if (whole == 0 || (whole > 1 && text[at - whole] == '0')) fail()
            if (at < text.length && text[at] == '.') {
                at += 1
                if (digits() == 0) fail()
            }
            if (at < text.length && (text[at] == 'e' || text[at] == 'E')) {
                at += 1
                if (at < text.length && (text[at] == '+' || text[at] == '-')) at += 1
                if (digits() == 0) fail()
            }
            return Numeral(text.substring(start, at))
        }

        private fun digits(): Int {
            val start = at
            while (at < text.length && text[at] in '0'..'9') at += 1
            return at - start
        }

        private fun word(word: String, value: Any?): Any? {
            if (!text.startsWith(word, at)) fail()
            at += word.length
            return value
        }

        private fun skipSpace() {
            while (at < text.length && (text[at] == ' ' || text[at] == '\n' || text[at] == '\r' || text[at] == '\t')) at += 1
        }

        private fun peek(): Char = if (at < text.length) text[at] else fail()

        private fun fail(): Nothing = throw IOException("settings.json is not valid JSON (character $at)")
    }

    private fun write(value: Any?, depth: Int, out: StringBuilder) {
        when (value) {
            null -> out.append("null")
            is String -> quote(value, out)
            is Boolean -> out.append(value)
            is Numeral -> out.append(value.text)
            is Map<*, *> -> {
                val keys = value.keys.map { it as String }.sortedWith(KeyOrder)
                block('{', '}', keys.size, depth, out) { index ->
                    quote(keys[index], out)
                    out.append(": ")
                    write(value[keys[index]], depth + 1, out)
                }
            }
            is List<*> -> block('[', ']', value.size, depth, out) { index -> write(value[index], depth + 1, out) }
            else -> throw IOException("settings.json holds a value that cannot be written")
        }
    }

    private inline fun block(open: Char, close: Char, count: Int, depth: Int, out: StringBuilder, item: (Int) -> Unit) {
        out.append(open).append('\n')
        for (index in 0 until count) {
            repeat(depth + 1) { out.append("  ") }
            item(index)
            if (index < count - 1) out.append(',')
            out.append('\n')
        }
        // Foundation prints an empty object or array with a blank line inside.
        if (count == 0) out.append('\n')
        repeat(depth) { out.append("  ") }
        out.append(close)
    }

    private fun quote(text: String, out: StringBuilder) {
        out.append('"')
        for (ch in text) {
            when (ch) {
                '"' -> out.append("\\\"")
                '\\' -> out.append("\\\\")
                '\n' -> out.append("\\n")
                '\r' -> out.append("\\r")
                '\t' -> out.append("\\t")
                '\b' -> out.append("\\b")
                '\u000C' -> out.append("\\f")
                else -> if (ch < ' ') out.append("\\u00").append(ch.code.toString(16).padStart(2, '0')) else out.append(ch)
            }
        }
        out.append('"')
    }

    /**
     * The order Foundation's `.sortedKeys` gives on iOS, which is also what
     * `localizedStandardCompare` gives and not plain code order: punctuation,
     * then digits, then letters; letters without regard to case; runs of
     * digits by their value (`item2` before `item10`). When that leaves two
     * keys level, the first place they differ decides: lowercase before
     * uppercase, fewer leading zeros first.
     *
     * Checked against Foundation for printable ASCII. Other characters sort
     * after the letters in code order, where Foundation would file `é` next
     * to `e`.
     */
    object KeyOrder : Comparator<String> {
        private const val MARKS = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$"

        override fun compare(a: String, b: String): Int {
            var i = 0
            var j = 0
            var tie = 0
            while (i < a.length && j < b.length) {
                if (a[i] in '0'..'9' && b[j] in '0'..'9') {
                    val endA = digitsEnd(a, i)
                    val endB = digitsEnd(b, j)
                    val startA = zerosEnd(a, i, endA)
                    val startB = zerosEnd(b, j, endB)
                    if (endA - startA != endB - startB) return (endA - startA).compareTo(endB - startB)
                    for (offset in 0 until endA - startA) {
                        if (a[startA + offset] != b[startB + offset]) return a[startA + offset].compareTo(b[startB + offset])
                    }
                    if (tie == 0) tie = (endA - i).compareTo(endB - j)
                    i = endA
                    j = endB
                    continue
                }
                val order = rank(a[i]).compareTo(rank(b[j]))
                if (order != 0) return order
                if (tie == 0 && a[i] != b[j]) tie = if (a[i] in 'a'..'z') -1 else 1
                i += 1
                j += 1
            }
            val rest = (a.length - i).compareTo(b.length - j)
            return if (rest != 0) rest else tie
        }

        private fun rank(ch: Char): Int {
            val mark = MARKS.indexOf(ch)
            return when {
                mark >= 0 -> mark
                ch in '0'..'9' -> 100
                ch in 'a'..'z' -> 200 + (ch - 'a')
                ch in 'A'..'Z' -> 200 + (ch - 'A')
                else -> 1000 + ch.code
            }
        }

        private fun digitsEnd(text: String, from: Int): Int {
            var end = from
            while (end < text.length && text[end] in '0'..'9') end += 1
            return end
        }

        private fun zerosEnd(text: String, from: Int, end: Int): Int {
            var start = from
            while (start < end && text[start] == '0') start += 1
            return start
        }
    }
}
