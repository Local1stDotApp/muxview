package app.local1st.muxview.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentPath
import kotlinx.coroutines.launch

private sealed interface FileState {
    data object Loading : FileState
    data object Ready : FileState
    data class Failed(val message: String) : FileState
}

/** The file changed on the host after it was read here. */
private class FileChangedException : Exception()

/**
 * One of the agent's text files (its instructions, settings.json,
 * config.toml) to read and change, for an app with no file browser of its
 * own; [AgentContext.openFile] picks it. Read when opened and written whole
 * on Save. A file that changed on the host since it was read, as when the
 * CLI saved a setting meanwhile, is not written over.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentFileScreen(context: AgentContext, path: String, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val name = AgentPath.lastComponent(path)
    var state by remember { mutableStateOf<FileState>(FileState.Loading) }
    var saved by remember { mutableStateOf("") }
    var text by remember { mutableStateOf("") }
    // When the text was read: null for a file not there yet, which Save makes.
    var readAt by remember { mutableStateOf<Long?>(null) }
    var saving by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val changed = stringResource(R.string.agent_file_changed, name, context.hostName)

    LaunchedEffect(path) {
        runCatching {
            // The time first: a change between the two then shows as one at Save.
            val at = context.files.modifiedAt(path)
            val bytes = context.files.read(path)
            readAt = if (bytes == null) null else at
            bytes?.let { String(it, Charsets.UTF_8) }.orEmpty()
        }.onSuccess {
            saved = it
            text = it
            state = FileState.Ready
        }.onFailure { state = FileState.Failed(it.message ?: it.toString()) }
    }

    val dirty = text != saved
    val canSave = state == FileState.Ready && dirty && !saving

    fun save() {
        if (!canSave) return
        saving = true
        error = null
        scope.launch {
            val result = runCatching {
                if (context.files.modifiedAt(path) != readAt) throw FileChangedException()
                context.files.write(text.toByteArray(Charsets.UTF_8), AgentPath.deletingLastComponent(path), name)
            }
            saving = false
            result.onSuccess {
                saved = text
                onBack()
            }.onFailure { error = if (it is FileChangedException) changed else it.message ?: it.toString() }
        }
    }

    fun discard() {
        text = saved
        error = null
    }

    BackHandler(enabled = dirty) { discard() }

    AgentSettingsScaffold(
        title = name,
        navigationIcon = {
            if (dirty) {
                TextButton(onClick = ::discard, modifier = Modifier.testTag("xfiles_agent_file_discard")) {
                    Text(stringResource(R.string.agent_discard))
                }
            } else {
                AgentBackButton(onBack)
            }
        },
        actions = {
            if (saving) {
                LoadingIndicator(Modifier.padding(horizontal = 12.dp).size(SmallIndicator))
            } else if (state == FileState.Ready) {
                TextButton(onClick = ::save, enabled = canSave, modifier = Modifier.testTag("xfiles_agent_file_save")) {
                    Text(stringResource(R.string.agent_save))
                }
            }
        },
    ) { padding ->
        when (val current = state) {
            FileState.Loading -> Box(Modifier.fillMaxSize().padding(padding), Alignment.Center) { LoadingIndicator() }
            is FileState.Failed -> Box(Modifier.padding(padding)) { Footnote(current.message) }
            FileState.Ready -> Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(top = 8.dp, bottom = 24.dp)
                    .testTag("xfiles_agent_file"),
            ) {
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it; error = null },
                    minLines = 12,
                    textStyle = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
                    placeholder = if (name.endsWith(".md")) ({ Text(stringResource(R.string.agent_markdown_placeholder)) }) else null,
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                    modifier = Modifier.fillMaxWidth().heightIn(min = 240.dp).padding(horizontal = 16.dp)
                        .testTag("xfiles_agent_file_text"),
                )
                error?.let {
                    Text(
                        it,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                    )
                }
                Footnote(stringResource(R.string.agent_saved_to, context.displayPath(path), context.hostName))
            }
        }
    }
}
