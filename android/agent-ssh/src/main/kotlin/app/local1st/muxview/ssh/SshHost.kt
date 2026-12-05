package app.local1st.muxview.ssh

import app.local1st.muxview.agent.AgentHost
import app.local1st.muxview.agent.AgentHostFiles
import net.schmizz.keepalive.KeepAliveProvider
import net.schmizz.sshj.DefaultConfig
import net.schmizz.sshj.SSHClient
import net.schmizz.sshj.common.Buffer
import net.schmizz.sshj.common.KeyType
import net.schmizz.sshj.sftp.FileAttributes
import net.schmizz.sshj.sftp.OpenMode
import net.schmizz.sshj.sftp.SFTPClient
import net.schmizz.sshj.transport.verification.FingerprintVerifier
import net.schmizz.sshj.transport.verification.HostKeyVerifier
import net.schmizz.sshj.transport.verification.OpenSSHKnownHosts
import net.schmizz.sshj.userauth.password.PasswordUtils
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.security.PublicKey
import java.util.Base64
import java.util.EnumSet
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/** How to sign in to a host. */
sealed interface SshLogin {
    val user: String

    data class Password(override val user: String, val password: String) : SshLogin

    /** A private key's text, OpenSSH or PEM. */
    data class Key(override val user: String, val key: String, val passphrase: String? = null) : SshLogin

    /** A private key file this process can read. */
    data class KeyFile(override val user: String, val path: String, val passphrase: String? = null) : SshLogin
}

/** Which host keys a connection accepts. */
fun interface HostKeys {
    fun verifier(): HostKeyVerifier

    companion object {
        /** Only the key with [fingerprint], `SHA256:…` as `ssh-keygen -lf` prints it. */
        fun pinned(fingerprint: String) = HostKeys { FingerprintVerifier.getInstance(fingerprint) }

        /**
         * The key the person trusted, [trusted]; without one, or with another
         * key, the connection fails with [UnknownHostKey], which carries the key
         * the host showed so the person can compare it and trust it.
         */
        fun asking(trusted: String?) = HostKeys { Asking(trusted) }

        /** `SHA256:…`, as `ssh-keygen -lf` prints it. */
        fun fingerprint(key: PublicKey): String {
            val blob = Buffer.PlainBuffer().putPublicKey(key).compactData
            val digest = MessageDigest.getInstance("SHA-256").digest(blob)
            return "SHA256:" + Base64.getEncoder().withoutPadding().encodeToString(digest)
        }
    }
}

/** The host showed a key no one trusted yet ([fingerprint]), or another key than the one trusted. */
class UnknownHostKey(val host: String, val fingerprint: String, val changed: Boolean) :
    IOException(if (changed) "$host shows another host key: $fingerprint" else "$host shows a host key not trusted yet: $fingerprint")

private class Asking(val trusted: String?) : HostKeyVerifier {
    @Volatile var seen: String? = null

    override fun verify(hostname: String, port: Int, key: PublicKey): Boolean {
        val fingerprint = HostKeys.fingerprint(key)
        seen = fingerprint
        return fingerprint == trusted
    }

    override fun findExistingAlgorithms(hostname: String, port: Int): List<String> = emptyList()
}

/**
 * A host reached over SSH, as an [AgentHost]: one connection, made when it is
 * first needed, carries every command and file the agent core asks for. A
 * connection that died is replaced once before a failure is reported.
 */
class SshHost(
    override val id: String,
    override val name: String,
    private val address: String,
    private val port: Int = 22,
    private val login: SshLogin,
    private val hostKeys: HostKeys,
    override val usesHerdr: Boolean = true,
) : AgentHost, AutoCloseable {
    private val lock = Any()
    private var client: SSHClient? = null

    override fun exec(command: String, timeoutMillis: Long): ByteArray =
        retryingOnce { ssh -> run(ssh, command, timeoutMillis) }

    override fun <T> withFiles(block: (AgentHostFiles) -> T): T =
        withSftp { block(Files(it)) }

    /** Runs [block] with SFTP on the connection, once more on a new one if the old one had died. */
    fun <T> withSftp(block: (SFTPClient) -> T): T =
        retryingOnce { ssh -> ssh.newSFTPClient().use(block) }

    /** Signs in now, if not signed in yet: the way to learn early that the host or the login is wrong. */
    fun connect() {
        connected()
    }

    override fun close() {
        synchronized(lock) {
            client?.let { runCatching { it.disconnect() } }
            client = null
        }
    }

    /** [work] on the open connection; once more on a new one if the old one had died. */
    private fun <T> retryingOnce(work: (SSHClient) -> T): T {
        val first = connected()
        return try {
            work(first)
        } catch (error: Exception) {
            if (error is InterruptedException || first.isConnected) throw error
            drop(first)
            work(connected())
        }
    }

    private fun connected(): SSHClient = synchronized(lock) {
        client?.takeIf { it.isConnected && it.isAuthenticated }?.let { return it }
        client?.let { runCatching { it.disconnect() } }
        client = null
        val ssh = SSHClient(DefaultConfig().apply { keepAliveProvider = KeepAliveProvider.KEEP_ALIVE })
        val verifier = hostKeys.verifier()
        try {
            ssh.connectTimeout = 15_000
            ssh.addHostKeyVerifier(verifier)
            ssh.connect(address, port)
            ssh.connection.keepAlive.keepAliveInterval = 30
            when (val login = login) {
                is SshLogin.Password -> ssh.authPassword(login.user, login.password)
                is SshLogin.Key -> {
                    val finder = login.passphrase?.let { PasswordUtils.createOneOff(it.toCharArray()) }
                    ssh.authPublickey(login.user, ssh.loadKeys(login.key, null, finder))
                }
                is SshLogin.KeyFile -> {
                    val keys = login.passphrase?.let { ssh.loadKeys(login.path, it) } ?: ssh.loadKeys(login.path)
                    ssh.authPublickey(login.user, keys)
                }
            }
        } catch (error: Exception) {
            runCatching { ssh.disconnect() }
            if (verifier is Asking) {
                val seen = verifier.seen
                if (seen != null && seen != verifier.trusted) throw UnknownHostKey(name, seen, changed = verifier.trusted != null)
            }
            throw IOException("Couldn't sign in to $name ($address:$port): ${error.message}", error)
        }
        client = ssh
        ssh
    }

    private fun drop(dead: SSHClient) = synchronized(lock) {
        if (client === dead) client = null
        runCatching { dead.disconnect() }
    }

    private fun run(ssh: SSHClient, command: String, timeoutMillis: Long): ByteArray =
        ssh.startSession().use { session ->
            val timedOut = AtomicBoolean(false)
            val watchdog = timers.schedule(
                { timedOut.set(true); runCatching { session.close() } },
                timeoutMillis,
                TimeUnit.MILLISECONDS,
            )
            try {
                val running = session.exec(command)
                // What the command prints on stderr is not wanted, but left
                // unread it would fill the channel and stall the command.
                val drained = drains.submit { runCatching { running.errorStream.copyTo(ByteArrayOutputStream()) } }
                val output = running.inputStream.readBytes()
                running.join(5, TimeUnit.SECONDS)
                drained.cancel(true)
                output
            } catch (error: Exception) {
                if (timedOut.get()) throw IOException("$name took longer than ${timeoutMillis / 1000} s to answer", error)
                throw error
            } finally {
                watchdog.cancel(false)
            }
        }

    private class Files(private val sftp: SFTPClient) : AgentHostFiles {
        override fun exists(path: String): Boolean = sftp.statExistence(path) != null

        override fun homeDirectory(): String = runCatching { sftp.canonicalize(".") }.getOrNull()?.takeIf { it.isNotEmpty() } ?: "/"

        override fun createNew(path: String, bytes: ByteArray, mode: Int) {
            val attributes = FileAttributes.Builder().withPermissions(mode).build()
            sftp.open(path, EnumSet.of(OpenMode.WRITE, OpenMode.CREAT, OpenMode.EXCL), attributes).use { file ->
                var offset = 0
                while (offset < bytes.size) {
                    val length = minOf(CHUNK, bytes.size - offset)
                    file.write(offset.toLong(), bytes, offset, length)
                    offset += length
                }
            }
        }

        override fun remove(path: String) = sftp.rm(path)
    }

    private companion object {
        const val CHUNK = 32 * 1024
        val timers = Executors.newSingleThreadScheduledExecutor { Thread(it, "ssh-timeouts").apply { isDaemon = true } }
        val drains = Executors.newCachedThreadPool { Thread(it, "ssh-stderr").apply { isDaemon = true } }
    }
}

/**
 * The host keys seen so far, in OpenSSH's `known_hosts` format: a host seen
 * for the first time is trusted and written down; a host whose key changed is
 * refused until its line is removed. What the web server uses.
 */
class KnownHostsFile(private val file: File) : HostKeys {
    private val lock = Any()

    override fun verifier(): HostKeyVerifier = synchronized(lock) {
        file.parentFile?.mkdirs()
        Verifier(file, lock)
    }

    private class Verifier(file: File, private val lock: Any) : OpenSSHKnownHosts(file) {
        override fun hostKeyUnverifiableAction(hostname: String, key: PublicKey): Boolean = synchronized(lock) {
            // Read again first: another host may have been written down since.
            val current = OpenSSHKnownHosts(khFile)
            current.entries().add(HostEntry(null, hostname, KeyType.fromKey(key), key))
            current.write()
            true
        }
    }
}
