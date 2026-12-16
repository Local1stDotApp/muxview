package app.local1st.muxview.ssh

import net.schmizz.sshj.DefaultConfig
import net.schmizz.sshj.common.SecurityUtils
import org.junit.Assert.assertEquals
import org.junit.Test
import java.security.AlgorithmParameters
import java.security.Provider
import java.security.Security
import java.util.TreeSet

/**
 * BouncyCastle loads the class of an algorithm by name, so a shrunk Android app
 * has only those this jar's R8 rules name. One they lack fails in that app's
 * release build alone; this finds it here, such as after an sshj update.
 */
class KeepRulesTest {
    /** Stands in for BouncyCastle and writes down the class of each algorithm asked for. */
    private class Asked : Provider("BC", "1", "BouncyCastle, watched") {
        val bouncyCastle = Class.forName("org.bouncycastle.jce.provider.BouncyCastleProvider")
            .getDeclaredConstructor().newInstance() as Provider
        val classes = TreeSet<String>()

        override fun getService(type: String, algorithm: String): Service? =
            bouncyCastle.getService(type, algorithm)?.also { classes += it.className }
    }

    @Test
    fun theRulesNameEveryClassSshjAsksFor() {
        val asked = Asked()
        Security.removeProvider("BC")
        Security.insertProviderAt(asked, 1)
        try {
            val config = DefaultConfig() // tries every cipher
            config.macFactories.forEach { it.create().init(ByteArray(64)) }
            config.keyExchangeFactories.filter { it.name != "ext-info-c" }.forEach { it.create() }
            config.keyAlgorithms.forEach { it.create().newSignature() }
            // What a key exchange and the key files ask for once they run.
            listOf("SHA-1", "SHA-256", "SHA-384", "SHA-512").forEach { SecurityUtils.getMessageDigest(it) }
            listOf("DH", "DSA", "EC", "Ed25519", "RSA", "X25519").forEach { SecurityUtils.getKeyFactory(it) }
            AlgorithmParameters.getInstance("EC")
        } finally {
            Security.removeProvider("BC")
            Security.addProvider(asked.bouncyCastle)
        }
        val rules = javaClass.getResource("/META-INF/com.android.tools/r8/muxview-agent-ssh.pro")!!.readText()
        assertEquals(emptyList<String>(), asked.classes.filter { it !in rules })
    }
}
