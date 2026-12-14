package app.local1st.muxview.agent.transcript

import app.local1st.muxview.ffi.textHeadCutAtBoundary
import java.io.ByteArrayOutputStream
import java.io.InputStream

/**
 * The start of a text file that is too long to show whole. Where the cut
 * goes is Muxview's Rust core (`TextHead`).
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
        fun cutAtBoundary(data: ByteArray): ByteArray = textHeadCutAtBoundary(data)
    }
}
