package app.local1st.muxview.example

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentHome
import app.local1st.muxview.agent.AgentRemote
import app.local1st.muxview.ssh.SshHost
import app.local1st.muxview.ssh.UnknownHostKey
import app.local1st.muxview.ui.AgentApp
import app.local1st.muxview.ui.AgentMemory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.bouncycastle.jce.provider.BouncyCastleProvider
import java.security.Security

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // sshj needs the whole of BouncyCastle, not the trimmed copy Android carries.
        Security.removeProvider("BC")
        Security.insertProviderAt(BouncyCastleProvider(), 1)
        enableEdgeToEdge()
        val store = HostStore(this)
        setContent { ExampleTheme { ExampleApp(store) } }
    }
}

@Composable
private fun ExampleTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val context = LocalContext.current
    val colors = when {
        Build.VERSION.SDK_INT >= 31 -> if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        dark -> darkColorScheme()
        else -> lightColorScheme()
    }
    MaterialTheme(colorScheme = colors, content = content)
}

private sealed interface Screen {
    data object Hosts : Screen
    data class Edit(val host: SavedHost?) : Screen
    data class Agents(val host: SavedHost) : Screen
    data class App(val host: SavedHost, val remote: AgentRemote, val home: AgentHome) : Screen
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun ExampleApp(store: HostStore) {
    var hosts by remember { mutableStateOf(store.all()) }
    var screen by remember { mutableStateOf<Screen>(Screen.Hosts) }
    // One SSH connection a host, kept while the app runs; a changed host gets a new one.
    val connections = remember { HashMap<String, Pair<SavedHost, SshHost>>() }
    val memories = remember { HashMap<String, AgentMemory>() }

    fun connection(host: SavedHost): SshHost {
        connections[host.id]?.takeIf { it.first == host }?.let { return it.second }
        connections.remove(host.id)?.second?.close()
        return host.connection().also { connections[host.id] = host to it }
    }

    fun save(host: SavedHost) {
        store.save(host)
        hosts = store.all()
    }

    Box(Modifier.fillMaxSize().semantics { testTagsAsResourceId = true }) {
        when (val current = screen) {
            Screen.Hosts -> HostsScreen(
                hosts = hosts,
                onAdd = { screen = Screen.Edit(null) },
                onOpen = { screen = Screen.Agents(it) },
                onRemove = { host ->
                    store.remove(host)
                    connections.remove(host.id)?.second?.close()
                    hosts = store.all()
                },
            )
            is Screen.Edit -> HostForm(
                initial = current.host,
                onSave = { host ->
                    save(host)
                    screen = Screen.Agents(host)
                },
                onCancel = { screen = current.host?.let { Screen.Agents(it) } ?: Screen.Hosts },
            )
            is Screen.Agents -> {
                val host = current.host
                val ssh = remember(host) { connection(host) }
                AgentsScreen(
                    host = host,
                    remote = remember(ssh) { AgentRemote(ssh) },
                    onTrust = { fingerprint ->
                        val trusted = host.copy(fingerprint = fingerprint)
                        save(trusted)
                        screen = Screen.Agents(trusted)
                    },
                    onOpen = { remote, home -> screen = Screen.App(host, remote, home) },
                    onEdit = { screen = Screen.Edit(host) },
                    onBack = { screen = Screen.Hosts },
                )
            }
            is Screen.App -> {
                val ssh = connection(current.host)
                val memory = memories.getOrPut(current.host.id + "/" + current.home.kind.rawValue) { AgentMemory.InMemory() }
                val app = remember(current) {
                    ExampleAppHost(ssh, current.home.path, memory) { screen = Screen.Agents(current.host) }
                }
                AgentApp(current.home, current.remote, app)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun HostsScreen(
    hosts: List<SavedHost>,
    onAdd: () -> Unit,
    onOpen: (SavedHost) -> Unit,
    onRemove: (SavedHost) -> Unit,
) {
    var removing by remember { mutableStateOf<SavedHost?>(null) }
    Scaffold(
        topBar = { TopAppBar(title = { Text("Hosts") }) },
        floatingActionButton = {
            ExtendedFloatingActionButton(
                onClick = onAdd,
                icon = { Icon(Icons.Outlined.Add, contentDescription = null) },
                text = { Text("Add Host") },
                modifier = Modifier.testTag("example_add_host"),
            )
        },
    ) { padding ->
        if (hosts.isEmpty()) {
            Column(
                Modifier.fillMaxSize().padding(padding).padding(32.dp),
                verticalArrangement = Arrangement.Center,
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text("No hosts yet", style = MaterialTheme.typography.titleMedium)
                Spacer(Modifier.height(8.dp))
                Text(
                    "Add a machine you reach over SSH. Its coding agents show here, and the sessions Herdr keeps running there.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        } else {
            LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
                items(hosts, key = { it.id }) { host ->
                    ListItem(
                        onClick = { onOpen(host) },
                        modifier = Modifier.testTag("example_host"),
                        supportingContent = { Text("${host.user}@${host.address}" + if (host.port != 22) ":${host.port}" else "") },
                        trailingContent = {
                            IconButton(onClick = { removing = host }) { Icon(Icons.Outlined.Delete, contentDescription = "Remove") }
                        },
                    ) { Text(host.name) }
                    HorizontalDivider()
                }
            }
        }
    }
    removing?.let { host ->
        AlertDialog(
            onDismissRequest = { removing = null },
            text = { Text("Remove ${host.name}? Its sign-in and trusted key are forgotten on this phone. Nothing changes on the host.") },
            confirmButton = { TextButton(onClick = { removing = null; onRemove(host) }) { Text("Remove") } },
            dismissButton = { TextButton(onClick = { removing = null }) { Text("Cancel") } },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun HostForm(initial: SavedHost?, onSave: (SavedHost) -> Unit, onCancel: () -> Unit) {
    var name by remember { mutableStateOf(initial?.name.orEmpty()) }
    var address by remember { mutableStateOf(initial?.address.orEmpty()) }
    var port by remember { mutableStateOf((initial?.port ?: 22).toString()) }
    var user by remember { mutableStateOf(initial?.user.orEmpty()) }
    var password by remember { mutableStateOf(initial?.password.orEmpty()) }
    var key by remember { mutableStateOf(initial?.key.orEmpty()) }
    var passphrase by remember { mutableStateOf(initial?.passphrase.orEmpty()) }
    var herdr by remember { mutableStateOf(initial?.herdr ?: true) }
    val portNumber = port.toIntOrNull()?.takeIf { it in 1..65535 }
    val ready = address.isNotBlank() && user.isNotBlank() && portNumber != null && (password.isNotEmpty() || key.isNotBlank())
    BackHandler(onBack = onCancel)
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(if (initial == null) "Add Host" else "Edit Host") },
                navigationIcon = { IconButton(onClick = onCancel) { Icon(Icons.AutoMirrored.Outlined.ArrowBack, contentDescription = "Back") } },
                actions = {
                    TextButton(
                        enabled = ready,
                        modifier = Modifier.testTag("example_save_host"),
                        onClick = {
                            val moved = initial != null && (initial.address != address.trim() || initial.port != portNumber)
                            onSave(
                                SavedHost(
                                    id = initial?.id ?: java.util.UUID.randomUUID().toString(),
                                    name = name.trim().ifEmpty { address.trim() },
                                    address = address.trim(),
                                    port = portNumber!!,
                                    user = user.trim(),
                                    password = password,
                                    key = key.trim(),
                                    passphrase = passphrase,
                                    // A host that moved shows its key again before it is trusted.
                                    fingerprint = if (moved) "" else initial?.fingerprint.orEmpty(),
                                    herdr = herdr,
                                ),
                            )
                        },
                    ) { Text("Save") }
                },
            )
        },
    ) { padding ->
        Column(
            Modifier.fillMaxSize().padding(padding).imePadding().verticalScroll(rememberScrollState()).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Field("Name", name, "example_name") { name = it }
            Field("Address", address, "example_address", KeyboardType.Uri) { address = it }
            Field("Port", port, "example_port", KeyboardType.Number) { port = it }
            Field("User", user, "example_user") { user = it }
            Field("Password", password, "example_password", KeyboardType.Password, secret = true) { password = it }
            OutlinedTextField(
                value = key,
                onValueChange = { key = it },
                label = { Text("Private key (instead of a password)") },
                placeholder = { Text("-----BEGIN OPENSSH PRIVATE KEY-----") },
                textStyle = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                minLines = 3,
                modifier = Modifier.fillMaxWidth().testTag("example_key"),
            )
            if (key.isNotBlank()) Field("Key passphrase", passphrase, "example_passphrase", KeyboardType.Password, secret = true) { passphrase = it }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Herdr keeps sessions running", style = MaterialTheme.typography.bodyLarge)
                    Text(
                        "Off: only the sessions' history shows.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(checked = herdr, onCheckedChange = { herdr = it }, modifier = Modifier.testTag("example_herdr"))
            }
        }
    }
}

@Composable
private fun Field(
    label: String,
    value: String,
    tag: String,
    keyboard: KeyboardType = KeyboardType.Text,
    secret: Boolean = false,
    onChange: (String) -> Unit,
) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        label = { Text(label) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = keyboard, autoCorrectEnabled = false),
        visualTransformation = if (secret) PasswordVisualTransformation() else androidx.compose.ui.text.input.VisualTransformation.None,
        modifier = Modifier.fillMaxWidth().testTag(tag),
    )
}

private sealed interface AgentsState {
    data object Loading : AgentsState
    data class Found(val homes: List<AgentHome>) : AgentsState
    data class Untrusted(val key: UnknownHostKey) : AgentsState
    data class Failed(val message: String) : AgentsState
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AgentsScreen(
    host: SavedHost,
    remote: AgentRemote,
    onTrust: (String) -> Unit,
    onOpen: (AgentRemote, AgentHome) -> Unit,
    onEdit: () -> Unit,
    onBack: () -> Unit,
) {
    val context = LocalContext.current
    var attempt by remember { mutableIntStateOf(0) }
    var state by remember(remote) { mutableStateOf<AgentsState>(AgentsState.Loading) }
    val networkAnswered = rememberLocalNetworkAnswer()
    LaunchedEffect(remote, attempt, networkAnswered) {
        state = AgentsState.Loading
        // The probe waits while the system asks for the local network.
        if (!networkAnswered) return@LaunchedEffect
        state = withContext(Dispatchers.IO) {
            try {
                AgentsState.Found(remote.probeServer().homes)
            } catch (key: UnknownHostKey) {
                AgentsState.Untrusted(key)
            } catch (error: Exception) {
                val message = error.message ?: error.toString()
                AgentsState.Failed(if (localNetworkAllowed(context)) message else "$message\n\n$LOCAL_NETWORK_HINT")
            }
        }
    }
    BackHandler(onBack = onBack)
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(host.name) },
                navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Outlined.ArrowBack, contentDescription = "Back") } },
                actions = { IconButton(onClick = onEdit) { Icon(Icons.Outlined.Edit, contentDescription = "Edit") } },
            )
        },
    ) { padding ->
        when (val current = state) {
            AgentsState.Loading -> Box(Modifier.fillMaxSize().padding(padding), Alignment.Center) { CircularProgressIndicator() }
            is AgentsState.Failed -> Message(padding, current.message, "Try Again") { attempt++ }
            is AgentsState.Untrusted -> {
                Box(Modifier.fillMaxSize().padding(padding))
                TrustDialog(host, current.key, onTrust = { onTrust(current.key.fingerprint) }, onCancel = onBack)
            }
            is AgentsState.Found -> if (current.homes.isEmpty()) {
                Message(padding, "No coding agents on ${host.name}: no ~/.claude, ~/.codex, ~/.grok or ~/.gemini/antigravity-cli.", "Look Again") { attempt++ }
            } else {
                LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
                    items(current.homes, key = { it.kind.rawValue }) { home ->
                        ListItem(
                            onClick = { onOpen(remote, home) },
                            modifier = Modifier.testTag("example_agent_${home.kind.rawValue}"),
                            supportingContent = {
                                Text(home.path + if (home.binaryInstalled) "" else "\nIts command is not on PATH: history only.")
                            },
                        ) { Text(home.kind.displayName) }
                        HorizontalDivider()
                    }
                }
            }
        }
    }
}

/**
 * Android 17 keeps an app off the local network until the person allows it,
 * under Nearby devices: a host on the same Wi-Fi never answers without it.
 * Asked once a run, when a host is first opened. A host on the internet, or
 * behind a router, answers either way, so the app goes on after a no.
 */
@Composable
private fun rememberLocalNetworkAnswer(): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.CINNAMON_BUN) return true
    val context = LocalContext.current
    var answered by remember { mutableStateOf(localNetworkAsked || localNetworkAllowed(context)) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        localNetworkAsked = true
        answered = true
    }
    LaunchedEffect(Unit) {
        if (!answered) launcher.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
    }
    return answered
}

private var localNetworkAsked = false

private fun localNetworkAllowed(context: Context): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.CINNAMON_BUN ||
        context.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED

private const val LOCAL_NETWORK_HINT =
    "If this host is on your own network, allow Nearby devices for Muxview in Settings → Apps: Android 17 keeps apps off the local network without it."

@Composable
private fun Message(padding: PaddingValues, text: String, action: String, onAction: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(padding).padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(text, style = MaterialTheme.typography.bodyMedium)
        Spacer(Modifier.height(16.dp))
        Button(onClick = onAction) { Text(action) }
    }
}

@Composable
private fun TrustDialog(host: SavedHost, key: UnknownHostKey, onTrust: () -> Unit, onCancel: () -> Unit) {
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text(if (key.changed) "Host Key Changed" else "Trust ${host.name}?") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    if (key.changed) {
                        "${host.address} shows another key than the one you trusted. Someone may be between you and the host. Trust it only if you know why it changed."
                    } else {
                        "This is the first time ${host.address} is reached from here. Compare its key with what the host prints for ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub."
                    },
                )
                Text(key.fingerprint, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = { TextButton(onClick = onTrust, modifier = Modifier.testTag("example_trust")) { Text("Trust") } },
        dismissButton = { TextButton(onClick = onCancel) { Text("Cancel") } },
    )
}

