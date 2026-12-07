package app.local1st.muxview.web

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

class AuthTest {
    private val store: File = Files.createTempDirectory("muxview-auth").resolve("sessions").toFile()

    @Test
    fun aSignInOutlastsARestart() {
        val cookie = Auth("correct-horse", store).signIn()
        assertTrue(Auth("correct-horse", store).knows(cookie))
    }

    @Test
    fun signingOutEndsTheSessionForLaterRunsToo() {
        val first = Auth("correct-horse", store)
        val kept = first.signIn()
        val ended = first.signIn()
        first.signOut(ended)
        assertFalse(first.knows(ended))
        val second = Auth("correct-horse", store)
        assertFalse(second.knows(ended))
        assertTrue(second.knows(kept))
    }

    @Test
    fun aNewTokenSignsEveryoneOut() {
        val cookie = Auth("correct-horse", store).signIn()
        assertFalse(Auth("battery-staple", store).knows(cookie))
        // Back to the old token after a sign-in under the new one: the old sessions are gone.
        Auth("battery-staple", store).signIn()
        assertFalse(Auth("correct-horse", store).knows(cookie))
    }

    @Test
    fun theStoreHoldsNoCookieAndOnlyItsOwnerReadsIt() {
        val cookie = Auth("correct-horse", store).signIn()
        val text = store.readText()
        assertFalse(text.contains(cookie))
        assertFalse(text.contains("correct-horse"))
        assertTrue(store.canRead())
        val mode = Files.getPosixFilePermissions(store.toPath()).map { it.name }.toSet()
        assertFalse(mode.any { it.startsWith("GROUP_") || it.startsWith("OTHERS_") })
    }

    @Test
    fun aSessionRunsOut() {
        var clock = 1_000_000L
        val auth = Auth("correct-horse", store) { clock }
        val cookie = auth.signIn()
        clock += Auth.SESSION_MILLIS - 1
        assertTrue(auth.knows(cookie))
        assertTrue(Auth("correct-horse", store) { clock }.knows(cookie))
        clock += 2
        assertFalse(auth.knows(cookie))
        assertFalse(Auth("correct-horse", store) { clock }.knows(cookie))
    }

    @Test
    fun aStoreThatCantBeWrittenLeavesSignInsInMemory() {
        val nowhere = File(store.parentFile, "missing-folder/sessions")
        val auth = Auth("correct-horse", nowhere)
        val cookie = auth.signIn()
        assertTrue(auth.knows(cookie))
        assertFalse(nowhere.exists())
    }

    @Test
    fun withoutAStoreSignInsLastAsLongAsTheServer() {
        val auth = Auth("correct-horse")
        val cookie = auth.signIn()
        assertTrue(auth.knows(cookie))
        assertFalse(Auth("correct-horse").knows(cookie))
    }

    @Test
    fun aDamagedStoreCountsForNothing() {
        store.writeText("not a sessions file\n")
        val auth = Auth("correct-horse", store)
        assertFalse(auth.knows("not"))
        val cookie = auth.signIn()
        assertTrue(Auth("correct-horse", store).knows(cookie))
    }
}
