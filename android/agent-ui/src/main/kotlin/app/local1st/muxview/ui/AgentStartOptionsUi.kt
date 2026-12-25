package app.local1st.muxview.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.CodexModelCatalog

/**
 * A permission mode's name. Bypass permissions is named too: a settings file
 * may say it. Codex's `/permissions` presets have their own names.
 */
@Composable
internal fun modeTitle(mode: String?): String = when (mode) {
    null -> stringResource(R.string.agent_mode_unset)
    AgentStartOptions.CODEX_ASK -> stringResource(R.string.agent_codex_preset_ask)
    AgentStartOptions.CODEX_APPROVE_FOR_ME -> stringResource(R.string.agent_codex_preset_approve_for_me)
    AgentStartOptions.CODEX_FULL_ACCESS -> stringResource(R.string.agent_codex_preset_full_access)
    AgentStartOptions.CODEX_READ_ONLY -> stringResource(R.string.agent_codex_preset_read_only)
    "default" -> stringResource(R.string.agent_mode_default)
    "acceptEdits" -> stringResource(R.string.agent_mode_acceptEdits)
    "plan" -> stringResource(R.string.agent_mode_plan)
    "auto" -> stringResource(R.string.agent_mode_auto)
    AgentStartOptions.BYPASS_MODE -> stringResource(R.string.agent_mode_bypassPermissions)
    else -> mode
}

/** What the mode does, for the ones XFiles knows. */
@Composable
internal fun modeDetail(mode: String?, kind: AgentKind): String? =
    // The Antigravity CLI's auto mode asks for less than Claude Code's.
    if (kind == AgentKind.AGY && mode == "auto") stringResource(R.string.agent_mode_auto_agy_detail) else modeDetail(mode)

@Composable
internal fun modeDetail(mode: String?): String? = when (mode) {
    null -> stringResource(R.string.agent_mode_unset_detail)
    AgentStartOptions.CODEX_ASK -> stringResource(R.string.agent_codex_preset_ask_detail)
    AgentStartOptions.CODEX_APPROVE_FOR_ME -> stringResource(R.string.agent_codex_preset_approve_for_me_detail)
    AgentStartOptions.CODEX_FULL_ACCESS -> stringResource(R.string.agent_codex_preset_full_access_detail)
    AgentStartOptions.CODEX_READ_ONLY -> stringResource(R.string.agent_codex_preset_read_only_detail)
    "default" -> stringResource(R.string.agent_mode_default_detail)
    "acceptEdits" -> stringResource(R.string.agent_mode_acceptEdits_detail)
    "plan" -> stringResource(R.string.agent_mode_plan_detail)
    "auto" -> stringResource(R.string.agent_mode_auto_detail)
    AgentStartOptions.BYPASS_MODE -> stringResource(R.string.agent_mode_bypassPermissions_detail)
    else -> null
}

@Composable
internal fun effortTitle(effort: String?): String = when (effort) {
    null -> stringResource(R.string.agent_mode_unset)
    "low" -> stringResource(R.string.agent_effort_low)
    "medium" -> stringResource(R.string.agent_effort_medium)
    "high" -> stringResource(R.string.agent_effort_high)
    "xhigh" -> stringResource(R.string.agent_effort_xhigh)
    "max" -> stringResource(R.string.agent_effort_max)
    "ultra" -> stringResource(R.string.agent_effort_ultra)
    // A level Codex has and this version does not name ("minimal"): as Codex writes it.
    else -> effort.take(1).uppercase(java.util.Locale.ROOT) + effort.drop(1)
}

/**
 * A model's name as the agent shows it: "Opus" for `opus`, "GPT-6-Luna" for
 * `gpt-6-luna`, "Grok 4.7 Fast" for `grok-4.7-build-fast`.
 */
@Composable
internal fun modelTitle(model: String?, kind: AgentKind, codex: CodexModelCatalog?): String =
    if ((kind == AgentKind.CODEX || kind == AgentKind.GROK) && model != null) CodexModelCatalog.displayName(model, codex)
    else AgentSettingsCopy.modelTitle(model)

/** "Claude Code uses its own default." under Not set, with the agent's name. */
@Composable
internal fun unsetDetail(kind: AgentKind): String =
    if (kind == AgentKind.CLAUDE) stringResource(R.string.agent_mode_unset_detail)
    else stringResource(R.string.agent_unset_detail, kind.displayName)

/** "Bypass permissions · Effort: Max · Ultracode", or null when XFiles adds nothing. */
@Composable
internal fun startSummary(options: AgentStartOptions, kind: AgentKind, codex: CodexModelCatalog? = null): String? {
    if (!AgentStartOptions.appliesTo(kind)) return null
    val known = options.known(kind, codex)
    val parts = listOfNotNull(
        known.mode?.let { modeTitle(it) },
        known.model?.let { modelTitle(it, kind, codex) },
        known.effort?.let { stringResource(R.string.agent_effort_value, effortTitle(it)) },
        if (known.ultracode) stringResource(R.string.agent_ultracode) else null,
    )
    return parts.takeIf { it.isNotEmpty() }?.joinToString(" · ")
}

/** Which list of start options the session's menu shows instead of its own items. */
internal enum class AgentStartChoice {
    PERMISSIONS, MODEL, EFFORT;

    /** Its part of the test tags. */
    val tagName: String get() = name.lowercase(java.util.Locale.ROOT)

    companion object
}

@Composable
private fun AgentStartChoice.title(value: String?, kind: AgentKind, codex: CodexModelCatalog?): String = when (this) {
    AgentStartChoice.PERMISSIONS -> modeTitle(value)
    // Given on the command line, the model holds for that session only.
    AgentStartChoice.MODEL -> modelTitle(value, kind, codex)
    AgentStartChoice.EFFORT -> effortTitle(value)
}

/** Codex's and Grok Build's models carry their own words under them. */
@Composable
private fun AgentStartChoice.detail(value: String?, kind: AgentKind, codex: CodexModelCatalog?): String? = when {
    value == null -> unsetDetail(kind)
    this == AgentStartChoice.PERMISSIONS -> modeDetail(value, kind)
    this == AgentStartChoice.MODEL && (kind == AgentKind.CODEX || kind == AgentKind.GROK) -> codex?.model(value)?.summary
    this == AgentStartChoice.MODEL -> AgentSettingsCopy.modelDetail(value, kind)
    else -> null
}

/** For Codex and Grok Build, the efforts the picked model takes. */
private fun AgentStartChoice.values(kind: AgentKind, known: AgentStartOptions, codex: CodexModelCatalog?): List<String> = when (this) {
    AgentStartChoice.PERMISSIONS -> AgentStartOptions.modes(kind)
    AgentStartChoice.MODEL -> AgentStartOptions.models(kind, codex)
    AgentStartChoice.EFFORT -> AgentStartOptions.efforts(kind, known.model, codex)
}

/**
 * The start options [kind] takes, in the order they show. Codex's and Grok
 * Build's models come from the list each keeps; without one, its settings
 * decide.
 */
internal fun AgentStartChoice.Companion.offered(kind: AgentKind, codex: CodexModelCatalog? = null): List<AgentStartChoice> =
    AgentStartChoice.entries.filter { it != AgentStartChoice.MODEL || AgentStartOptions.models(kind, codex).isNotEmpty() }

private fun AgentStartChoice.current(options: AgentStartOptions): String? = when (this) {
    AgentStartChoice.PERMISSIONS -> options.mode
    AgentStartChoice.MODEL -> options.model
    AgentStartChoice.EFFORT -> options.effort
}

private fun AgentStartChoice.picking(options: AgentStartOptions, value: String?): AgentStartOptions = when (this) {
    AgentStartChoice.PERMISSIONS -> options.copy(mode = value)
    AgentStartChoice.MODEL -> options.copy(model = value)
    AgentStartChoice.EFFORT -> options.copy(effort = value)
}

/** The current value of one start option, as the menu row shows it. */
@Composable
internal fun AgentStartChoice.valueTitle(options: AgentStartOptions, kind: AgentKind, codex: CodexModelCatalog? = null): String =
    title(current(options.known(kind, codex)), kind, codex)

@Composable
internal fun AgentStartChoice.label(): String = stringResource(
    when (this) {
        AgentStartChoice.PERMISSIONS -> R.string.agent_permissions
        AgentStartChoice.MODEL -> R.string.agent_model
        AgentStartChoice.EFFORT -> R.string.agent_effort
    },
)

/** The choices of one start option, "Not set" first, the current one checked. */
@Composable
internal fun AgentStartChoiceItems(
    choice: AgentStartChoice,
    options: AgentStartOptions,
    kind: AgentKind,
    tagPrefix: String,
    codex: CodexModelCatalog? = null,
    onPick: (AgentStartOptions) -> Unit,
) {
    val known = options.known(kind, codex)
    val values: List<String?> = listOf<String?>(null) + choice.values(kind, known, codex)
    values.forEach { value ->
        val selected = value == choice.current(known)
        val title = choice.title(value, kind, codex)
        val detail = choice.detail(value, kind, codex)
        DropdownMenuItem(
            text = {
                // Two lines: room above and below, so the rows read apart.
                Column(Modifier.padding(vertical = 6.dp)) {
                    Text(title)
                    detail?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            },
            trailingIcon = { if (selected) Icon(Icons.Outlined.Check, contentDescription = null) },
            onClick = { onPick(choice.picking(known, value)) },
            modifier = Modifier.testTag("${tagPrefix}_${value ?: "unset"}"),
        )
    }
}

/**
 * Claude Code's Ultracode in a menu, checked while it is on: it is on or off beside the effort,
 * not one of its levels. [detail]: what it does, or why it can't change now.
 */
@Composable
internal fun UltracodeMenuItem(on: Boolean, detail: String, enabled: Boolean, tag: String, onSwitch: (Boolean) -> Unit) {
    DropdownMenuItem(
        text = {
            Column(Modifier.padding(vertical = 6.dp)) {
                Text(stringResource(R.string.agent_ultracode))
                Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        },
        trailingIcon = { if (on) Icon(Icons.Outlined.Check, contentDescription = null) },
        enabled = enabled,
        onClick = { onSwitch(!on) },
        // The check is only drawn: a screen reader hears whether it is on.
        modifier = Modifier.semantics { toggleableState = ToggleableState(on) }.testTag(tag),
    )
}

/** New Session's row for Claude Code's Ultracode, a switch after the effort. */
@Composable
internal fun AgentStartUltracodeRow(options: AgentStartOptions, enabled: Boolean, onPick: (AgentStartOptions) -> Unit) {
    Row(
        Modifier
            .agentRow()
            .toggleable(options.ultracode, enabled = enabled, role = Role.Switch) { onPick(options.copy(ultracode = it)) }
            .testTag("xfiles_agent_new_ultracode")
            .padding(horizontal = 8.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.agent_ultracode), style = MaterialTheme.typography.bodyLarge)
            Text(
                stringResource(R.string.agent_ultracode_detail),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        // The whole row takes the tap.
        Switch(checked = options.ultracode, onCheckedChange = null, enabled = enabled)
    }
}

/** A New Session row: the option's name, its value, and its choices on tap. */
@Composable
internal fun AgentStartOptionRow(
    choice: AgentStartChoice,
    options: AgentStartOptions,
    kind: AgentKind,
    enabled: Boolean,
    codex: CodexModelCatalog? = null,
    onPick: (AgentStartOptions) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    val name = choice.tagName
    Box {
        FormRow(
            label = choice.label(),
            value = choice.valueTitle(options, kind, codex),
            enabled = enabled,
            tag = "xfiles_agent_new_$name",
            valueTag = "xfiles_agent_new_${name}_value",
            onClick = { open = true },
        )
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            AgentStartChoiceItems(choice, options, kind, "xfiles_agent_${name}", codex) { open = false; onPick(it) }
        }
    }
}
