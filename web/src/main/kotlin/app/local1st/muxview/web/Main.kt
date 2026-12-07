package app.local1st.muxview.web

import app.local1st.muxview.ssh.KnownHostsFile
import io.ktor.server.cio.CIO
import io.ktor.server.engine.embeddedServer
import java.io.File
import kotlin.system.exitProcess

fun main() {
    val config = try {
        WebConfig.fromEnvironment()
    } catch (error: ConfigError) {
        System.err.println("muxview-web: ${error.message}")
        exitProcess(2)
    }
    val token = config.token ?: Auth.randomToken().also {
        // Like a notebook server: without a token set, one is made for this
        // run and printed, so the person can sign in.
        println("No MUXVIEW_TOKEN set. Sign in with this token, valid until the server stops:")
        println("    $it")
    }
    val hosts = Hosts(config.hosts, KnownHostsFile(File(config.dataDir, "known_hosts")))
    Runtime.getRuntime().addShutdownHook(Thread { hosts.close() })
    println("Muxview web on http://${config.bind}:${config.port}, hosts: ${config.hosts.joinToString { it.id }}")
    val state = WebState(hosts, Auth(token, File(config.dataDir, "sessions")))
    embeddedServer(CIO, port = config.port, host = config.bind) {
        muxview(state)
        closeIdleTabs(state)
    }.start(wait = true)
}
