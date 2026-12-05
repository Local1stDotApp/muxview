package app.local1st.muxview.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.InsertDriveFile
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentDocumentKind
import app.local1st.muxview.agent.AgentDocumentSummary
import app.local1st.muxview.agent.AgentDocuments
import app.local1st.muxview.agent.AgentFrontmatterDocument
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentSessionScan
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
internal fun AgentDocumentKind.listTitle(): String = stringResource(
    when (this) {
        AgentDocumentKind.SKILL -> R.string.agent_skills
        AgentDocumentKind.SUBAGENT -> R.string.agent_subagents
        AgentDocumentKind.COMMAND -> R.string.agent_commands
        AgentDocumentKind.MEMORY -> R.string.agent_memory
        AgentDocumentKind.RULE -> R.string.agent_rules
    },
)

/** The header over the Markdown text of one document. */
@Composable
private fun AgentDocumentKind.bodyTitle(): String = stringResource(
    when (this) {
        AgentDocumentKind.SKILL -> R.string.agent_instructions
        AgentDocumentKind.SUBAGENT -> R.string.agent_system_prompt
        AgentDocumentKind.COMMAND -> R.string.agent_prompt
        AgentDocumentKind.MEMORY -> R.string.agent_note
        AgentDocumentKind.RULE -> R.string.agent_rule
    },
)

@Composable
private fun AgentDocumentKind.newTitle(): String =
    stringResource(if (this == AgentDocumentKind.SUBAGENT) R.string.agent_new_subagent else R.string.agent_new_skill)

private sealed interface ListState {
    data object Loading : ListState
    data class Ready(val items: List<AgentDocumentSummary>) : ListState
    data class Failed(val message: String?) : ListState
}

/** Skills, subagents, commands, memory notes or rules: one row each, read with one `exec`. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentDocumentListScreen(
    context: AgentContext,
    kind: AgentDocumentKind,
    /** Memory notes are grouped by project; these are the projects' names by folder. */
    projectNames: Map<String, String>,
    onOpen: (AgentDocumentSummary?) -> Unit,
    onBack: () -> Unit,
) {
    var state by remember { mutableStateOf<ListState>(ListState.Loading) }
    var refreshing by remember { mutableStateOf(false) }
    var reload by remember { mutableIntStateOf(0) }
    val incomplete = stringResource(R.string.agent_list_incomplete)

    LaunchedEffect(reload) {
        val result = withContext(Dispatchers.IO) {
            runCatching {
                AgentDocuments.parseList(
                    context.remote.run(AgentDocuments.listCommand(kind, context.home), timeoutSeconds = 30),
                    kind,
                    context.home,
                )
            }
        }
        refreshing = false
        val items = result.getOrNull()
        state = when {
            items != null -> ListState.Ready(items)
            // Keep what is shown; a failed refresh of a shown list is not worth losing it.
            state is ListState.Ready -> state
            else -> ListState.Failed(result.exceptionOrNull()?.message ?: incomplete)
        }
    }

    AgentSettingsScaffold(
        title = kind.listTitle(),
        navigationIcon = { AgentBackButton(onBack) },
        actions = {
            if (kind.canCreate) {
                TooltipIconButton(
                    kind.newTitle(),
                    Icons.Outlined.Add,
                    modifier = Modifier.testTag("xfiles_agent_documents_add"),
                ) { onOpen(null) }
            }
        },
    ) { padding ->
        // Pulled from under the bar; the rows scroll under the gesture bar.
        val below = PaddingValues(bottom = padding.calculateBottomPadding() + 8.dp)
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = { refreshing = true; reload++ },
            modifier = Modifier.fillMaxSize().padding(top = padding.calculateTopPadding()),
        ) {
            when (val current = state) {
                ListState.Loading -> Column(Modifier.fillMaxSize().padding(below), Arrangement.Center, Alignment.CenterHorizontally) {
                    LoadingIndicator()
                }
                is ListState.Failed -> LazyColumn(Modifier.fillMaxSize(), contentPadding = below) {
                    item { Footnote(current.message ?: incomplete) }
                }
                is ListState.Ready -> LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_documents"), contentPadding = below) {
                    if (current.items.isEmpty()) {
                        item { Footnote(stringResource(R.string.agent_none_yet)) }
                    }
                    val groups = when (kind) {
                        AgentDocumentKind.SKILL -> listOf(
                            null to current.items.filter { !it.readOnly },
                            "synced" to current.items.filter { it.readOnly },
                        ).filter { it.second.isNotEmpty() }
                        AgentDocumentKind.MEMORY -> current.items.groupBy { it.group.orEmpty() }.toSortedMap().toList()
                        else -> listOf(null to current.items)
                    }
                    for ((group, items) in groups) {
                        // Codex's top-level memories have no group: no header over them.
                        if (!group.isNullOrEmpty()) {
                            item(key = "header-$group") {
                                SectionHeader(
                                    when {
                                        kind == AgentDocumentKind.SKILL -> stringResource(R.string.agent_synced_section)
                                        else -> projectNames[group] ?: AgentSessionScan.projectName(null, group)
                                    },
                                )
                            }
                        }
                        items(items, key = { it.path }) { item ->
                            DocumentRow(item) { onOpen(item) }
                        }
                        if (kind == AgentDocumentKind.SKILL && group == "synced") {
                            item(key = "synced-footer") { Footnote(stringResource(R.string.agent_synced_footer)) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun DocumentRow(item: AgentDocumentSummary, onClick: () -> Unit) {
    NavRow(
        icon = if (item.readOnly) Icons.Outlined.Lock else null,
        title = item.name,
        detail = item.description ?: item.excerpt,
        detailLines = 2,
        tag = "xfiles_agent_doc_${item.name}",
        onClick = onClick,
    )
}

private sealed interface EditorState {
    data object Loading : EditorState
    data object Ready : EditorState
    data class Failed(val message: String) : EditorState
}

/**
 * One skill, subagent, command, memory note or rule as a form: its name,
 * description and Markdown text. Nothing is written until Save, and Save reads
 * the file again so keys the form does not show are kept.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentDocumentEditorScreen(
    context: AgentContext,
    kind: AgentDocumentKind,
    /** null: a new one. */
    summary: AgentDocumentSummary?,
    onDone: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val creating = summary == null
    // A synced skill: its fields are read only rather than disabled, so the text
    // keeps full contrast and can still be selected and copied.
    val readOnly = summary?.readOnly == true
    val showsName = kind.namesFile
    var state by remember { mutableStateOf<EditorState>(if (creating) EditorState.Ready else EditorState.Loading) }
    var savedName by remember { mutableStateOf(summary?.name.orEmpty()) }
    var savedDescription by remember { mutableStateOf("") }
    var savedBody by remember { mutableStateOf("") }
    var name by remember { mutableStateOf(summary?.name.orEmpty()) }
    var description by remember { mutableStateOf("") }
    var body by remember { mutableStateOf("") }
    var saving by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf<Boolean?>(null) }
    // Asked after Delete when the item's bin folder is not there yet.
    var newBin by remember { mutableStateOf<AgentNewBin?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val taken = stringResource(R.string.agent_name_taken)

    LaunchedEffect(summary) {
        if (summary == null) return@LaunchedEffect
        val result = runCatching { context.files.read(summary.path) ?: throw java.io.FileNotFoundException(summary.path) }
        result.onSuccess { data ->
            val document = AgentFrontmatterDocument(String(data, Charsets.UTF_8))
            savedDescription = document.value("description").orEmpty().trim()
            savedBody = document.body
            description = savedDescription
            body = savedBody
            state = EditorState.Ready
        }.onFailure { state = EditorState.Failed(it.message ?: it.toString()) }
    }

    val trimmedName = name.trim()
    val trimmedDescription = description.trim()
    val dirty = (showsName && trimmedName != savedName) || trimmedDescription != savedDescription || body != savedBody
    val nameProblemKey = if (showsName && (creating || trimmedName != savedName)) AgentDocuments.nameProblem(trimmedName, kind) else null
    val nameProblem = nameProblemKey?.let { key ->
        stringResource(
            when (key) {
                "agent_name_required" -> R.string.agent_name_required
                "agent_name_reserved" -> R.string.agent_name_reserved
                else -> R.string.agent_name_rule
            },
        )
    }
    // Claude Code needs a subagent's description, and Codex skips a skill without one.
    val needsDescription = kind == AgentDocumentKind.SUBAGENT || (kind == AgentDocumentKind.SKILL && context.kind == AgentKind.CODEX)
    val canSave = state == EditorState.Ready && !readOnly && !saving && !deleting && dirty && nameProblem == null &&
        (!needsDescription || trimmedDescription.isNotEmpty())

    fun save() {
        if (!canSave) return
        saving = true
        error = null
        problem = null
        scope.launch {
            val result = runCatching {
                if (summary == null) {
                    val location = AgentDocuments.newLocation(kind, context.home, trimmedName)
                    val file = AgentPath.appending(location.folder, location.file)
                    val item = if (kind == AgentDocumentKind.SKILL) location.folder else file
                    if (context.files.exists(item)) throw NameTakenException()
                    val text = AgentDocuments.newText(kind, trimmedName, trimmedDescription, body)
                    context.files.write(text.toByteArray(Charsets.UTF_8), location.folder, location.file, makeFolder = true)
                } else {
                    var path = summary.path
                    // A skill's folder and a subagent's file are named after it; they follow a new name.
                    if (showsName && trimmedName != savedName) {
                        val item = summary.itemPath
                        val itemName = AgentPath.lastComponent(item)
                        val wanted = if (kind == AgentDocumentKind.SKILL) trimmedName else "$trimmedName.md"
                        val namedAfterIt = if (kind == AgentDocumentKind.SKILL) itemName == savedName else itemName == "$savedName.md"
                        if (namedAfterIt) {
                            val target = AgentPath.appending(AgentPath.deletingLastComponent(item), wanted)
                            if (context.files.exists(target)) throw NameTakenException()
                            val renamed = context.files.rename(item, wanted)
                            path = if (kind == AgentDocumentKind.SKILL) AgentPath.appending(renamed, "SKILL.md") else renamed
                        }
                    }
                    // Read again: only what the form changed is replaced.
                    val current = context.files.read(path)?.let { String(it, Charsets.UTF_8) }.orEmpty()
                    val document = AgentFrontmatterDocument(current)
                    if (showsName && trimmedName != savedName) document.set("name", trimmedName)
                    if (trimmedDescription != savedDescription) document.set("description", trimmedDescription.ifEmpty { null })
                    if (body != savedBody) document.body = body
                    context.files.write(document.text.toByteArray(Charsets.UTF_8), AgentPath.deletingLastComponent(path), AgentPath.lastComponent(path))
                }
            }
            // Saved, the editor leaves with its spinner, as the new-session form
            // does: put back as it was, it took taps on its way out.
            result.onSuccess {
                savedName = trimmedName
                savedDescription = trimmedDescription
                savedBody = body
                onDone()
            }.onFailure {
                saving = false
                if (it is NameTakenException) problem = taken else error = it.message ?: it.toString()
            }
        }
    }

    fun discard() {
        name = savedName
        description = savedDescription
        body = savedBody
        problem = null
    }

    BackHandler(enabled = dirty && !creating) { discard() }

    AgentSettingsScaffold(
        title = summary?.name ?: kind.newTitle(),
        navigationIcon = {
            when {
                creating -> TooltipIconButton(
                    stringResource(R.string.agent_cancel),
                    Icons.Outlined.Close,
                    modifier = Modifier.testTag("xfiles_agent_doc_cancel"),
                    onClick = onDone,
                )
                dirty -> TextButton(onClick = ::discard, modifier = Modifier.testTag("xfiles_agent_doc_discard")) {
                    Text(stringResource(R.string.agent_discard))
                }
                else -> AgentBackButton(onDone)
            }
        },
        actions = {
            if (!readOnly) {
                if (saving) {
                    LoadingIndicator(Modifier.padding(horizontal = 12.dp).size(SmallIndicator))
                } else {
                    TextButton(onClick = ::save, enabled = canSave, modifier = Modifier.testTag("xfiles_agent_doc_save")) {
                        Text(stringResource(R.string.agent_save))
                    }
                }
            }
        },
    ) { padding ->
        when (val current = state) {
            EditorState.Loading -> Column(Modifier.fillMaxSize().padding(padding), Arrangement.Center, Alignment.CenterHorizontally) {
                LoadingIndicator()
            }
            is EditorState.Failed -> Box(Modifier.padding(padding)) { Footnote(current.message) }
            EditorState.Ready -> Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(bottom = 24.dp)
                    .testTag("xfiles_agent_document"),
            ) {
                if (showsName) {
                    SectionHeader(stringResource(R.string.agent_name))
                    OutlinedTextField(
                        value = name,
                        onValueChange = { name = it; problem = null },
                        readOnly = readOnly,
                        singleLine = true,
                        placeholder = { Text(if (kind == AgentDocumentKind.SUBAGENT) "code-reviewer" else "release-notes") },
                        isError = (nameProblem != null && trimmedName.isNotEmpty()) || problem != null,
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).testTag("xfiles_agent_doc_name"),
                    )
                    val nameNote = problem ?: (if (trimmedName.isNotEmpty()) nameProblem else null)
                    if (nameNote != null) {
                        Text(
                            nameNote,
                            color = MaterialTheme.colorScheme.error,
                            style = MaterialTheme.typography.bodySmall,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                        )
                    }
                    if (!readOnly) Footnote(stringResource(R.string.agent_name_rule))
                }
                SectionHeader(stringResource(R.string.agent_description))
                OutlinedTextField(
                    value = description,
                    onValueChange = { description = it },
                    readOnly = readOnly,
                    minLines = 2,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).testTag("xfiles_agent_doc_description"),
                )
                when (kind) {
                    AgentDocumentKind.SKILL ->
                        Footnote(stringResource(R.string.agent_skill_description_footer, context.kind.speakerName))
                    AgentDocumentKind.SUBAGENT ->
                        Footnote(stringResource(R.string.agent_subagent_description_footer, context.kind.speakerName))
                    else -> Unit
                }
                SectionHeader(kind.bodyTitle())
                OutlinedTextField(
                    value = body,
                    onValueChange = { body = it },
                    readOnly = readOnly,
                    minLines = 8,
                    placeholder = { Text(stringResource(R.string.agent_markdown_placeholder)) },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 180.dp).padding(horizontal = 16.dp)
                        .testTag("xfiles_agent_doc_body"),
                )
                val path = summary?.path ?: AgentDocuments.newLocation(kind, context.home, trimmedName.ifEmpty { "…" })
                    .let { AgentPath.appending(it.folder, it.file) }
                Footnote(
                    if (readOnly) stringResource(R.string.agent_synced_footer)
                    else stringResource(R.string.agent_saved_to, context.displayPath(path), context.hostName),
                )
                error?.let {
                    Text(
                        it,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                    )
                }
                if (summary != null) {
                    if (context.canShowFiles) {
                        NavRow(Icons.AutoMirrored.Outlined.InsertDriveFile, stringResource(R.string.agent_view_file), tag = "xfiles_agent_doc_view_file") {
                            context.showFiles(summary.path, open = true)
                        }
                        NavRow(
                            Icons.Outlined.Folder,
                            stringResource(R.string.agent_show_files),
                            context.displayPath(summary.itemPath),
                            tag = "xfiles_agent_doc_show_files",
                        ) { context.showFiles(summary.itemPath) }
                    }
                    if (!readOnly && kind != AgentDocumentKind.MEMORY) {
                        NavRow(
                            Icons.Outlined.Delete,
                            stringResource(R.string.agent_delete),
                            tag = "xfiles_agent_doc_delete",
                            busy = deleting,
                            destructive = true,
                        ) {
                            if (!deleting) scope.launch { confirmDelete = context.files.deletesToBin() }
                        }
                    }
                }
            }
        }
    }

    val toBin = confirmDelete
    if (toBin != null && summary != null) {
        AlertDialog(
            onDismissRequest = { confirmDelete = null },
            // A dialog is its own window: expose its tags to UI tests again.
            modifier = Modifier.semantics { testTagsAsResourceId = true },
            text = {
                Text(
                    if (toBin) stringResource(R.string.agent_delete_to_bin, summary.name, context.hostName)
                    else stringResource(R.string.agent_delete_for_good, summary.name),
                )
            },
            confirmButton = {
                TextButton(
                    modifier = Modifier.testTag("xfiles_agent_doc_delete_confirm"),
                    onClick = {
                        confirmDelete = null
                        deleting = true
                        scope.launch {
                            // A bin whose folder is not there yet is made only after the person says yes.
                            val fresh = if (toBin) runCatching { context.files.newBin(summary.itemPath) }.getOrNull() else null
                            if (fresh != null) {
                                deleting = false
                                newBin = fresh
                                return@launch
                            }
                            val result = runCatching { context.files.trash(summary.itemPath) }
                            // Deleted, the editor leaves as it is, still busy.
                            result.onSuccess { onDone() }.onFailure {
                                deleting = false
                                error = it.message ?: it.toString()
                            }
                        }
                    },
                ) { Text(stringResource(R.string.agent_delete), color = MaterialTheme.colorScheme.error) }
            },
            dismissButton = { TextButton(onClick = { confirmDelete = null }) { Text(stringResource(R.string.agent_cancel)) } },
        )
    }

    // The same question the browser asks before it makes a bin folder.
    val asked = newBin
    if (asked != null && summary != null) {
        fun finish(permanently: Boolean) {
            newBin = null
            deleting = true
            scope.launch {
                if (!permanently) context.files.agreeToBin(asked)
                val result = runCatching { context.files.trash(summary.itemPath, permanently) }
                result.onSuccess { onDone() }.onFailure {
                    deleting = false
                    error = it.message ?: it.toString()
                }
            }
        }
        AlertDialog(
            onDismissRequest = { newBin = null },
            modifier = Modifier.semantics { testTagsAsResourceId = true },
            title = { Text(asked.title) },
            text = { Text(asked.message) },
            confirmButton = {
                TextButton(onClick = { finish(permanently = false) }, modifier = Modifier.testTag("xfiles_new_bin_use")) {
                    Text(stringResource(R.string.agent_use_recycle_bin))
                }
            },
            dismissButton = {
                Row {
                    TextButton(onClick = { newBin = null }) { Text(stringResource(R.string.agent_cancel)) }
                    TextButton(onClick = { finish(permanently = true) }, modifier = Modifier.testTag("xfiles_new_bin_delete_permanently")) {
                        Text(stringResource(R.string.agent_delete_permanently), color = MaterialTheme.colorScheme.error)
                    }
                }
            },
        )
    }
}

private class NameTakenException : Exception()
