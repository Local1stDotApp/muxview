package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentAttachments
import io.ktor.http.ContentType
import io.ktor.http.HttpStatusCode
import io.ktor.http.content.PartData
import io.ktor.server.application.ApplicationCall
import io.ktor.server.request.contentType
import io.ktor.server.request.receiveMultipart
import io.ktor.server.routing.Route
import io.ktor.server.routing.post
import io.ktor.utils.io.discard
import io.ktor.utils.io.readRemaining
import kotlinx.io.readByteArray

/** Files that go up at once: each is held in memory until all have come. */
internal const val MAX_ATTACHMENTS = 10

private const val MEGABYTE = 1024 * 1024

/**
 * Files for a message, as the apps add them: each goes to the host's `/tmp`
 * (`xfiles-<token>-<name>`, 0600), and the page puts what names it into the
 * message, where the person sees it before sending. See [AgentAttachments].
 */
internal fun Route.attachments(state: WebState) {
    post("/api/hosts/{host}/agents/{kind}/attachments") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        handled {
            val files = Uploads.receive(call)
            if (files.isEmpty()) throw Refused(HttpStatusCode.BadRequest, "no_files", "The upload has no files")
            // All of them, or none: a file that fails takes the ones before it along.
            val paths = io { host.remote.upload(files) }
            call.json(mapOf("paths" to paths, "references" to paths.map { AgentAttachments.reference(it, home.kind) }))
        }
    }
}

internal object Uploads {
    suspend fun receive(call: ApplicationCall): List<Pair<String, ByteArray>> {
        if (!call.request.contentType().match(ContentType.MultiPart.FormData)) {
            throw Refused(HttpStatusCode.UnsupportedMediaType, "not_multipart", "Send the files as multipart/form-data")
        }
        // A file's own limit is checked below, so a file a little over it
        // is read to its end and turned away by name. The parser's limit only
        // keeps a field from filling the memory.
        val parts = call.receiveMultipart(formFieldLimit = MAX_ATTACHMENTS.toLong() * AgentAttachments.MAX_BYTES + MEGABYTE)
        val files = mutableListOf<Pair<String, ByteArray>>()
        var refused: Refused? = null
        while (true) {
            val part = parts.readPart() ?: break
            try {
                if (part !is PartData.FileItem) continue
                val channel = part.provider()
                // Once one is turned away the rest is read and dropped, so the answer can go.
                if (refused == null && files.size == MAX_ATTACHMENTS) refused = tooMany()
                if (refused != null) {
                    channel.discard()
                    continue
                }
                val name = name(part.originalFileName)
                val bytes = channel.readRemaining(AgentAttachments.MAX_BYTES + 1L).readByteArray()
                refused = when {
                    bytes.size > AgentAttachments.MAX_BYTES -> {
                        channel.discard()
                        Refused(HttpStatusCode.PayloadTooLarge, "too_large", "$name is larger than ${AgentAttachments.MAX_BYTES / MEGABYTE} MB")
                    }
                    bytes.isEmpty() -> Refused(HttpStatusCode.BadRequest, "empty", "$name is empty")
                    else -> null
                }
                if (refused == null) files += name to bytes else files.clear()
            } finally {
                part.dispose()
            }
        }
        refused?.let { throw it }
        return files
    }

    fun tooMany() = Refused(HttpStatusCode.PayloadTooLarge, "too_many", "Up to $MAX_ATTACHMENTS files at a time")

    /**
     * The file's name as the browser sent it. Browsers send a name's UTF-8
     * bytes as they are, and the header comes in as one character a byte.
     */
    fun name(sent: String?): String {
        val raw = sent?.trim().orEmpty()
        val name = if (raw.isNotEmpty() && raw.all { it.code < 0x100 } && raw.any { it.code >= 0x80 }) {
            val bytes = raw.toByteArray(Charsets.ISO_8859_1)
            val decoder = Charsets.UTF_8.newDecoder()
            runCatching { decoder.decode(java.nio.ByteBuffer.wrap(bytes)).toString() }.getOrDefault(raw)
        } else {
            raw
        }
        return name.ifEmpty { "paste" }
    }
}
