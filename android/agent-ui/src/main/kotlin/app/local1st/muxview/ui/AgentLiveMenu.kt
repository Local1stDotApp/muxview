package app.local1st.muxview.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentLiveChoice
import app.local1st.muxview.agent.AgentLiveStep
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.liveModes
import app.local1st.muxview.agent.ClaudeLiveSwitch
import app.local1st.muxview.agent.ClaudeScreens
import app.local1st.muxview.agent.CodexScreens

/**
 * The choices of one of the running session's settings, the one Claude Code
 * shows checked. They change unless it [asks] something: its pickers open
 * during a turn too, and the turn goes on; only at a question is there no
 * input box to open them from.
 */
@Composable
internal fun AgentLiveChoiceItems(
    choice: AgentStartChoice,
    current: String?,
    asks: Boolean,
    onPick: (String) -> Unit,
) {
    val values = when (choice) {
        AgentStartChoice.PERMISSIONS -> AgentStartOptions.MODES
        AgentStartChoice.MODEL -> ClaudeLiveSwitch.MODELS
        AgentStartChoice.EFFORT -> AgentStartOptions.EFFORTS
    }
    val later = stringResource(R.string.agent_switch_after_answer)
    values.forEach { value ->
        val title = when (choice) {
            AgentStartChoice.PERMISSIONS -> modeTitle(value)
            AgentStartChoice.MODEL -> AgentSettingsCopy.modelTitle(value)
            AgentStartChoice.EFFORT -> effortTitle(value)
        }
        val detail = when {
            asks -> later
            choice == AgentStartChoice.PERMISSIONS -> modeDetail(value)
            else -> null
        }
        DropdownMenuItem(
            text = {
                Column(Modifier.padding(vertical = 6.dp)) {
                    Text(title)
                    detail?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            },
            trailingIcon = { if (value == current) Icon(Icons.Outlined.Check, contentDescription = null) },
            enabled = !asks,
            onClick = { onPick(value) },
            modifier = Modifier.testTag("xfiles_agent_live_${choice.tagName}_$value"),
        )
    }
}

/**
 * Claude Code's own question before a switch ("Switch model?"), asked here
 * with its own answers; the last is its "No, go back". It must be answered:
 * Claude Code waits on it.
 */
@Composable
internal fun AgentSwitchQuestionDialog(question: ClaudeScreens.Question, onAnswer: (index: Int) -> Unit) {
    val last = question.choices.size - 1
    AlertDialog(
        onDismissRequest = {},
        properties = DialogProperties(dismissOnBackPress = false, dismissOnClickOutside = false),
        modifier = Modifier.semantics { testTagsAsResourceId = true }.testTag("xfiles_agent_switch_question"),
        title = { Text(question.title) },
        text = {
            if (question.message.isNotEmpty()) {
                Text(question.message, modifier = Modifier.verticalScroll(rememberScrollState()))
            }
        },
        confirmButton = {
            Column(horizontalAlignment = Alignment.End) {
                question.choices.forEachIndexed { index, choice ->
                    if (index == last) return@forEachIndexed
                    TextButton(onClick = { onAnswer(index) }, modifier = Modifier.testTag("xfiles_agent_switch_answer_${choice.key}")) {
                        Text(choice.label)
                    }
                }
            }
        },
        dismissButton = {
            question.choices.lastOrNull()?.let { choice ->
                TextButton(onClick = { onAnswer(last) }, modifier = Modifier.testTag("xfiles_agent_switch_answer_${choice.key}")) {
                    Text(choice.label)
                }
            }
        },
    )
}

/** [words] as they are typed in a shell: one it would take apart, such as Ultracode's `{"ultracode":true}`, in quotes. */
internal fun commandLine(words: List<String>): String = words.joinToString(" ") { word ->
    if (word.isNotEmpty() && word.all { it.isLetterOrDigit() || it in "-_./:=@%+," }) word
    else "'" + word.replace("'", "'\\''") + "'"
}

/**
 * Claude Code takes Bypass permissions only at start: it can be ended and
 * started again on the same conversation, as at the desk. The question names
 * the server and the exact command.
 */
@Composable
internal fun AgentBypassRestartDialog(hostName: String, command: String, onRestart: () -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        modifier = Modifier.semantics { testTagsAsResourceId = true },
        title = { Text(stringResource(R.string.agent_bypass_restart_title)) },
        text = {
            Text(
                appString(R.string.agent_bypass_restart_body, hostName, command),
                modifier = Modifier.verticalScroll(rememberScrollState()).testTag("xfiles_agent_bypass_restart"),
            )
        },
        confirmButton = {
            TextButton(onClick = onRestart, modifier = Modifier.testTag("xfiles_agent_restart")) {
                Text(stringResource(R.string.agent_restart), color = MaterialTheme.colorScheme.error)
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel, modifier = Modifier.testTag("xfiles_agent_restart_cancel")) {
                Text(stringResource(R.string.agent_cancel))
            }
        },
    )
}

/** Bypass needs a restart on the same conversation, and XFiles cannot tell which one the pane runs. */
@Composable
internal fun AgentBypassNeedsStartDialog(onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        modifier = Modifier.semantics { testTagsAsResourceId = true },
        text = { Text(appString(R.string.agent_bypass_needs_start), modifier = Modifier.testTag("xfiles_agent_bypass_needs_start")) },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.agent_ok)) } },
    )
}

/**
 * Codex's `/permissions` presets for a running Codex, the one it runs under
 * checked. They change only while Codex waits for a message: its picker opens
 * over its input box.
 */
@Composable
internal fun AgentCodexPresetItems(current: String?, idle: Boolean, onPick: (String) -> Unit) {
    val waiting = stringResource(R.string.agent_codex_switch_idle_only)
    AgentStartOptions.CODEX_MODES.forEach { preset ->
        DropdownMenuItem(
            text = {
                Column(Modifier.padding(vertical = 6.dp)) {
                    Text(modeTitle(preset))
                    Text(
                        if (idle) modeDetail(preset).orEmpty() else waiting,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            },
            trailingIcon = { if (preset == current) Icon(Icons.Outlined.Check, contentDescription = null) },
            enabled = idle,
            onClick = { onPick(preset) },
            modifier = Modifier.testTag("xfiles_agent_live_permissions_$preset"),
        )
    }
}

/**
 * One step of a Codex picker (`/model`'s models or a model's levels, or the
 * Full Access question): its title and rows in Codex's words, its marks
 * appended. Cancel, or a tap outside, closes the picker in Codex too.
 */
@Composable
internal fun AgentCodexStepDialog(picker: CodexScreens.Picker, onPick: (row: Int) -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        modifier = Modifier.semantics { testTagsAsResourceId = true }.testTag("xfiles_agent_codex_step"),
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(
                    picker.title,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(bottom = 8.dp).testTag("xfiles_agent_codex_step_title"),
                )
                picker.rows.forEachIndexed { index, row ->
                    val marks = listOfNotNull(if (row.isCurrent) "(current)" else null, if (row.isDefault) "(default)" else null)
                    Column(
                        Modifier.fillMaxWidth().clickable { onPick(index) }.padding(vertical = 10.dp)
                            .testTag("xfiles_agent_codex_row_$index"),
                    ) {
                        Text((listOf(row.label) + marks).joinToString(" "), style = MaterialTheme.typography.bodyLarge)
                        if (row.detail.isNotEmpty()) {
                            Text(row.detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onCancel, modifier = Modifier.testTag("xfiles_agent_codex_cancel")) {
                Text(stringResource(R.string.agent_cancel))
            }
        },
    )
}

/**
 * The modes Shift+Tab goes through in a running Grok Build or Antigravity CLI,
 * the one its screen shows checked. They change unless it waits at a question;
 * the Antigravity CLI's only while it waits for a message, as its footer shows
 * its progress instead of its mode while it works.
 */
@Composable
internal fun AgentLiveModeItems(kind: AgentKind, current: String?, enabled: Boolean, onPick: (mode: String, title: String) -> Unit) {
    val waiting = stringResource(R.string.agent_live_switch_idle_only, kind.displayName)
    kind.liveModes.forEach { value ->
        val title = modeTitle(value)
        DropdownMenuItem(
            text = {
                Column(Modifier.padding(vertical = 6.dp)) {
                    Text(title)
                    (if (enabled) modeDetail(value, kind) else waiting)?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            },
            trailingIcon = { if (value == current) Icon(Icons.Outlined.Check, contentDescription = null) },
            enabled = enabled,
            onClick = { onPick(value, title) },
            modifier = Modifier.testTag("xfiles_agent_live_permissions_$value"),
        )
    }
}

/**
 * One step of a Grok Build or Antigravity CLI picker (`/model`'s models, a
 * context window, an effort): its rows in the agent's words, its own mark on
 * the current one. Cancel, or a tap outside, closes the picker there too.
 */
@Composable
internal fun AgentLiveStepDialog(step: AgentLiveStep, onPick: (row: Int) -> Unit, onCancel: () -> Unit) {
    val title = when (step.choice) {
        AgentLiveChoice.MODEL -> stringResource(R.string.agent_model)
        AgentLiveChoice.WINDOW -> stringResource(R.string.agent_context_window)
        AgentLiveChoice.EFFORT -> stringResource(R.string.agent_effort)
    }
    AlertDialog(
        onDismissRequest = onCancel,
        modifier = Modifier.semantics { testTagsAsResourceId = true }.testTag("xfiles_agent_live_step"),
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(
                    title,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(bottom = 8.dp).testTag("xfiles_agent_live_step_title"),
                )
                step.rows.forEachIndexed { index, row ->
                    Text(
                        if (index == step.current) row + " " + step.mark else row,
                        style = MaterialTheme.typography.bodyLarge,
                        modifier = Modifier.fillMaxWidth().clickable { onPick(index) }.padding(vertical = 10.dp)
                            .testTag("xfiles_agent_live_row_$index"),
                    )
                }
            }
        },
        confirmButton = {},
        dismissButton = {
            TextButton(onClick = onCancel, modifier = Modifier.testTag("xfiles_agent_live_cancel")) {
                Text(stringResource(R.string.agent_cancel))
            }
        },
    )
}

/**
 * Asked before a switch the agent itself saves as its default, as it does when
 * switched at the desk: names the agent, the keys or command XFiles uses, the
 * file, the server, and how to undo it.
 */
@Composable
internal fun AgentSwitchSavesDialog(kind: AgentKind, file: String, keys: String, hostName: String, onGo: () -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        modifier = Modifier.semantics { testTagsAsResourceId = true }.testTag("xfiles_agent_switch_saves"),
        title = { Text(stringResource(R.string.agent_switch_saves_title, kind.displayName)) },
        text = { Text(appString(R.string.agent_switch_saves_message, kind.displayName, file, hostName, keys)) },
        confirmButton = {
            TextButton(onClick = onGo, modifier = Modifier.testTag("xfiles_agent_switch_saves_go")) {
                Text(stringResource(R.string.agent_switch_saves_continue))
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel, modifier = Modifier.testTag("xfiles_agent_switch_saves_cancel")) {
                Text(stringResource(R.string.agent_cancel))
            }
        },
    )
}
