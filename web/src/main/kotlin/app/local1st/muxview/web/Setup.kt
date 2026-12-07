package app.local1st.muxview.web

import app.local1st.muxview.agent.AgentClaudeSettings
import app.local1st.muxview.agent.AgentDocumentKind
import app.local1st.muxview.agent.AgentDocumentSummary
import app.local1st.muxview.agent.AgentDocuments
import app.local1st.muxview.agent.AgentFrontmatterDocument
import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentPermissions
import app.local1st.muxview.agent.AgentPlugins
import app.local1st.muxview.agent.AgentProject
import app.local1st.muxview.agent.AgentSessionScan
import app.local1st.muxview.agent.AgentSetupSummary
import app.local1st.muxview.agent.CodexConfigToml
import app.local1st.muxview.agent.CodexModelCatalog
import app.local1st.muxview.json.JsonVal
import io.ktor.http.HttpStatusCode
import io.ktor.server.routing.Route
import io.ktor.server.routing.RoutingContext
import io.ktor.server.routing.delete
import io.ktor.server.routing.get
import io.ktor.server.routing.post
import io.ktor.server.routing.put
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.EnumSet
import net.schmizz.sshj.sftp.FileMode
import net.schmizz.sshj.sftp.OpenMode
import net.schmizz.sshj.sftp.SFTPClient

/** A call the page should not have made, or one the host's files turned down, with a code the page words. */
internal class Refused(val status: HttpStatusCode, val code: String, message: String) : Exception(message)

/**
 * The agent's files as Setup reads and changes them, over SFTP: what the
 * apps' `AgentFiles` is to their forms. Paths are absolute on the host.
 */
internal class SetupFiles(private val sftp: SFTPClient) {
    /** When the file at [path] last changed, in milliseconds since 1970; null when it is not there. */
    fun modifiedAt(path: String): Long? = sftp.statExistence(path)?.mtime?.times(1000)

    fun exists(path: String): Boolean = sftp.statExistence(path) != null

    /** The file's bytes; null when it is not there. Fails when it is larger than [limit]. */
    fun read(path: String, limit: Int = READ_LIMIT): ByteArray? {
        val attributes = sftp.statExistence(path) ?: return null
        if (attributes.type == FileMode.Type.DIRECTORY) throw IOException("${AgentPath.lastComponent(path)} is a folder")
        if (attributes.size > limit) throw IOException("${AgentPath.lastComponent(path)} is larger than ${limit / (1024 * 1024)} MB")
        return sftp.open(path, EnumSet.of(OpenMode.READ)).use { file ->
            val out = ByteArrayOutputStream()
            val buffer = ByteArray(CHUNK)
            var offset = 0L
            while (true) {
                val read = file.read(offset, buffer, 0, buffer.size)
                if (read <= 0) break
                out.write(buffer, 0, read)
                offset += read
                if (offset > limit) throw IOException("${AgentPath.lastComponent(path)} is larger than ${limit / (1024 * 1024)} MB")
            }
            out.toByteArray()
        }
    }

    /** Writes [bytes] over the file at [path], or makes it; a file that is there keeps its permissions. */
    fun write(path: String, bytes: ByteArray) {
        sftp.open(path, EnumSet.of(OpenMode.WRITE, OpenMode.CREAT, OpenMode.TRUNC)).use { file ->
            var offset = 0
            while (offset < bytes.size) {
                val length = minOf(CHUNK, bytes.size - offset)
                file.write(offset.toLong(), bytes, offset, length)
                offset += length
            }
        }
    }

    /** Makes [path] and the folders above it that are not there yet. */
    fun makeFolders(path: String) = sftp.mkdirs(path)

    fun rename(from: String, to: String) = sftp.rename(from, to)

    /** Deletes the file, or the folder with all it holds; a link goes, not what it points to. */
    fun delete(path: String) {
        if (sftp.lstat(path).type == FileMode.Type.DIRECTORY) {
            for (entry in sftp.ls(path)) {
                if (entry.name == "." || entry.name == "..") continue
                delete(AgentPath.appending(path, entry.name))
            }
            sftp.rmdir(path)
        } else {
            sftp.rm(path)
        }
    }

    companion object {
        /** As the apps read the agent's files: settings and documents are far smaller. */
        const val READ_LIMIT = 4 * 1024 * 1024
        private const val CHUNK = 32 * 1024
    }
}

/** Which of the host's files Setup may read and change: the agent's own. */
internal object SetupPaths {
    /** Whether [path] is inside [home]'s folder, or the instructions file the agent reads beside it. */
    fun allowed(path: String, home: AgentHome): Boolean {
        if (!plain(path)) return false
        return path.startsWith(home.path.trimEnd('/') + "/") || path == home.kind.instructionsPath(home.path)
    }

    /** Whether [item] is one of [kind]'s documents under [home]: below its folder, never the folder itself. */
    fun document(item: String, kind: AgentDocumentKind, home: AgentHome): Boolean {
        if (!plain(item)) return false
        val folder = AgentPath.appending(home.path, kind.folder(home.kind))
        return item.startsWith("$folder/")
    }

    /** An absolute path with no empty, `.` or `..` parts, so it means what it says. */
    private fun plain(path: String): Boolean {
        if (!path.startsWith("/") || path.contains('\u0000')) return false
        return path.substring(1).split('/').none { it.isEmpty() || it == "." || it == ".." }
    }
}

/** What the Setup tab and its pages show, as the page reads it. */
internal object SetupViews {
    /** `~/.claude/skills/x/SKILL.md`: a path in the agent's folder the way the person knows it. */
    fun shown(path: String, home: AgentHome): String {
        val root = home.path.trimEnd('/')
        return if (path == root || path.startsWith("$root/")) "~/${home.kind.folderName}${path.removePrefix(root)}" else path
    }

    /** The instructions file the agent reads, and how its row names it. */
    fun instructions(home: AgentHome, summary: AgentSetupSummary?): Pair<String, String> {
        val kind = home.kind
        // Codex reads AGENTS.override.md instead of AGENTS.md when it has text.
        val name = if (kind == AgentKind.CODEX && summary?.codexOverride == true) "AGENTS.override.md" else kind.instructionsFileName
        return when (kind) {
            AgentKind.CODEX -> AgentPath.appending(home.path, name) to name
            // The Antigravity CLI reads Gemini's GEMINI.md, beside its own folder.
            AgentKind.AGY -> kind.instructionsPath(home.path) to "~/.gemini/GEMINI.md"
            else -> kind.instructionsPath(home.path) to name
        }
    }

    fun setup(home: AgentHome, hostName: String, canStart: Boolean, summary: AgentSetupSummary, codex: CodexModelCatalog?): Map<String, Any?> {
        val kind = home.kind
        val (instructionsPath, instructionsShown) = instructions(home, summary)
        // A settings.json that can't be read shows as one that sets nothing, as in the apps.
        val claude = if (kind != AgentKind.CLAUDE) null
        else summary.settings?.let { runCatching { AgentClaudeSettings(it) }.getOrNull() } ?: AgentClaudeSettings()
        val config = if (kind == AgentKind.CODEX) summary.settings?.toString(Charsets.UTF_8).orEmpty() else null
        val installed = summary.installedPlugins?.let(AgentPlugins::installed).orEmpty()
        fun codexValue(key: String, known: List<String>) = config?.let {
            mapOf("value" to CodexConfigToml.value(key, it), "editable" to CodexConfigToml.editable(key, it), "known" to known)
        }
        return mapOf(
            "home" to Views.home(home),
            "host" to hostName,
            "speaker" to kind.speakerName,
            "canStart" to canStart,
            "folderShown" to "~/${kind.folderName}",
            "counts" to AgentDocumentKind.entries.associate { it.rawValue to summary.count(it) },
            "syncedSkills" to summary.syncedSkills,
            "instructions" to mapOf("path" to instructionsPath, "shown" to instructionsShown),
            "settingsFile" to mapOf("name" to kind.settingsFileName, "path" to AgentPath.appending(home.path, kind.settingsFileName)),
            "claude" to claude?.let { mapOf("model" to it.selectedModel, "mode" to it.permissionMode, "models" to it.offeredModels) },
            "plugins" to installed.map { key ->
                val (name, marketplace) = AgentPlugins.split(key)
                mapOf("key" to key, "name" to name, "marketplace" to marketplace, "enabled" to (claude?.enabledPlugins?.get(key) == true))
            },
            "codexPlugins" to summary.codexPlugins.map {
                mapOf("name" to it.name, "title" to it.displayName, "summary" to it.summary, "version" to it.version, "marketplace" to it.marketplace)
            },
            "codex" to config?.let {
                mapOf(
                    "model" to CodexConfigToml.value(CodexConfigToml.MODEL, it),
                    CodexConfigToml.APPROVAL_POLICY to codexValue(CodexConfigToml.APPROVAL_POLICY, CodexConfigToml.APPROVAL_POLICIES),
                    CodexConfigToml.SANDBOX_MODE to codexValue(CodexConfigToml.SANDBOX_MODE, CodexConfigToml.SANDBOX_MODES),
                )
            },
            // The models Codex's `/model` lists, in its words.
            "models" to codex?.listed.orEmpty().map { mapOf("id" to it.slug, "title" to it.displayName, "detail" to it.summary) },
        )
    }

    fun document(item: AgentDocumentSummary, home: AgentHome): Map<String, Any?> = mapOf(
        "path" to item.path,
        "shown" to shown(item.path, home),
        "item" to item.itemPath,
        "name" to item.name,
        "description" to item.description,
        "excerpt" to item.excerpt,
        "readOnly" to item.readOnly,
        "group" to item.group,
    )

    /** Memory notes are grouped by project: each group's folder with the project's name. */
    fun projectNames(items: List<AgentDocumentSummary>, projects: List<AgentProject>): Map<String, String> {
        val known = projects.associate { AgentPath.lastComponent(it.key) to it.name }
        return items.mapNotNull { it.group?.takeIf(String::isNotEmpty) }.distinct()
            .associateWith { known[it] ?: AgentSessionScan.projectName(null, it) }
    }
}

private fun JsonVal?.text(): String? = (this as? JsonVal.Str)?.value

private fun RoutingContext.documentKind(home: AgentHome): AgentDocumentKind {
    val kind = AgentDocumentKind.fromRawValue(call.parameters["doc"].orEmpty())
    if (kind == null || !kind.available(home.kind)) throw Refused(HttpStatusCode.NotFound, "no_such_list", "${home.kind.displayName} has no such list")
    return kind
}

private fun allowedPath(path: String?, home: AgentHome): String {
    if (path == null || !SetupPaths.allowed(path, home)) throw Refused(HttpStatusCode.Forbidden, "outside_folder", "That file is outside the agent's folder")
    return path
}

private fun nameTaken(): Refused = Refused(HttpStatusCode.Conflict, "name_taken", "That name is taken")

/**
 * Setup, as the apps' Setup tab: the agent's instructions, its documents
 * (skills, subagents, commands, memory, rules), its settings and plugins,
 * read with one command each and changed through SFTP. Each change reads the
 * file again first and replaces only what the form changed; a file the host
 * changed since the page read it is not written over.
 */
internal fun Route.setup(state: WebState) {
    get("/api/hosts/{host}/agents/{kind}/setup") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val answer = io {
                val summary = AgentSetupSummary.parse(host.remote.run(AgentSetupSummary.command(home), timeoutSeconds = 30))
                    ?: throw IOException("The server did not finish reading the setup")
                val codex = if (home.kind == AgentKind.CODEX) runCatching { host.remote.codexModels(home) }.getOrNull() else null
                // New Session shows over every tab, as in the apps.
                val live = if (host.config.herdr) runCatching { host.remote.liveState() }.getOrNull() else null
                SetupViews.setup(home, host.config.name, host.canStart(home, live), summary, codex)
            }
            call.json(answer)
        }
    }

    get("/api/hosts/{host}/agents/{kind}/documents/{doc}") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val kind = documentKind(home)
            val answer = io {
                val items = AgentDocuments.parseList(host.remote.run(AgentDocuments.listCommand(kind, home), timeoutSeconds = 30), kind, home)
                    ?: throw Refused(HttpStatusCode.BadGateway, "list_incomplete", "The server did not finish the list")
                // Named as on the Projects tab: from each project's newest log, read now where it was not read yet.
                val projects = if (kind == AgentDocumentKind.MEMORY) SetupViews.projectNames(items, runCatching { host.projects(home) }.getOrDefault(emptyList())) else emptyMap()
                // Where a new one goes, with "{name}" for the name typed.
                val newShown = if (kind.canCreate) AgentDocuments.newLocation(kind, home, "{name}").let { SetupViews.shown(AgentPath.appending(it.folder, it.file), home) } else null
                mapOf(
                    "items" to items.map { SetupViews.document(it, home) },
                    "projects" to projects,
                    "host" to host.config.name,
                    "newShown" to newShown,
                )
            }
            call.json(answer)
        }
    }

    // One document as a form: its description and Markdown text.
    get("/api/hosts/{host}/agents/{kind}/documents/{doc}/one") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val kind = documentKind(home)
            val path = call.request.queryParameters["path"]
            if (path == null || !SetupPaths.document(path, kind, home)) throw Refused(HttpStatusCode.Forbidden, "outside_folder", "That is not one of the agent's documents")
            val answer = io {
                val data = host.files { it.read(path) } ?: throw Refused(HttpStatusCode.NotFound, "gone", "${AgentPath.lastComponent(path)} is no longer there")
                val document = AgentFrontmatterDocument(String(data, Charsets.UTF_8))
                mapOf("description" to document.value("description").orEmpty().trim(), "body" to document.body)
            }
            call.json(answer)
        }
    }

    post("/api/hosts/{host}/agents/{kind}/documents/{doc}") {
        if (call.denied(state, mutating = true)) return@post
        val (host, home) = call.target(state) ?: return@post
        val body = call.body()
        handled {
            val kind = documentKind(home)
            if (!kind.canCreate) throw Refused(HttpStatusCode.BadRequest, "cannot_create", "Only skills and subagents can be made here")
            val name = body?.get("name").text()?.trim().orEmpty()
            val description = body?.get("description").text()?.trim().orEmpty()
            val text = body?.get("body").text().orEmpty()
            AgentDocuments.nameProblem(name, kind)?.let { throw Refused(HttpStatusCode.BadRequest, it, "That name can't be used") }
            // Claude Code needs a subagent's description, and Codex skips a skill without one.
            if (description.isEmpty() && (kind == AgentDocumentKind.SUBAGENT || (kind == AgentDocumentKind.SKILL && home.kind == AgentKind.CODEX))) {
                throw Refused(HttpStatusCode.BadRequest, "description_required", "A description is required")
            }
            val path = io {
                val location = AgentDocuments.newLocation(kind, home, name)
                val file = AgentPath.appending(location.folder, location.file)
                val item = if (kind == AgentDocumentKind.SKILL) location.folder else file
                host.files { files ->
                    if (files.exists(item)) throw nameTaken()
                    files.makeFolders(location.folder)
                    files.write(file, AgentDocuments.newText(kind, name, description, text).toByteArray(Charsets.UTF_8))
                }
                file
            }
            call.json(mapOf("path" to path))
        }
    }

    // Saves what the form changed: the name (a skill's folder and a subagent's file follow it), the description, the text.
    put("/api/hosts/{host}/agents/{kind}/documents/{doc}") {
        if (call.denied(state, mutating = true)) return@put
        val (host, home) = call.target(state) ?: return@put
        val body = call.body()
        handled {
            val kind = documentKind(home)
            val start = body?.get("path").text()
            if (start == null || !SetupPaths.document(start, kind, home)) throw Refused(HttpStatusCode.Forbidden, "outside_folder", "That is not one of the agent's documents")
            val savedName = body?.get("savedName").text().orEmpty()
            val name = body?.get("name").text()?.trim()?.takeIf { kind.namesFile && it != savedName }
            val description = body?.get("description").text()?.trim()
            val text = body?.get("body").text()
            if (name != null) AgentDocuments.nameProblem(name, kind)?.let { throw Refused(HttpStatusCode.BadRequest, it, "That name can't be used") }
            val path = io {
                host.files { files ->
                    var path = start
                    if (name != null) {
                        val item = if (kind == AgentDocumentKind.SKILL) AgentPath.deletingLastComponent(start) else start
                        val itemName = AgentPath.lastComponent(item)
                        val namedAfterIt = if (kind == AgentDocumentKind.SKILL) itemName == savedName else itemName == "$savedName.md"
                        if (namedAfterIt) {
                            val wanted = if (kind == AgentDocumentKind.SKILL) name else "$name.md"
                            val target = AgentPath.appending(AgentPath.deletingLastComponent(item), wanted)
                            if (files.exists(target)) throw nameTaken()
                            files.rename(item, target)
                            path = if (kind == AgentDocumentKind.SKILL) AgentPath.appending(target, "SKILL.md") else target
                        }
                    }
                    // Read again: only what the form changed is replaced.
                    val document = AgentFrontmatterDocument(files.read(path)?.toString(Charsets.UTF_8).orEmpty())
                    if (name != null) document.set("name", name)
                    if (description != null) document.set("description", description.ifEmpty { null })
                    if (text != null) document.body = text
                    files.write(path, document.text.toByteArray(Charsets.UTF_8))
                    path
                }
            }
            call.json(mapOf("path" to path))
        }
    }

    // There is no Recycle Bin here: the page asks first, as for any delete that can't be undone.
    delete("/api/hosts/{host}/agents/{kind}/documents/{doc}") {
        if (call.denied(state, mutating = true)) return@delete
        val (host, home) = call.target(state) ?: return@delete
        handled {
            val kind = documentKind(home)
            // Memory notes are Claude Code's to keep.
            if (kind == AgentDocumentKind.MEMORY) throw Refused(HttpStatusCode.BadRequest, "cannot_delete", "Memory notes can't be deleted here")
            val item = call.request.queryParameters["item"]
            if (item == null || !SetupPaths.document(item, kind, home)) throw Refused(HttpStatusCode.Forbidden, "outside_folder", "That is not one of the agent's documents")
            io { host.files { it.delete(item) } }
            call.json(mapOf("ok" to true))
        }
    }

    // One of the agent's text files, read whole: its instructions, settings.json, config.toml.
    get("/api/hosts/{host}/agents/{kind}/file") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            val path = allowedPath(call.request.queryParameters["path"], home)
            val answer = io {
                host.files { files ->
                    // The time first: a change between the two then shows as one at Save.
                    val at = files.modifiedAt(path)
                    val data = files.read(path)
                    mapOf(
                        "text" to data?.toString(Charsets.UTF_8).orEmpty(),
                        "readAt" to if (data == null) null else at,
                        "host" to host.config.name,
                        "shown" to SetupViews.shown(path, home),
                    )
                }
            }
            call.json(answer)
        }
    }

    // Written whole, unless the host changed the file since the page read it, as when the CLI saved a setting meanwhile.
    put("/api/hosts/{host}/agents/{kind}/file") {
        if (call.denied(state, mutating = true)) return@put
        val (host, home) = call.target(state) ?: return@put
        val body = call.body()
        handled {
            val path = allowedPath(body?.get("path").text(), home)
            val text = body?.get("text").text() ?: throw Refused(HttpStatusCode.BadRequest, "no_text", "Nothing to save")
            val readAt = (body?.get("readAt") as? JsonVal.Num)?.value?.toLong()
            io {
                host.files { files ->
                    if (files.modifiedAt(path) != readAt) throw Refused(HttpStatusCode.Conflict, "file_changed", "The file changed on the host")
                    files.write(path, text.toByteArray(Charsets.UTF_8))
                }
            }
            call.json(mapOf("ok" to true))
        }
    }

    // A setting the Setup pages apply when a row is tapped, read again and written back.
    put("/api/hosts/{host}/agents/{kind}/settings/{setting}") {
        if (call.denied(state, mutating = true)) return@put
        val (host, home) = call.target(state) ?: return@put
        val body = call.body()
        handled {
            val value = body?.get("value").text()?.trim()?.takeIf { it.isNotEmpty() }
            val setting = call.parameters["setting"].orEmpty()
            io {
                when {
                    home.kind == AgentKind.CLAUDE && setting == "model" ->
                        host.editSettings(home) { AgentClaudeSettings.applying(value, it) }
                    home.kind == AgentKind.CLAUDE && setting == "plugin" -> {
                        val key = value ?: throw Refused(HttpStatusCode.BadRequest, "no_plugin", "Which plugin?")
                        val on = (body?.get("enabled") as? JsonVal.Bool)?.value ?: throw Refused(HttpStatusCode.BadRequest, "no_switch", "On or off?")
                        host.editSettings(home) { AgentClaudeSettings.applyingPlugin(key, on, it) }
                    }
                    home.kind == AgentKind.CODEX && setting == "model" ->
                        host.editConfig(home) { CodexConfigToml.setting(CodexConfigToml.MODEL, value, it) }
                    home.kind == AgentKind.CODEX && (setting == CodexConfigToml.APPROVAL_POLICY || setting == CodexConfigToml.SANDBOX_MODE) -> {
                        val known = if (setting == CodexConfigToml.APPROVAL_POLICY) CodexConfigToml.APPROVAL_POLICIES else CodexConfigToml.SANDBOX_MODES
                        if (value != null && value !in known) throw Refused(HttpStatusCode.BadRequest, "unknown_value", "Codex has no such setting")
                        host.editConfig(home) { CodexConfigToml.setting(setting, value, it) }
                    }
                    else -> throw Refused(HttpStatusCode.NotFound, "no_such_setting", "${home.kind.displayName} has no such setting here")
                }
            }
            call.json(mapOf("ok" to true))
        }
    }

    // Claude Code's permissions as a form: the default mode and the allow and deny rules.
    get("/api/hosts/{host}/agents/{kind}/permissions") {
        if (call.denied(state)) return@get
        val (host, home) = call.target(state) ?: return@get
        handled {
            if (home.kind != AgentKind.CLAUDE) throw Refused(HttpStatusCode.NotFound, "no_such_setting", "${home.kind.displayName} has no such setting here")
            val path = AgentPath.appending(home.path, "settings.json")
            val answer = io {
                val data = host.files { it.read(path) } ?: ByteArray(0)
                runCatching { AgentPermissions(data) }.fold(
                    onSuccess = {
                        mapOf("mode" to it.mode, "modes" to it.offeredModes, "allow" to it.allow, "deny" to it.deny, "path" to path, "host" to host.config.name)
                    },
                    // A file Claude Code can't read either: the page offers the file itself.
                    onFailure = { mapOf("unreadable" to (it.message ?: it.javaClass.simpleName), "path" to path, "host" to host.config.name) },
                )
            }
            call.json(answer)
        }
    }

    put("/api/hosts/{host}/agents/{kind}/permissions") {
        if (call.denied(state, mutating = true)) return@put
        val (host, home) = call.target(state) ?: return@put
        val body = call.body()
        handled {
            if (home.kind != AgentKind.CLAUDE) throw Refused(HttpStatusCode.NotFound, "no_such_setting", "${home.kind.displayName} has no such setting here")
            fun rules(key: String) = body?.get(key)?.arr()?.mapNotNull { it.text()?.trim()?.takeIf(String::isNotEmpty) }?.distinct().orEmpty()
            val form = AgentPermissions(mode = body?.get("mode").text()?.takeIf { it.isNotEmpty() }, allow = rules("allow"), deny = rules("deny"))
            // Read again: only the fields of the form are replaced.
            io { host.editSettings(home) { form.applying(it) } }
            call.json(mapOf("ok" to true))
        }
    }
}
