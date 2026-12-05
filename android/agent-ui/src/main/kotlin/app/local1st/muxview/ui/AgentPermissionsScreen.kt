package app.local1st.muxview.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentPermissions
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private enum class RuleList { ALLOW, DENY }

/**
 * The permission part of Claude Code's `settings.json` as a form: the default
 * mode and the allow / deny rules. Nothing is written until Save, and Save
 * reads the file again so a change made on the server in between is kept.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class, androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
internal fun AgentPermissionsScreen(context: AgentContext, onBack: () -> Unit) {
    val scope = rememberCoroutineScope()
    val path = AgentPath.appending(context.home.path, "settings.json")
    var saved by remember { mutableStateOf<AgentPermissions?>(null) }
    var draft by remember { mutableStateOf(AgentPermissions()) }
    var failure by remember { mutableStateOf<String?>(null) }
    var unreadable by remember { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf<RuleList?>(null) }
    var reload by remember { mutableIntStateOf(0) }
    val dirty = saved != null && draft != saved

    LaunchedEffect(reload) {
        val result = withContext(Dispatchers.IO) { runCatching { AgentPermissions(readSettings(context, path)) } }
        result.onSuccess { saved = it; draft = it; failure = null; unreadable = false }
            .onFailure { unreadable = true; failure = it.message }
    }

    fun save() {
        if (saving) return
        saving = true
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    // Read again: only the fields of the form are replaced.
                    val next = draft.applying(readSettings(context, path))
                    context.files.write(next, context.home.path, "settings.json")
                }
            }
            saving = false
            result.onSuccess { reload++ }.onFailure { failure = it.message ?: it.toString() }
        }
    }

    // Leaving with changes drops them, the same as Discard.
    BackHandler(onBack = onBack)

    AgentSettingsScaffold(
        title = stringResource(R.string.agent_permissions),
        navigationIcon = {
            if (dirty) {
                TextButton(onClick = onBack, modifier = Modifier.testTag("xfiles_agent_permissions_discard")) {
                    Text(stringResource(R.string.agent_discard))
                }
            } else {
                AgentBackButton(onBack)
            }
        },
        actions = {
            TextButton(onClick = ::save, enabled = dirty && !saving, modifier = Modifier.testTag("xfiles_agent_permissions_save")) {
                Text(stringResource(R.string.agent_save))
            }
        },
    ) { padding ->
        when {
            unreadable -> Column(Modifier.padding(padding).padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(R.string.agent_permissions_unreadable))
                failure?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                TextButton(onClick = { context.openFile(path) }) { Text(stringResource(R.string.agent_view_file)) }
            }
            saved == null -> Column(Modifier.fillMaxSize().padding(padding), Arrangement.Center, Alignment.CenterHorizontally) {
                LoadingIndicator()
            }
            else -> LazyColumn(Modifier.fillMaxSize().selectableGroup().testTag("xfiles_agent_permissions"), contentPadding = listPadding(padding)) {
                item { SectionHeader(stringResource(R.string.agent_default_mode)) }
                items(draft.offeredModes, key = { it ?: "unset" }) { mode ->
                    ChoiceRow(
                        title = modeTitle(mode),
                        detail = modeDetail(mode),
                        selected = mode == draft.selectedMode,
                        tag = "xfiles_agent_mode_${mode ?: "unset"}",
                    ) {
                        // "manual" in the file is the Manual row already; tapping it changes nothing.
                        if (mode != draft.selectedMode) draft = draft.copy(mode = mode)
                    }
                }
                item { SectionHeader(stringResource(R.string.agent_always_allow)) }
                items(draft.allow, key = { "allow-$it" }) { rule ->
                    RuleRow(rule) { draft = draft.copy(allow = draft.allow - rule) }
                }
                item { AddRuleRow("xfiles_agent_add_allow") { adding = RuleList.ALLOW } }
                item { SectionHeader(stringResource(R.string.agent_never_allow)) }
                items(draft.deny, key = { "deny-$it" }) { rule ->
                    RuleRow(rule) { draft = draft.copy(deny = draft.deny - rule) }
                }
                item { AddRuleRow("xfiles_agent_add_deny") { adding = RuleList.DENY } }
                item {
                    Footnote(stringResource(R.string.agent_rules_footer))
                }
                item {
                    NavRow(null, stringResource(R.string.agent_view_file)) { context.openFile(path) }
                }
                item {
                    Footnote(stringResource(R.string.agent_permissions_footer, context.hostName))
                    failure?.let { Footnote(it) }
                }
            }
        }
    }

    adding?.let { which ->
        var text by remember(which) { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { adding = null },
            // A dialog is its own window; its tags need this again to be findable.
            modifier = Modifier.semantics { testTagsAsResourceId = true },
            title = { Text(stringResource(if (which == RuleList.ALLOW) R.string.agent_always_allow else R.string.agent_never_allow)) },
            text = {
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    singleLine = true,
                    placeholder = { Text(if (which == RuleList.ALLOW) "Bash(git log:*)" else "Read(./.env)") },
                    modifier = Modifier.fillMaxWidth().testTag("xfiles_agent_rule_field"),
                )
            },
            confirmButton = {
                TextButton(
                    modifier = Modifier.testTag("xfiles_agent_rule_ok"),
                    onClick = {
                        val existing = if (which == RuleList.ALLOW) draft.allow else draft.deny
                        AgentPermissions.cleaned(text, existing)?.let { rule ->
                            draft = if (which == RuleList.ALLOW) draft.copy(allow = draft.allow + rule) else draft.copy(deny = draft.deny + rule)
                        }
                        adding = null
                    },
                ) { Text(stringResource(R.string.agent_ok)) }
            },
            dismissButton = { TextButton(onClick = { adding = null }) { Text(stringResource(R.string.agent_cancel)) } },
        )
    }
}

/** The file's bytes; a file that does not exist yet reads as empty settings. */
private suspend fun readSettings(context: AgentContext, path: String): ByteArray =
    context.files.read(path) ?: ByteArray(0)

// modeTitle and modeDetail live in AgentStartOptionsUi.kt, shared with New Session.

@Composable
private fun RuleRow(rule: String, onDelete: () -> Unit) {
    Row(Modifier.agentRow().padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(rule, fontFamily = FontFamily.Monospace, modifier = Modifier.weight(1f).padding(vertical = 12.dp))
        TooltipIconButton(stringResource(R.string.agent_delete), Icons.Outlined.Delete, onClick = onDelete)
    }
}

@Composable
private fun AddRuleRow(tag: String, onClick: () -> Unit) {
    Text(
        stringResource(R.string.agent_add_rule),
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.agentRow(onClick).testTag(tag).padding(horizontal = 8.dp, vertical = 14.dp),
    )
}

@Composable
internal fun Footnote(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}
