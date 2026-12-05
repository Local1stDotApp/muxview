package app.local1st.muxview.example

import android.content.Context
import app.local1st.muxview.ssh.HostKeys
import app.local1st.muxview.ssh.SshHost
import app.local1st.muxview.ssh.SshLogin
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

/** A host the person added: where it is, how to sign in, and the host key they trusted. */
data class SavedHost(
    val id: String = UUID.randomUUID().toString(),
    val name: String,
    val address: String,
    val port: Int = 22,
    val user: String,
    /** Signs in with this password, unless there is a [key]. */
    val password: String = "",
    /** A private key's text, OpenSSH or PEM. */
    val key: String = "",
    val passphrase: String = "",
    /** The host key the person trusted, `SHA256:…`; empty until they do. */
    val fingerprint: String = "",
    /** Whether Herdr keeps sessions running there; without it only history shows. */
    val herdr: Boolean = true,
) {
    val login: SshLogin
        get() = if (key.isNotBlank()) SshLogin.Key(user, key, passphrase.ifEmpty { null }) else SshLogin.Password(user, password)

    fun connection(): SshHost =
        SshHost(id, name, address, port, login, HostKeys.asking(fingerprint.ifEmpty { null }), usesHerdr = herdr)

    fun toJson(): JSONObject = JSONObject()
        .put("id", id).put("name", name).put("address", address).put("port", port).put("user", user)
        .put("password", password).put("key", key).put("passphrase", passphrase)
        .put("fingerprint", fingerprint).put("herdr", herdr)

    companion object {
        fun fromJson(json: JSONObject) = SavedHost(
            id = json.getString("id"),
            name = json.getString("name"),
            address = json.getString("address"),
            port = json.optInt("port", 22),
            user = json.getString("user"),
            password = json.optString("password"),
            key = json.optString("key"),
            passphrase = json.optString("passphrase"),
            fingerprint = json.optString("fingerprint"),
            herdr = json.optBoolean("herdr", true),
        )
    }
}

/**
 * The hosts, in the app's private preferences. An example keeps it simple: a
 * real app would keep the passwords and keys in the Android Keystore.
 */
class HostStore(context: Context) {
    private val prefs = context.getSharedPreferences("hosts", Context.MODE_PRIVATE)

    fun all(): List<SavedHost> {
        val array = JSONArray(prefs.getString(KEY, "[]"))
        return (0 until array.length()).map { SavedHost.fromJson(array.getJSONObject(it)) }
    }

    fun save(host: SavedHost) {
        val hosts = all().filter { it.id != host.id } + host
        write(hosts.sortedBy { it.name.lowercase() })
    }

    fun remove(host: SavedHost) = write(all().filter { it.id != host.id })

    private fun write(hosts: List<SavedHost>) {
        prefs.edit().putString(KEY, JSONArray(hosts.map(SavedHost::toJson)).toString()).apply()
    }

    private companion object {
        const val KEY = "hosts.v1"
    }
}
