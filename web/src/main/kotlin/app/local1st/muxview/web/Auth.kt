package app.local1st.muxview.web

import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * Who may use the page. The page drives coding agents on the hosts, so every
 * call but signing in needs the token, or the cookie that signing in with it
 * gives. Calls that change something also need [HEADER], which a page on
 * another site cannot send.
 *
 * Sign-ins outlast a restart: [store], in the data folder, keeps each
 * session's cookie as a hash keyed with the token, never the cookie itself,
 * and when it runs out. The key is the token, so a new token signs every
 * browser out. Without a store, sign-ins last as long as the server.
 */
class Auth(
    private val token: String,
    private val store: File? = null,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val key = SecretKeySpec(token.toByteArray(Charsets.UTF_8), "HmacSHA256")
    private val sessions = ConcurrentHashMap<String, Long>()
    private val failures = ConcurrentHashMap<String, Failures>()
    private val storeLock = Any()

    /** The store's first line: which token its hashes were keyed with. */
    private val header = "muxview-sessions-1 ${digest("sessions")}"

    private data class Failures(val count: Int, val since: Long)

    init {
        load()
    }

    /** True when [presented] is the token. Comparing takes the same time whatever it holds. */
    fun matches(presented: String): Boolean =
        MessageDigest.isEqual(presented.toByteArray(Charsets.UTF_8), token.toByteArray(Charsets.UTF_8))

    /** A new signed-in session's cookie value. */
    fun signIn(): String {
        val cookie = randomToken()
        sessions[digest(cookie)] = now() + SESSION_MILLIS
        save()
        return cookie
    }

    /** Ends the cookie's session, also for every later run of the server. */
    fun signOut(cookie: String?) {
        if (cookie != null && sessions.remove(digest(cookie)) != null) save()
    }

    /** Whether the cookie belongs to a session that has not run out. */
    fun knows(cookie: String?): Boolean {
        if (cookie == null) return false
        val id = digest(cookie)
        val until = sessions[id] ?: return false
        if (until < now()) {
            sessions.remove(id)
            return false
        }
        return true
    }

    /** Whether a bearer token in the Authorization header is the token. */
    fun bearer(header: String?): Boolean {
        val presented = header?.takeIf { it.startsWith("Bearer ") }?.removePrefix("Bearer ")?.trim() ?: return false
        return matches(presented)
    }

    /** Whether [client] has to wait before trying the token again. */
    fun lockedOut(client: String): Boolean {
        val seen = failures[client] ?: return false
        if (now() - seen.since > LOCKOUT_MILLIS) {
            failures.remove(client)
            return false
        }
        return seen.count >= MAX_FAILURES
    }

    fun failed(client: String) {
        failures.merge(client, Failures(1, now())) { old, _ ->
            if (now() - old.since > LOCKOUT_MILLIS) Failures(1, now()) else old.copy(count = old.count + 1)
        }
    }

    fun succeeded(client: String) {
        failures.remove(client)
    }

    /** [text] as the store keeps it: an HMAC-SHA256 keyed with the token. */
    private fun digest(text: String): String {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(key)
        return Base64.getUrlEncoder().withoutPadding().encodeToString(mac.doFinal(text.toByteArray(Charsets.UTF_8)))
    }

    /** Reads the sessions that haven't run out; a store written under another token counts for nothing. */
    private fun load() {
        val file = store?.takeIf { it.isFile } ?: return
        val lines = runCatching { file.readLines() }.getOrElse { return }
        if (lines.firstOrNull() != header) return
        val time = now()
        for (line in lines.drop(1)) {
            val parts = line.split(' ')
            val until = parts.getOrNull(1)?.toLongOrNull() ?: continue
            if (parts.size == 2 && until > time) sessions[parts[0]] = until
        }
    }

    /** Writes the sessions that haven't run out. When that fails, they last as long as the server. */
    private fun save() {
        val file = store ?: return
        synchronized(storeLock) {
            runCatching {
                val time = now()
                val text = buildString {
                    append(header).append('\n')
                    sessions.forEach { (id, until) -> if (until > time) append(id).append(' ').append(until).append('\n') }
                }
                val temp = File(file.absoluteFile.parentFile, ".${file.name}.tmp")
                temp.writeText(text)
                temp.setReadable(false, false)
                temp.setReadable(true, true)
                Files.move(temp.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
            }.onFailure { System.err.println("muxview-web: can't keep sign-ins in ${file.path}: ${it.message}") }
        }
    }

    companion object {
        const val COOKIE = "muxview_session"
        const val HEADER = "X-Muxview"
        const val SESSION_MILLIS = 30L * 24 * 3_600 * 1_000
        const val MAX_FAILURES = 10
        const val LOCKOUT_MILLIS = 10L * 60 * 1_000

        fun randomToken(): String {
            val bytes = ByteArray(24)
            SecureRandom().nextBytes(bytes)
            return Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
        }
    }
}
