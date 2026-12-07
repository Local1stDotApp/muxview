package app.local1st.muxview.web

import org.junit.Assert.assertEquals
import org.junit.Test

class AttachmentsTest {
    /** A name's UTF-8 bytes as the multipart header hands them over: one character a byte. */
    private fun asSent(name: String) = String(name.toByteArray(Charsets.UTF_8), Charsets.ISO_8859_1)

    @Test
    fun namesComeBackAsTyped() {
        assertEquals("notes.txt", Uploads.name("notes.txt"))
        assertEquals("截图 一.png", Uploads.name(asSent("截图 一.png")))
        assertEquals("Café menu.pdf", Uploads.name(asSent("Café menu.pdf")))
        // Already whole, or not UTF-8 at all: left as it came.
        assertEquals("截图.png", Uploads.name("截图.png"))
        assertEquals("café.txt", Uploads.name("café.txt"))
    }

    @Test
    fun aFileWithoutANameIsAPaste() {
        assertEquals("paste", Uploads.name(null))
        assertEquals("paste", Uploads.name("   "))
        assertEquals("image.png", Uploads.name("  image.png "))
    }
}
