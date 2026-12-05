package app.local1st.muxview.ssh

import org.apache.sshd.server.SshServer
import org.apache.sshd.server.command.CommandFactory
import org.apache.sshd.server.keyprovider.SimpleGeneratorHostKeyProvider
import org.apache.sshd.server.shell.ProcessShellCommandFactory
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import java.nio.file.Files

class SshHostTest {
    private lateinit var server: SshServer

    @Before
    fun start() {
        server = SshServer.setUpDefaultServer().apply {
            host = "127.0.0.1"
            port = 0
            keyPairProvider = SimpleGeneratorHostKeyProvider(Files.createTempDirectory("muxview-ssh").resolve("host.ser"))
            setPasswordAuthenticator { user, password, _ -> user == "sam" && password == "secret" }
            commandFactory = ProcessShellCommandFactory.INSTANCE as CommandFactory
            start()
        }
    }

    @After
    fun stop() {
        server.stop(true)
    }

    private fun host(keys: HostKeys, password: String = "secret") =
        SshHost("desk", "Desk", "127.0.0.1", server.port, SshLogin.Password("sam", password), keys)

    /** The key the host showed, read from the refusal of a connection that trusts none yet. */
    private fun shownKey(): UnknownHostKey =
        try {
            host(HostKeys.asking(null)).use { it.connect() }
            fail("an untrusted key was accepted")
            throw AssertionError()
        } catch (refused: UnknownHostKey) {
            refused
        }

    @Test
    fun aKeyNoOneTrustedYetIsShownForThePersonToCompare() {
        val refused = shownKey()
        assertFalse(refused.changed)
        // As ssh-keygen -lf prints it: SHA256: and 43 characters of unpadded Base64.
        assertTrue(refused.fingerprint, Regex("SHA256:[A-Za-z0-9+/]{43}").matches(refused.fingerprint))
    }

    @Test
    fun onceTrustedTheHostRunsCommands() {
        val fingerprint = shownKey().fingerprint
        host(HostKeys.asking(fingerprint)).use { desk ->
            assertEquals("hello\n", String(desk.exec("echo hello", 10_000)))
        }
        host(HostKeys.pinned(fingerprint)).use { desk ->
            assertEquals("again\n", String(desk.exec("echo again", 10_000)))
        }
    }

    @Test
    fun anotherKeyThanTheTrustedOneIsRefusedAsChanged() {
        try {
            host(HostKeys.asking("SHA256:" + "A".repeat(43))).use { it.connect() }
            fail("another key was accepted")
        } catch (refused: UnknownHostKey) {
            assertTrue(refused.changed)
        }
    }

    @Test
    fun aWrongPasswordSaysWhichHostRefused() {
        val fingerprint = shownKey().fingerprint
        try {
            host(HostKeys.asking(fingerprint), password = "nope").use { it.connect() }
            fail("a wrong password signed in")
        } catch (error: java.io.IOException) {
            assertFalse(error is UnknownHostKey)
            assertTrue(error.message, error.message!!.startsWith("Couldn't sign in to Desk"))
        }
    }
}
