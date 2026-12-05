package app.local1st.muxview.json

/**
 * Small JSON object/array codec used by Dropbox and OneDrive.
 * Avoids Android's unit-test stub of `org.json`.
 */
sealed class JsonVal {
    data class Obj(val map: LinkedHashMap<String, JsonVal>) : JsonVal()
    data class Arr(val items: List<JsonVal>) : JsonVal()
    data class Str(val value: String) : JsonVal()
    data class Num(val value: Double) : JsonVal()
    data class Bool(val value: Boolean) : JsonVal()
    data object Null : JsonVal()

    fun obj(): Map<String, JsonVal> = (this as? Obj)?.map ?: emptyMap()
    fun arr(): List<JsonVal> = (this as? Arr)?.items ?: emptyList()
    fun str(default: String = ""): String = when (this) {
        is Str -> value
        is Num -> if (value == value.toLong().toDouble()) value.toLong().toString() else value.toString()
        is Bool -> value.toString()
        else -> default
    }
    fun long(default: Long = 0L): Long = when (this) {
        is Num -> value.toLong()
        is Str -> value.toLongOrNull() ?: default
        else -> default
    }
    fun bool(default: Boolean = false): Boolean = when (this) {
        is Bool -> value
        else -> default
    }
    operator fun get(key: String): JsonVal? = (this as? Obj)?.map?.get(key)
}

object Json {
    fun parse(text: String): JsonVal = Parser(text).parseValue()

    /** Like [parse], but only a text that is one JSON value and nothing more. */
    fun parseWhole(text: String): JsonVal = Parser(text).parseWhole()

    fun obj(vararg pairs: Pair<String, Any?>): String = stringify(pairs.toMap())

    fun stringify(value: Any?): String = when (value) {
        null -> "null"
        is JsonVal.Obj -> stringify(value.map)
        is JsonVal.Arr -> stringify(value.items)
        is JsonVal.Str -> quote(value.value)
        is JsonVal.Num -> number(value.value)
        is JsonVal.Bool -> if (value.value) "true" else "false"
        is JsonVal.Null -> "null"
        is String -> quote(value)
        is Boolean -> if (value) "true" else "false"
        is Int, is Long, is Short, is Byte -> value.toString()
        is Float, is Double -> number((value as Number).toDouble())
        is Map<*, *> -> value.entries.joinToString(",", "{", "}") { (k, v) ->
            "${quote(k.toString())}:${stringify(v)}"
        }
        is Iterable<*> -> value.joinToString(",", "[", "]") { stringify(it) }
        else -> quote(value.toString())
    }

    private fun number(d: Double): String {
        val l = d.toLong()
        return if (d == l.toDouble()) l.toString() else d.toString()
    }

    private fun quote(s: String): String {
        val out = StringBuilder(s.length + 2)
        out.append('"')
        for (ch in s) {
            when (ch) {
                '\\' -> out.append("\\\\")
                '"' -> out.append("\\\"")
                '\n' -> out.append("\\n")
                '\r' -> out.append("\\r")
                '\t' -> out.append("\\t")
                else -> if (ch.code < 0x20) {
                    out.append("\\u").append(ch.code.toString(16).padStart(4, '0'))
                } else {
                    out.append(ch)
                }
            }
        }
        out.append('"')
        return out.toString()
    }

    private class Parser(private val src: String) {
        private var i = 0

        fun parseWhole(): JsonVal {
            val value = parseValue()
            skip()
            if (i != src.length) error("JSON has more after the value at $i")
            return value
        }

        fun parseValue(): JsonVal {
            skip()
            if (i >= src.length) return JsonVal.Null
            return when (val ch = src[i]) {
                '{' -> parseObj()
                '[' -> parseArr()
                '"' -> JsonVal.Str(parseString())
                't' -> { expect("true"); JsonVal.Bool(true) }
                'f' -> { expect("false"); JsonVal.Bool(false) }
                'n' -> { expect("null"); JsonVal.Null }
                '-', in '0'..'9' -> parseNumber()
                else -> error("JSON unexpected '$ch' at $i")
            }
        }

        private fun parseObj(): JsonVal.Obj {
            expect("{")
            val map = LinkedHashMap<String, JsonVal>()
            skip()
            if (peek('}')) { i++; return JsonVal.Obj(map) }
            while (true) {
                skip()
                val key = parseString()
                skip(); expect(":"); skip()
                map[key] = parseValue()
                skip()
                if (peek('}')) { i++; return JsonVal.Obj(map) }
                expect(",")
            }
        }

        private fun parseArr(): JsonVal.Arr {
            expect("[")
            val items = ArrayList<JsonVal>()
            skip()
            if (peek(']')) { i++; return JsonVal.Arr(items) }
            while (true) {
                items += parseValue()
                skip()
                if (peek(']')) { i++; return JsonVal.Arr(items) }
                expect(",")
            }
        }

        private fun parseString(): String {
            expect("\"")
            val out = StringBuilder()
            while (i < src.length) {
                val ch = src[i++]
                when (ch) {
                    '"' -> return out.toString()
                    '\\' -> {
                        if (i >= src.length) error("unterminated escape")
                        when (val e = src[i++]) {
                            '"', '\\', '/' -> out.append(e)
                            'b' -> out.append('\b')
                            'f' -> out.append('\u000C')
                            'n' -> out.append('\n')
                            'r' -> out.append('\r')
                            't' -> out.append('\t')
                            'u' -> {
                                val hex = src.substring(i, i + 4)
                                i += 4
                                out.append(hex.toInt(16).toChar())
                            }
                            else -> out.append(e)
                        }
                    }
                    else -> out.append(ch)
                }
            }
            error("unterminated string")
        }

        private fun parseNumber(): JsonVal.Num {
            val start = i
            if (peek('-')) i++
            while (i < src.length && src[i].isDigit()) i++
            if (peek('.')) {
                i++
                while (i < src.length && src[i].isDigit()) i++
            }
            if (i < src.length && (src[i] == 'e' || src[i] == 'E')) {
                i++
                if (i < src.length && (src[i] == '+' || src[i] == '-')) i++
                while (i < src.length && src[i].isDigit()) i++
            }
            return JsonVal.Num(src.substring(start, i).toDouble())
        }

        private fun skip() {
            while (i < src.length && src[i].isWhitespace()) i++
        }

        private fun peek(ch: Char): Boolean = i < src.length && src[i] == ch

        private fun expect(token: String) {
            skip()
            if (!src.startsWith(token, i)) error("expected $token at $i")
            i += token.length
        }
    }
}
