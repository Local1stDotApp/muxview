package app.local1st.muxview.web

import app.local1st.muxview.ssh.KnownHostsFile
import io.ktor.client.request.bearerAuth
import io.ktor.client.request.get
import io.ktor.client.request.header
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.server.testing.ApplicationTestBuilder
import io.ktor.server.testing.testApplication
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files

class ApiTest {
    private val token = "correct-horse"

    private fun ApplicationTestBuilder.start() {
        // A host nothing listens on: these calls never reach it.
        val host = HostConfig(id = "desk", name = "Desk", address = "127.0.0.1", port = 1, user = "sam", password = "x")
        val known = KnownHostsFile(Files.createTempDirectory("muxview").resolve("known_hosts").toFile())
        application { muxview(WebState(Hosts(listOf(host), known), Auth(token))) }
    }

    @Test
    fun nothingAnswersBeforeSigningIn() = testApplication {
        start()
        val response = client.get("/api/hosts")
        assertEquals(HttpStatusCode.Unauthorized, response.status)
        assertTrue(response.bodyAsText().contains("signed_out"))
    }

    @Test
    fun signingInGivesACookieOnlyThisSiteSends() = testApplication {
        start()
        assertEquals(HttpStatusCode.Forbidden, client.post("/api/login") { setBody("""{"token":"$token"}""") }.status)
        val wrong = client.post("/api/login") {
            header(Auth.HEADER, "1")
            setBody("""{"token":"nope"}""")
        }
        assertEquals(HttpStatusCode.Unauthorized, wrong.status)
        val right = client.post("/api/login") {
            header(Auth.HEADER, "1")
            setBody("""{"token":"$token"}""")
        }
        assertEquals(HttpStatusCode.OK, right.status)
        val cookie = right.headers[HttpHeaders.SetCookie].orEmpty()
        assertTrue(cookie, cookie.startsWith("${Auth.COOKIE}="))
        assertTrue(cookie, cookie.contains("HttpOnly"))
        assertTrue(cookie, cookie.contains("SameSite=Strict"))

        val session = cookie.substringBefore(';')
        val hosts = client.get("/api/hosts") { header(HttpHeaders.Cookie, session) }
        assertEquals(HttpStatusCode.OK, hosts.status)
        assertEquals("""{"hosts":[{"id":"desk","name":"Desk","herdr":true}]}""", hosts.bodyAsText())
    }

    @Test
    fun behindAProxyThatEndsTlsTheCookieTravelsOnlyOverHttps() = testApplication {
        start()
        suspend fun cookie(vararg headers: Pair<String, String>): String =
            client.post("/api/login") {
                header(Auth.HEADER, "1")
                headers.forEach { (name, value) -> header(name, value) }
                setBody("""{"token":"$token"}""")
            }.headers[HttpHeaders.SetCookie].orEmpty()
        assertTrue(cookie("X-Forwarded-Proto" to "https").contains("Secure"))
        assertTrue(cookie("Forwarded" to "for=10.0.0.2;proto=https").contains("Secure"))
        assertTrue(!cookie().contains("Secure"))
    }

    @Test
    fun aChangeNeedsTheHeaderAnotherSiteCannotSend() = testApplication {
        start()
        val response = client.post("/api/hosts/desk/agents/claude/sessions/abc/send") {
            bearerAuth(token)
            setBody("""{"text":"hello"}""")
        }
        assertEquals(HttpStatusCode.Forbidden, response.status)
    }

    @Test
    fun theTokenAlsoWorksAsABearerForScripts() = testApplication {
        start()
        assertEquals(HttpStatusCode.OK, client.get("/api/hosts") { bearerAuth(token) }.status)
        assertEquals(HttpStatusCode.Unauthorized, client.get("/api/hosts") { bearerAuth("wrong") }.status)
    }

    @Test
    fun wrongBearerTokensCountTowardsTheLockout() = testApplication {
        start()
        repeat(9) { assertEquals(HttpStatusCode.Unauthorized, client.get("/api/hosts") { bearerAuth("guess-$it") }.status) }
        // The tenth wrong guess locks the client out, the right token included.
        assertEquals(HttpStatusCode.Unauthorized, client.get("/api/hosts") { bearerAuth("guess-9") }.status)
        assertEquals(HttpStatusCode.TooManyRequests, client.get("/api/hosts") { bearerAuth(token) }.status)
        val signIn = client.post("/api/login") {
            header(Auth.HEADER, "1")
            setBody("""{"token":"$token"}""")
        }
        assertEquals(HttpStatusCode.TooManyRequests, signIn.status)
    }

    @Test
    fun pagesMayNotLoadAnythingFromElsewhere() = testApplication {
        start()
        val headers = client.get("/api/me").headers
        assertTrue(headers["Content-Security-Policy"].orEmpty().startsWith("default-src 'self'"))
        assertEquals("nosniff", headers["X-Content-Type-Options"])
        assertEquals("DENY", headers["X-Frame-Options"])
    }

    @Test
    fun anUnknownHostIsNotFound() = testApplication {
        start()
        assertEquals(HttpStatusCode.NotFound, client.get("/api/hosts/lab/agents") { bearerAuth(token) }.status)
    }

    @Test
    fun completionAsksForACommandOrAFile() = testApplication {
        start()
        val path = "/api/hosts/desk/agents/claude/sessions/abc/complete"
        assertEquals(HttpStatusCode.Unauthorized, client.get("$path?type=command&word=mo").status)
        val signedIn = client.post("/api/login") {
            header(Auth.HEADER, "1")
            setBody("""{"token":"$token"}""")
        }
        val session = signedIn.headers[HttpHeaders.SetCookie].orEmpty().substringBefore(';')
        val wrong = client.get("$path?type=folder&word=x") { header(HttpHeaders.Cookie, session) }
        assertEquals(HttpStatusCode.BadRequest, wrong.status)
        assertTrue(wrong.bodyAsText().contains("Complete a command or a file"))
    }
}
