package app.local1st.muxview.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.background
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Extension
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LargeFlexibleTopAppBar
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentClaudeSettings
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentPlugins
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.CodexConfigToml
import app.local1st.muxview.agent.CodexPlugin
import kotlinx.coroutines.launch

/** One value a choice screen offers; null stands for "not set". */
internal data class AgentChoice(val value: String?, val title: String, val detail: String?)

/**
 * A setting screen of the agent app, as the app's own Settings: a large title
 * that collapses into the bar as the content scrolls, with no block of colour:
 * the content passes under it, blurred. [content] gets the
 * padding that keeps it clear of the bar and the gesture bar.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentSettingsScaffold(
    title: String,
    navigationIcon: @Composable () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable (PaddingValues) -> Unit,
) {
    val scrollBehavior = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    // The bar has no block of colour: the page passes under it, blurred (see BlurredTopBar).
    val backdrop = rememberBackdrop()
    CompositionLocalProvider(LocalBackdrop provides backdrop) {
        Scaffold(
            modifier = Modifier.fillMaxSize().nestedScroll(scrollBehavior.nestedScrollConnection),
            containerColor = MaterialTheme.colorScheme.surface,
            topBar = {
                BlurredTopBar {
                    LargeFlexibleTopAppBar(
                        title = { Text(title) },
                        navigationIcon = navigationIcon,
                        actions = actions,
                        colors = TopAppBarDefaults.topAppBarColors(
                            containerColor = Color.Transparent,
                            scrolledContainerColor = Color.Transparent,
                        ),
                        scrollBehavior = scrollBehavior,
                    )
                }
            },
        ) { padding ->
            Box(
                Modifier
                    .fillMaxSize()
                    .backdropSource(backdrop)
                    .background(MaterialTheme.colorScheme.surface),
                propagateMinConstraints = true,
            ) {
                content(padding)
            }
        }
    }
}

/**
 * One of a few values, picked with a radio button as in the app's Settings.
 * [busy]: the pick is being written; an indicator shows at the row's end.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ChoiceRow(
    title: String,
    detail: String?,
    selected: Boolean,
    tag: String,
    busy: Boolean = false,
    detailLines: Int = Int.MAX_VALUE,
    onClick: () -> Unit,
) {
    Row(
        Modifier.agentRow()
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .testTag(tag)
            .padding(horizontal = 8.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        RadioButton(selected = selected, onClick = null)
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            if (!detail.isNullOrEmpty()) {
                Text(
                    detail,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = detailLines,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (busy) LoadingIndicator(Modifier.size(SmallIndicator))
    }
}

/**
 * One setting with a few known values, applied when a row is tapped: the tapped
 * row spins until the file is written, and a later tap waits its turn instead
 * of being dropped.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AgentChoiceScreen(
    title: String,
    footer: String?,
    options: List<AgentChoice>,
    selected: String?,
    allowsOther: Boolean,
    tag: String,
    apply: suspend (String?) -> Unit,
    onBack: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var current by remember { mutableStateOf(selected) }
    var extra by remember { mutableStateOf(listOfNotNull(selected?.takeIf { value -> options.none { it.value == value } })) }
    var applying by remember { mutableStateOf<Pair<String?, Boolean>?>(null) }
    var queued by remember { mutableStateOf<Pair<String?, Boolean>?>(null) }
    var asking by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun choose(value: String?) {
        if (applying != null) {
            // One write at a time to the same file; the latest tap goes next.
            queued = value to true
            return
        }
        if (value == current) return
        applying = value to true
        error = null
        scope.launch {
            var next: String? = value
            while (true) {
                val result = runCatching { apply(next) }
                result.onSuccess { current = next }.onFailure { error = it.message ?: it.toString() }
                val waiting = queued
                queued = null
                if (waiting == null || waiting.first == current) break
                next = waiting.first
                applying = next to true
            }
            applying = null
        }
    }

    AgentSettingsScaffold(title = title, navigationIcon = { AgentBackButton(onBack) }) { padding ->
        LazyColumn(Modifier.fillMaxSize().selectableGroup().testTag(tag), contentPadding = listPadding(padding)) {
            val all = options + extra.map { AgentChoice(it, it, null) }
            items(all, key = { it.value ?: "\u0000unset" }) { option ->
                val spinning = applying?.first == option.value && applying != null ||
                    queued?.first == option.value && queued != null
                ChoiceRow(
                    title = option.title,
                    detail = option.detail,
                    // While a pick is written, its row spins and none shows as picked.
                    selected = !spinning && applying == null && option.value == current,
                    tag = "${tag}_${option.value ?: "unset"}",
                    busy = spinning,
                    detailLines = 3,
                ) { choose(option.value) }
            }
            if (allowsOther) {
                item(key = "other") {
                    NavRow(icon = null, title = stringResource(R.string.agent_other_value), tag = "${tag}_other") { asking = true }
                }
            }
            error?.let { item(key = "error") { Footnote(it) } }
            footer?.let { item(key = "footer") { Footnote(it) } }
        }
    }

    if (asking) {
        var text by remember { mutableStateOf(current.orEmpty()) }
        AlertDialog(
            onDismissRequest = { asking = false },
            // A dialog is its own window: expose its tags to UI tests again.
            modifier = Modifier.semantics { testTagsAsResourceId = true },
            title = { Text(title) },
            text = {
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().testTag("${tag}_field"),
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    asking = false
                    val value = text.trim().ifEmpty { null }
                    if (value != null && options.none { it.value == value } && value !in extra) extra = extra + value
                    choose(value)
                }) { Text(stringResource(R.string.agent_ok)) }
            },
            dismissButton = { TextButton(onClick = { asking = false }) { Text(stringResource(R.string.agent_cancel)) } },
        )
    }
}

/** Claude Code's installed plugins with a switch each, saved to `enabledPlugins` in `settings.json`. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AgentPluginsScreen(
    context: AgentContext,
    installed: List<String>,
    enabled: Map<String, Boolean>,
    onBack: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val state = remember { mutableStateMapOf<String, Boolean>().apply { putAll(enabled) } }
    val writing = remember { mutableStateMapOf<String, Boolean>() }
    var error by remember { mutableStateOf<String?>(null) }

    fun set(key: String, on: Boolean) {
        writing[key] = true
        error = null
        scope.launch {
            val result = runCatching {
                AgentSettingsCopy.editSettings(context) { AgentClaudeSettings.applyingPlugin(key, on, it) }
            }
            result.onSuccess { state[key] = on }.onFailure { error = it.message ?: it.toString() }
            writing.remove(key)
        }
    }

    AgentSettingsScaffold(title = stringResource(R.string.agent_plugins), navigationIcon = { AgentBackButton(onBack) }) { padding ->
        LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_plugins"), contentPadding = listPadding(padding)) {
            if (installed.isEmpty()) item { Footnote(stringResource(R.string.agent_none_yet)) }
            items(installed, key = { it }) { key ->
                val (name, marketplace) = AgentPlugins.split(key)
                NavRow(
                    icon = Icons.Outlined.Extension,
                    title = name,
                    detail = marketplace,
                    busy = writing[key] == true,
                    trailing = {
                        Switch(
                            checked = state[key] == true,
                            onCheckedChange = { set(key, it) },
                            modifier = Modifier.testTag("xfiles_agent_plugin_$name"),
                        )
                    },
                ) { if (writing[key] != true) set(key, state[key] != true) }
            }
            error?.let { item(key = "error") { Footnote(it) } }
            item(key = "footer") { Footnote(stringResource(R.string.agent_saved_to, "settings.json", context.hostName)) }
        }
    }
}

/**
 * Codex's installed plugins. Codex installs and turns them on and off itself
 * (`/plugins`), so they are listed, not switched; a tap shows the plugin's
 * folder in Files.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun CodexPluginsScreen(context: AgentContext, plugins: List<CodexPlugin>, onBack: () -> Unit) {
    AgentSettingsScaffold(title = stringResource(R.string.agent_plugins), navigationIcon = { AgentBackButton(onBack) }) { padding ->
        LazyColumn(Modifier.fillMaxSize().testTag("xfiles_agent_plugins"), contentPadding = listPadding(padding)) {
            if (plugins.isEmpty()) item { Footnote(stringResource(R.string.agent_none_yet)) }
            items(plugins, key = { it.folder }) { plugin ->
                NavRow(
                    icon = Icons.Outlined.Extension,
                    title = plugin.displayName,
                    detail = listOfNotNull(plugin.summary, listOfNotNull(plugin.version, plugin.marketplace).joinToString(" · "))
                        .joinToString("\n"),
                    detailLines = 3,
                    tag = "xfiles_agent_plugin_${plugin.name}",
                ) { context.showFiles(plugin.folder) }
            }
            item(key = "footer") { Footnote(stringResource(R.string.agent_codex_plugins_footer)) }
        }
    }
}

/** Words for setting values, and the read-change-write of the settings files. */
internal object AgentSettingsCopy {
    @Composable
    fun modelTitle(model: String?): String = when (model) {
        null -> stringResource(R.string.agent_mode_unset)
        // Product names; not translated.
        "opus" -> "Opus"
        "sonnet" -> "Sonnet"
        "haiku" -> "Haiku"
        "fable" -> "Fable"
        "opusplan" -> stringResource(R.string.agent_model_opusplan)
        else -> model
    }

    @Composable
    fun modelDetail(model: String?, agent: AgentKind): String? = when (model) {
        null -> stringResource(R.string.agent_unset_detail, agent.displayName)
        "opusplan" -> stringResource(R.string.agent_model_opusplan_detail)
        else -> null
    }

    @Composable
    fun modeTitle(mode: String?): String = when (mode) {
        null -> stringResource(R.string.agent_mode_unset)
        "default", "manual" -> stringResource(R.string.agent_mode_default)
        "acceptEdits" -> stringResource(R.string.agent_mode_acceptEdits)
        "plan" -> stringResource(R.string.agent_mode_plan)
        "auto" -> stringResource(R.string.agent_mode_auto)
        AgentStartOptions.BYPASS_MODE -> stringResource(R.string.agent_mode_bypassPermissions)
        else -> mode
    }

    @Composable
    fun codexTitle(value: String?, key: String): String = when {
        value == null -> stringResource(R.string.agent_mode_unset)
        value !in known(key) -> value
        else -> stringResource(
            when (value) {
                "on-request" -> R.string.agent_codex_on_request
                "never" -> R.string.agent_codex_never
                "read-only" -> R.string.agent_codex_read_only
                "workspace-write" -> R.string.agent_codex_workspace_write
                else -> R.string.agent_codex_danger_full_access
            },
        )
    }

    @Composable
    fun codexDetail(value: String?, key: String): String? = when {
        value == null -> stringResource(R.string.agent_unset_detail, AgentKind.CODEX.displayName)
        value !in known(key) -> null
        else -> stringResource(
            when (value) {
                "on-request" -> R.string.agent_codex_on_request_detail
                "never" -> R.string.agent_codex_never_detail
                "read-only" -> R.string.agent_codex_read_only_detail
                "workspace-write" -> R.string.agent_codex_workspace_write_detail
                else -> R.string.agent_codex_danger_full_access_detail
            },
        )
    }

    fun known(key: String): List<String> =
        if (key == CodexConfigToml.APPROVAL_POLICY) CodexConfigToml.APPROVAL_POLICIES else CodexConfigToml.SANDBOX_MODES

    /** Reads `settings.json` again, changes it, and writes it back. */
    suspend fun editSettings(context: AgentContext, change: (ByteArray) -> ByteArray) {
        val path = AgentPath.appending(context.home.path, "settings.json")
        val next = change(context.files.read(path) ?: ByteArray(0))
        context.files.write(next, context.home.path, "settings.json")
    }

    /** Reads `config.toml` again, changes it, and writes it back. */
    suspend fun editConfig(context: AgentContext, change: (String) -> String) {
        val path = AgentPath.appending(context.home.path, "config.toml")
        val current = context.files.read(path)?.let { String(it, Charsets.UTF_8) }.orEmpty()
        context.files.write(change(current).toByteArray(Charsets.UTF_8), context.home.path, "config.toml")
    }
}
