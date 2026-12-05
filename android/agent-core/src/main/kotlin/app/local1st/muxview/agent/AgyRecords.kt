package app.local1st.muxview.agent

/**
 * What the Antigravity CLI (`agy`) keeps about a conversation outside its
 * transcript, read without its tools: the title in protobuf text format, and
 * the working folder from the conversation's own database. The Swift
 * original is `apple/Sources/MuxviewCore/Agents/AgyRecords.swift`.
 */
object AgyRecords {
    /**
     * A protobuf text-format string (`"Fix the \"build\""`), as the CLI writes
     * `title:"…"` in `annotations/<id>.pbtxt`. Go's `prototext` writes UTF-8
     * as it is and escapes quotes, backslashes and control characters; C++
     * writers escape other bytes in octal (`\346`), which is read too. Null
     * when the text is not a quoted string.
     */
    fun textFormatString(quoted: String): String? {
        val text = quoted.trim { it == ' ' || it == '\t' }
        if (!text.startsWith("\"")) return null
        val input = text.substring(1).encodeToByteArray()
        val bytes = java.io.ByteArrayOutputStream(input.size)
        var at = 0
        var closed = false
        while (at < input.size) {
            val byte = input[at++].toInt() and 0xFF
            if (byte == '"'.code) {
                closed = true
                break
            }
            if (byte != '\\'.code) {
                bytes.write(byte)
                continue
            }
            if (at >= input.size) break
            val next = input[at++].toInt() and 0xFF
            when (next) {
                'n'.code -> bytes.write(0x0A)
                't'.code -> bytes.write(0x09)
                'r'.code -> bytes.write(0x0D)
                in '0'.code..'7'.code -> {
                    var value = next - '0'.code
                    var digits = 0
                    while (digits < 2 && at < input.size) {
                        val digit = input[at].toInt() and 0xFF
                        if (digit !in '0'.code..'7'.code) break
                        value = value * 8 + (digit - '0'.code)
                        at++
                        digits++
                    }
                    bytes.write(value and 0xFF)
                }
                'x'.code -> {
                    var value = 0
                    var digits = 0
                    while (digits < 2 && at < input.size) {
                        val hex = AgentPath.hexDigit((input[at].toInt() and 0xFF).toChar())
                        if (hex < 0) break
                        value = value * 16 + hex
                        at++
                        digits++
                    }
                    bytes.write(value and 0xFF)
                }
                else -> bytes.write(next)
            }
        }
        // `cut` may have ended a long title before its closing quote.
        val value = bytes.toByteArray().decodeToString()
        if (value.isEmpty()) return null
        return if (closed) value else "$value…"
    }

    /**
     * The working folder of the conversation whose transcript is at [path]
     * (`…/brain/<id>/.system_generated/logs/transcript_full.jsonl`), from the
     * bytes [AgentSessionScan.detailCommand] found in its database: the
     * conversation's id, `:` (field 7 of the record, a string), a varint
     * length, then a `file://` URI that long.
     */
    fun workspace(hex: String, path: String): String? {
        val id = conversationId(path) ?: return null
        val bytes = bytes(hex) ?: return null
        val prefix = "$id:".encodeToByteArray()
        if (bytes.size <= prefix.size) return null
        for (index in prefix.indices) if (bytes[index] != prefix[index]) return null
        var at = prefix.size
        var length = 0
        var shift = 0
        while (at < bytes.size && shift < 21) {
            val byte = bytes[at].toInt() and 0xFF
            at++
            length = length or ((byte and 0x7F) shl shift)
            shift += 7
            if (byte < 0x80) break
        }
        if (length <= 0 || at + length > bytes.size) return null
        return folder(bytes.copyOfRange(at, at + length).decodeToString())
    }

    /** `/home/dev/my app` from `file:///home/dev/my%20app`. */
    internal fun folder(uri: String): String? {
        if (!uri.startsWith("file://")) return null
        val path = AgentPath.percentDecoded(uri.removePrefix("file://")) ?: return null
        if (!path.startsWith("/")) return null
        return if (path.length > 1 && path.endsWith("/")) path.dropLast(1) else path
    }

    /** The conversation a transcript belongs to: its folder under `brain/`. */
    fun conversationId(path: String): String? = AgentSessionScan.sessionId(path, AgentKind.AGY)

    internal fun bytes(hex: String): ByteArray? {
        if (hex.length < 2) return null
        val out = ByteArray(hex.length / 2)
        for (index in out.indices) {
            val high = AgentPath.hexDigit(hex[index * 2])
            val low = AgentPath.hexDigit(hex[index * 2 + 1])
            if (high < 0 || low < 0) return null
            out[index] = ((high shl 4) or low).toByte()
        }
        return out
    }
}
