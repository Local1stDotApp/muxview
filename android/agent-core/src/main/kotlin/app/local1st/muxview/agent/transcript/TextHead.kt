package app.local1st.muxview.agent.transcript

import java.io.ByteArrayOutputStream
import java.io.InputStream

/**
 * The start of a text file that is too long to show whole.
 *
 * Kotlin port of `apple/Sources/MuxviewCore/Util/TextHead.swift`.
 */
class TextHead(
    val data: ByteArray,
    /** True when the file goes on past [data]. */
    val truncated: Boolean,
) {
    override fun equals(other: Any?): Boolean =
        other is TextHead && truncated == other.truncated && data.contentEquals(other.data)

    override fun hashCode(): Int = 31 * data.contentHashCode() + truncated.hashCode()

    companion object {
        /**
         * Reads at most [limit] bytes and closes the stream. A longer file
         * gives its head, cut where a line or at least a character ends,
         * instead of failing.
         */
        fun read(stream: InputStream, limit: Int): TextHead = stream.use { input ->
            val out = ByteArrayOutputStream()
            val buffer = ByteArray(64 * 1024)
            // One byte past the limit tells a longer file from one that just fits.
            while (out.size() <= limit) {
                checkInterrupted()
                val want = minOf(buffer.size.toLong(), limit.toLong() + 1 - out.size()).toInt()
                val n = input.read(buffer, 0, want)
                if (n < 0) break
                out.write(buffer, 0, n)
            }
            val bytes = out.toByteArray()
            if (bytes.size <= limit) {
                TextHead(bytes, truncated = false)
            } else {
                TextHead(cutAtBoundary(bytes.copyOf(limit)), truncated = true)
            }
        }

        /**
         * Drops a broken tail: back to the last line end when that keeps at
         * least half of the text, otherwise off a UTF-8 character split by
         * the cut.
         */
        fun cutAtBoundary(data: ByteArray): ByteArray {
            val window = maxOf(data.size / 2, 1)
            val newline = data.lastIndexOf(0x0A.toByte())
            if (newline >= 0 && data.size - newline <= window) return data.copyOf(newline + 1)
            var end = data.size
            var back = 0
            while (end > 0 && back < 4) {
                val byte = data[end - 1].toInt() and 0xFF
                if (byte and 0x80 == 0) break
                end--
                back++
                if (byte and 0xC0 == 0xC0) break
            }
            // Only a sequence the cut left short is dropped; a whole one stays.
            if (end < data.size) {
                val lead = data[end].toInt() and 0xFF
                if (lead and 0xC0 == 0xC0) {
                    val need = if (lead and 0xE0 == 0xC0) 2 else if (lead and 0xF0 == 0xE0) 3 else 4
                    if (data.size - end >= need) return data
                }
            }
            return if (end == data.size) data else data.copyOf(end)
        }
    }
}
