package app.local1st.muxview.web

import app.local1st.muxview.json.Json
import app.local1st.muxview.json.JsonVal
import java.io.File

/** One machine the agents run on, as the config file names it. */
data class HostConfig(
    /** A short key for URLs: letters, digits, `-` and `_`. */
    val id: String,
    val name: String,
    val address: String,
    val port: Int = 22,
    val user: String,
    /** A private key file (OpenSSH or PEM), read when the host is first reached. */
    val privateKey: String? = null,
    val passphrase: String? = null,
    val password: String? = null,
    /**
     * The host key's fingerprint, `SHA256:…` as `ssh-keygen -lf` prints it.
     * Without one, the first key seen is kept in the data folder and a later
     * different key is refused.
     */
    val hostKey: String? = null,
    /** Whether Herdr keeps sessions running there; without it only history shows. */
    val herdr: Boolean = true,
)

/** What the server runs with: the environment, then the config file it names. */
data class WebConfig(
    val hosts: List<HostConfig>,
    /** The sign-in token; null makes the server pick one and print it. */
    val token: String?,
    val bind: String,
    val port: Int,
    /** Where the server keeps what it learns (host keys, sign-ins); it never writes elsewhere. */
    val dataDir: File,
) {
    companion object {
        fun fromEnvironment(env: Map<String, String> = System.getenv()): WebConfig {
            val file = File(env["MUXVIEW_CONFIG"] ?: "/config/muxview.json")
            if (!file.isFile) throw ConfigError("No config file at ${file.path}; set MUXVIEW_CONFIG")
            return WebConfig(
                hosts = ConfigFile.parse(file.readText()),
                token = env["MUXVIEW_TOKEN"]?.takeIf { it.isNotBlank() },
                bind = env["MUXVIEW_BIND"] ?: "0.0.0.0",
                port = env["MUXVIEW_PORT"]?.toIntOrNull() ?: 8080,
                dataDir = File(env["MUXVIEW_DATA"] ?: "/data"),
            )
        }
    }
}

class ConfigError(message: String) : Exception(message)

/**
 * The config file: `{"hosts": [{"id": "desk", "name": "Desk", "address":
 * "192.0.2.10", "user": "sam", "privateKey": "/config/id_ed25519"}]}`.
 */
object ConfigFile {
    private val idPattern = Regex("[A-Za-z0-9_-]{1,40}")

    fun parse(text: String): List<HostConfig> {
        val root = runCatching { Json.parse(text) }.getOrNull() as? JsonVal.Obj
            ?: throw ConfigError("The config file is not a JSON object")
        val hosts = root["hosts"]?.arr() ?: throw ConfigError("The config file lists no \"hosts\"")
        val parsed = hosts.mapIndexed { index, value -> host(value, index) }
        val repeated = parsed.groupBy { it.id }.filterValues { it.size > 1 }.keys
        if (repeated.isNotEmpty()) throw ConfigError("Host ids must differ: ${repeated.joinToString()}")
        return parsed
    }

    private fun host(value: JsonVal, index: Int): HostConfig {
        val where = "hosts[$index]"
        if (value !is JsonVal.Obj) throw ConfigError("$where is not an object")
        fun text(key: String): String? = value[key]?.takeIf { it !is JsonVal.Null }?.str()?.takeIf { it.isNotEmpty() }
        val id = text("id") ?: throw ConfigError("$where has no \"id\"")
        if (!idPattern.matches(id)) throw ConfigError("$where: the id may hold only letters, digits, - and _")
        val address = text("address") ?: throw ConfigError("$where has no \"address\"")
        val user = text("user") ?: throw ConfigError("$where has no \"user\"")
        val port = value["port"]?.long(22L)?.toInt() ?: 22
        if (port !in 1..65535) throw ConfigError("$where: port $port is out of range")
        val privateKey = text("privateKey")
        val password = text("password")
        if (privateKey == null && password == null) throw ConfigError("$where needs a \"privateKey\" or a \"password\"")
        return HostConfig(
            id = id,
            name = text("name") ?: id,
            address = address,
            port = port,
            user = user,
            privateKey = privateKey,
            passphrase = text("passphrase"),
            password = password,
            hostKey = text("hostKey"),
            herdr = value["herdr"]?.bool(true) ?: true,
        )
    }
}
