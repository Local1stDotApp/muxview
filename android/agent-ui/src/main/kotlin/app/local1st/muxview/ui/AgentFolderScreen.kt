package app.local1st.muxview.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ArrowUpward
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.CreateNewFolder
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentDisplay
import app.local1st.muxview.agent.AgentFolder
import app.local1st.muxview.agent.AgentPath
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private sealed interface FolderState {
    data object Loading : FolderState
    data class Ready(val folders: List<AgentFolder>) : FolderState
    data class Failed(val message: String) : FolderState
}

/**
 * One folder of the server, for picking where a new session starts: a tap opens
 * a folder in it or the one above, New folder makes one and opens it, and Choose
 * takes the one shown.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentFolderScreen(
    context: AgentContext,
    path: String,
    onOpen: (String) -> Unit,
    onPick: () -> Unit,
    onClose: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var state by remember { mutableStateOf<FolderState>(FolderState.Loading) }
    var naming by remember { mutableStateOf(false) }
    var making by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(path) {
        val listed = withContext(Dispatchers.IO) { runCatching { context.remote.folders(path) } }
        state = listed.fold({ FolderState.Ready(it) }, { FolderState.Failed(it.message ?: it.toString()) })
    }

    // Leaving this folder meanwhile ends the wait: the new one is there, and nothing moves.
    fun make(name: String) {
        making = true
        error = null
        scope.launch {
            val made = withContext(Dispatchers.IO) { runCatching { context.remote.makeFolder(path, name) } }
            making = false
            made.onSuccess(onOpen).onFailure { error = it.message ?: it.toString() }
        }
    }

    AgentSettingsScaffold(
        title = AgentPath.lastComponent(path),
        navigationIcon = {
            TooltipIconButton(
                stringResource(R.string.agent_cancel),
                Icons.Outlined.Close,
                modifier = Modifier.testTag("xfiles_agent_folder_cancel"),
                onClick = onClose,
            )
        },
        actions = {
            TextButton(
                onClick = onPick,
                enabled = !making && state !is FolderState.Failed,
                modifier = Modifier.testTag("xfiles_agent_folder_choose"),
            ) { Text(stringResource(R.string.agent_choose)) }
        },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_folders"), contentPadding = listPadding(padding)) {
            item(key = "/path") { Footnote(AgentDisplay.path(path)) }
            if (path != "/") {
                item(key = "/parent") {
                    NavRow(
                        icon = Icons.Outlined.ArrowUpward,
                        title = stringResource(R.string.agent_parent_folder),
                        tag = "xfiles_agent_folder_parent",
                        onClick = { onOpen(AgentPath.deletingLastComponent(path)) },
                    )
                }
            }
            if (state !is FolderState.Failed) {
                item(key = "/new") {
                    NavRow(
                        icon = Icons.Outlined.CreateNewFolder,
                        title = stringResource(R.string.agent_new_folder),
                        tag = "xfiles_agent_folder_new",
                        busy = making,
                        onClick = { if (!making) naming = true },
                    )
                }
            }
            error?.let { item(key = "/error") { Footnote(it) } }
            when (val shown = state) {
                FolderState.Loading -> item(key = "/loading") { Waiting() }
                is FolderState.Failed -> item(key = "/failed") { Footnote(shown.message) }
                is FolderState.Ready -> {
                    if (shown.folders.isEmpty()) {
                        item(key = "/none") { Footnote(stringResource(R.string.agent_no_folders)) }
                    }
                    items(shown.folders, key = { it.path }) { folder ->
                        NavRow(
                            icon = Icons.Outlined.Folder,
                            title = folder.name,
                            tag = "xfiles_agent_folder_${folder.name}",
                            onClick = { onOpen(folder.path) },
                        )
                    }
                }
            }
        }
    }

    if (naming) FolderNameDialog(onCreate = { naming = false; make(it) }, onDismiss = { naming = false })
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Waiting() {
    Row(Modifier.fillMaxWidth().padding(16.dp), horizontalArrangement = Arrangement.Center) {
        LoadingIndicator(Modifier.size(SmallIndicator))
    }
}

@Composable
private fun FolderNameDialog(onCreate: (String) -> Unit, onDismiss: () -> Unit) {
    var name by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    AlertDialog(
        onDismissRequest = onDismiss,
        // A dialog is its own window: expose its tags to UI tests again.
        modifier = Modifier.semantics { testTagsAsResourceId = true },
        title = { Text(stringResource(R.string.agent_new_folder)) },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                singleLine = true,
                label = { Text(stringResource(R.string.agent_name)) },
                modifier = Modifier.focusRequester(focus).testTag("xfiles_agent_folder_name"),
            )
        },
        confirmButton = {
            TextButton(
                onClick = { onCreate(name) },
                enabled = name.isNotBlank() && '/' !in name,
                modifier = Modifier.testTag("xfiles_agent_folder_create"),
            ) { Text(stringResource(R.string.agent_create)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.agent_cancel)) } },
    )
}
