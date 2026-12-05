package app.local1st.muxview.web

import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap

/**
 * Who may use the page. The page drives coding agents on the hosts, so every
 * call but signing in needs the token, or the cookie that signing in with it
 * gives. Calls that change something also need [HEADER], which a page on
 * another site cannot send.
 */
class Auth(private val token: String, private val now: () -> Long = System::currentTimeMillis) {
    private val sessions = ConcurrentHashMap<String, Long>()
    private val failures = ConcurrentHashMap<String, Failures>()

    private data class Failures(val count: Int, val since: Long)

    /** True when [presented] is the token. Comparing takes the same time whatever it holds. */
    fun matches(presented: String): Boolean =
        MessageDigest.isEqual(presented.toByteArray(Charsets.UTF_8), token.toByteArray(Charsets.UTF_8))

    /** A new signed-in session's cookie value. */
    fun signIn(): String {
        val id = randomToken()
        sessions[id] = now() + SESSION_MILLIS
        return id
    }

    fun signOut(cookie: String?) {
        if (cookie != null) sessions.remove(cookie)
    }

    /** Whether the cookie belongs to a session that has not run out. */
    fun knows(cookie: String?): Boolean {
        if (cookie == null) return false
        val until = sessions[cookie] ?: return false
        if (until < now()) {
            sessions.remove(cookie)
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
