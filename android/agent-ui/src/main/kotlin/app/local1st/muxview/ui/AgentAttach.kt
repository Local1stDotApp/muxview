package app.local1st.muxview.ui

import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.AttachFile
import androidx.compose.material.icons.outlined.ContentPaste
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.PhotoLibrary
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentAttachments
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.IOException

/**
 * The paperclip beside an agent's message box. Photos, files or what is on
 * the clipboard go to the server, and their mentions to [onAttached], which
 * puts them into the message where the person sees them before sending. See
 * [AgentAttachments]. Mirrors `AgentAttachmentControl` on iOS.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AgentAttachButton(
    context: AgentContext,
    enabled: Boolean,
    onUploadingChange: (Boolean) -> Unit,
    onAttached: (String) -> Unit,
    onError: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val android = LocalContext.current
    val scope = rememberCoroutineScope()
    var menu by remember { mutableStateOf(false) }
    var uploading by remember { mutableStateOf(false) }
    var clipboardHasFile by remember { mutableStateOf(false) }
    val failed = stringResource(R.string.agent_terminal_paste_failed)
    // The upload ends after recompositions: it hands its result to the latest
    // callbacks, so text typed meanwhile is kept.
    val attached by rememberUpdatedState(onAttached)
    val failure by rememberUpdatedState(onError)
    val uploadingChange by rememberUpdatedState(onUploadingChange)

    fun upload(uris: List<Uri>) {
        if (uris.isEmpty() || uploading) return
        uploading = true
        uploadingChange(true)
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val files = uris.mapIndexed { index, uri -> readPicked(android, uri, index + 1) }
                    context.remote.upload(files)
                }
            }
            uploading = false
            uploadingChange(false)
            result.onSuccess { paths ->
                attached(paths.joinToString(" ") { AgentAttachments.reference(it, context.kind) })
            }.onFailure {
                failure(listOfNotNull(failed, it.message).joinToString("\n"))
            }
        }
    }

    // No storage permission: the system pickers hand over only what was picked.
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(PHOTO_LIMIT)) { upload(it) }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { upload(it) }
    val label = stringResource(R.string.agent_terminal_attach)

    Box(modifier) {
        if (uploading) {
            // The upload's indicator, where the paperclip is, the size of the button.
            Box(
                Modifier.size(48.dp).testTag("xfiles_agent_attach").semantics { contentDescription = label },
                contentAlignment = Alignment.Center,
            ) { LoadingIndicator(Modifier.size(SmallIndicator)) }
        } else {
            TooltipIconButton(
                label,
                Icons.Outlined.AttachFile,
                enabled = enabled,
                modifier = Modifier.testTag("xfiles_agent_attach"),
            ) {
                clipboardHasFile = clipboardFile(android, read = false) != null
                menu = true
            }
        }
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            Text(
                stringResource(R.string.agent_terminal_attach_hint),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            )
            if (clipboardHasFile) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.agent_terminal_attach_paste)) },
                    leadingIcon = { Icon(Icons.Outlined.ContentPaste, contentDescription = null) },
                    modifier = Modifier.testTag("xfiles_agent_attach_paste"),
                    onClick = {
                        menu = false
                        val uri = clipboardFile(android, read = true)
                        if (uri == null) failure(failed) else upload(listOf(uri))
                    },
                )
            }
            DropdownMenuItem(
                text = { Text(stringResource(R.string.agent_terminal_attach_photos)) },
                leadingIcon = { Icon(Icons.Outlined.PhotoLibrary, contentDescription = null) },
                modifier = Modifier.testTag("xfiles_agent_attach_photos"),
                onClick = {
                    menu = false
                    photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                },
            )
            DropdownMenuItem(
                text = { Text(stringResource(R.string.agent_terminal_attach_files)) },
                leadingIcon = { Icon(Icons.Outlined.Folder, contentDescription = null) },
                modifier = Modifier.testTag("xfiles_agent_attach_files"),
                onClick = {
                    menu = false
                    files.launch(arrayOf("*/*"))
                },
            )
        }
    }
}

private const val PHOTO_LIMIT = 10

/**
 * The clipboard's file or image, if it holds one. With [read] false only its
 * description is looked at, which does not show Android's "pasted" notice.
 */
private fun clipboardFile(context: Context, read: Boolean): Uri? {
    val clipboard = context.getSystemService(ClipboardManager::class.java) ?: return null
    val description = clipboard.primaryClipDescription ?: return null
    val hasFile = (0 until description.mimeTypeCount).any {
        val type = description.getMimeType(it)
        type != ClipDescription.MIMETYPE_TEXT_PLAIN && type != ClipDescription.MIMETYPE_TEXT_HTML &&
            type != ClipDescription.MIMETYPE_TEXT_INTENT && type != ClipDescription.MIMETYPE_TEXT_URILIST
    }
    if (!hasFile) return null
    if (!read) return Uri.EMPTY
    val clip = clipboard.primaryClip ?: return null
    return (0 until clip.itemCount).firstNotNullOfOrNull { clip.getItemAt(it).uri }
}

/** Reads a picked or pasted file into memory, at most [AgentAttachments.MAX_BYTES]. */
private fun readPicked(context: Context, uri: Uri, sequence: Int): Pair<String, ByteArray> {
    val resolver = context.contentResolver
    var name: String? = null
    var size = -1L
    runCatching {
        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                name = cursor.getString(0)
                if (!cursor.isNull(1)) size = cursor.getLong(1)
            }
        }
    }
    if (size > AgentAttachments.MAX_BYTES) throw IOException("${name ?: "File"}: over ${AgentAttachments.MAX_BYTES / (1024 * 1024)} MB")
    val type = resolver.getType(uri)
    val fallback = "image-$sequence" + (type?.let { MimeTypeMap.getSingleton().getExtensionFromMimeType(it) }?.let { ".$it" } ?: "")
    val bytes = resolver.openInputStream(uri)?.use { input ->
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val n = input.read(buffer)
            if (n < 0) break
            out.write(buffer, 0, n)
            if (out.size() > AgentAttachments.MAX_BYTES) throw IOException("${name ?: fallback}: over ${AgentAttachments.MAX_BYTES / (1024 * 1024)} MB")
        }
        out.toByteArray()
    } ?: throw IOException("Could not read ${name ?: fallback}")
    if (bytes.isEmpty()) throw IOException("${name ?: fallback} is empty")
    return (name?.takeIf { it.isNotBlank() } ?: fallback) to bytes
}
