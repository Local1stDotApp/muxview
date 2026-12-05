package app.local1st.muxview.example

import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.ssh.SshHost
import app.local1st.muxview.ui.AgentAppHost
import app.local1st.muxview.ui.AgentFiles
import app.local1st.muxview.ui.AgentMemory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import net.schmizz.sshj.sftp.FileMode
import net.schmizz.sshj.sftp.OpenMode
import net.schmizz.sshj.sftp.SFTPClient
import java.io.FileNotFoundException
import java.io.IOException
import java.util.EnumSet

/**
 * What this app puts around the agent screens: memory for the run, and the
 * agent's files over SFTP. It has no file browser, terminal or Herdr guide,
 * so the screens leave those out.
 */
class ExampleAppHost(
    ssh: SshHost,
    home: String,
    override val memory: AgentMemory,
    private val onClose: () -> Unit,
) : AgentAppHost {
    override val appName = "Muxview"
    override val files: AgentFiles = SftpAgentFiles(ssh, home)
    override fun close() = onClose()
}

/** The agent's files over SFTP, on the host's one SSH connection. */
class SftpAgentFiles(private val ssh: SshHost, private val home: String) : AgentFiles {
    private suspend fun <T> sftp(block: (SFTPClient) -> T): T = withContext(Dispatchers.IO) { ssh.withSftp(block) }

    override suspend fun exists(path: String): Boolean = sftp { it.statExistence(path) != null }

    override suspend fun modifiedAt(path: String): Long? = sftp { it.statExistence(path)?.mtime?.times(1000) }

    override suspend fun read(path: String, limit: Int): ByteArray? = sftp { sftp ->
        val attributes = sftp.statExistence(path) ?: return@sftp null
        if (attributes.size > limit) throw IOException("${AgentPath.lastComponent(path)} is too large to edit here")
        sftp.open(path).use { file -> file.RemoteFileInputStream().use { it.readBytes() } }
    }

    override suspend fun write(bytes: ByteArray, folder: String, name: String, makeFolder: Boolean) = sftp { sftp ->
        if (makeFolder) makeFolders(sftp, folder)
        else if (sftp.statExistence(folder) == null) throw FileNotFoundException(folder)
        val path = AgentPath.appending(folder, name)
        sftp.open(path, EnumSet.of(OpenMode.WRITE, OpenMode.CREAT, OpenMode.TRUNC)).use { file ->
            var offset = 0
            while (offset < bytes.size) {
                val length = minOf(32 * 1024, bytes.size - offset)
                file.write(offset.toLong(), bytes, offset, length)
                offset += length
            }
        }
    }

    /** [folder], made level by level from the agent's folder down. */
    private fun makeFolders(sftp: SFTPClient, folder: String) {
        if (sftp.statExistence(folder) != null) return
        if (!folder.startsWith("$home/")) throw FileNotFoundException(folder)
        var current = home
        for (component in folder.removePrefix("$home/").split('/').filter { it.isNotEmpty() }) {
            current = AgentPath.appending(current, component)
            if (sftp.statExistence(current) == null) sftp.mkdir(current)
        }
    }

    override suspend fun rename(path: String, name: String): String {
        val target = AgentPath.appending(AgentPath.deletingLastComponent(path), name)
        sftp { it.rename(path, target) }
        return target
    }

    /** No Recycle Bin here: the screens ask before a delete, which is for good. */
    override suspend fun trash(path: String, permanently: Boolean) = sftp { remove(it, path) }

    private fun remove(sftp: SFTPClient, path: String) {
        // lstat: a link is removed itself, never followed into what it points at.
        val attributes = runCatching { sftp.lstat(path) }.getOrNull() ?: return
        if (attributes.type == FileMode.Type.DIRECTORY) {
            for (child in sftp.ls(path)) {
                if (child.name != "." && child.name != "..") remove(sftp, child.path)
            }
            sftp.rmdir(path)
        } else {
            sftp.rm(path)
        }
    }
}
