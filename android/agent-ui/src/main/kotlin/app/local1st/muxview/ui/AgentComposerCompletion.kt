package app.local1st.muxview.ui

import android.content.res.Configuration
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.local1st.muxview.agent.AgentCommand
import app.local1st.muxview.agent.AgentCompletion
import app.local1st.muxview.agent.AgentCompletionItem
import app.local1st.muxview.agent.AgentCompletionKind
import app.local1st.muxview.agent.AgentCompletionToken
import app.local1st.muxview.agent.AgentFileSearch
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.HerdrAgent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Completion in the message box, as the CLIs complete what is typed into
 * their own: `/` at the start offers the agent's commands, `@` before a word
 * offers files and folders, and the next message Claude Code or Grok suggests
 * in its empty box. The list floats above the box. A tap takes a row; with a
 * keyboard, ↑ and ↓ move, Tab takes the row, Enter takes it (and sends a
 * command, as the CLI runs it), and Esc closes the list until the word
 * changes. Tab in the empty box takes the suggestion. It only reads.
 */
@Stable
internal class ComposerCompletion(private val context: AgentContext) {
    sealed interface Note {
        data object Looking : Note
        data class Failed(val message: String) : Note
    }

    /** The word the cursor is in, while its rows show or load. */
    var word by mutableStateOf<AgentCompletionToken?>(null)
        private set
    var items by mutableStateOf<List<AgentCompletionItem>>(emptyList())
        private set

    /** The row Tab and Enter take: the first with a keyboard, none on touch. */
    var picked by mutableIntStateOf(-1)
        private set

    /** Files still being looked for, or why the rows could not be read. */
    var note by mutableStateOf<Note?>(null)
        private set

    /** The next message the agent suggests in its empty box. */
    var suggestion by mutableStateOf<String?>(null)
        private set

    /** Esc put the suggestion away; a new one shows again. */
    private var suggestionShut by mutableStateOf(false)

    /** The word Esc closed the list on; it stays closed until the word changes. */
    private var dismissed: AgentCompletionToken? = null

    /** The key whose press the list took, so its release goes nowhere else. */
    private var pressed: Key? = null

    private class Kept<T>(val key: String, val value: T, val at: Long)

    // What the server listed is kept a little while, so a word typed letter by
    // letter costs one listing, not one a key.
    @Volatile private var commands: Kept<List<AgentCommand>>? = null
    @Volatile private var listing: Kept<Pair<String, List<String>>>? = null

    val listShows: Boolean get() = word != null && (items.isNotEmpty() || note != null)

    fun suggestionShows(text: String): Boolean = !listShows && suggestion != null && !suggestionShut && text.isEmpty()

    /**
     * Follows the box: run whenever its text or cursor moves, and cancelled by
     * the next move. Reads the rows for the word the cursor is in.
     */
    suspend fun follow(value: TextFieldValue, cwd: String?, keyboard: Boolean) {
        val next = if (value.selection.collapsed) AgentCompletion.token(value.text, value.selection.start) else null
        if (next == null) {
            close()
            return
        }
        if (next == word && listShows) return
        if (next == dismissed) return
        dismissed = null
        word = next
        // Commands come from memory after the first look; files need a look on the server.
        delay(if (next.kind == AgentCompletionKind.COMMAND) 40 else 120)
        coroutineScope {
            val slow = if (next.kind == AgentCompletionKind.FILE) {
                launch {
                    delay(350)
                    if (items.isEmpty()) note = Note.Looking
                }
            } else {
                null
            }
            val read = withContext(Dispatchers.IO) { runCatching { rows(next, cwd) } }
            slow?.cancel()
            read.onSuccess { rows ->
                // No match closes the list, as the CLIs' menus close.
                items = rows
                picked = if (rows.isNotEmpty() && keyboard) 0 else -1
                note = null
            }.onFailure { failure ->
                items = emptyList()
                picked = -1
                note = Note.Failed(failure.message ?: failure.toString())
            }
        }
    }

    private fun rows(word: AgentCompletionToken, cwd: String?): List<AgentCompletionItem> = when (word.kind) {
        AgentCompletionKind.COMMAND -> AgentCompletion.commandItems(commands(cwd), word.query, context.kind)
        AgentCompletionKind.FILE -> if (cwd == null) emptyList() else AgentCompletion.fileItems(files(cwd, word.query), word.query, context.kind)
    }

    private fun commands(cwd: String?): List<AgentCommand> {
        val key = cwd.orEmpty()
        commands?.takeIf { it.key == key && fresh(it) }?.let { return it.value }
        return context.remote.commands(context.home, cwd).also { commands = Kept(key, it, System.currentTimeMillis()) }
    }

    private fun files(cwd: String, query: String): List<String> {
        listing?.takeIf { it.key == cwd && fresh(it) }?.let { kept ->
            AgentFileSearch.narrowed(kept.value.first, kept.value.second, query)?.let { return it }
        }
        return context.remote.completionFiles(cwd, query).also { listing = Kept(cwd, query to it, System.currentTimeMillis()) }
    }

    private fun fresh(kept: Kept<*>): Boolean = System.currentTimeMillis() - kept.at < LIST_MS

    fun close() {
        word = null
        items = emptyList()
        picked = -1
        note = null
    }

    /** Esc: the list stays closed until the word changes. */
    fun dismiss() {
        dismissed = word
        close()
    }

    fun move(step: Int) {
        if (items.isEmpty()) return
        picked = if (picked < 0) (if (step > 0) 0 else items.lastIndex) else (picked + step + items.size) % items.size
    }

    /** The box after taking row [index] of the list, and whether it goes out now. */
    fun take(text: String, index: Int, byEnter: Boolean): Pair<TextFieldValue, Boolean>? {
        val item = items.getOrNull(index) ?: return null
        val word = word ?: return null
        val edit = AgentCompletion.apply(text, word, item)
        val sends = byEnter && item.enterSends
        val taken = if (sends) edit.text.trimEnd() else edit.text
        close()
        // A folder goes on listing what is inside it: the box moved, so the list follows.
        return TextFieldValue(taken, TextRange(minOf(edit.cursor, taken.length))) to sends
    }

    /**
     * A key pressed in the box on a keyboard: true when the list or the
     * suggestion took it.
     */
    fun key(event: KeyEvent, text: String, onTake: (Int, Boolean) -> Unit, onSuggestion: () -> Unit): Boolean {
        if (event.type == KeyEventType.KeyUp) {
            if (event.key != pressed) return false
            pressed = null
            return true
        }
        if (event.type != KeyEventType.KeyDown) return false
        val took = if (!listShows) {
            when {
                !suggestionShows(text) -> false
                event.key == Key.Tab && !event.isShiftPressed -> { onSuggestion(); true }
                event.key == Key.Escape -> { suggestionShut = true; true }
                else -> false
            }
        } else {
            when (event.key) {
                Key.DirectionDown -> { move(1); true }
                Key.DirectionUp -> { move(-1); true }
                Key.Tab -> if (event.isShiftPressed || items.isEmpty()) false else { onTake(maxOf(picked, 0), false); true }
                Key.Enter, Key.NumPadEnter -> if (event.isShiftPressed || picked < 0) false else { onTake(picked, true); true }
                Key.Escape -> { dismiss(); true }
                else -> false
            }
        }
        if (took) pressed = event.key
        return took
    }

    fun dropSuggestion() {
        suggestion = null
    }

    /** Claude Code and Grok Build write their suggestion a moment after the turn ends: looks a few times. */
    suspend fun lookForSuggestion(agent: HerdrAgent) {
        if (context.kind != AgentKind.CLAUDE && context.kind != AgentKind.GROK) return
        var waited = 0L
        for (at in longArrayOf(800, 2_500, 6_000)) {
            delay(at - waited)
            waited = at
            val found = withContext(Dispatchers.IO) { runCatching { context.remote.promptSuggestion(agent) }.getOrNull() }
            if (found != null) {
                if (found != suggestion) suggestionShut = false
                suggestion = found
                return
            }
        }
    }

    companion object {
        /** A new command or file shows within this. */
        const val LIST_MS = 30_000L
    }
}

/** Whether a keyboard with arrow keys is attached, so the first row starts picked. */
@Composable
internal fun hasHardKeyboard(): Boolean {
    val configuration = LocalConfiguration.current
    return configuration.keyboard != Configuration.KEYBOARD_NOKEYS &&
        configuration.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO
}

/**
 * The list above the message box: the rows for the word being typed, or
 * The agent's suggestion while the box is empty. Shows nothing otherwise.
 */
@Composable
internal fun ComposerCompletionList(
    completion: ComposerCompletion,
    text: String,
    keyboard: Boolean,
    onTake: (Int) -> Unit,
    onSuggestion: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val label = stringResource(R.string.agent_completion_list)
    val suggestion = completion.suggestion
    when {
        completion.listShows -> Surface(
            modifier = modifier.semantics { contentDescription = label },
            shape = RoundedCornerShape(24.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            shadowElevation = 2.dp,
        ) {
            val state = rememberLazyListState()
            val items = completion.items
            val picked = completion.picked
            // A new word starts at the top; a row picked by the keys stays in sight.
            LaunchedEffect(items) { state.scrollToItem(0) }
            LaunchedEffect(picked) {
                if (picked < 0) return@LaunchedEffect
                val info = state.layoutInfo
                val row = info.visibleItemsInfo.firstOrNull { it.index == picked }
                when {
                    row == null || row.offset < info.viewportStartOffset -> state.scrollToItem(picked)
                    row.offset + row.size > info.viewportEndOffset -> state.scrollBy((row.offset + row.size - info.viewportEndOffset).toFloat())
                }
            }
            LazyColumn(
                state = state,
                contentPadding = PaddingValues(6.dp),
                modifier = Modifier.heightIn(max = 280.dp).testTag("xfiles_agent_completion"),
            ) {
                if (items.isEmpty()) {
                    item(key = "note") {
                        when (val note = completion.note) {
                            ComposerCompletion.Note.Looking -> NoteRow(stringResource(R.string.agent_completion_looking), MaterialTheme.colorScheme.onSurfaceVariant)
                            is ComposerCompletion.Note.Failed -> NoteRow(note.message, MaterialTheme.colorScheme.error)
                            null -> Unit
                        }
                    }
                }
                itemsIndexed(items, key = { index, item -> "$index ${item.insert}" }) { index, item ->
                    CompletionRow(item, index == picked) { onTake(index) }
                }
            }
        }
        suggestion != null && completion.suggestionShows(text) -> Surface(
            modifier = modifier,
            shape = RoundedCornerShape(24.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            shadowElevation = 2.dp,
        ) {
            val use = stringResource(R.string.agent_completion_use_suggestion)
            Row(
                Modifier
                    .padding(6.dp)
                    .clip(RoundedCornerShape(18.dp))
                    .clickable(onClickLabel = use, onClick = onSuggestion)
                    .heightIn(min = 48.dp)
                    .padding(horizontal = 12.dp, vertical = 8.dp)
                    .testTag("xfiles_agent_suggestion"),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    suggestion,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (keyboard) KeyCap("Tab")
            }
        }
    }
}

@Composable
private fun CompletionRow(item: AgentCompletionItem, picked: Boolean, onClick: () -> Unit) {
    val mono = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace)
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(if (picked) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
            .clickable(onClick = onClick)
            .heightIn(min = 48.dp)
            .padding(horizontal = 12.dp, vertical = 6.dp)
            // The row Enter takes is "selected"; on touch, where none is, nothing is read out.
            .semantics { if (picked) selected = true }
            .testTag("xfiles_agent_completion_row"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        // A long path keeps its start and its file's name.
        Text(
            item.label,
            style = mono,
            maxLines = 1,
            overflow = if (item.kind == AgentCompletionItem.Kind.COMMAND) TextOverflow.Ellipsis else TextOverflow.MiddleEllipsis,
            modifier = if (item.detail.isEmpty() && item.hint == null) Modifier.weight(1f, fill = false) else Modifier,
        )
        item.hint?.let {
            Text(
                it,
                style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                color = muted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.widthIn(max = 150.dp),
            )
        }
        item.tag?.let {
            Text(
                it,
                style = MaterialTheme.typography.labelSmall,
                color = muted,
                maxLines = 1,
                modifier = Modifier
                    .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(6.dp))
                    .padding(horizontal = 6.dp, vertical = 1.dp),
            )
        }
        if (item.detail.isNotEmpty()) {
            Text(
                item.detail,
                style = MaterialTheme.typography.bodySmall,
                color = muted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
        }
    }
}

@Composable
private fun NoteRow(text: String, color: Color) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = color,
        modifier = Modifier.fillMaxWidth().heightIn(min = 40.dp).padding(horizontal = 12.dp, vertical = 10.dp),
    )
}

@Composable
private fun KeyCap(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.labelSmall.copy(fontFamily = FontFamily.Monospace),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(5.dp))
            .padding(horizontal = 5.dp, vertical = 1.dp),
    )
}
