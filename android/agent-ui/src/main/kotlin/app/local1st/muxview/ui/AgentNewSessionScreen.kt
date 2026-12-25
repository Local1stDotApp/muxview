package app.local1st.muxview.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentAttachments
import app.local1st.muxview.agent.AgentDisplay
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentPath
import app.local1st.muxview.agent.AgentProject
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.HerdrAgent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Starts an agent in a new Herdr pane: what to do, in which folder (one it has
 * worked in, or any other on the server), and with which permissions, model and
 * effort, and whether Claude Code has Ultracode on. A page of its own with Start in its
 * bar, as iOS shows it in a sheet; Close leaves it, also while the agent
 * starts (it is then not opened).
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentNewSessionScreen(
    context: AgentContext,
    /** Folders the agent has worked in, newest first. */
    projects: List<AgentProject>,
    selected: AgentProject?,
    onCancel: () -> Unit,
    /** The agent as started, the message it was started for, and when Start was tapped (ms). */
    onStarted: (HerdrAgent, String?, Long) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var prompt by remember { mutableStateOf("") }
    var project by remember { mutableStateOf(selected ?: projects.firstOrNull()) }
    // The person picked the folder (a project or the home folder) here.
    var picked by remember { mutableStateOf(selected != null) }
    // A list still loading when the form opened fills in: the newest project is
    // taken unless a folder was picked here.
    LaunchedEffect(projects) {
        if (!picked && project == null) project = projects.firstOrNull()
    }
    var picking by remember { mutableStateOf(false) }
    // The folders opened one after another to pick another one, the last shown in the
    // form's place; none while the form is. What the form holds stays meanwhile.
    var browsing by remember { mutableStateOf(emptyList<String>()) }
    BackHandler(browsing.isNotEmpty()) { browsing = browsing.dropLast(1) }
    var starting by remember { mutableStateOf(false) }
    // A file still uploading has no mention in the message yet.
    var attaching by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    // Kept for the server as soon as it is picked, so Continue uses it too.
    var options by remember { mutableStateOf(context.startOptions) }
    val pick: (AgentStartOptions) -> Unit = { options = it; context.startOptions = it }
    // The folder the agent starts in: the chosen project, or the login's home.
    val homeFolder = context.home.loginHome
    val herdr = context.remote.herdr
    val codex = context.codexModels
    // Codex's or Grok Build's model list, read again in case it changed since.
    LaunchedEffect(Unit) { context.refreshCodexModels() }

    fun start() {
        val text = prompt.trim()
        val cwd = project?.cwd ?: homeFolder
        val label = (project?.name ?: context.kind.displayName).take(24)
        // Checked against Codex's list: an effort the model lacks stays off its command line.
        val chosen = options.known(context.kind, codex)
        val tappedAt = System.currentTimeMillis()
        starting = true
        error = null
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                // The message follows once the agent is at its prompt (the session screen sends it).
                runCatching { context.remote.start(context.kind, cwd, label, options = chosen) }
            }
            // On success the session takes the form's place, and the form keeps
            // its spinner while it fades out, as on iOS: put back as it was, it
            // read as a start that had not happened, and its Start took taps.
            result.onSuccess { onStarted(it, text.ifEmpty { null }, tappedAt) }.onFailure {
                starting = false
                error = it.message ?: it.toString()
            }
        }
    }

    fun choose(path: String) {
        project = if (path == homeFolder) {
            null
        } else {
            projects.firstOrNull { it.cwd == path }
                ?: AgentProject(key = path, cwd = path, name = AgentPath.lastComponent(path), sessions = emptyList())
        }
        picked = true
        browsing = emptyList()
    }

    val form: @Composable () -> Unit = {
        AgentSettingsScaffold(
            title = stringResource(R.string.agent_new_session),
            navigationIcon = {
                TooltipIconButton(
                    stringResource(R.string.agent_cancel),
                    Icons.Outlined.Close,
                    modifier = Modifier.testTag("xfiles_agent_new_cancel"),
                    onClick = onCancel,
                )
            },
            actions = {
                if (starting) {
                    LoadingIndicator(Modifier.padding(horizontal = 12.dp).size(SmallIndicator).testTag("xfiles_agent_new_starting"))
                } else {
                    TextButton(onClick = ::start, enabled = !attaching, modifier = Modifier.testTag("xfiles_agent_new_start")) {
                        Text(stringResource(R.string.agent_start))
                    }
                }
            },
        ) { padding ->
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(bottom = 24.dp)) {
                OutlinedTextField(
                    value = prompt,
                    onValueChange = { prompt = it },
                    enabled = !starting,
                    placeholder = { Text(stringResource(R.string.agent_prompt_placeholder, context.kind.speakerName)) },
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).heightIn(min = 120.dp)
                        .testTag("xfiles_agent_new_prompt"),
                )
                // The clip's 24 dp icon lines up with the text above it.
                AgentAttachButton(
                    context = context,
                    enabled = !starting,
                    onUploadingChange = { attaching = it },
                    onAttached = { prompt = AgentAttachments.inserting(it, prompt).first },
                    onError = { error = it },
                    modifier = Modifier.padding(start = 4.dp),
                )
                Box {
                    FormRow(
                        label = stringResource(R.string.agent_project),
                        value = project?.name ?: stringResource(R.string.agent_home_folder),
                        enabled = !starting,
                        tag = "xfiles_agent_new_project",
                        onClick = { picking = true },
                    )
                    DropdownMenu(expanded = picking, onDismissRequest = { picking = false }) {
                        // A folder picked from the server, not worked in yet, heads the list.
                        val own = project?.takeIf { chosen -> projects.take(30).none { it.key == chosen.key } }
                        (listOfNotNull(own) + projects.take(30)).forEach { candidate ->
                            DropdownMenuItem(
                                text = {
                                    Column {
                                        Text(candidate.name)
                                        Text(
                                            AgentDisplay.path(candidate.cwd.orEmpty()),
                                            style = MaterialTheme.typography.bodySmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                },
                                onClick = { project = candidate; picked = true; picking = false },
                            )
                        }
                        DropdownMenuItem(
                            text = {
                                Column {
                                    Text(stringResource(R.string.agent_home_folder))
                                    Text(AgentDisplay.path(homeFolder), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                }
                            },
                            onClick = { project = null; picked = true; picking = false },
                        )
                        HorizontalDivider()
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.agent_other_folder)) },
                            leadingIcon = { Icon(Icons.Outlined.Folder, contentDescription = null) },
                            modifier = Modifier.testTag("xfiles_agent_new_other_folder"),
                            onClick = {
                                picking = false
                                // From beside the folder selected.
                                browsing = listOf(project?.cwd?.let(AgentPath::deletingLastComponent) ?: homeFolder)
                            },
                        )
                    }
                }
                if (AgentStartOptions.appliesTo(context.kind)) {
                    // Codex's and Grok Build's models come from the list each keeps; without one, its settings decide.
                    AgentStartChoice.offered(context.kind, codex).forEach { choice ->
                        AgentStartOptionRow(choice, options, context.kind, enabled = !starting, codex = codex, onPick = pick)
                    }
                    if (context.kind == AgentKind.CLAUDE) AgentStartUltracodeRow(options, enabled = !starting, onPick = pick)
                }
                error?.let {
                    Text(
                        it,
                        color = MaterialTheme.colorScheme.error,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp).testTag("xfiles_agent_new_error"),
                    )
                }
                if (herdr != null) {
                    Footnote(appString(R.string.agent_new_note, context.kind.displayName, context.hostName, herdr.session))
                    // The agent's own /new keeps the tab; idle tabs close by themselves.
                    Box(Modifier.testTag("xfiles_agent_new_tip")) { Footnote(appString(R.string.agent_new_tip_clear)) }
                } else if (context.remote.liveAllowed) {
                    // Where the host keeps no Herdr, the session opens in Rex.
                    Footnote(appString(R.string.agent_new_note_rex, context.kind.displayName, context.hostName))
                    Box(Modifier.testTag("xfiles_agent_new_tip")) { Footnote(appString(R.string.agent_new_tip_clear_rex)) }
                }
            }
        }
    }

    AnimatedContent(
        targetState = browsing,
        contentKey = { it.lastOrNull() },
        transitionSpec = pageMotion { it.size },
        label = "agent folder",
    ) { opened ->
        val path = opened.lastOrNull()
        if (path == null) {
            form()
        } else {
            AgentFolderScreen(
                context = context,
                path = path,
                onOpen = { if (browsing == opened) browsing = opened + it },
                onPick = { choose(path) },
                onClose = { browsing = emptyList() },
            )
        }
    }
}

/** A row of the form: its name, and on the right what it is set to; a tap opens its choices. */
@Composable
internal fun FormRow(label: String, value: String, enabled: Boolean, tag: String, valueTag: String? = null, onClick: () -> Unit) {
    Row(
        Modifier.agentRow(onClick = onClick, enabled = enabled).testTag(tag).padding(horizontal = 8.dp, vertical = 14.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, style = MaterialTheme.typography.bodyLarge)
        Text(
            value,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = 16.dp).then(if (valueTag != null) Modifier.testTag(valueTag) else Modifier),
        )
    }
}
