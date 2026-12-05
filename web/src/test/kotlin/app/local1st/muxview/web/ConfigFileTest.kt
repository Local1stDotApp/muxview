package app.local1st.muxview.web

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class ConfigFileTest {
    @Test
    fun theExampleInTheFolderIsAValidConfig() {
        // Gradle runs tests in the project folder, beside the example.
        val hosts = ConfigFile.parse(java.io.File("muxview.example.json").readText())
        assertEquals(listOf("desk", "lab"), hosts.map { it.id })
        assertEquals(2222, hosts[1].port)
        assertEquals(false, hosts[1].herdr)
    }

    @Test
    fun aHostTakesItsDefaults() {
        val host = ConfigFile.parse(
            """{"hosts": [{"id": "desk", "address": "192.0.2.10", "user": "sam", "privateKey": "/config/id_ed25519"}]}""",
        ).single()
        assertEquals(HostConfig(id = "desk", name = "desk", address = "192.0.2.10", user = "sam", privateKey = "/config/id_ed25519"), host)
        assertEquals(22, host.port)
        assertTrue(host.herdr)
    }

    @Test
    fun everyFieldIsRead() {
        val host = ConfigFile.parse(
            """{"hosts": [{"id": "lab", "name": "Lab box", "address": "lab.example.com", "port": 2222, "user": "dev",
               "password": "secret", "hostKey": "SHA256:abc", "herdr": false}]}""",
        ).single()
        assertEquals(HostConfig("lab", "Lab box", "lab.example.com", 2222, "dev", null, null, "secret", "SHA256:abc", false), host)
    }

    @Test
    fun aBrokenFileSaysWhatIsWrong() {
        fun message(text: String) = assertThrows(ConfigError::class.java) { ConfigFile.parse(text) }.message
        assertEquals("The config file is not a JSON object", message("[]"))
        assertEquals("The config file lists no \"hosts\"", message("{}"))
        assertEquals("hosts[0] has no \"address\"", message("""{"hosts": [{"id": "a", "user": "u", "password": "p"}]}"""))
        assertEquals(
            "hosts[0] needs a \"privateKey\" or a \"password\"",
            message("""{"hosts": [{"id": "a", "address": "h", "user": "u"}]}"""),
        )
        assertEquals(
            "hosts[0]: the id may hold only letters, digits, - and _",
            message("""{"hosts": [{"id": "a/b", "address": "h", "user": "u", "password": "p"}]}"""),
        )
        assertEquals(
            "Host ids must differ: a",
            message("""{"hosts": [{"id": "a", "address": "h", "user": "u", "password": "p"}, {"id": "a", "address": "i", "user": "u", "password": "p"}]}"""),
        )
    }
}
