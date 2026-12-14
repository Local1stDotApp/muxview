@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.local1st.muxview.ui

import androidx.compose.foundation.layout.height
import androidx.compose.material3.ButtonDefaults
import android.graphics.Typeface
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.DisposableEffect
import app.local1st.muxview.agent.AgentTurnWatch
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.material.icons.outlined.Check
import app.local1st.muxview.agent.AgentRemote
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material.icons.outlined.ExpandCircleDown
import app.local1st.muxview.agent.AgentAttachments
import app.local1st.muxview.agent.transcript.TranscriptFold
import android.text.format.DateFormat
import android.text.format.DateUtils
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.outlined.KeyboardReturn
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameMillis
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.geometry.Offset
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material3.PlainTooltip
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonColors
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.TooltipBox
import androidx.compose.material3.TooltipDefaults
import androidx.compose.material3.rememberTooltipState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.local1st.muxview.agent.AgentDialogLayout
import app.local1st.muxview.agent.AgentKind
import app.local1st.muxview.agent.AgentLogReader
import app.local1st.muxview.agent.ClaudeInputBox
import app.local1st.muxview.agent.AgentModelName
import app.local1st.muxview.agent.AgentOutbox
import app.local1st.muxview.agent.AgentScreenText
import app.local1st.muxview.agent.AgentScreens
import app.local1st.muxview.agent.AgentSession
import app.local1st.muxview.agent.AgentStartOptions
import app.local1st.muxview.agent.AgentLive
import app.local1st.muxview.agent.AgentLiveChoice
import app.local1st.muxview.agent.AgentLiveLook
import app.local1st.muxview.agent.AgentLiveOutcome
import app.local1st.muxview.agent.AgentLiveState
import app.local1st.muxview.agent.AgentLiveStep
import app.local1st.muxview.agent.AgentLiveSwitch
import app.local1st.muxview.agent.AgentProcessSession
import app.local1st.muxview.agent.ClaudeLiveSettings
import app.local1st.muxview.agent.ClaudeLiveSwitch
import app.local1st.muxview.agent.ClaudeScreens
import app.local1st.muxview.agent.ClaudeSwitchOutcome
import app.local1st.muxview.agent.ClaudeNewSession
import app.local1st.muxview.agent.CodexPickStep
import app.local1st.muxview.agent.CodexScreens
import app.local1st.muxview.agent.CodexCommandOutput
import app.local1st.muxview.agent.CodexModelCatalog
import app.local1st.muxview.agent.HerdrAgent
import app.local1st.muxview.agent.HerdrCLI
import app.local1st.muxview.agent.HerdrAgentStatus
import app.local1st.muxview.agent.HerdrError
import app.local1st.muxview.agent.HerdrIntegrationState
import app.local1st.muxview.agent.transcript.SessionTranscript
import app.local1st.muxview.agent.transcript.SessionTranscriptScanner
import app.local1st.muxview.agent.transcript.TranscriptSearch
import app.local1st.muxview.agent.transcript.ToolOutput
import app.local1st.muxview.agent.answer
import app.local1st.muxview.agent.closeCodexPicker
import app.local1st.muxview.agent.closeLivePicker
import app.local1st.muxview.agent.liveLook
import app.local1st.muxview.agent.liveModeSaves
import app.local1st.muxview.agent.liveSwitchSaves
import app.local1st.muxview.agent.openLivePicker
import app.local1st.muxview.agent.pickLiveRow
import app.local1st.muxview.agent.setLiveMode
import app.local1st.muxview.agent.switchesLive
import app.local1st.muxview.agent.codexFooter
import app.local1st.muxview.agent.codexScreen
import app.local1st.muxview.agent.CodexNewSession
import app.local1st.muxview.agent.openCodexPicker
import app.local1st.muxview.agent.pickCodexRow
import app.local1st.muxview.agent.setCodexPlan
import app.local1st.muxview.agent.liveSettings
import app.local1st.muxview.agent.restart
import app.local1st.muxview.agent.switchEffort
import app.local1st.muxview.agent.switchModel
import app.local1st.muxview.agent.switchPermissionMode
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.isActive
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** Whether the log goes back further than what was read, for the row above the conversation. */
internal enum class EarlierState { NONE, AVAILABLE, LOADING, FAILED }

/** What Find does once an earlier stretch of the log is read. */
private data class FindAfterEarlier(val stepping: Boolean, val before: Int, val read: Boolean, val query: String, val tick: Int)

/**
 * A message Claude Code took back, as its log line reads, and where the line
 * sits; [replacedBy] is the outbox message sent after it.
 */
private data class TakenBack(val index: Int, val text: String, val replacedBy: Int? = null)

/** Claude Code's question before a switch, and what the switch set, noted once it is answered yes. */
private class PendingQuestion(val question: ClaudeScreens.Question, val applied: () -> Unit)

/**
 * A step of one of Codex's pickers shown here; the titles of the steps shown
 * so far in the same flow, this one's included; and what to note once Codex
 * is back at its box.
 */
private class CodexStep(val picker: CodexScreens.Picker, val shown: List<String>, val applied: () -> Unit)

/**
 * Asked before a switch the agent saves as its default: the file, the keys or
 * command XFiles uses, and what to do once the person agrees.
 */
private class SavesQuestion(val file: String, val keys: String, val go: () -> Unit)

/** Session screens on screen now (main thread): one that replaced the screen being left is not a calm moment. */
private object AgentSessionScreens {
    var shown = 0
}

/**
 * A log line and what was typed, give or take spacing and the tags Claude
 * Code wraps around some messages.
 */
private fun sameText(logged: String, typed: String): Boolean {
    fun squeezed(text: String) = text.replace(Regex("<[^>\n]*>"), "").filterNot { it.isWhitespace() }
    return squeezed(logged) == squeezed(typed)
}

/**
 * One session: the conversation from its log, and, while Herdr runs it, its
 * state, the agent's own questions with keys to answer them, and a field to
 * send it a message.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
internal fun AgentSessionScreen(
    context: AgentContext,
    initialSession: AgentSession?,
    initialAgent: HerdrAgent?,
    startedWith: String?,
    clearedFrom: String? = null,
    newConversationAtMs: Long? = null,
    find: String? = null,
    /** Started from New Session: when Start was tapped (ms). */
    startedAtMs: Long? = null,
    onBack: () -> Unit,
    onReplace: (AgentPage) -> Unit = {},
) {
    val scope = rememberCoroutineScope()
    // After a /new Herdr may go on naming the conversation before it for the pane.
    val cleared = remember { clearedFrom?.lowercase() }
    // The conversation a `/new` handed this screen (Claude Code), kept while
    // Herdr still names the one before it for the pane.
    val followedId = remember { if (clearedFrom != null) initialAgent?.sessionId?.lowercase() else null }
    // A Codex here moved on to a new conversation at this time (`/new`, or
    // "clear context" under a plan): its log comes with its first message, and
    // is a thread begun no earlier than this.
    val awaitingNew = newConversationAtMs
    // A /new went to the agent; the screen moves to the conversation it starts
    // once that is found, and the old one is not polled meanwhile.
    var followingClear by remember { mutableStateOf(false) }
    var session by remember { mutableStateOf(initialSession) }
    var agent by remember { mutableStateOf(initialAgent) }
    // With its Herdr session: pane ids repeat across sessions.
    val openedAgentId = remember { initialAgent?.id }
    // When the screen opened, to look for a new Codex log no older than that,
    // and the log of a Codex started from here once found in its sessions folder.
    val openedUptime = remember { android.os.SystemClock.elapsedRealtime() }
    var discoveredId by remember { mutableStateOf<String?>(null) }
    // When a message was last sent from here.
    var lastSentAt by remember { mutableStateOf<Long?>(null) }
    // When Herdr began to call a blocked agent unknown.
    var blockedUnknownSince by remember { mutableStateOf<Long?>(null) }
    // The log as last read.
    var transcript by remember { mutableStateOf<SessionTranscript?>(null) }
    // The conversation comes from a log, or will once it has one; without one
    // the agent's screen is mirrored, and a sent message shows there.
    val readsLog = (session?.id ?: agent?.sessionId?.lowercase()?.takeIf { it != cleared } ?: followedId ?: discoveredId) != null ||
        awaitingNew != null
    // What a resting Codex's screen showed on the last look: how many commands
    // it runs in the background, and whether it waits at a picker Herdr reads as
    // idle (shown as its question).
    var codexBackground by remember { mutableIntStateOf(0) }
    // The commands Codex's `/ps` last listed, shown while their count holds.
    var codexBackgroundCommands by remember { mutableStateOf(emptyList<String>()) }
    var codexAsking by remember { mutableStateOf(false) }
    // Grok Build shows its trust question while Herdr calls it idle.
    var restingAsks by remember { mutableStateOf(false) }
    // What slash commands sent from here printed, read off Codex's screen
    // (Codex keeps none of it in its log): where each goes in the log (the
    // number of entries it had when the command went), the command, and its
    // output. Codex's own screen keeps them only until it restarts too.
    var commandOutputs by remember { mutableStateOf(emptyList<CommandOutput>()) }
    // Reading a command's output; stopped once another message goes.
    var commandRead by remember { mutableStateOf<Job?>(null) }
    // The footer the look before read; one is noted when two looks agree, as
    // Codex redraws it in steps after a Plan mode change.
    var lookedCodexFooter by remember { mutableStateOf<CodexScreens.Footer?>(null) }
    // When the logs were last searched for a message that did not reach this
    // conversation's log.
    var searchedForMessageAt by remember { mutableStateOf(0L) }
    // Messages sent from here that the log does not show yet; the conversation
    // shows them after the log's own, marked as on their way. A session XFiles
    // just started opens as the conversation it will be: the message it was
    // given, then the agent at work.
    val initialOutbox = remember {
        if (startedWith != null && (initialSession?.id ?: initialAgent?.sessionId) != null) {
            AgentOutbox().add(startedWith, AgentOutbox.State.WAITING, null)
        } else {
            AgentOutbox() to null
        }
    }
    var outbox by remember { mutableStateOf(initialOutbox.first) }
    // The first message's place in the outbox.
    var firstMessageId by remember { mutableStateOf(initialOutbox.second) }
    // Turns sent from here, and how many ended with the agent's answer: leaving after one
    // is a calm moment for the rating prompt.
    var turns by remember { mutableStateOf(AgentTurnWatch()) }
    // The message the agent was started for, until it is sent: the agent takes
    // it once it is at its prompt, after a first question if one comes.
    var firstMessage by remember { mutableStateOf(startedWith) }
    val openedAt = remember { System.currentTimeMillis() }
    // Whether the log has been read once: until then a spinner, not "nothing yet".
    var readOnce by remember { mutableStateOf(false) }
    var screenText by remember { mutableStateOf("") }
    /** Claude Code's working line as last read off its screen, and when (ms). */
    var screenWorking by remember { mutableStateOf<Pair<ClaudeScreens.Activity, Long>?>(null) }
    var dialogText by remember { mutableStateOf("") }
    // Claude Code's dialog sorted for a card of Material's own pieces, when it sorts
    // into one ([AgentDialogLayout]); otherwise the card shows it as the terminal does.
    var dialogLayout by remember { mutableStateOf<AgentDialogLayout?>(null) }
    // Claude Code's side-question panel (`/btw`) as last read off its screen. Its log
    // never holds it; like the panel in place of the box, the card stands in for the
    // message field until Esc closes it.
    var sideQuestion by remember { mutableStateOf<ClaudeScreens.SideQuestion?>(null) }
    // When a side question went from here: its panel is looked for even while Herdr
    // calls the agent idle.
    var sideAskedAt by remember { mutableStateOf<Long?>(null) }
    // The side question's copy key shows ✓ for a moment once it has copied.
    var copiedAt by remember { mutableStateOf(0L) }
    // Leaving after a turn sent from here ended with its answer is a calm moment for the
    // store's rating card: not while the agent waits at a question, and not when another
    // conversation took this one's place (after a /new).
    val hostActivity = LocalActivity.current
    DisposableEffect(Unit) {
        AgentSessionScreens.shown++
        onDispose {
            AgentSessionScreens.shown--
            if (hostActivity != null && turns.finished > 0 && agent?.status != HerdrAgentStatus.BLOCKED && dialogText.isEmpty()) {
                context.app.sessionLeft(hostActivity) { AgentSessionScreens.shown == 0 }
            }
        }
    }
    // The session the unsent text is kept under: as opened, so it is found again.
    val draftKey = remember { initialSession?.id ?: initialAgent?.sessionId?.lowercase() ?: initialAgent?.id }
    var message by remember { mutableStateOf(if (startedWith == null) draftKey?.let(context::draft).orEmpty() else "") }
    // The box as typed, with its cursor and the keyboard's word in progress; [message] is its text.
    var field by remember { mutableStateOf(TextFieldValue(message, TextRange(message.length))) }
    fun setMessage(text: String) {
        message = text
        if (field.text != text) field = TextFieldValue(text, TextRange(text.length))
        draftKey?.let { context.setDraft(text, it) }
    }
    fun setField(value: TextFieldValue) {
        field = value
        if (message != value.text) {
            message = value.text
            draftKey?.let { context.setDraft(value.text, it) }
        }
    }
    // `/` commands, `@` files and Claude Code's suggested next message, above the box.
    val completion = remember { ComposerCompletion(context) }
    var fieldFocused by remember { mutableStateOf(false) }
    // Runs of tool calls opened by a tap, by their first entry.
    var expandedRuns by remember { mutableStateOf(emptySet<Int>()) }
    // Long tool outputs opened in full, by their entry.
    var openOutputs by remember { mutableStateOf(emptySet<Int>()) }
    // Tool calls whose whole input shows, in its own lines, by their entry.
    var openInputs by remember { mutableStateOf(emptySet<Int>()) }
    var busy by remember { mutableStateOf(false) }
    // A file still uploading has no mention in the message yet.
    var attaching by remember { mutableStateOf(false) }
    var answerQueued by remember { mutableStateOf(false) }
    // The answer reached the terminal: the question stays dimmed until a look
    // taken since shows what the agent does next, so it never reads as
    // unanswered for the moment in between.
    var answerLanded by remember { mutableStateOf(false) }
    var answerLandedAt by remember { mutableLongStateOf(0L) }
    var error by remember { mutableStateOf<String?>(null) }
    var menu by remember { mutableStateOf(false) }
    // The menu shows one start option's choices in place of its own items.
    var menuChoice by remember { mutableStateOf<AgentStartChoice?>(null) }
    // How Continue starts the agent: kept for the server, shared with New Session.
    var startOptions by remember { mutableStateOf(context.startOptions) }
    // The menu shows one of the running session's settings in place of its own items.
    var menuLive by remember { mutableStateOf<AgentStartChoice?>(null) }
    // A switch of the running session's mode, model or effort is under way.
    var switching by remember { mutableStateOf(false) }
    // What a switch from here set, shown until the log has an answer at it:
    // the log names a model and effort only on answers.
    var switchedModel by remember { mutableStateOf<String?>(null) }
    var switchedEffort by remember { mutableStateOf<String?>(null) }
    // The log's entry count when they were set.
    var switchedAt by remember { mutableStateOf<Int?>(null) }
    // What Claude Code's screen showed when last read: the log names a mode
    // once a turn, and an effort only on answers.
    var footer by remember { mutableStateOf<ClaudeLiveSettings?>(null) }
    // The log's run when the screen was read. A newer mode in the log replaces
    // the footer's, a newer answer its effort; a command typed since (`/model`)
    // changes neither.
    var footerRun by remember { mutableStateOf<SessionTranscript.Run?>(null) }
    // Reads of Claude Code's screen under way.
    var footerReads by remember { mutableIntStateOf(0) }
    // Polls so far, and whether the latest one saw a turn end: Claude Code's
    // screen is read then, and every other poll while work runs in the background.
    var polls by remember { mutableIntStateOf(0) }
    var turnEnded by remember { mutableStateOf(false) }
    // Claude Code's own question before a switch, asked here.
    var switchQuestion by remember { mutableStateOf<PendingQuestion?>(null) }
    // Codex's footer when last read (its model, effort and Plan mode), and the
    // log's run then: a newer answer's model or effort replaces it.
    var codexFooter by remember { mutableStateOf<CodexScreens.Footer?>(null) }
    var codexFooterRun by remember { mutableStateOf<SessionTranscript.Run?>(null) }
    var readingCodexFooter by remember { mutableStateOf(false) }
    // The footer was read once since the screen opened.
    var codexFooterAsked by remember { mutableStateOf(false) }
    // A preset picked in Codex's `/permissions` from here, until a newer turn
    // in the log names its own; and the log's run then.
    var switchedPreset by remember { mutableStateOf<String?>(null) }
    var switchedPresetRun by remember { mutableStateOf<SessionTranscript.Run?>(null) }
    // The step of Codex's picker shown here, in Codex's words.
    var codexStep by remember { mutableStateOf<CodexStep?>(null) }
    // What a running Grok Build's or Antigravity CLI's screen showed when last
    // read: its mode, model and effort. Their logs name none.
    var liveLook by remember { mutableStateOf<AgentLiveLook?>(null) }
    var readingLiveLook by remember { mutableStateOf(false) }
    var liveLookAsked by remember { mutableStateOf(false) }
    // The step of its picker shown here, in its words.
    var liveStep by remember { mutableStateOf<AgentLiveStep?>(null) }
    // The files the person agreed on this screen that the agent may save a
    // switch in ([liveSwitchSaves]): asked once a screen.
    var liveSavesAgreed by remember { mutableStateOf(emptySet<String>()) }
    var savesQuestion by remember { mutableStateOf<SavesQuestion?>(null) }
    // Bypass permissions needs a restart: the session id and how it starts again.
    var bypassOffer by remember { mutableStateOf<Pair<String, AgentStartOptions>?>(null) }
    var bypassNeedsStart by remember { mutableStateOf(false) }
    // Find in the conversation, Safari style: a field where the message field is.
    var finding by remember { mutableStateOf(false) }
    var findField by remember { mutableStateOf(TextFieldValue("")) }
    // What Find looks for, as last run; empty when Find is closed.
    var findQuery by remember { mutableStateOf("") }
    var findMatches by remember { mutableStateOf(emptyList<TranscriptSearch.Match>()) }
    var findCurrent by remember { mutableStateOf<Int?>(null) }
    // Bumped to scroll the match shown into view, once the rows show it.
    var findReveal by remember { mutableIntStateOf(0) }
    var findFocus by remember { mutableIntStateOf(0) }
    // Where the match shown sits in its row's text, once the row is laid out.
    var matchRect by remember { mutableStateOf<Pair<TranscriptSearch.Match, Rect>?>(null) }
    val matchRequester = remember { BringIntoViewRequester() }
    val findFocusRequester = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    val localContext = LocalContext.current
    val resources = localContext.resources
    var pollNow by remember { mutableIntStateOf(0) }
    // The log from its end: what the agent appends, and earlier stretches as
    // the reader scrolls up. A weak network carries only what is shown.
    val reader = remember { AgentLogReader() }
    // The newest reading shown, so one that arrives late does not replace it.
    var shownVersion by remember { mutableStateOf(0L) }
    var earlierState by remember { mutableStateOf(EarlierState.NONE) }
    var loadingEarlier by remember { mutableStateOf(false) }
    // Entries read in from before the first reading: the rows' keys stay put
    // as the conversation grows at its top.
    var keyBase by remember { mutableIntStateOf(0) }
    // The row the reader was on when earlier entries came in, and how far below the top.
    var restoreAnchor by remember { mutableStateOf<Pair<String, Int>?>(null) }
    // Find reads earlier stretches until it has a match.
    var findingEarlier by remember { mutableStateOf(false) }
    var findAfterEarlier by remember { mutableStateOf<FindAfterEarlier?>(null) }
    var findTick by remember { mutableIntStateOf(0) }
    // Find's reads that came while a read for scrolling ran; they go once it ends.
    val earlierWaiters = remember { ArrayList<() -> Unit>() }
    // Text to find once the conversation shows: the session was opened from a search.
    var findOnOpen by remember { mutableStateOf(find) }
    // Herdr's session hook on the server, read the first time a bare screen shows;
    // null before that, or when the server does not say.
    var integration by remember { mutableStateOf<HerdrIntegrationState?>(null) }
    var integrationChecked by remember { mutableStateOf(false) }
    var installingLink by remember { mutableStateOf(false) }
    var askingLink by remember { mutableStateOf(false) }
    var linkDone by remember { mutableStateOf(false) }
    // When the log was last written, while Continue asks whether to go on.
    var continueAfter by remember { mutableStateOf<Long?>(null) }
    // One answer without the agent must not take the composer away; the second in a row is believed.
    val missedOnce = remember { java.util.concurrent.atomic.AtomicBoolean(false) }
    val pollMutex = remember { Mutex() }
    val pollCount = remember { java.util.concurrent.atomic.AtomicInteger() }
    // The screen's first look follows a /new typed at the desk at once.
    val followedOnce = remember { java.util.concurrent.atomic.AtomicBoolean(false) }
    val listState = rememberLazyListState()
    // The reader follows the end, as in Messages, until they scroll up themselves;
    // only their own scrolling changes it, and sending a message brings them back.
    var followsEnd by remember { mutableStateOf(true) }
    // A tap on the button to the person's previous message reads further back
    // while it looks for one; what each read brought in front is checked once drawn.
    var seekingMine by remember { mutableStateOf(false) }
    var mineRead by remember { mutableStateOf<MineRead?>(null) }
    var mineTick by remember { mutableIntStateOf(0) }
    // How many entries the last read further back brought in front.
    val lastEarlierEntries = remember { java.util.concurrent.atomic.AtomicInteger() }
    LaunchedEffect(listState) {
        snapshotFlow { listState.isScrollInProgress to listState.canScrollForward }
            .collect { (scrolling, more) -> if (scrolling) followsEnd = !more }
    }
    // The bar and the message box float over the conversation. When the room
    // left between them changes (the keyboard, a question, a longer message),
    // a reader at the end stays at the end, above the box.
    LaunchedEffect(listState) {
        snapshotFlow { listState.layoutInfo.let { it.viewportSize.height - it.beforeContentPadding - it.afterContentPadding } }
            .collect {
                val count = listState.layoutInfo.totalItemsCount
                if (followsEnd && !finding && count > 0) listState.scrollToItem(count - 1)
            }
    }

    // Keys tapped under a question, sent in order. Moves may pile up; an
    // answering key closes the batch, so a second tap cannot land on whatever
    // the agent asks next.
    val pendingKeys = remember { ArrayList<String>() }
    var sendingKeys by remember { mutableStateOf(false) }

    // The last message sent from here, exactly as typed.
    var lastSent by remember { mutableStateOf<String?>(null) }
    // Stop was tapped: once the agent is back at its prompt, what Claude Code
    // put back in its own box comes back to the field, as at the desk.
    var takeBackAfterStop by remember { mutableStateOf(false) }
    // The message Claude Code took back, as its log line reads, and where the
    // line sits. The log keeps it until the next message replaces it; it is
    // left out meanwhile, as Claude Code's own screen leaves it out.
    var takenBack by remember { mutableStateOf<TakenBack?>(null) }
    val inputNotEmpty = stringResource(R.string.agent_input_not_empty)

    // Claude Code puts a message stopped before its answer back in its own box;
    // it comes back to the field here, so it can be fixed and sent again. The
    // box is emptied before the next message goes.
    fun takeBack(box: ClaudeInputBox?) {
        takeBackAfterStop = false
        if (box == null || box.isEmpty || message.isNotBlank()) return
        val sent = lastSent
        val text = when {
            sent != null && box.shows(sent) -> sent
            // Typed at the desk: as close as the screen shows it.
            !box.hasStandIns -> box.text
            else -> return
        }
        setMessage(text)
        // A message still waiting in Claude Code's queue came back with it,
        // and is no longer on its way.
        outbox.messages
            .filter { (it.state == AgentOutbox.State.QUEUED || it.state == AgentOutbox.State.SENT) && sameText(it.text, text) }
            .forEach { outbox = outbox.removing(it.id) }
        val all = transcript?.entries.orEmpty()
        val last = all.lastOrNull()
        if (last != null && last.kind == SessionTranscript.Entry.Kind.User && sameText(last.text, text)) {
            takenBack = TakenBack(all.size - 1, last.text)
        }
    }

    suspend fun poll() = pollMutex.withLock {
        if (followingClear) return@withLock
        val lookedAt = System.nanoTime()
        val remote = context.remote
        val wantedId = session?.id ?: agent?.sessionId?.lowercase()?.takeIf { it != cleared } ?: followedId ?: discoveredId
        // A resting Codex's screen: a picker Herdr reads as idle, work in the
        // background, its footer. Every other poll, every poll while a picker
        // shows, and as soon as a turn ends; not while a switch from here drives
        // one of its pickers.
        val looksAtCodex = context.kind == AgentKind.CODEX && !switching && codexStep == null &&
            (polls % 2 == 0 || codexAsking || agent?.status == HerdrAgentStatus.WORKING)
        var look: CodexScreens.Look? = null
        // Grok Build's trust question at its start, which Herdr reads as idle.
        val looksAtResting = context.kind == AgentKind.GROK && !switching && (polls % 2 == 0 || restingAsks)
        var restingAsked: Boolean? = null
        var liveSeen: AgentLiveLook? = null
        // The message sent from here a while ago that this conversation's log
        // still does not have, to look for in the others (Codex only, at most
        // every few seconds). After a /new at the desk Herdr still names this
        // conversation, and the message went to the one the pane runs now.
        val findMessage = run {
            val sent = lastSent
            val at = lastSentAt
            if (context.kind != AgentKind.CODEX || agent == null || session == null || sent == null || at == null) return@run null
            val age = System.currentTimeMillis() - at
            if (age <= 6_000 || age >= 120_000 || System.currentTimeMillis() - searchedForMessageAt <= 5_000) return@run null
            val logged = transcript?.entries.orEmpty().takeLast(30)
                .any { it.kind == SessionTranscript.Entry.Kind.User && sameText(it.text, sent) }
            // A slash command never reaches the log; its output is read off the screen.
            if (logged || CodexNewSession.starts(sent) || CodexCommandOutput.isCommand(sent)) null else sent
        }
        val findSentAt = lastSentAt ?: System.currentTimeMillis()
        if (findMessage != null) searchedForMessageAt = System.currentTimeMillis()
        // Claude Code's `/btw` panel is on its screen only. Herdr calls the agent
        // working while it is up, when the screen is read anyway; it is looked for
        // at rest too while one shows or was just asked.
        val watchesSide = context.kind == AgentKind.CLAUDE &&
            (sideQuestion != null || sideAskedAt?.let { System.currentTimeMillis() - it < 30_000 } == true)
        var side: ClaudeScreens.SideQuestion? = null
        var movedTo: String? = null
        var found: HerdrAgent? = null
        var claimed: Set<String> = emptySet()
        var discovered = discoveredId
        var liveKnown = false
        var herdrMissing = false
        var dialog = ""
        var layout: AgentDialogLayout? = null
        var screen = ""
        var working: ClaudeScreens.Activity? = null
        var nextSession = session
        val nextTranscript = transcript
        var readFailed = false
        var readOutcome: AgentLogReader.Outcome? = null
        // Codex's desktop app writes a thread it opens again into a new file;
        // while the session runs, its files are listed again now and then.
        val lookAgainTurn = context.kind == AgentKind.CODEX && pollCount.incrementAndGet() % 5 == 0
        val readsBox = takeBackAfterStop
        var boxRead = false
        var box: ClaudeInputBox? = null
        // Reads what is new in the log; null when nothing could be read.
        fun readLog(parts: List<String>): Result<AgentLogReader.Outcome>? =
            if (parts.isEmpty()) null else runCatching { reader.readMore(parts) { remote.runPacked(it) } }
        // A session whose files are known is read while Herdr is asked about
        // it: on a slow network the two waits overlap instead of adding up.
        val knownParts = nextSession?.takeIf { it.cwd != null && it.displayTitle != null && !lookAgainTurn }?.parts.orEmpty()
        withContext(Dispatchers.IO) { coroutineScope {
            val early = async { readLog(knownParts) }
            if (remote.liveAllowed) {
                val state = runCatching { remote.liveState() }.getOrNull()
                if (state != null) {
                    liveKnown = true
                    herdrMissing = state == AgentLiveState.NotInstalled
                    val listed = (state as? AgentLiveState.Running)?.agents.orEmpty()
                    // A /new typed at the desk leaves Herdr, without its hook, naming the
                    // session before: this session may be what such a pane runs now, or no
                    // longer what the pane Herdr names for it runs.
                    val everyone = if (context.kind == AgentKind.CLAUDE && listed.isNotEmpty()) {
                        remote.followClears(context.home, listed, force = !followedOnce.getAndSet(true))
                    } else {
                        listed
                    }
                    claimed = everyone.mapNotNull { it.sessionId?.lowercase() }.toSet()
                    val mine = everyone.filter { it.kind == context.kind }
                    if (wantedId != null) found = mine.firstOrNull { it.sessionId?.lowercase() == wantedId }
                    if (found == null && openedAgentId != null) {
                        // Without the hook Herdr has no session id; the pane is the identity.
                        // After a /new it may still name the session before it.
                        found = mine.firstOrNull {
                            it.id == openedAgentId &&
                                (it.sessionId == null || wantedId == null || it.sessionId?.lowercase() == clearedFrom?.lowercase())
                        }
                    }
                    if (found == null && agent != null && session == null) {
                        // Started from here a moment ago: the name is ours.
                        found = mine.firstOrNull { it.name != null && it.name == agent?.name }
                    }
                    found?.takeIf { looksAtCodex && it.status.acceptsPrompt }?.let { resting ->
                        look = runCatching { remote.codexScreen(resting) }.getOrNull()
                        look?.dialog?.let { asked ->
                            found = resting.withStatus(HerdrAgentStatus.BLOCKED)
                            dialog = asked
                        }
                    }
                    found?.takeIf { looksAtResting && it.status.acceptsPrompt }?.let { resting ->
                        val shown = runCatching { remote.screen(resting) }.getOrDefault("")
                        val asked = AgentScreens.idleDialog(context.kind, shown)
                        restingAsked = asked != null
                        liveSeen = AgentLive.look(context.kind, shown)
                        if (asked != null) {
                            found = resting.withStatus(HerdrAgentStatus.BLOCKED)
                            dialog = asked
                        }
                    }
                    found?.let { live ->
                        if (live.status == HerdrAgentStatus.BLOCKED && dialog.isEmpty()) {
                            val read = runCatching { remote.dialogRead(live) }.getOrNull()
                            dialog = read?.text.orEmpty()
                            layout = read?.layout
                        }
                        // A new conversation's screen is Codex's welcome; its log comes with the first message.
                        if (nextTranscript == null && wantedId == null && nextSession == null && awaitingNew == null) {
                            screen = runCatching { remote.screen(live) }.getOrDefault("")
                        }
                        if (readsBox && live.status.acceptsPrompt) {
                            box = runCatching { remote.inputBox(live) }.getOrNull()
                            boxRead = true
                        }
                        if (live.status == HerdrAgentStatus.WORKING) {
                            // The working line over the box ("✽ Processing… (2m 5s · ↓ 9.2k
                            // tokens)", Codex's "• Working (12s • esc to interrupt)") and
                            // the tip under it are on the screen only.
                            if (context.kind == AgentKind.CLAUDE) {
                                // With its colours: they tell the steps under way over the
                                // working line from calls that have ended.
                                val coloured = runCatching { remote.ansiScreen(live) }.getOrDefault("")
                                val shown = ClaudeInputBox.plainText(coloured)
                                working = ClaudeScreens.activityFromAnsi(coloured)
                                side = ClaudeScreens.sideQuestion(shown)
                                liveSeen = AgentLive.look(context.kind, shown)
                            } else {
                                val shown = runCatching { remote.screen(live) }.getOrDefault("")
                                working = AgentScreens.activity(context.kind, shown)
                                liveSeen = AgentLive.look(context.kind, shown)
                            }
                        } else if (watchesSide && live.status.acceptsPrompt) {
                            side = ClaudeScreens.sideQuestion(runCatching { remote.screen(live) }.getOrDefault(""))
                        }
                        if (side != null && working == null && live.status == HerdrAgentStatus.WORKING) {
                            // Only the panel is up: the turn before it ended, and Claude Code
                            // waits there as it does at its prompt.
                            found = live.withStatus(HerdrAgentStatus.IDLE)
                        }
                    }
                }
            }
            // A Codex started here takes no session id and, without Herdr's
            // hook, reports none: its log is the newest one in its folder
            // that no other agent runs. Herdr is then told, as the hook would.
            val live = found
            val liveCwd = live?.cwd
            // After a /new Herdr still names the conversation before it, and the
            // new one is a thread begun since the /new.
            if (context.kind == AgentKind.CODEX && wantedId == null && discovered == null && nextSession == null &&
                live != null && (live.sessionId == null || live.sessionId?.lowercase() == cleared) && liveCwd != null
            ) {
                val minutes = ((android.os.SystemClock.elapsedRealtime() - openedUptime) / 60_000).toInt() + 2
                // Only a thread begun since: the /new, or for a Codex started here,
                // since a little before this screen opened (its start comes first).
                // The newest log in the folder may be another conversation.
                // Since Start was tapped, with a few seconds for the clocks: a thread
                // another session began in the same folder a minute before is not this one.
                val bornWithin = awaitingNew?.let { (System.currentTimeMillis() - it) / 1000.0 }
                    ?: startedAtMs?.let { (System.currentTimeMillis() - it) / 1000.0 + 10 }
                    ?: if (startedWith != null) (System.currentTimeMillis() - openedAt) / 1000.0 + 120 else null
                discovered = runCatching { remote.newCodexSession(context.home, liveCwd, minutes, claimed, bornWithin) }.getOrNull()
                // A pane that has a session moves on only with "clear".
                val source = if (live.sessionId == null) null else "clear"
                discovered?.let { id -> runCatching { remote.report(live, context.kind, id, startSource = source) } }
            }
            val holder = found
            val holderCwd = holder?.cwd
            if (findMessage != null && holder != null && holderCwd != null && wantedId != null) {
                movedTo = runCatching {
                    remote.codexSessionHolding(context.home, findMessage, holderCwd, claimed + wantedId, findSentAt, 10)
                }.getOrNull()
                movedTo?.let { id -> runCatching { remote.report(holder, context.kind, id, startSource = "clear") } }
            }
            val lookAgain = lookAgainTurn && found != null
            // A log found before its first message has no folder or title yet
            // (a session started here); it is read again until it has.
            val unfinished = nextSession.let { it == null || it.cwd == null || it.displayTitle == null }
            if (unfinished || lookAgain) {
                // After a /new Herdr may still name the conversation before it: not this one.
                val id = found?.sessionId?.lowercase()?.takeIf { it != cleared } ?: wantedId ?: discovered
                val fresh = id?.let { runCatching { remote.session(context.home, it) }.getOrNull() }
                // Same files: the list's details stay.
                if (fresh != null && (unfinished || fresh.parts != nextSession?.parts)) nextSession = fresh
            }
            val parts = nextSession?.parts.orEmpty()
            var read = early.await()
            // The session's files were found or changed meanwhile.
            if (parts != knownParts) read = readLog(parts)
            read?.onSuccess { readOutcome = it }?.onFailure { readFailed = true }
        } }
        if (readOutcome != null) readOnce = true
        val moved = movedTo
        val holder = found
        if (moved != null && holder != null) {
            onReplace(AgentPage.Session(null, holder.running(moved), clearedFrom = session?.id))
            return@withLock
        }
        if (discovered != null) discoveredId = discovered
        val looked = look
        if (looked != null) {
            codexAsking = looked.dialog != null
            looked.background?.let {
                // Another count: the list `/ps` gave no longer holds.
                if (it != codexBackgroundCommands.size) codexBackgroundCommands = emptyList()
                codexBackground = it
            }
            looked.footer?.let { now ->
                val run = nextTranscript?.run
                val fresh = codexFooter.takeIf { codexFooterRun?.model == run?.model && codexFooterRun?.effort == run?.effort }
                if (now == lookedCodexFooter && now != fresh) {
                    codexFooter = now
                    codexFooterRun = run
                }
                lookedCodexFooter = now
            }
        } else if (context.kind == AgentKind.CODEX && (found == null || found?.status == HerdrAgentStatus.WORKING)) {
            codexAsking = false
        }
        liveSeen?.let { if (!switching) liveLook = it }
        val askedAtRest = restingAsked
        if (askedAtRest != null) {
            restingAsks = askedAtRest
        } else if (found == null || found?.status == HerdrAgentStatus.WORKING) {
            restingAsks = false
        }
        session = nextSession
        (readOutcome as? AgentLogReader.Outcome.Read)?.let { read ->
            // An earlier stretch read meanwhile is in a newer reading.
            if (read.version > shownVersion) {
                shownVersion = read.version
                transcript = read.transcript
            }
        }
        // A failed read waits for a tap rather than trying again every poll.
        if (!loadingEarlier) {
            earlierState = when {
                !reader.hasEarlier -> EarlierState.NONE
                earlierState == EarlierState.FAILED -> EarlierState.FAILED
                else -> EarlierState.AVAILABLE
            }
        }
        switchedAt?.let { mark ->
            // An answer since the switch: the log names what it ran at.
            if (transcript?.entries.orEmpty().drop(mark).any { it.kind == SessionTranscript.Entry.Kind.Assistant }) {
                switchedAt = null
                switchedModel = null
                switchedEffort = null
            }
        }
        if (liveKnown) {
            context.herdrMissing = herdrMissing
            val before = agent
            found?.let { now ->
                // A turn ended: Claude Code says what it left running ("2 shells still running").
                if (before != null && now.id == before.id && now.status != before.status && now.status.acceptsPrompt) turnEnded = true
            }
            // Herdr reports a blocked agent as unknown for 3–4 s now and then
            // (seen ~20 s after a start): for up to 5 s the question stays.
            var flicker = false
            if (found?.status == HerdrAgentStatus.UNKNOWN && before?.status == HerdrAgentStatus.BLOCKED) {
                val since = blockedUnknownSince ?: System.currentTimeMillis()
                blockedUnknownSince = since
                flicker = System.currentTimeMillis() - since < 5_000
            } else {
                blockedUnknownSince = null
            }
            if (!flicker) {
                agent = found ?: agent?.takeIf { missedOnce.compareAndSet(false, true) }
                if (found != null) missedOnce.set(false)
                dialogText = dialog
                dialogLayout = layout
                if (answerLanded && lookedAt > answerLandedAt) {
                    answerLanded = false
                    answerQueued = false
                }
                if (found != null || agent == null) sideQuestion = side
                if (side != null) sideAskedAt = null
            }
        }
        screenText = screen
        val readWorking = working
        if (readWorking != null) {
            screenWorking = readWorking to System.currentTimeMillis()
        } else if (found?.status != HerdrAgentStatus.WORKING) {
            screenWorking = null
        }
        // What was sent from here and is in the log now leaves the outbox. The
        // agent idle over a message that is nowhere counts only on a read that
        // reached the log's end.
        val idle = !readFailed && (agent?.status?.acceptsPrompt ?: true)
        val (reconciled, landed) = outbox.reconciling(transcript, idle)
        outbox = reconciled
        if (sideQuestion != null) {
            // The panel shows the side question sent from here; the log never will.
            outbox.messages.filter { ClaudeScreens.isSideQuestion(it.text) }.forEach { outbox = outbox.removing(it.id) }
        }
        if (!readFailed) {
            val watched = turns.looked(agent?.status, transcript, landed)
            if (watched.finished > turns.finished) context.app.turnFinished()
            turns = watched
        }
        takenBack?.let { back ->
            val all = transcript?.entries.orEmpty()
            // The message sent after it is in the log now, in its place.
            val replaced = back.replacedBy?.let { outbox.state(it) == null } ?: false
            // Or the log moved on.
            if (replaced || all.size != back.index + 1 || all.last().text != back.text) takenBack = null
        }
        if (boxRead) takeBack(box)
        polls++
    }

    LaunchedEffect(pollNow) {
        while (true) {
            runCatching { poll() }
            delay(2_000)
        }
    }

    // Looks that keep failing don't hold the question dimmed for good.
    LaunchedEffect(answerLanded) {
        if (!answerLanded) return@LaunchedEffect
        delay(5_000)
        answerLanded = false
        answerQueued = false
    }

    // Model names as Codex's list has them, and its models for Continue.
    LaunchedEffect(Unit) { context.refreshCodexModels() }

    val entries = transcript?.entries.orEmpty().let { all ->
        val back = takenBack
        if (back != null && all.size == back.index + 1 && all.last().text == back.text) all.dropLast(1) else all
    }.let { withCommandOutputs(it, commandOutputs) }
    // Each run of tool calls folds to one line, as Claude Code folds them.
    val foldedRows = remember(entries, expandedRuns, openOutputs) { TranscriptFold.rows(entries, expandedRuns, openOutputs) }
    val outgoing = outbox.messages
    val workingNow = agent?.status == HerdrAgentStatus.WORKING
    // The run the agent is still in reads as Claude Code words it meanwhile
    // ("Running 1 shell command…"). Only the end of the log is looked at.
    val runUnderWay = TranscriptFold.runUnderWay(entries, transcript?.openCalls.orEmpty(), workingNow)
    val transcriptAgent = transcript?.agent ?: SessionTranscript.Agent.of(context.kind)
    // A reader at the end stays at the end as the reply arrives, as a sent
    // message shows, and as the working line comes and goes: title, rows,
    // sent messages, working line, end. Not while Find shows a match.
    // Under it, what Claude Code still runs in the background, as its screen
    // last showed it, with the log's words for the shell commands. The log
    // alone cannot tell work that died with an earlier process from work that runs.
    val backgroundLines: List<String>? = run {
        if (context.kind == AgentKind.CODEX) {
            // Codex's line over its box: "1 background terminal running". Its
            // `/ps` names them; sent from here, its list is read off the screen.
            if (agent == null || codexBackground == 0) return@run null
            val count = resources.getString(R.string.agent_background_shells, codexBackground)
            if (codexBackgroundCommands.size != codexBackground) {
                return@run listOf(count, resources.getString(R.string.agent_codex_background_hint))
            }
            return@run listOf(count + " · " + codexBackgroundCommands.joinToString(", "))
        }
        val work = footer?.background?.takeIf { it.count > 0 }
        if (agent == null || context.kind != AgentKind.CLAUDE || work == null) return@run null
        val lines = work.agents.map { listOfNotNull(it.name, it.activity.takeIf(String::isNotEmpty), it.elapsed).joinToString(" · ") }
        if (work.shells == 0) return@run lines
        val titles = transcript?.background.orEmpty()
            .filter { it.kind == SessionTranscript.BackgroundTask.Kind.SHELL && it.title.isNotEmpty() }.map { it.title }
        val count = resources.getString(R.string.agent_background_shells, work.shells)
        lines + (if (titles.isEmpty()) count else count + " · " + titles.joinToString(", "))
    }
    // The working line and the background block come after the sent messages.
    LaunchedEffect(entries.size, outgoing.size, workingNow, backgroundLines?.size) {
        if (!finding && followsEnd && (entries.isNotEmpty() || outgoing.isNotEmpty())) {
            val last = (if (transcript?.title != null) 1 else 0) + (if (earlierState != EarlierState.NONE) 1 else 0) +
                foldedRows.size + outgoing.size + (if (workingNow) 1 else 0) + (if (backgroundLines != null) 1 else 0)
            listState.scrollToItem(last)
        }
    }

    // A message that did not go out goes back in the field, ahead of anything
    // typed since, to be sent again.
    fun restoreUnsent(text: String) {
        setMessage(if (message.isBlank()) text else text + "\n" + message)
    }

    fun sendKeys(keys: List<String>) {
        val live = agent ?: return
        if (busy || answerQueued) return
        pendingKeys += keys
        if (keys.any { it !in setOf("up", "down", "shift+left", "shift+right") }) answerQueued = true
        if (sendingKeys) return
        // Under Codex's plan, "Yes, clear context and implement" starts a new conversation.
        val startsFresh = context.kind == AgentKind.CODEX && keys.size == 1 && CodexNewSession.startsFresh(dialogText, keys[0])
        val sentAt = System.currentTimeMillis()
        val oldId = session?.id ?: live.sessionId?.lowercase()
        sendingKeys = true
        scope.launch {
            var failure: Throwable? = null
            do {
                while (failure == null && pendingKeys.isNotEmpty()) {
                    val batch = pendingKeys.toList()
                    pendingKeys.clear()
                    failure = withContext(Dispatchers.IO) { runCatching { context.remote.sendKeys(live, batch) }.exceptionOrNull() }
                }
                // The agent redraws a moment after the key lands; a key tapped
                // in that moment still goes out.
                delay(400)
            } while (failure == null && pendingKeys.isNotEmpty())
            pendingKeys.clear()
            sendingKeys = false
            if (failure == null && answerQueued) {
                answerLandedAt = System.nanoTime()
                answerLanded = true
            } else {
                answerQueued = false
            }
            failure?.let { error = it.message }
            if (failure == null && startsFresh) {
                onReplace(AgentPage.Session(null, live.withoutSession(), clearedFrom = oldId, newConversationAtMs = sentAt))
                return@launch
            }
            pollNow++
        }
    }

    // XFiles closed this session's tab after it sat idle past the prompt cache.
    // The field stays, as if the tab had: a message resumes the session in a
    // new one and goes to it.
    fun resumesOnSend(): Boolean {
        val known = session ?: return false
        return agent == null && known.cwd != null && context.canStart && context.closedIdle(known.id)
    }

    // Grok Build's /new, the Antigravity CLI's /new or /clear: the same process
    // runs a new session at once. Herdr goes on naming the old one, so the
    // process says which (AgentProcessSession); this screen then gives way to
    // it. The old one stays in the list.
    fun followNewSessionOfProcess(live: HerdrAgent) {
        val oldId = session?.id ?: live.sessionId?.lowercase() ?: return
        followingClear = true
        scope.launch {
            var found: String? = null
            for (attempt in 0 until 10) {
                if (attempt > 0) delay(750)
                found = withContext(Dispatchers.IO) { runCatching { context.remote.sessionAfterNew(live, oldId) }.getOrNull() }
                if (found != null) break
            }
            followingClear = false
            val id = found
            if (id == null) {
                pollNow++
            } else {
                onReplace(AgentPage.Session(null, live.running(id), clearedFrom = oldId))
            }
        }
    }

    // /new, /clear and /reset start a new conversation in the same Claude Code,
    // as at the desk; the tab stays. Once the new log is found (or Herdr's hook
    // reports it), this screen gives way to that conversation. The old one
    // stays in the list.
    fun followIfNewConversation(text: String, live: HerdrAgent, sentAtMs: Long) {
        if (context.kind == AgentKind.CODEX) {
            // `/new`, `/clear` or `/fork` in Codex: the same tab, a new
            // conversation, which has no log until its first message (Codex
            // writes it then). This screen gives way to one that waits for that
            // log; the old conversation stays in the list.
            if (!CodexNewSession.starts(text)) return
            val oldId = session?.id ?: live.sessionId?.lowercase() ?: discoveredId
            onReplace(AgentPage.Session(null, live.withoutSession(), clearedFrom = oldId, newConversationAtMs = sentAtMs))
            return
        }
        if (AgentProcessSession.movesOn(context.kind)) {
            if (AgentProcessSession.startsNew(text, context.kind)) followNewSessionOfProcess(live)
            return
        }
        if (context.kind != AgentKind.CLAUDE || !ClaudeNewSession.starts(text)) return
        val oldId = session?.id ?: agent?.sessionId?.lowercase() ?: discoveredId ?: return
        val oldPath = session?.path ?: return
        followingClear = true
        scope.launch {
            var found: String? = null
            // Claude Code writes the new log at once; a slow link gets a few looks.
            for (attempt in 0 until 8) {
                if (attempt > 0) delay(750)
                found = withContext(Dispatchers.IO) {
                    runCatching { context.remote.sessionAfterClear(live, oldId, oldPath, sentAtMs) }.getOrNull()
                }
                if (found != null) break
            }
            followingClear = false
            val id = found
            if (id == null) {
                pollNow++
            } else {
                onReplace(AgentPage.Session(null, live.running(id), clearedFrom = oldId))
            }
        }
    }

    // Herdr starts an agent, then hands it the message: a start that waited for
    // the first answer would keep the New Session sheet up through it. The send
    // runs in the screen's scope: the effect below restarts as `busy` changes,
    // and a send cancelled with it would leave the screen busy for good.
    fun sendFirstMessage() {
        val text = firstMessage ?: return
        val live = agent ?: return
        if (!live.status.acceptsPrompt || busy) return
        firstMessage = null
        busy = true
        val sentAt = System.currentTimeMillis()
        val id = firstMessageId
        id?.let { outbox = outbox.withState(AgentOutbox.State.SENDING, it) }
        scope.launch {
            val failure = withContext(Dispatchers.IO) { runCatching { context.remote.prompt(live, text) }.exceptionOrNull() }
            busy = false
            when {
                failure == null -> {
                    lastSent = text
                    // Gone from the outbox while it was sent: the log has it already.
                    turns = turns.sent(text, id, inLog = id != null && outbox.state(id) == null)
                    firstMessageId = null
                    if (id != null && outbox.state(id) == AgentOutbox.State.SENDING) {
                        outbox = outbox.withState(AgentOutbox.State.SENT, id)
                    }
                    followIfNewConversation(text, live, sentAt)
                }
                // A question came up first; the message waits for its answer.
                (failure as? HerdrError)?.code == HerdrError.AGENT_BLOCKED -> {
                    firstMessage = text
                    id?.let { outbox = outbox.withState(AgentOutbox.State.WAITING, it) }
                }
                // Not sent: it goes back in the field, to send again.
                else -> {
                    id?.let { outbox = outbox.removing(it) }
                    firstMessageId = null
                    restoreUnsent(text)
                    error = if ((failure as? HerdrError)?.code == HerdrError.INPUT_NOT_EMPTY) inputNotEmpty else failure.message
                }
            }
            pollNow++
        }
    }
    LaunchedEffect(agent?.status, firstMessage, busy) { sendFirstMessage() }

    fun startContinuing(onDone: (Boolean) -> Unit = {}) {
        val known = session ?: return onDone(false)
        val cwd = known.cwd ?: return onDone(false)
        if (busy) return onDone(false)
        busy = true
        val options = startOptions
        scope.launch {
            val label = (known.displayTitle ?: context.kind.displayName).take(24)
            val result = withContext(Dispatchers.IO) {
                runCatching { context.remote.start(context.kind, cwd, label, resume = known.id, options = options) }
            }
            busy = false
            result.onSuccess { started ->
                agent = started
                context.forgetClosedIdle(known.id)
                // A tab was just opened: a good moment to close the idle ones.
                scope.launch(Dispatchers.IO) { context.closeIdleTabs(setOf(started.id, known.id), force = true) }
            }.onFailure { error = it.message }
            onDone(result.isSuccess)
            pollNow++
        }
    }

    // A message typed into a session whose idle tab XFiles closed: Herdr
    // reopens the session with the start options, then the message goes.
    fun resumeAndSend() {
        val text = message.trim()
        if (text.isEmpty()) return
        completion.dropSuggestion()
        val id = if (readsLog) {
            val (next, added) = outbox.add(text, AgentOutbox.State.WAITING, transcript)
            outbox = next
            added
        } else {
            null
        }
        firstMessageId = id
        firstMessage = text
        setMessage("")
        followsEnd = true
        seekingMine = false
        startContinuing { started ->
            if (started) return@startContinuing
            // Not reopened: the message goes back in the field.
            id?.let { outbox = outbox.removing(it) }
            firstMessageId = null
            firstMessage = null
            restoreUnsent(text)
        }
    }

    fun send() {
        if (agent == null && resumesOnSend() && !busy) {
            resumeAndSend()
            return
        }
        val live = agent ?: return
        val text = message.trim()
        val sentAt = System.currentTimeMillis()
        if (text.isEmpty()) {
            if (live.status == HerdrAgentStatus.WORKING) {
                takeBackAfterStop = true
                turns = turns.cancelled()
                sendKeys(listOf("esc"))
            }
            return
        }
        if (busy) return
        busy = true
        followsEnd = true
        seekingMine = false
        completion.dropSuggestion()
        commandRead?.cancel()
        commandRead = null
        // Codex prints what its own commands (/status, /ps, /diff) show on its
        // screen only: the conversation is read before and after.
        val codexCommand = context.kind == AgentKind.CODEX && CodexCommandOutput.isCommand(text)
        val commandAt = transcript?.entries?.size ?: 0
        // The message leaves the field at once and shows in the conversation,
        // marked as on its way, until the agent writes it into its log. The
        // field stays free for the next one.
        val id = if (readsLog) {
            val (next, added) = outbox.add(text, AgentOutbox.State.SENDING, transcript)
            lastSentAt = System.currentTimeMillis()
            outbox = next
            added
        } else {
            null
        }
        // It replaces a message Claude Code took back: that one stays out
        // until this one is in the log.
        if (id != null) takenBack = takenBack?.copy(replacedBy = id)
        setMessage("")
        scope.launch {
            var before: List<String>? = null
            val failure = withContext(Dispatchers.IO) {
                runCatching {
                    if (codexCommand) before = runCatching { context.remote.codexConversation(live) }.getOrNull()
                    context.remote.prompt(live, text)
                }.exceptionOrNull()
            }
            busy = false
            if (failure != null) {
                id?.let {
                    if (takenBack?.replacedBy == it) takenBack = takenBack?.copy(replacedBy = null)
                    outbox = outbox.removing(it)
                }
                restoreUnsent(text)
                when ((failure as? HerdrError)?.code) {
                    // Blocked means a dialog came up first; the poll shows it.
                    HerdrError.AGENT_BLOCKED -> Unit
                    HerdrError.INPUT_NOT_EMPTY -> error = inputNotEmpty
                    else -> error = failure.message
                }
            } else {
                lastSent = text
                if (context.kind == AgentKind.CLAUDE && ClaudeScreens.isSideQuestion(text)) {
                    // Answered in Claude Code's panel, beside any turn under way.
                    sideAskedAt = System.currentTimeMillis()
                } else {
                    turns = turns.sent(text, id, inLog = id != null && outbox.state(id) == null)
                }
                if (id != null) {
                    if (outbox.state(id) == AgentOutbox.State.SENDING) outbox = outbox.withState(AgentOutbox.State.SENT, id)
                } else {
                    // The next line in the log is this message, even if it reads the same.
                    takenBack = null
                }
                followIfNewConversation(text, live, sentAt)
                if (codexCommand) {
                    // Reads what the command printed and shows it where the command went.
                    val command = text.trim()
                    val seen = before
                    commandRead = scope.launch {
                        val output = withContext(Dispatchers.IO) {
                            runCatching { context.remote.codexCommandOutput(live, command, seen, cancelled = { !isActive }) }.getOrNull()
                        }
                        if (!isActive) return@launch
                        commandRead = null
                        if (output == null) return@launch
                        // The command shows as the person's message from here on.
                        id?.let { outbox = outbox.removing(it) }
                        commandOutputs = commandOutputs + CommandOutput(commandAt, command, output)
                        if (command.split(" ").first() == "/ps") codexBackgroundCommands = CodexCommandOutput.backgroundCommands(output).orEmpty()
                    }
                }
            }
            pollNow++
        }
    }

    // A log written this recently may still be open in a terminal Herdr does not
    // see (Zellij, tmux, a plain shell): a second agent would write into it, so ask.
    fun continueSession() {
        val known = session ?: return
        if (known.cwd == null || busy) return
        busy = true
        scope.launch {
            // A pane may run it already, one Herdr names for the session before it
            // (a /new typed at the desk): that one, not a second Claude Code.
            if (context.kind == AgentKind.CLAUDE) {
                val running = withContext(Dispatchers.IO) {
                    runCatching {
                        val agents = (context.remote.liveState() as? AgentLiveState.Running)?.agents.orEmpty()
                        context.remote.followClears(context.home, agents, force = true)
                            .firstOrNull { it.kind == context.kind && it.sessionId?.lowercase() == known.id.lowercase() }
                    }.getOrNull()
                }
                if (running != null) {
                    busy = false
                    agent = running
                    pollNow++
                    return@launch
                }
            }
            val listed = (known.mtime * 1000).toLong()
            // The log's time as the server has it now, not when the list was read.
            val fresh = withContext(Dispatchers.IO) {
                runCatching { context.files.modifiedAt(known.path) }.getOrNull()
            }
            val lastWrite = maxOf(listed, fresh ?: 0L)
            busy = false
            if (System.currentTimeMillis() - lastWrite < RECENT_WRITE_MS) continueAfter = lastWrite else startContinuing()
        }
    }

    // ---- This session's mode, model and effort ----

    // The mode shown: Claude Code's footer as last read, until a newer turn in the log names one.
    fun shownMode(): String? {
        if (context.kind.switchesLive) return liveLook?.mode
        val now = transcript?.run
        if (context.kind == AgentKind.CODEX) {
            val preset = switchedPreset
            return if (preset != null && switchedPresetRun?.permissionMode == now?.permissionMode) preset else now?.permissionMode
        }
        val read = footer
        return if (read != null && footerRun?.permissionMode == now?.permissionMode) read.mode else now?.permissionMode
    }

    // Claude Code's effort as its screen last showed it, while no answer has come since.
    fun footerEffort(): String? {
        val now = transcript?.run
        val read = footer ?: return null
        return if (footerRun?.effort == now?.effort && footerRun?.model == now?.model) read.effort else null
    }

    // The model alias (`opus`) the session runs: a switch from here, or the latest answer's model.
    fun shownModelAlias(): String? {
        switchedModel?.let { return it }
        val id = transcript?.run?.model?.lowercase() ?: return null
        return LIVE_MODELS.firstOrNull { id.contains(it) }
    }

    fun shownEffort(): String? = switchedEffort ?: footerEffort() ?: transcript?.run?.effort

    fun noteFooter(live: ClaudeLiveSettings) {
        footer = live
        footerRun = transcript?.run
    }

    fun noteFooterMode(mode: String) = noteFooter(ClaudeLiveSettings(mode, footerEffort()))

    // Reads Claude Code's screen: the footer's mode is on the screen, not in the log.
    // After a switch it reads again until a menu is gone; a new model comes with its own default effort.
    // A periodic read is skipped while another is under way; a read after a switch never is.
    fun readFooter(tries: Int = 1, periodic: Boolean = false) {
        val live = agent ?: return
        if (periodic && footerReads > 0) return
        footerReads++
        scope.launch {
            val read = try {
                withContext(Dispatchers.IO) { runCatching { context.remote.liveSettings(live, tries) }.getOrNull() }
            } finally {
                footerReads--
            }
            read?.let(::noteFooter)
        }
    }

    // Whether Claude Code's screen is read on the polls: the log says work went
    // to the background, or the screen still showed some.
    fun watchesBackground(): Boolean {
        if (agent == null || context.kind != AgentKind.CLAUDE) return false
        return !transcript?.background.isNullOrEmpty() || (footer?.background?.count ?: 0) > 0
    }

    // ---- A running Codex: its footer ----

    // Codex's footer as last read, while no answer in the log has come since.
    fun codexFresh(): CodexScreens.Footer? {
        val read = codexFooter ?: return null
        val now = transcript?.run
        return if (codexFooterRun?.model == now?.model && codexFooterRun?.effort == now?.effort) read else null
    }

    // The model as Codex's footer names it ("GPT-6-Luna"), also once the log's
    // id (`gpt-6-luna`) is the same model; else the log's id.
    fun codexModelName(): String? {
        codexFresh()?.let { return it.model }
        val id = transcript?.run?.model ?: return codexFooter?.model
        val read = codexFooter
        // Before (or without) a look at the footer: the name Codex's list gives it.
        return if (read != null && read.model.equals(id, ignoreCase = true)) read.model else CodexModelCatalog.displayName(id, context.codexModels)
    }

    // The effort shown: the fresh footer's (nil where Codex says "default"), else the log's.
    fun codexEffort(): String? {
        val fresh = codexFresh()
        return if (fresh != null) fresh.effort else transcript?.run?.effort
    }

    fun noteCodexFooter(read: CodexScreens.Footer) {
        codexFooter = read
        codexFooterRun = transcript?.run
    }

    // Reads Codex's footer for the subtitle, once it runs and waits.
    fun refreshCodexFooter() {
        val live = agent ?: return
        if (readingCodexFooter) return
        readingCodexFooter = true
        codexFooterAsked = true
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { context.remote.codexFooter(live) } }
            readingCodexFooter = false
            // A read that did not reach the server is tried again on the next poll.
            if (result.isFailure) codexFooterAsked = false
            result.getOrNull()?.let(::noteCodexFooter)
        }
    }

    // What a running Grok Build's or Antigravity CLI's screen says it runs.
    fun refreshLiveLook(tries: Int = 1) {
        val live = agent ?: return
        if (readingLiveLook && tries <= 1) return
        readingLiveLook = true
        liveLookAsked = true
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { context.remote.liveLook(live, tries) } }
            readingLiveLook = false
            result.getOrNull()?.let { liveLook = it }
        }
    }

    LaunchedEffect(polls) {
        val live = agent
        val ended = turnEnded
        turnEnded = false
        if (live != null && context.kind.switchesLive && polls > 0 && live.status.acceptsPrompt && (ended || !liveLookAsked)) {
            // Opened on it, or a turn ended: what its screen says it runs now.
            refreshLiveLook()
        }
        // After a poll has read the log: the footer is fresh against the log's run then.
        if (live != null && context.kind == AgentKind.CODEX && polls > 0 && !codexFooterAsked && live.status.acceptsPrompt) {
            // Opened on a running Codex: its footer names the model as Codex does.
            refreshCodexFooter()
        }
        if (live == null || context.kind != AgentKind.CLAUDE || live.status == HerdrAgentStatus.BLOCKED) return@LaunchedEffect
        if (ended || (polls % 2 == 0 && watchesBackground())) readFooter(periodic = true)
    }

    // A Claude Code that came up (opened, continued, restarted) may run in another mode
    // than the log's last record: a resumed one logs its mode only with its next turn.
    // Its footer says.
    LaunchedEffect(agent?.id) {
        val live = agent ?: return@LaunchedEffect
        if (context.kind == AgentKind.CLAUDE && live.status != HerdrAgentStatus.BLOCKED) readFooter(tries = 12)
    }

    // The words for a switch that did not go through.
    fun switchFailure(failure: Throwable, choice: String?): String? = if (context.kind.switchesLive) {
        val name = context.kind.displayName
        when ((failure as? HerdrError)?.code) {
            ClaudeLiveSwitch.MENU_MISSING -> resources.getString(R.string.agent_live_switch_no_menu, name)
            ClaudeLiveSwitch.CHOICE_MISSING -> resources.getString(R.string.agent_live_switch_no_choice, name, choice.orEmpty())
            HerdrError.AGENT_BLOCKED -> resources.getString(R.string.agent_live_switch_when_idle, name)
            HerdrError.INPUT_NOT_EMPTY -> resources.getString(R.string.agent_live_switch_box_not_empty, name)
            else -> failure.message
        }
    } else if (context.kind == AgentKind.CODEX) {
        when ((failure as? HerdrError)?.code) {
            ClaudeLiveSwitch.MENU_MISSING -> resources.getString(R.string.agent_codex_switch_no_menu)
            ClaudeLiveSwitch.CHOICE_MISSING -> resources.getString(R.string.agent_codex_switch_no_choice, choice.orEmpty())
            HerdrError.AGENT_BLOCKED -> resources.getString(R.string.agent_codex_switch_when_idle)
            HerdrError.INPUT_NOT_EMPTY -> resources.getString(R.string.agent_codex_switch_box_not_empty)
            else -> failure.message
        }
    } else when ((failure as? HerdrError)?.code) {
        ClaudeLiveSwitch.MENU_MISSING -> resources.getString(R.string.agent_switch_no_menu)
        ClaudeLiveSwitch.CHOICE_MISSING -> resources.getString(R.string.agent_switch_no_choice, choice.orEmpty())
        ClaudeLiveSwitch.RESTART_FAILED -> resources.getString(R.string.agent_restart_failed)
        HerdrError.AGENT_BLOCKED -> resources.getString(R.string.agent_switch_when_idle)
        HerdrError.INPUT_NOT_EMPTY -> resources.getString(R.string.agent_switch_box_not_empty)
        else -> failure.message
    }

    fun beginSwitch() {
        switching = true
        busy = true
        error = null
        menu = false
        menuLive = null
    }

    fun endSwitch() {
        switching = false
        busy = false
    }

    fun noteSwitch(applied: () -> Unit) {
        applied()
        switchedAt = transcript?.entries?.size ?: 0
        readFooter(tries = 12)
    }

    // Claude Code takes Bypass permissions only at start: it can be ended and
    // started again on the same conversation, as at the desk.
    fun offerBypassRestart() {
        val id = session?.id ?: agent?.sessionId?.lowercase()
        if (id == null) {
            bypassNeedsStart = true
            return
        }
        // A resumed session keeps its last answer's model but not its effort:
        // the model goes on the command line only when it was switched from
        // here since; the effort the menu shows always does. Claude Code's
        // indicator over its box goes at the next answer, and then the log's
        // effort is the session's.
        val options = AgentStartOptions(
            mode = AgentStartOptions.BYPASS_MODE,
            effort = shownEffort()?.takeIf { it in AgentStartOptions.EFFORTS },
            model = switchedModel,
        )
        bypassOffer = id to options
    }

    // Shift+Tab until Claude Code's footer shows `mode`, as at the desk.
    fun switchMode(mode: String) {
        // Asked even when the menu shows it: Claude Code's footer is what counts.
        val live = agent ?: return
        if (busy) return
        beginSwitch()
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { context.remote.switchPermissionMode(live, mode) } }
            endSwitch()
            result.onSuccess { reached ->
                if (reached) noteFooterMode(mode) else if (mode == AgentStartOptions.BYPASS_MODE) offerBypassRestart()
            }.onFailure { error = switchFailure(it, mode) }
            pollNow++
        }
    }

    // Runs a switch through one of Claude Code's pickers; `applied` notes what
    // it set once it is done, after Claude Code's question if it asks one.
    fun runPicker(choice: String, work: () -> ClaudeSwitchOutcome, applied: (String?) -> Unit) {
        beginSwitch()
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { work() } }
            endSwitch()
            result.onSuccess { outcome ->
                when (outcome) {
                    is ClaudeSwitchOutcome.Done -> noteSwitch { applied(outcome.effort) }
                    is ClaudeSwitchOutcome.Question -> switchQuestion = PendingQuestion(outcome.question) { applied(outcome.effort) }
                }
            }.onFailure { error = switchFailure(it, choice) }
            pollNow++
        }
    }

    fun switchModel(alias: String) {
        // Asked even when the menu ticks it: the log knows only the last
        // answer's model, and the picker's tick is what counts.
        val live = agent ?: return
        if (busy) return
        runPicker(alias, { context.remote.switchModel(live, alias) }) { effort ->
            switchedModel = alias
            // The picker sets the model's own default effort along with it.
            switchedEffort = effort
            footer = footer?.copy(effort = null)
        }
    }

    fun switchEffort(level: String) {
        val live = agent ?: return
        if (busy) return
        runPicker(level, { context.remote.switchEffort(live, level) }) { effort -> switchedEffort = effort ?: level }
    }

    // Answers Claude Code's question by the choice's own key; the first goes ahead with the switch.
    fun answerSwitch(pending: PendingQuestion, index: Int) {
        switchQuestion = null
        val live = agent ?: return
        val choice = pending.question.choices.getOrNull(index) ?: return
        beginSwitch()
        scope.launch {
            val failure = withContext(Dispatchers.IO) { runCatching { context.remote.answer(live, choice.key) }.exceptionOrNull() }
            endSwitch()
            if (failure != null) error = switchFailure(failure, null) else if (index == 0) noteSwitch(pending.applied)
            pollNow++
        }
    }

    fun restartInBypass(sessionId: String, options: AgentStartOptions) {
        bypassOffer = null
        val live = agent ?: return
        if (busy) return
        val label = (session?.displayTitle ?: context.kind.displayName).take(24)
        beginSwitch()
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching { context.remote.restart(live, sessionId, options, label) }
            }
            result.onSuccess {
                agent = it
                noteFooterMode(AgentStartOptions.BYPASS_MODE)
            }.onFailure { error = switchFailure(it, null) }
            endSwitch()
            pollNow++
        }
    }

    // ---- A running Codex: its own pickers ----

    // Esc in Codex until its box is back.
    fun closeCodexPickerHere() {
        codexStep = null
        val live = agent ?: return
        beginSwitch()
        scope.launch {
            withContext(Dispatchers.IO) { runCatching { context.remote.closeCodexPicker(live) } }
            endSwitch()
            pollNow++
        }
    }

    // Goes on from a pick: another step of Codex's shows here; back at the box,
    // `applied` notes what was set. A step that comes back to one shown before
    // (Cancel in the Full Access question) is closed, and nothing changes, as at the desk.
    fun followCodex(step: CodexPickStep, shown: List<String>, applied: () -> Unit) {
        when (step) {
            is CodexPickStep.Done -> {
                applied()
                step.footer?.let(::noteCodexFooter)
                pollNow++
            }
            is CodexPickStep.Picker -> if (step.picker.title in shown) {
                closeCodexPickerHere()
            } else {
                codexStep = CodexStep(step.picker, shown + step.picker.title, applied)
            }
        }
    }

    // A row of the step shown: `s` where Codex offers it, else Enter.
    fun pickCodex(step: CodexStep, row: Int) {
        codexStep = null
        val live = agent ?: return
        beginSwitch()
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { context.remote.pickCodexRow(live, step.picker, row) } }
            endSwitch()
            result.onSuccess { followCodex(it, step.shown, step.applied) }.onFailure {
                error = switchFailure(it, step.picker.rows.getOrNull(row)?.label)
                pollNow++
            }
        }
    }

    // Picks `preset` in Codex's `/permissions`, as at the desk. Full Access
    // asks first; that question shows in Codex's words.
    fun switchCodexPermissions(preset: String) {
        val live = agent ?: return
        val label = AgentStartOptions.codexPresetLabel(preset) ?: return
        if (busy) return
        beginSwitch()
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val picker = context.remote.openCodexPicker(live, "/permissions")
                    val row = picker.indexOf(label) ?: run {
                        runCatching { context.remote.closeCodexPicker(live) }
                        throw HerdrError(ClaudeLiveSwitch.CHOICE_MISSING, "Codex's menu has no \"$label\"")
                    }
                    if (picker.rows[row].isCurrent) {
                        context.remote.closeCodexPicker(live)
                        picker.title to CodexPickStep.Done(null)
                    } else {
                        picker.title to context.remote.pickCodexRow(live, picker, row)
                    }
                }
            }
            endSwitch()
            result.onSuccess { (title, step) ->
                followCodex(step, listOf(title)) {
                    switchedPreset = preset
                    switchedPresetRun = transcript?.run
                }
            }.onFailure {
                error = switchFailure(it, label)
                pollNow++
            }
        }
    }

    // Codex's `/model`: its steps (the models, a model's reasoning levels,
    // "More reasoning…") show one after another in Codex's words. Back at the
    // box, the footer says what the session runs.
    fun openCodexModelPicker() {
        val live = agent ?: return
        if (busy) return
        beginSwitch()
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { context.remote.openCodexPicker(live, "/model") } }
            endSwitch()
            result.onSuccess { picker -> codexStep = CodexStep(picker, listOf(picker.title)) {} }
                .onFailure { error = switchFailure(it, null) }
        }
    }

    // Shift+Tab, as at the desk: Codex cycles Default and Plan.
    fun setCodexPlanHere(on: Boolean) {
        val live = agent ?: return
        if (busy) return
        beginSwitch()
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { context.remote.setCodexPlan(live, on) } }
            endSwitch()
            result.onSuccess(::noteCodexFooter).onFailure { error = switchFailure(it, null) }
            pollNow++
        }
    }

    // ---- A running Grok Build or Antigravity CLI: its own keys and pickers ----

    // Runs `go` once the person agreed that the agent saves the switch in
    // `file`, as it does when switched at the desk. Asked once a screen and
    // file; nothing to ask without a file.
    fun confirmSaves(file: String?, keys: String, go: () -> Unit) {
        if (file == null || file in liveSavesAgreed) return go()
        savesQuestion = SavesQuestion(file, keys, go)
    }

    // Shift+Tab until the screen shows `mode`, as at the desk; `title` names it.
    fun switchLiveMode(mode: String, title: String) {
        if (agent == null || busy) return
        confirmSaves(context.kind.liveModeSaves(liveLook?.mode, mode), "Shift+Tab") {
            val live = agent ?: return@confirmSaves
            if (busy) return@confirmSaves
            beginSwitch()
            scope.launch {
                val result = withContext(Dispatchers.IO) { runCatching { context.remote.setLiveMode(live, mode) } }
                endSwitch()
                result.onSuccess { liveLook = it }.onFailure {
                    error = switchFailure(it, title)
                    refreshLiveLook(tries = 6)
                }
                pollNow++
            }
        }
    }

    fun closeLivePickerHere() {
        liveStep = null
        val live = agent ?: return
        beginSwitch()
        scope.launch {
            withContext(Dispatchers.IO) { runCatching { context.remote.closeLivePicker(live) } }
            endSwitch()
            pollNow++
        }
    }

    // The agent's `/model` or `/effort`: its steps show one after another in
    // its words, picked as at the desk.
    fun openLivePickerHere(choice: AgentLiveChoice) {
        if (agent == null || busy) return
        val keys = if (choice == AgentLiveChoice.EFFORT) "/effort" else "/model"
        confirmSaves(context.kind.liveSwitchSaves(AgentLiveSwitch.MODEL), keys) {
            val live = agent ?: return@confirmSaves
            if (busy) return@confirmSaves
            beginSwitch()
            scope.launch {
                val result = withContext(Dispatchers.IO) { runCatching { context.remote.openLivePicker(live, choice) } }
                endSwitch()
                result.onSuccess { liveStep = it }.onFailure {
                    error = switchFailure(it, null)
                    pollNow++
                }
            }
        }
    }

    fun pickLive(step: AgentLiveStep, row: Int) {
        liveStep = null
        val live = agent ?: return
        beginSwitch()
        scope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { context.remote.pickLiveRow(live, step, row) } }
            endSwitch()
            result.onSuccess { outcome ->
                when (outcome) {
                    is AgentLiveOutcome.Step -> liveStep = outcome.step
                    is AgentLiveOutcome.Done -> {
                        val look = outcome.look
                        if (look != null) liveLook = look else refreshLiveLook(tries = 6)
                        pollNow++
                    }
                }
            }.onFailure {
                error = switchFailure(it, step.rows.getOrNull(row))
                pollNow++
            }
        }
    }

    // ---- Find ----

    // The conversation's rows, as the list shows them: title, the earlier row, rows, sent messages.
    val titleRows = if (transcript?.title != null) 1 else 0
    val headRows = titleRows + (if (earlierState != EarlierState.NONE) 1 else 0)
    val showsTranscript = entries.isNotEmpty() || outgoing.isNotEmpty()

    // The place an item of the list shows text from, for matching it.
    fun placeOfItem(item: Int): TranscriptSearch.Place? {
        if (titleRows == 1 && item == 0) return TranscriptSearch.Place.Title
        val row = item - headRows
        return when {
            row in foldedRows.indices -> when (val folded = foldedRows[row]) {
                is TranscriptFold.Row.Message -> TranscriptSearch.Place.Entry(folded.index)
                is TranscriptFold.Row.Summary -> TranscriptSearch.Place.Entry(folded.index)
                is TranscriptFold.Row.Output -> TranscriptSearch.Place.Entry(folded.index)
                else -> null
            }
            row - foldedRows.size in outgoing.indices -> TranscriptSearch.Place.Outgoing(row - foldedRows.size)
            else -> null
        }
    }

    fun itemOfPlace(place: TranscriptSearch.Place): Int? {
        val count = headRows + foldedRows.size + outgoing.size
        return (0 until count).firstOrNull { placeOfItem(it) == place }
    }

    // Where Find's matches start in a long output's whole text; null for an entry that is not one.
    fun outputMatchStarts(index: Int): List<Int>? {
        val entry = entries.getOrNull(index) ?: return null
        val failed = (entry.kind as? SessionTranscript.Entry.Kind.ToolResult)?.failed ?: return null
        if (findQuery.isEmpty() || !ToolOutput.folds(entry.text, failed)) return null
        return TranscriptSearch.ranges(findQuery, entry.text).map { it.first }
    }

    // The item that shows a match: of a long output, the stretch it is in.
    fun itemOfMatch(match: TranscriptSearch.Match): Int? {
        val index = (match.place as? TranscriptSearch.Place.Entry)?.index ?: return itemOfPlace(match.place)
        val starts = outputMatchStarts(index) ?: return itemOfPlace(match.place)
        val row = foldedRows.indexOfFirst {
            it is TranscriptFold.Row.Output && it.index == index && ToolOutput.occurrenceIn(it.part, starts, match.occurrence) != null
        }
        return if (row >= 0) row + headRows else itemOfPlace(match.place)
    }

    // The place of the row in the middle of the screen; null at the end, where Find starts at the newest.
    fun placeOnScreen(): TranscriptSearch.Place? {
        if (!listState.canScrollForward) return null
        val info = listState.layoutInfo
        // The middle of what the bar and the message box leave in sight.
        val middle = (info.viewportSize.height - info.beforeContentPadding - info.afterContentPadding) / 2
        val item = info.visibleItemsInfo.firstOrNull { it.offset <= middle && it.offset + it.size > middle }
            ?: info.visibleItemsInfo.lastOrNull() ?: return null
        for (index in item.index downTo 0) placeOfItem(index)?.let { return it }
        return null
    }

    // Opens what folds the match away, then scrolls to it.
    fun reveal(match: TranscriptSearch.Match) {
        val index = (match.place as? TranscriptSearch.Place.Entry)?.index
        if (index != null) {
            var opens: Int? = null
            for (row in foldedRows) {
                if (row is TranscriptFold.Row.Tools && !row.expanded && index in row.start until row.start + row.entries.size) opens = row.start
                if (row is TranscriptFold.Row.Compaction && row.index == index && row.summary.isNotEmpty() && !row.expanded) opens = index
            }
            opens?.let { expandedRuns = expandedRuns + it }
            // A long output opens in full, wherever in it the match is.
            if (outputMatchStarts(index) != null) openOutputs = openOutputs + index
            // So does a tool call's input, for a match past its folded line.
            val entry = entries.getOrNull(index)
            if (entry != null && entry.kind is SessionTranscript.Entry.Kind.Tool && index !in openInputs) {
                val folded = TranscriptSearch.text(entry.copy(text = SessionTranscriptScanner.oneLine(entry.text)))
                if (TranscriptSearch.ranges(findQuery, folded).size <= match.occurrence) openInputs = openInputs + index
            }
        }
        matchRect = null
        findReveal++
    }

    // The first row of the conversation on screen, and how far below the top of
    // the content (under the floating bar) it starts.
    fun contentAnchor(): Pair<String, Int>? {
        val info = listState.layoutInfo
        val item = info.visibleItemsInfo.firstOrNull { (it.key as? String)?.let { key -> key != "title" && key != "earlier" } == true }
            ?: return null
        return (item.key as String) to item.offset
    }

    // Reads the stretch of the log before what is shown; for Find ([matching]),
    // back to the newest earlier line that holds the words, in one read.
    // [done] says whether anything was read.
    fun loadEarlier(matching: String? = null, done: ((Boolean) -> Unit)? = null) {
        if (loadingEarlier && done != null) {
            // A read for scrolling is under way: Find goes once it ends.
            earlierWaiters += { loadEarlier(matching, done) }
            return
        }
        if (loadingEarlier || !reader.hasEarlier) {
            done?.invoke(false)
            return
        }
        loadingEarlier = true
        earlierState = EarlierState.LOADING
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val run = AgentLogReader.Runner { context.remote.runPacked(it) }
                    if (matching != null) reader.readEarlier(run, matching) else reader.readEarlier(run)
                }
            }
            loadingEarlier = false
            val earlier = result.getOrNull()
            lastEarlierEntries.set(0)
            when {
                result.isFailure -> earlierState = EarlierState.FAILED
                // Find found nothing further back; the log may still go back.
                earlier == null -> earlierState = if (reader.hasEarlier) EarlierState.AVAILABLE else EarlierState.NONE
                else -> {
                    earlierState = if (reader.hasEarlier) EarlierState.AVAILABLE else EarlierState.NONE
                    val read = earlier.transcript
                    if (read != null && earlier.version > shownVersion) {
                        // What points into the conversation moves down with it.
                        val moved = earlier.entries
                        lastEarlierEntries.set(moved)
                        if (!followsEnd) restoreAnchor = contentAnchor()
                        outbox = outbox.shifted(earlier.userMessages)
                        takenBack = takenBack?.let { it.copy(index = it.index + moved) }
                        switchedAt = switchedAt?.let { it + moved }
                        commandOutputs = commandOutputs.map { it.copy(after = it.after + moved) }
                        expandedRuns = expandedRuns.map { it + moved }.toSet()
                        openOutputs = openOutputs.map { it + moved }.toSet()
                        openInputs = openInputs.map { it + moved }.toSet()
                        findMatches = findMatches.map { match ->
                            val place = match.place as? TranscriptSearch.Place.Entry ?: return@map match
                            match.copy(place = TranscriptSearch.Place.Entry(place.index + moved))
                        }
                        matchRect = null
                        keyBase += moved
                        shownVersion = earlier.version
                        transcript = read
                    }
                }
            }
            done?.invoke(earlier != null)
            val waiting = earlierWaiters.toList()
            earlierWaiters.clear()
            waiting.forEach { it() }
        }
    }

    // Finds what the field holds and shows the match nearest what is on screen.
    // Only the log's end was read: with no match, Find reads further back.
    fun runFind() {
        findQuery = findField.text.trim()
        findMatches = TranscriptSearch.matches(findQuery, transcript?.title, entries, outgoing.map { it.text })
        findCurrent = TranscriptSearch.startIndex(findMatches, placeOnScreen())
        findCurrent?.let { reveal(findMatches[it]) }
        if (findMatches.isEmpty() && findQuery.isNotEmpty() && reader.hasEarlier && !findingEarlier) {
            findingEarlier = true
            val query = findQuery
            loadEarlier(query) { read -> findingEarlier = false; findAfterEarlier = FindAfterEarlier(false, 0, read, query, ++findTick) }
        }
    }

    // The next match (1) or the one before (-1), round the ends. Up from the
    // oldest match read so far, the log is read further back first.
    fun stepFind(delta: Int) {
        val current = findCurrent ?: return
        if (findMatches.isEmpty()) return
        if (delta < 0 && current == 0 && reader.hasEarlier) {
            if (findingEarlier) return
            findingEarlier = true
            val query = findQuery
            val before = findMatches.size
            loadEarlier(query) { read -> findingEarlier = false; findAfterEarlier = FindAfterEarlier(true, before, read, query, ++findTick) }
            return
        }
        findCurrent = TranscriptSearch.step(current, delta, findMatches.size)
        findCurrent?.let { reveal(findMatches[it]) }
    }

    // An earlier stretch came in for Find: show the match it holds, or read on.
    LaunchedEffect(findAfterEarlier) {
        val job = findAfterEarlier ?: return@LaunchedEffect
        findAfterEarlier = null
        // Closed, or another search typed meanwhile.
        if (!finding || findQuery != job.query) return@LaunchedEffect
        val current = findCurrent?.let { findMatches.getOrNull(it) }
        val matches = TranscriptSearch.matches(findQuery, transcript?.title, entries, outgoing.map { it.text })
        findMatches = matches
        findCurrent = current?.let { matches.indexOf(it).takeIf { at -> at >= 0 } }
        val step: (Int) -> Unit = { delta ->
            findCurrent?.let { at ->
                findCurrent = TranscriptSearch.step(at, delta, matches.size)
                findCurrent?.let { reveal(matches[it]) }
            }
        }
        when {
            matches.size > job.before && job.stepping -> step(-1)
            matches.size > job.before -> {
                findCurrent = TranscriptSearch.startIndex(matches, placeOnScreen())
                findCurrent?.let { reveal(matches[it]) }
            }
            job.read && reader.hasEarlier -> {
                findingEarlier = true
                loadEarlier(job.query) { read -> findingEarlier = false; findAfterEarlier = job.copy(read = read, tick = ++findTick) }
            }
            // The log begins here: round to the newest match, as Find does.
            job.stepping -> step(-1)
        }
    }

    // [focus] false: the bar shows without the keyboard (a session opened from a search).
    fun startFind(focus: Boolean = true) {
        if (!showsTranscript) return
        menu = false
        finding = true
        findField = findField.copy(selection = TextRange(0, findField.text.length))
        if (focus) findFocus++
        if (findField.text.isNotBlank()) runFind()
    }

    // Closes Find: the marks go, opened runs stay open.
    fun endFind() {
        if (!finding) return
        finding = false
        findingEarlier = false
        findQuery = ""
        findMatches = emptyList()
        findCurrent = null
        matchRect = null
        focusManager.clearFocus()
    }

    // Return goes on up the conversation, to older matches.
    fun findReturn() {
        if (findCurrent == null || findQuery != findField.text.trim()) runFind() else stepFind(-1)
    }

    // The session was opened from a search: Find runs on its words once the conversation shows.
    LaunchedEffect(showsTranscript) {
        val query = findOnOpen ?: return@LaunchedEffect
        if (!showsTranscript) return@LaunchedEffect
        findOnOpen = null
        findField = TextFieldValue(query)
        startFind(focus = false)
    }

    // A row's key: its place counted from the first reading, which earlier
    // stretches read in above do not change.
    fun rowKey(row: TranscriptFold.Row): String = when (row) {
        is TranscriptFold.Row.Message -> "e${row.index - keyBase}"
        is TranscriptFold.Row.Tools -> "t${row.start - keyBase}"
        is TranscriptFold.Row.Compaction -> "c${row.index - keyBase}"
        is TranscriptFold.Row.Summary -> "s${row.index - keyBase}"
        is TranscriptFold.Row.OutputHead -> "h${row.index - keyBase}"
        is TranscriptFold.Row.Output -> if (row.folded) "f${row.index - keyBase}" else "p${row.index - keyBase}_${row.part.start}"
    }

    // Earlier entries came in above: the reader stays on the row they were
    // reading, at the same height, and the earlier row moves up out of view.
    LaunchedEffect(restoreAnchor) {
        val (key, offset) = restoreAnchor ?: return@LaunchedEffect
        restoreAnchor = null
        val at = foldedRows.indexOfFirst { rowKey(it) == key }.takeIf { it >= 0 }?.let { it + headRows }
            ?: outgoing.indexOfFirst { "o${it.id}" == key }.takeIf { it >= 0 }?.let { headRows + foldedRows.size + it }
            ?: return@LaunchedEffect
        if (offset >= 0) {
            listState.scrollToItem(at)
            if (offset > 0) listState.scrollBy(-offset.toFloat())
        } else {
            listState.scrollToItem(at, -offset)
        }
    }

    // ---- Jumps ----

    // The person's nearest message above what shows: the last row of theirs that
    // starts above the top of the open part, under the floating bar. An item's
    // offset counts from there.
    fun mineAbove(): Int? {
        val visible = listState.layoutInfo.visibleItemsInfo
        if (visible.isEmpty()) return null
        // The first item that starts at or below the top; theirs before it are above.
        // An item a jump left at the top (offset 0) is not above: only one that starts higher.
        val firstBelow = visible.firstOrNull { it.offset >= -4 }?.index ?: (visible.last().index + 1)
        for (item in minOf(firstBelow, headRows + foldedRows.size) - 1 downTo headRows) {
            val row = foldedRows[item - headRows]
            if (row is TranscriptFold.Row.Message && row.entry.kind == SessionTranscript.Entry.Kind.User) return item
        }
        return null
    }

    val hasMineAbove by remember(foldedRows, headRows) { derivedStateOf { mineAbove() != null } }
    val jumpDistance = with(LocalDensity.current) { 120.dp.roundToPx() }
    // The jump to the end shows once the reader left it and is more than a little way up.
    val farFromEnd by remember(jumpDistance) {
        derivedStateOf {
            val info = listState.layoutInfo
            val last = info.visibleItemsInfo.lastOrNull()
            when {
                last == null -> false
                last.index < info.totalItemsCount - 1 -> true
                else -> last.offset + last.size - (info.viewportEndOffset - info.afterContentPadding) >= jumpDistance
            }
        }
    }
    // The button to the person's previous message sits in the top bar before More
    // whenever the conversation has rows: a button that is always there lives in a
    // bar that is always there and covers none of the words. With nowhere to go it
    // turns off rather than leaving, so the title does not move.
    val offersMine = showsTranscript && (entries.isNotEmpty() || earlierState != EarlierState.NONE)
    val mineEnabled = seekingMine || earlierState != EarlierState.NONE || hasMineAbove
    // Only a jump the reader scrolled for floats over the words.
    val showsJump = showsTranscript && !followsEnd && farFromEnd

    fun jumpToEnd() {
        // A later tap stands over a read still looking for their message.
        seekingMine = false
        followsEnd = true
        scope.launch {
            val count = listState.layoutInfo.totalItemsCount
            if (count > 0) listState.scrollToItem(count - 1)
        }
    }

    fun seekMine(reads: Int) {
        loadEarlier { _ ->
            if (seekingMine) mineRead = MineRead(lastEarlierEntries.get(), reads, ++mineTick)
        }
    }

    // Their nearest message above what shows comes to the top. With none in what
    // was read, earlier stretches are read first, a few at most; then the top of
    // what was read shows, where the conversation begins or the earlier row says
    // why it stopped.
    fun previousMine() {
        if (seekingMine) return
        val item = mineAbove()
        if (item != null) {
            followsEnd = false
            scope.launch {
                listState.scrollToItem(item)
                // A message in the last screen can't come to the top: the end, followed.
                followsEnd = !listState.canScrollForward
            }
            return
        }
        if (earlierState == EarlierState.NONE) return
        seekingMine = true
        seekMine(1)
    }

    // A read for that button ended. The entries it read in front are all above
    // what shows, and the reader's place is kept first.
    LaunchedEffect(mineRead) {
        val read = mineRead ?: return@LaunchedEffect
        if (!seekingMine) return@LaunchedEffect
        snapshotFlow { restoreAnchor }.first { it == null }
        val row = foldedRows.indexOfLast {
            it is TranscriptFold.Row.Message && it.entry.kind == SessionTranscript.Entry.Kind.User && it.index < read.moved
        }
        if (row < 0 && read.moved > 0 && reader.hasEarlier && read.reads < MINE_READS) {
            seekMine(read.reads + 1)
            return@LaunchedEffect
        }
        seekingMine = false
        followsEnd = false
        listState.scrollToItem(if (row >= 0) headRows + row else 0)
        if (row >= 0) followsEnd = !listState.canScrollForward
    }

    // Read on when the reader is within a screen of the top, as a chat app
    // loads history. The row merely drawn is not enough: the list starts at its
    // top for a moment before it goes to the end, and a reload draws it at the
    // old offset until the reader's place is restored. The position must hold
    // for a moment first.
    val latestLoadEarlier by rememberUpdatedState<() -> Unit> { loadEarlier() }
    LaunchedEffect(listState) {
        snapshotFlow {
            val info = listState.layoutInfo
            val earlierRow = info.visibleItemsInfo.firstOrNull { it.key == "earlier" }
            earlierState == EarlierState.AVAILABLE && restoreAnchor == null && !loadingEarlier &&
                earlierRow != null && earlierRow.offset + earlierRow.size > info.viewportStartOffset &&
                earlierRow.offset < info.viewportEndOffset
        }.collectLatest { near ->
            if (!near) return@collectLatest
            delay(350)
            latestLoadEarlier()
        }
    }

    val latestRunFind by rememberUpdatedState<() -> Unit> { runFind() }
    // A long session is searched once the typing pauses.
    LaunchedEffect(findField.text, finding) {
        if (!finding) return@LaunchedEffect
        delay(250)
        if (findField.text.trim() != findQuery) latestRunFind()
    }
    LaunchedEffect(findFocus) {
        if (findFocus > 0) runCatching { findFocusRequester.requestFocus() }
    }
    // The log grew while Find is open: the same match stays current.
    LaunchedEffect(entries.size, outgoing.size, transcript?.title) {
        if (!finding || findQuery.isEmpty()) return@LaunchedEffect
        val current = findCurrent?.let { findMatches.getOrNull(it) }
        findMatches = TranscriptSearch.matches(findQuery, transcript?.title, entries, outgoing.map { it.text })
        findCurrent = current?.let { findMatches.indexOf(it).takeIf { at -> at >= 0 } } ?: findMatches.lastIndex.takeIf { it >= 0 }
    }
    // The match shown comes into view: its row in the middle, then, in a long
    // answer, the match itself.
    LaunchedEffect(findReveal) {
        if (findReveal == 0) return@LaunchedEffect
        val match = findCurrent?.let { findMatches.getOrNull(it) } ?: return@LaunchedEffect
        val item = itemOfMatch(match) ?: return@LaunchedEffect
        // Find moved the reader to a match: they stay there, after Close too, until they scroll to the end.
        followsEnd = false
        listState.scrollToItem(item)
        val info = listState.layoutInfo
        // What the floating bar and message box leave in sight.
        val viewport = info.viewportSize.height - info.beforeContentPadding - info.afterContentPadding
        info.visibleItemsInfo.firstOrNull { it.index == item }?.let { shown ->
            if (shown.size < viewport) listState.scrollBy(-(viewport - shown.size) / 2f)
        }
        val rect = withTimeoutOrNull(1_000) { snapshotFlow { matchRect }.first { it?.first == match } }?.second ?: return@LaunchedEffect
        // Clear of the bar and the box too, which the list's own reach includes.
        val above = 60f + listState.layoutInfo.beforeContentPadding
        val below = 60f + listState.layoutInfo.afterContentPadding
        runCatching { matchRequester.bringIntoView(Rect(rect.left, rect.top - above, rect.right, rect.bottom + below)) }
    }

    // What Find marks in the row that shows `place`.
    fun rowFind(place: TranscriptSearch.Place): RowFind? {
        if (findQuery.isEmpty()) return null
        val current = findCurrent?.let { findMatches.getOrNull(it) }?.takeIf { it.place == place } ?: return RowFind(findQuery, null)
        return RowFind(findQuery, current.occurrence, matchRequester) { rect -> matchRect = current to rect }
    }

    // What Find marks in a stretch of a long output: the match shown is
    // counted in the whole output, so its number in the stretch is worked out.
    fun outputFind(row: TranscriptFold.Row.Output): RowFind? {
        if (findQuery.isEmpty()) return null
        val current = findCurrent?.let { findMatches.getOrNull(it) }
            ?.takeIf { it.place == TranscriptSearch.Place.Entry(row.index) } ?: return RowFind(findQuery, null)
        val starts = outputMatchStarts(row.index) ?: return RowFind(findQuery, null)
        val occurrence = ToolOutput.occurrenceIn(row.part, starts, current.occurrence) ?: return RowFind(findQuery, null)
        return RowFind(findQuery, occurrence, matchRequester) { rect -> matchRect = current to rect }
    }

    val title = session?.displayTitle ?: agent?.sessionTitle ?: context.kind.displayName
    val run = transcript?.run
    // The model and effort the latest answer ran at, as the log says, or as a
    // switch from here set them since; and the permission mode.
    // For Codex, the model as its footer names it, and Plan mode before the
    // permissions: the line is cut at its end.
    val subtitle = (
        if (context.kind == AgentKind.CODEX) {
            listOfNotNull(
                codexModelName(),
                codexEffort()?.let { stringResource(R.string.agent_effort_value, effortTitle(it)) },
                if (codexFooter?.plan == true) stringResource(R.string.agent_mode_plan) else null,
            )
        } else if (context.kind.switchesLive) {
            // As the screen names them: "Grok 4.7", "Gemini 4 Neon".
            listOfNotNull(
                liveLook?.model,
                liveLook?.effort?.let { stringResource(R.string.agent_effort_value, effortTitle(it)) },
            )
        } else {
            listOfNotNull(
                switchedModel?.let { AgentSettingsCopy.modelTitle(it) } ?: run?.model?.let(AgentModelName::display),
                (switchedEffort ?: run?.effort)?.let { stringResource(R.string.agent_effort_value, effortTitle(it)) },
            )
        } + listOfNotNull(shownMode()?.takeIf { AgentStartOptions.appliesTo(context.kind) }?.let { modeTitle(it) })
    ).takeIf { it.isNotEmpty() }?.joinToString(" · ")
    val status = agent?.status
    // While the agent works, the transcript ends in a line saying so and for
    // how long, as Claude Code's own does. Timed from the latest message.
    val working = status == HerdrAgentStatus.WORKING
    var now by remember { mutableStateOf(System.currentTimeMillis()) }
    LaunchedEffect(working) {
        while (working) {
            now = System.currentTimeMillis()
            delay(1_000)
        }
    }
    // A message sent from here a moment ago may not be in the log yet: the
    // turn it starts is timed from it, not from the one before.
    val activityStart = listOfNotNull(run?.promptAtMillis ?: openedAt.takeIf { startedWith != null }, lastSentAt).maxOrNull()
    val elapsed = activityStart?.let { now - it }?.takeIf { it > -60_000 && it < 24 * 3600_000L }?.coerceAtLeast(0)
    // Claude Code's own line, as the terminal shows it, ticking on from when
    // it was read; read again every poll while it works.
    val shownWorking = screenWorking?.takeIf { now - it.second < 15_000 }
    val activity = if (!working) {
        null
    } else if (shownWorking != null) {
        val (line, readAt) = shownWorking
        // What the terminal draws under a call still running shows with it.
        val endsInCall = transcript?.entries?.lastOrNull()?.kind is SessionTranscript.Entry.Kind.Tool
        Activity(
            line.verb, line.parenthetical(((now - readAt) / 1000).toInt()), separator = " ", notes = line.notes,
            progress = if (endsInCall) line.progress else emptyList(),
            // Every step the terminal draws over its line, as long as it draws it: a call that
            // has come back stays there until something follows it, as at the desk.
            steps = line.steps, spinner = context.kind,
        )
    } else {
        Activity(stringResource(R.string.agent_working), elapsed?.let(::elapsedWords), spinner = context.kind)
    }
    // TalkBack hears each change of state; the screen shows it by what it offers.
    val view = androidx.compose.ui.platform.LocalView.current
    val statusWords = status?.let { statusLabel(it).first }
    var announced by remember { mutableStateOf(status) }
    LaunchedEffect(status) {
        if (status != announced && announced != null && statusWords != null) view.announceForAccessibility(statusWords)
        announced = status
    }
    // Claude Code's side-question panel takes its box's place, as a dialog does; its
    // card takes the field's place the same way.
    val side = sideQuestion?.takeIf { agent != null }
    val blocked = status == HerdrAgentStatus.BLOCKED || side != null
    val cardText = side?.text ?: dialogText
    val canContinue = agent == null && session?.cwd != null && context.canStart
    val resumes = resumesOnSend()

    // The hook state is read the first time it could matter: a bare screen of a running agent.
    val bareScreen = transcript?.entries.isNullOrEmpty() && screenText.isNotEmpty() && agent != null
    LaunchedEffect(bareScreen) {
        // herdr-core and Rex have no hooks to ask about.
        if (bareScreen && !integrationChecked && agent?.knownByProcess != true) {
            integration = withContext(Dispatchers.IO) {
                runCatching { context.remote.integrationState(context.kind) }.getOrNull()
            }
            integrationChecked = true
        }
    }

    if (askingLink) {
        // The whole conversation needs Herdr's hook, which changes the agent's own
        // settings on the server. Nothing is written before the person has read what
        // changes and said yes.
        AlertDialog(
            onDismissRequest = { askingLink = false },
            // Dialogs are windows of their own: their tags need this again.
            modifier = Modifier.semantics { testTagsAsResourceId = true },
            title = { Text(stringResource(R.string.agent_link_ask_title, context.kind.displayName)) },
            text = {
                Text(
                    stringResource(
                        if (context.kind == AgentKind.CODEX) R.string.agent_link_ask_codex else R.string.agent_link_ask_claude,
                        context.hostName,
                    ),
                    modifier = Modifier.verticalScroll(rememberScrollState()).testTag("xfiles_agent_link_ask"),
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        askingLink = false
                        installingLink = true
                        scope.launch {
                            val failure = withContext(Dispatchers.IO) {
                                runCatching { context.remote.installIntegration(context.kind) }.exceptionOrNull()
                            }
                            installingLink = false
                            if (failure == null) {
                                integration = HerdrIntegrationState.CURRENT
                                linkDone = true
                            } else {
                                error = failure.message
                            }
                        }
                    },
                    modifier = Modifier.testTag("xfiles_agent_link_install"),
                ) { Text(stringResource(R.string.agent_install)) }
            },
            dismissButton = {
                TextButton(onClick = { askingLink = false }, modifier = Modifier.testTag("xfiles_agent_link_cancel")) {
                    Text(stringResource(R.string.agent_cancel))
                }
            },
        )
    }
    if (linkDone) {
        AlertDialog(
            onDismissRequest = { linkDone = false },
            modifier = Modifier.semantics { testTagsAsResourceId = true },
            text = { Text(stringResource(R.string.agent_link_done), modifier = Modifier.testTag("xfiles_agent_link_done")) },
            confirmButton = { TextButton(onClick = { linkDone = false }) { Text(stringResource(R.string.agent_ok)) } },
        )
    }
    continueAfter?.let { lastWrite ->
        val now = System.currentTimeMillis()
        // A server clock a little ahead must not read "in 2 minutes".
        val ago = DateUtils.getRelativeTimeSpanString(minOf(lastWrite, now - 1_000), now, DateUtils.SECOND_IN_MILLIS).toString()
        AlertDialog(
            onDismissRequest = { continueAfter = null },
            modifier = Modifier.semantics { testTagsAsResourceId = true },
            title = { Text(stringResource(R.string.agent_continue_recent_title)) },
            text = {
                Text(
                    stringResource(R.string.agent_continue_recent_body, ago, context.kind.displayName),
                    modifier = Modifier.testTag("xfiles_agent_continue_recent"),
                )
            },
            confirmButton = {
                TextButton(
                    onClick = { continueAfter = null; startContinuing() },
                    modifier = Modifier.testTag("xfiles_agent_continue_here"),
                ) { Text(stringResource(R.string.agent_continue_here)) }
            },
            dismissButton = {
                TextButton(onClick = { continueAfter = null }, modifier = Modifier.testTag("xfiles_agent_continue_cancel")) {
                    Text(stringResource(R.string.agent_cancel))
                }
            },
        )
    }

    switchQuestion?.let { pending ->
        AgentSwitchQuestionDialog(pending.question) { index -> answerSwitch(pending, index) }
    }
    codexStep?.let { step ->
        AgentCodexStepDialog(step.picker, onPick = { row -> pickCodex(step, row) }, onCancel = ::closeCodexPickerHere)
    }
    liveStep?.let { step ->
        AgentLiveStepDialog(step, onPick = { row -> pickLive(step, row) }, onCancel = ::closeLivePickerHere)
    }
    savesQuestion?.let { question ->
        AgentSwitchSavesDialog(
            kind = context.kind,
            file = question.file,
            keys = question.keys,
            hostName = context.hostName,
            onGo = {
                savesQuestion = null
                liveSavesAgreed = liveSavesAgreed + question.file
                question.go()
            },
            onCancel = { savesQuestion = null },
        )
    }
    bypassOffer?.let { (sessionId, options) ->
        val command = (listOf(AgentKind.CLAUDE.binaryName) + HerdrCLI.agentArguments(AgentKind.CLAUDE, sessionId, options))
            .joinToString(" ")
        AgentBypassRestartDialog(
            hostName = context.hostName,
            command = command,
            onRestart = { restartInBypass(sessionId, options) },
            onCancel = { bypassOffer = null },
        )
    }
    if (bypassNeedsStart) AgentBypassNeedsStartDialog { bypassNeedsStart = false }
    BackHandler(enabled = finding) { endFind() }

    // The list follows the word the cursor is in, while the box has the focus.
    val hardKeyboard = hasHardKeyboard()
    LaunchedEffect(field.text, field.selection, fieldFocused) {
        if (fieldFocused) completion.follow(field, agent?.cwd ?: session?.cwd, hardKeyboard) else completion.close()
    }
    // Claude Code suggests a next message once its turn ends; it goes once the agent works again.
    val idleAgent = agent?.takeIf { it.status.acceptsPrompt }
    LaunchedEffect(idleAgent?.id, idleAgent != null) {
        val idle = idleAgent
        if (idle == null) completion.dropSuggestion() else completion.lookForSuggestion(idle)
    }
    fun takeCompletion(index: Int, byEnter: Boolean) {
        val (value, sends) = completion.take(message, index, byEnter) ?: return
        setField(value)
        if (sends) send()
    }
    fun takeSuggestion() {
        val text = completion.suggestion ?: return
        setField(TextFieldValue(text, TextRange(text.length)))
    }

    // Whether the floating box under the conversation has anything to hold:
    // an error, a question, Find, the message field, or Continue.
    val composerShows = error != null || blocked || finding || agent != null || resumes || canContinue

    AgentFloatingScaffold(
        // It opens at the end of the conversation, already under the bar.
        scrollableState = listState,
        modifier = Modifier.onPreviewKeyEvent { event ->
            // Find with a keyboard, as in a browser.
            if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            when {
                event.isCtrlPressed && event.key == Key.F -> { startFind(); true }
                finding && event.isCtrlPressed && event.key == Key.G -> { stepFind(if (event.isShiftPressed) -1 else 1); true }
                finding && event.key == Key.Escape -> { endFind(); true }
                else -> false
            }
        },
        topBar = { scrollBehavior -> FloatingTopAppBar(
            scrollBehavior = scrollBehavior,
            title = {
                val live = agent
                if (live == null) {
                    Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.testTag("xfiles_agent_session_title"))
                } else {
                    // While it runs, a tap on the title shows what its terminal shows
                    // around the input box (a status line, the footer, notices).
                    TerminalStatusTitle(title, live, context.kind, context.remote)
                }
            },
            subtitle = {
                subtitle?.let {
                    Text(
                        it,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.testTag("xfiles_agent_session_subtitle"),
                    )
                }
            },
            navigationIcon = { AgentBackButton(onBack) },
            actions = {
                // Permissions, Model and Effort of the running session, as at the desk.
                val liveControls = agent != null && context.kind == AgentKind.CLAUDE
                // For Codex: its own presets, Model and Effort, and Plan mode.
                val codexControls = agent != null && context.kind == AgentKind.CODEX
                // For Grok Build and the Antigravity CLI: Shift+Tab's modes, their own pickers.
                val agentLiveControls = agent != null && context.kind.switchesLive
                if (offersMine) {
                    JumpButton(
                        stringResource(R.string.agent_jump_to_your_message), PreviousMessageIcon,
                        busy = seekingMine,
                        enabled = mineEnabled,
                        colors = IconButtonDefaults.iconButtonColors(),
                        modifier = Modifier.testTag("xfiles_agent_jump_to_your_message"),
                        onClick = ::previousMine,
                    )
                }
                if (switching) {
                    // The switch's spinner, in the button that started it.
                    val label = stringResource(R.string.agent_switching)
                    Box(
                        Modifier.size(48.dp).testTag("xfiles_agent_switching").clearAndSetSemantics { contentDescription = label },
                        contentAlignment = Alignment.Center,
                    ) { LoadingIndicator(Modifier.size(SmallIndicator)) }
                } else {
                    TooltipIconButton(
                        stringResource(R.string.agent_more),
                        Icons.Outlined.MoreVert,
                        modifier = Modifier.testTag("xfiles_agent_session_more"),
                    ) {
                        menu = true
                        // The footer's mode is on Claude Code's screen, not in the log: read it as the menu opens.
                        if (liveControls) readFooter()
                        // Codex's footer names its model, effort and Plan mode.
                        if (codexControls) refreshCodexFooter()
                        // Grok's box edge and the Antigravity CLI's footer name what they run.
                        if (agentLiveControls) refreshLiveLook()
                    }
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false; menuChoice = null; menuLive = null }) {
                    val choice = menuChoice
                    val live = menuLive
                    val liveAgent = agent
                    if (live != null && liveAgent != null && context.kind.switchesLive) {
                        // Grok Build's box, and its mode on it, stay while it works; the
                        // Antigravity CLI's footer then shows its progress instead.
                        val open = if (context.kind == AgentKind.GROK) {
                            liveAgent.status != HerdrAgentStatus.BLOCKED
                        } else {
                            liveAgent.status.acceptsPrompt
                        }
                        AgentLiveModeItems(context.kind, liveLook?.mode, open) { mode, title ->
                            menu = false
                            menuLive = null
                            switchLiveMode(mode, title)
                        }
                    } else if (live != null && liveAgent != null && context.kind == AgentKind.CODEX) {
                        AgentCodexPresetItems(current = shownMode(), idle = liveAgent.status.acceptsPrompt) { preset ->
                            menu = false
                            menuLive = null
                            switchCodexPermissions(preset)
                        }
                    } else if (live != null && liveAgent != null) {
                        AgentLiveChoiceItems(
                            choice = live,
                            current = when (live) {
                                AgentStartChoice.PERMISSIONS -> shownMode()
                                AgentStartChoice.MODEL -> shownModelAlias()
                                AgentStartChoice.EFFORT -> shownEffort()
                            },
                            idle = liveAgent.status.acceptsPrompt,
                            blocked = liveAgent.status == HerdrAgentStatus.BLOCKED,
                        ) { value ->
                            menu = false
                            menuLive = null
                            when (live) {
                                AgentStartChoice.PERMISSIONS -> switchMode(value)
                                AgentStartChoice.MODEL -> switchModel(value)
                                AgentStartChoice.EFFORT -> switchEffort(value)
                            }
                        }
                    } else if (choice != null) {
                        AgentStartChoiceItems(choice, startOptions, context.kind, "xfiles_agent_session_choice", context.codexModels) { picked ->
                            startOptions = picked
                            context.startOptions = picked
                            menu = false
                            menuChoice = null
                        }
                    } else {
                        val openTerminal = context.app.openTerminal
                        // Rex has no command that shows its terminal elsewhere.
                        if (agent?.canOpenTerminal == true && openTerminal != null) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.agent_open_its_terminal)) },
                                onClick = {
                                    menu = false
                                    val live = agent
                                    scope.launch {
                                        if (live != null) withContext(Dispatchers.IO) { runCatching { context.remote.focus(live) } }
                                        // The Herdr session the agent runs in, on its pane; for
                                        // herdr-core, its terminal.
                                        openTerminal(live?.terminalSession)
                                    }
                                },
                            )
                        }
                        session?.takeIf { context.canShowFiles }?.let { known ->
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.agent_show_log)) },
                                onClick = { menu = false; context.showFiles(known.path) },
                            )
                        }
                        if (showsTranscript) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.agent_find)) },
                                onClick = { startFind() },
                                modifier = Modifier.testTag("xfiles_agent_session_find"),
                            )
                        }
                        (session?.cwd ?: agent?.cwd)?.takeIf { context.canShowFiles }?.let { cwd ->
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.agent_show_in_files)) },
                                onClick = { menu = false; context.showFiles(cwd) },
                            )
                        }
                        // How Continue starts the agent, while it is offered.
                        if (canContinue && AgentStartOptions.appliesTo(context.kind)) {
                            HorizontalDivider()
                            // Codex lists its models only once it runs.
                            AgentStartChoice.offered(context.kind, context.codexModels).forEach { option ->
                                StartOptionMenuItem(
                                    option.label(),
                                    option.valueTitle(startOptions, context.kind, context.codexModels),
                                    "xfiles_agent_session_${option.tagName}",
                                ) { menuChoice = option }
                            }
                        } else if (codexControls) {
                            val liveAgent = agent
                            val idle = liveAgent?.status?.acceptsPrompt == true
                            val waiting = stringResource(R.string.agent_codex_switch_idle_only)
                            HorizontalDivider()
                            StartOptionMenuItem(
                                stringResource(R.string.agent_permissions),
                                shownMode()?.let { modeTitle(it) },
                                "xfiles_agent_live_permissions",
                            ) { menuLive = AgentStartChoice.PERMISSIONS }
                            val now = listOfNotNull(codexModelName(), codexEffort()?.let { effortTitle(it) }).joinToString(" · ")
                            DropdownMenuItem(
                                text = {
                                    Column(Modifier.padding(vertical = 6.dp)) {
                                        Text(stringResource(R.string.agent_codex_model_effort))
                                        (if (idle) now.ifEmpty { null } else waiting)?.let {
                                            Text(
                                                it,
                                                style = MaterialTheme.typography.bodySmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                modifier = Modifier.testTag("xfiles_agent_codex_model_effort_value"),
                                            )
                                        }
                                    }
                                },
                                enabled = idle,
                                onClick = {
                                    menu = false
                                    openCodexModelPicker()
                                },
                                modifier = Modifier.testTag("xfiles_agent_codex_model_effort"),
                            )
                            val planOn = codexFooter?.plan ?: false
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.agent_mode_plan)) },
                                trailingIcon = { if (planOn) Icon(Icons.Outlined.Check, contentDescription = null) },
                                enabled = liveAgent?.status != HerdrAgentStatus.BLOCKED,
                                onClick = {
                                    menu = false
                                    setCodexPlanHere(!planOn)
                                },
                                modifier = Modifier.testTag("xfiles_agent_codex_plan"),
                            )
                        } else if (agentLiveControls) {
                            val idle = agent?.status?.acceptsPrompt == true
                            val waiting = stringResource(R.string.agent_live_switch_idle_only, context.kind.displayName)
                            val effortNow = liveLook?.effort?.let { effortTitle(it) }
                            HorizontalDivider()
                            StartOptionMenuItem(
                                stringResource(R.string.agent_permissions),
                                liveLook?.mode?.let { modeTitle(it) },
                                "xfiles_agent_live_permissions",
                            ) { menuLive = AgentStartChoice.PERMISSIONS }
                            val now = listOfNotNull(liveLook?.model, effortNow).joinToString(" · ")
                            LiveActionItem(
                                stringResource(R.string.agent_codex_model_effort),
                                if (idle) now.ifEmpty { null } else waiting,
                                idle,
                                "xfiles_agent_live_model",
                            ) {
                                menu = false
                                openLivePickerHere(AgentLiveChoice.MODEL)
                            }
                            LiveActionItem(
                                stringResource(R.string.agent_effort),
                                if (idle) effortNow else waiting,
                                idle,
                                "xfiles_agent_live_effort",
                            ) {
                                menu = false
                                openLivePickerHere(AgentLiveChoice.EFFORT)
                            }
                        } else if (liveControls) {
                            HorizontalDivider()
                            StartOptionMenuItem(
                                stringResource(R.string.agent_permissions),
                                shownMode()?.let { modeTitle(it) },
                                "xfiles_agent_live_permissions",
                            ) { menuLive = AgentStartChoice.PERMISSIONS }
                            StartOptionMenuItem(
                                stringResource(R.string.agent_model),
                                switchedModel?.let { AgentSettingsCopy.modelTitle(it) } ?: run?.model?.let(AgentModelName::display),
                                "xfiles_agent_live_model",
                            ) { menuLive = AgentStartChoice.MODEL }
                            StartOptionMenuItem(
                                stringResource(R.string.agent_effort),
                                shownEffort()?.let { effortTitle(it) },
                                "xfiles_agent_live_effort",
                            ) { menuLive = AgentStartChoice.EFFORT }
                        }
                    }
                }
            },
        ) },
        bottomBar = {
            // The controls float over the conversation, clear of the gesture bar and of the
            // keyboard; the conversation scrolls under them, and its padding follows their
            // height, whatever they hold. Behind them, as under iOS's floating controls, the
            // conversation fades into the page towards the screen's foot instead of meeting a
            // block of colour.
            val page = MaterialTheme.colorScheme.surface
            // As under iOS's controls the conversation blurs more and more towards the edge,
            // with a light tint, never solid: it stays in sight.
            val behind = rememberBarBackdrop(page, atTop = false)
            // Over the gesture bar the safe area is the whole gap. With none, as over the keyboard
            // (the page is already lifted above it), a gap of its own.
            val density = LocalDensity.current
            val gestureBar = WindowInsets.navigationBars.getBottom(density)
            val keyboard = WindowInsets.ime.getBottom(density)
            val bottomGap = with(density) { maxOf(gestureBar - keyboard, 12.dp.roundToPx()).toDp() }
            val messageShows = (agent != null || resumes) && !blocked && !finding
            val continueShows = canContinue && !resumes && !finding
            Column(
                Modifier
                    .fillMaxWidth()
                    .then(
                        if (composerShows) {
                            Modifier
                                .then(behind)
                                .padding(top = 12.dp)
                        } else {
                            Modifier
                        },
                    )
                    .padding(start = 12.dp, end = 12.dp, bottom = bottomGap),
                verticalArrangement = Arrangement.spacedBy(10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (error != null || blocked || finding) {
                    Surface(
                        modifier = Modifier.widthIn(max = 720.dp).fillMaxWidth(),
                        shape = RoundedCornerShape(28.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                    ) {
                        Column(
                            Modifier.padding(8.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            error?.let {
                                Text(
                                    it,
                                    color = MaterialTheme.colorScheme.error,
                                    style = MaterialTheme.typography.bodySmall,
                                    modifier = Modifier.padding(horizontal = 8.dp),
                                )
                            }
                            if (blocked) {
                                // Claude Code's own dialog in Material's pieces when it sorts into one;
                                // a side question's panel, and any other dialog, as the terminal draws it.
                                val native = if (side == null) dialogLayout else null
                                if (cardText.isNotEmpty() && native != null) {
                                    AgentDialogCard(
                                        layout = native,
                                        summary = cardText,
                                        enabled = !busy && !answerQueued,
                                        onChoice = { sendKeys(native.keys(it)) },
                                    )
                                } else if (cardText.isNotEmpty()) {
                                    // A new question opens where it asks. Read from its start, an
                                    // edit's diff filled the card and its question and choices
                                    // were out of sight. A side question reads from its question down.
                                    val dialogScroll = rememberScrollState()
                                    var dialogTextLayout by remember { mutableStateOf<TextLayoutResult?>(null) }
                                    LaunchedEffect(cardText) {
                                        val layout = snapshotFlow { dialogTextLayout }.filterNotNull().first { it.layoutInput.text.text == cardText }
                                        val line = if (side != null) null else AgentScreenText.questionLine(dialogText)
                                        if (line == null || line == 0) {
                                            dialogScroll.scrollTo(0)
                                        } else {
                                            val offset = dialogText.split("\n").take(line).sumOf { it.length + 1 }
                                            dialogScroll.scrollTo(layout.getLineTop(layout.getLineForOffset(offset)).toInt())
                                        }
                                    }
                                    SelectionContainer {
                                        // The agent's own screen, inset in the box: the lowest tone in
                                        // either theme, so it reads apart from the box around it.
                                        Text(
                                            cardText,
                                            color = MaterialTheme.colorScheme.onSurface,
                                            fontFamily = FontFamily.Monospace,
                                            fontSize = 13.sp,
                                            onTextLayout = { dialogTextLayout = it },
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .heightIn(max = 280.dp)
                                                .background(MaterialTheme.colorScheme.surfaceContainerLowest, RoundedCornerShape(20.dp))
                                                .verticalScroll(dialogScroll)
                                                .padding(12.dp)
                                                .testTag("xfiles_agent_dialog"),
                                        )
                                    }
                                }
                                // The panel's own footer says what its keys do.
                                if (side == null) {
                                    Text(
                                        stringResource(
                                            if (native != null) R.string.agent_dialog_note_native else R.string.agent_dialog_note,
                                            context.kind.speakerName,
                                        ),
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.padding(horizontal = 8.dp),
                                    )
                                }
                                val copied = System.currentTimeMillis() - copiedAt < 1_500
                                // The panel's keys, as its footer offers them.
                                val keys = side?.keys?.map { (if (it.key == ClaudeScreens.SideQuestion.COPY_KEY && copied) "✓" else it.label) to it.key }
                                    ?: AgentScreens.dialogKeys(context.kind, dialogText).let { all ->
                                        // The native card's rows pick the choices; Esc and Enter stay.
                                        if (native != null) all.filter { it.second.toIntOrNull() == null } else all
                                    }
                                // Past six keys the choices get a row of their own, so each stays
                                // a thumb wide (Claude Code's questions offer up to six).
                                val rows = if (keys.size > 6) listOf(keys.dropLast(2), keys.takeLast(2)) else listOf(keys)
                                rows.forEach { row -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    row.forEach { (label, key) ->
                                        FilledTonalButton(
                                            onClick = {
                                                if (key == ClaudeScreens.SideQuestion.COPY_KEY) {
                                                    // Claude Code's `c` copies to the clipboard of the computer it
                                                    // runs on; from here it goes to this phone's.
                                                    val answer = side?.answer.orEmpty()
                                                    if (answer.isNotEmpty()) {
                                                        localContext.getSystemService(android.content.ClipboardManager::class.java)
                                                            ?.setPrimaryClip(android.content.ClipData.newPlainText("Claude", answer))
                                                        copiedAt = System.currentTimeMillis()
                                                        scope.launch { delay(1_600); copiedAt = 0L }
                                                    }
                                                } else {
                                                    sendKeys(AgentScreens.keysPressed(key, context.kind, dialogText))
                                                }
                                            },
                                            enabled = !busy && !answerQueued,
                                            // Five keys share the row on a phone; the default padding wraps "esc".
                                            contentPadding = PaddingValues(horizontal = 4.dp),
                                            modifier = Modifier.weight(1f).testTag("xfiles_agent_key_$key"),
                                        ) {
                                            if (key == "enter") {
                                                Icon(Icons.AutoMirrored.Outlined.KeyboardReturn, contentDescription = "Return")
                                            } else {
                                                Text(label, maxLines = 1)
                                            }
                                        }
                                    }
                                } }
                            }
                            if (finding) {
                                AgentFindBar(
                                    query = findField,
                                    onQuery = { findField = it },
                                    position = findCurrent?.let { it + 1 to findMatches.size },
                                    focusRequester = findFocusRequester,
                                    onSearch = ::findReturn,
                                    onStep = ::stepFind,
                                    onDone = ::endFind,
                                    searchingEarlier = findingEarlier,
                                    hasEarlier = earlierState != EarlierState.NONE,
                                )
                            }
                        }
                    }
                }
                if (continueShows) {
                    // As on iOS: a large capsule and the note under it, floating on their own
                    // over the blurred conversation, with room around them.
                    Button(
                        onClick = ::continueSession,
                        enabled = !busy,
                        modifier = Modifier
                            .widthIn(max = 720.dp)
                            .fillMaxWidth()
                            .height(ButtonDefaults.MediumContainerHeight)
                            .testTag("xfiles_agent_continue"),
                    ) {
                        // Sized to the label's line, so the button keeps its height.
                        if (busy) LoadingIndicator(Modifier.size(SmallIndicator))
                        else Text(stringResource(R.string.agent_continue), style = MaterialTheme.typography.titleMedium)
                    }
                    val note = if (context.remote.herdr == null) {
                        stringResource(R.string.agent_continue_note_rex, context.hostName)
                    } else {
                        stringResource(R.string.agent_continue_note, context.hostName)
                    }
                    Text(
                        startSummary(startOptions, context.kind, context.codexModels)?.let { "$note\n$it" } ?: note,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                        modifier = Modifier
                            .widthIn(max = 720.dp)
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp)
                            .testTag("xfiles_agent_continue_note"),
                    )
                }
                if (messageShows) {
                    ComposerCompletionList(
                        completion = completion,
                        text = message,
                        keyboard = hardKeyboard,
                        onTake = { takeCompletion(it, byEnter = false) },
                        onSuggestion = ::takeSuggestion,
                        modifier = Modifier.widthIn(max = 720.dp).fillMaxWidth(),
                    )
                    // As on iOS: the paperclip is a circle of its own, and the send button sits
                    // inside the field's pill at its end, level with the last line as it grows.
                    Row(
                        Modifier.widthIn(max = 720.dp).fillMaxWidth(),
                        verticalAlignment = Alignment.Bottom,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        ) {
                            Box(Modifier.size(56.dp), contentAlignment = Alignment.Center) {
                                AgentAttachButton(
                                    context = context,
                                    enabled = !busy,
                                    onUploadingChange = { attaching = it },
                                    onAttached = { setMessage(AgentAttachments.inserting(it, message).first) },
                                    onError = { error = it },
                                )
                            }
                        }
                        Surface(
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(28.dp),
                            color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        ) {
                            Row(verticalAlignment = Alignment.Bottom) {
                                TextField(
                                    value = field,
                                    onValueChange = ::setField,
                                    placeholder = { Text(stringResource(R.string.agent_message, context.kind.speakerName)) },
                                    maxLines = 5,
                                    // The pill around it is the field's look.
                                    colors = TextFieldDefaults.colors(
                                        focusedContainerColor = Color.Transparent,
                                        unfocusedContainerColor = Color.Transparent,
                                        disabledContainerColor = Color.Transparent,
                                        focusedIndicatorColor = Color.Transparent,
                                        unfocusedIndicatorColor = Color.Transparent,
                                        disabledIndicatorColor = Color.Transparent,
                                    ),
                                    modifier = Modifier
                                        .weight(1f)
                                        .onFocusChanged { fieldFocused = it.isFocused }
                                        // Before the field's own keys, so Tab and Enter take a row.
                                        .onPreviewKeyEvent { completion.key(it, message, ::takeCompletion, ::takeSuggestion) }
                                        .testTag("xfiles_agent_message"),
                                )
                                val stops = message.isBlank() && status == HerdrAgentStatus.WORKING
                                TooltipIconButton(
                                    stringResource(if (stops) R.string.agent_stop else R.string.agent_send),
                                    if (stops) Icons.Filled.Stop else Icons.AutoMirrored.Filled.Send,
                                    enabled = !busy && !attaching && (message.isNotBlank() || stops),
                                    filled = true,
                                    modifier = Modifier.padding(8.dp).size(40.dp).testTag("xfiles_agent_send"),
                                    onClick = ::send,
                                )
                            }
                        }
                    }
                }
            }
        },
    ) { padding ->
        // At rest, the first row clears the floating bar and the last the floating box.
        val top = padding.calculateTopPadding()
        val bottom = padding.calculateBottomPadding()
        Box(Modifier.fillMaxSize()) {
            when {
                entries.isNotEmpty() || outgoing.isNotEmpty() -> LazyColumn(
                    state = listState,
                    contentPadding = PaddingValues(top = top, bottom = bottom + 8.dp),
                    modifier = Modifier.fillMaxSize().testTag("xfiles_agent_transcript"),
                ) {
                    transcript?.title?.let { heading ->
                        item(key = "title") {
                            FoundText(
                                AnnotatedString(heading),
                                rowFind(TranscriptSearch.Place.Title),
                                style = MaterialTheme.typography.titleLarge,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                            )
                        }
                    }
                    if (earlierState != EarlierState.NONE) {
                        item(key = "earlier") { EarlierRow(earlierState) { loadEarlier() } }
                    }
                    // Rows that come in fade in and the ones below make room smoothly, as a
                    // fold opens or the reply arrives. A row that goes (the working line, a
                    // sent message the log now has) goes at once: fading, it would sit over
                    // the row that takes its place.
                    foldedRows.forEach { row ->
                        when (row) {
                            is TranscriptFold.Row.Message -> item(key = rowKey(row)) { Box(Modifier.animateItem(fadeOutSpec = null)) {
                                TranscriptEntry(
                                    row.entry, context.kind, rowFind(TranscriptSearch.Place.Entry(row.index)),
                                    index = row.index,
                                    codex = transcript?.agent == SessionTranscript.Agent.CODEX,
                                    grok = transcript?.agent == SessionTranscript.Agent.GROK,
                                    inputOpen = row.index in openInputs,
                                ) { openInputs = if (row.index in openInputs) openInputs - row.index else openInputs + row.index }
                            } }
                            is TranscriptFold.Row.Tools -> item(key = rowKey(row)) { Box(Modifier.animateItem(fadeOutSpec = null)) {
                                ToolsLine(row, transcriptAgent, running = row.start == runUnderWay) {
                                    expandedRuns = if (row.start in expandedRuns) expandedRuns - row.start else expandedRuns + row.start
                                }
                            } }
                            is TranscriptFold.Row.Compaction -> item(key = rowKey(row)) { Box(Modifier.animateItem(fadeOutSpec = null)) {
                                CompactionLine(row, codex = transcript?.agent == SessionTranscript.Agent.CODEX) {
                                    expandedRuns = if (row.index in expandedRuns) expandedRuns - row.index else expandedRuns + row.index
                                }
                            } }
                            is TranscriptFold.Row.Summary -> item(key = rowKey(row)) { Box(Modifier.animateItem(fadeOutSpec = null)) {
                                CompactionSummary(row.text, rowFind(TranscriptSearch.Place.Entry(row.index)))
                            } }
                            is TranscriptFold.Row.OutputHead -> item(key = rowKey(row)) { Box(Modifier.animateItem(fadeOutSpec = null)) {
                                OutputHead(row) {
                                    openOutputs = if (row.index in openOutputs) openOutputs - row.index else openOutputs + row.index
                                }
                            } }
                            is TranscriptFold.Row.Output -> item(key = rowKey(row)) { Box(Modifier.animateItem(fadeOutSpec = null)) {
                                OutputPart(row, outputFind(row)) { openOutputs = openOutputs + row.index }
                            } }
                        }
                    }
                    outgoing.forEachIndexed { index, sent ->
                        item(key = "o${sent.id}") { Box(Modifier.animateItem(fadeOutSpec = null)) { OutgoingEntry(sent, index, rowFind(TranscriptSearch.Place.Outgoing(index))) } }
                    }
                    activity?.let { line -> item(key = "activity") { Box(Modifier.animateItem(fadeOutSpec = null)) { ActivityLine(line) } } }
                    backgroundLines?.let { lines -> item(key = "background") { Box(Modifier.animateItem(fadeOutSpec = null)) { BackgroundWork(lines) } } }
                    item(key = "end") { Box(Modifier.size(1.dp)) }
                }
                // With no log yet the screen is mirrored; a question card
                // already shows the part of it that matters.
                screenText.isNotEmpty() && !(blocked && dialogText.isNotEmpty()) -> Column(Modifier.fillMaxSize().padding(top = top)) {
                    ScreenHeader(
                        // A Codex started here is being matched to its log, and read once
                        // found; the hook is no answer to that, so it is not offered for
                        // the first minute.
                        // Grok Build and the Antigravity CLI are tied to their logs through
                        // their processes ([AgentProcessSession]); no hook is offered for them,
                        // nor in herdr-core or Rex, which have no hooks.
                        offer = agent != null && !(context.kind == AgentKind.CODEX && openedAgentId != null &&
                            android.os.SystemClock.elapsedRealtime() - openedUptime < 60_000) &&
                            (context.kind == AgentKind.CLAUDE || context.kind == AgentKind.CODEX) && agent?.knownByProcess != true &&
                            (integration == HerdrIntegrationState.NOT_INSTALLED ||
                            integration == HerdrIntegrationState.OUTDATED),
                        installing = installingLink,
                        onOffer = { askingLink = true },
                    )
                    Text(
                        screenText,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth()
                            .verticalScroll(rememberScrollState())
                            // Scrolls under the floating box, its end resting above it.
                            .padding(start = 12.dp, end = 12.dp, bottom = if (activity == null) bottom + 12.dp else 12.dp)
                            .testTag("xfiles_agent_screen"),
                    )
                    activity?.let { line -> Box(Modifier.padding(bottom = bottom)) { ActivityLine(line) } }
                }
                session != null && transcript == null && !readOnce -> Column(
                    Modifier.fillMaxSize().padding(top = top, bottom = bottom), Arrangement.Center, Alignment.CenterHorizontally,
                ) { LoadingIndicator() }
                // A new conversation with no log yet shows the agent at work where
                // its first message will be.
                awaitingNew != null && activity != null -> Column(Modifier.fillMaxSize().padding(top = top)) {
                    activity.let { line -> ActivityLine(line) }
                }
                else -> Text(
                    stringResource(R.string.agent_no_log),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.align(Alignment.Center).padding(top = top, bottom = bottom).padding(32.dp),
                )
            }
            // Over the floating box at its trailing edge, the jump to the end, once the
            // reader is a little way up.
            Box(
                Modifier
                    .align(Alignment.BottomCenter)
                    // The bar keeps 12 dp over its box: the circle rests on that.
                    .padding(start = 12.dp, end = 12.dp, bottom = bottom)
                    .widthIn(max = 720.dp)
                    .fillMaxWidth(),
                contentAlignment = Alignment.CenterEnd,
            ) {
                AnimatedVisibility(
                    showsJump,
                    enter = fadeIn() + scaleIn(initialScale = 0.9f),
                    exit = fadeOut() + scaleOut(targetScale = 0.9f),
                ) {
                    Surface(
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        shadowElevation = 6.dp,
                        // Its edge, for the dark theme, where the shadow does not show.
                        border = BorderStroke(Dp.Hairline, MaterialTheme.colorScheme.outlineVariant),
                    ) {
                        JumpButton(
                            stringResource(R.string.agent_jump_to_latest), Icons.Filled.ArrowDownward,
                            modifier = Modifier.testTag("xfiles_agent_jump_to_latest"),
                            onClick = ::jumpToEnd,
                        )
                    }
                }
            }
        }
    }
}

/** How many earlier stretches one tap on the button to the person's previous message reads at most. */
private const val MINE_READS = 8

/** A read for that button: how many entries it brought in front, which read it was, and a tick that tells reads apart. */
private data class MineRead(val moved: Int, val reads: Int, val tick: Int)

/**
 * A message bubble with an arrow up in it, as iOS (`arrow.up.message`) and the web page draw
 * it: an up arrow alone is Send on those.
 */
private val PreviousMessageIcon: ImageVector by lazy {
    ImageVector.Builder("PreviousMessage", 24.dp, 24.dp, 24f, 24f).apply {
        for (path in listOf(
            "M12 3.5c4.7 0 8.5 3.1 8.5 7s-3.8 7-8.5 7c-1 0-2-.15-2.9-.4L5 19l.9-3.4C4.4 14.3 3.5 12.5 3.5 10.5c0-3.9 3.8-7 8.5-7z",
            "M12 14V7.5M9.2 10.3 12 7.5l2.8 2.8",
        )) {
            addPath(
                pathData = addPathNodes(path),
                stroke = SolidColor(Color.Black),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }
    }.build()
}

/** A jump, its [label] shown on long-press; [busy] puts a spinner in its icon's place. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun JumpButton(
    label: String,
    icon: ImageVector,
    modifier: Modifier = Modifier,
    busy: Boolean = false,
    enabled: Boolean = true,
    colors: IconButtonColors = IconButtonDefaults.iconButtonColors(contentColor = MaterialTheme.colorScheme.onSurface),
    onClick: () -> Unit,
) {
    TooltipBox(
        positionProvider = TooltipDefaults.rememberPlainTooltipPositionProvider(),
        tooltip = { PlainTooltip { Text(label) } },
        state = rememberTooltipState(),
    ) {
        IconButton(
            onClick = onClick,
            enabled = enabled,
            colors = colors,
            modifier = modifier.size(48.dp).semantics { contentDescription = label },
        ) {
            if (busy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp) else Icon(icon, contentDescription = null)
        }
    }
}

/** "1m 12s", in the reader's language: at most two units, as Claude Code shows it. */
private fun elapsedWords(millis: Long): String {
    val seconds = millis / 1000
    val parts = listOf(
        android.icu.util.MeasureUnit.HOUR to seconds / 3600,
        android.icu.util.MeasureUnit.MINUTE to seconds % 3600 / 60,
        android.icu.util.MeasureUnit.SECOND to seconds % 60,
    ).dropWhile { it.second == 0L }.take(2).ifEmpty { listOf(android.icu.util.MeasureUnit.SECOND to 0L) }
    val format = android.icu.text.MeasureFormat.getInstance(
        java.util.Locale.getDefault(),
        android.icu.text.MeasureFormat.FormatWidth.NARROW,
    )
    return format.formatMeasures(*parts.map { android.icu.util.Measure(it.second, it.first) }.toTypedArray())
}

/** A folded run of tool calls: what ran, a failure if any, and a tap to open it. */
/**
 * The row above a conversation read from its end: it reads the stretch
 * before as it comes into view, with a spinner meanwhile; after a failed
 * read a tap tries again.
 */
@Composable
private fun EarlierRow(state: EarlierState, onLoad: () -> Unit) {
    val failed = state == EarlierState.FAILED
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (failed) Modifier.clickable(onClick = onLoad) else Modifier)
            .padding(horizontal = 16.dp, vertical = 12.dp)
            .testTag("xfiles_agent_transcript_earlier"),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (!failed) {
            LoadingIndicator(Modifier.size(SmallIndicator))
            Box(Modifier.size(8.dp))
        }
        Text(
            stringResource(if (failed) R.string.agent_transcript_earlier_failed else R.string.agent_transcript_loading_earlier),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
    }
}

/**
 * A run of tool calls folded to one line, in [agent]'s words; [running] while
 * the agent is still in it ([TranscriptFold.runUnderWay]).
 */
@Composable
private fun ToolsLine(row: TranscriptFold.Row.Tools, agent: SessionTranscript.Agent, running: Boolean, onToggle: () -> Unit) {
    val steps = agent.headsEachStep
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val failed = TranscriptFold.failedCount(row.entries)
    val action = stringResource(if (row.expanded) R.string.agent_collapse else R.string.agent_expand)
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(onClickLabel = action, onClick = onToggle)
            .padding(horizontal = 16.dp, vertical = 8.dp)
            .testTag("xfiles_agent_tools_${row.start}"),
        verticalAlignment = if (steps) Alignment.Top else Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        FoldChevron(row.expanded, meta, 16.dp)
        Text(
            // Codex's, Grok's and the Antigravity CLI's screens head every step ("• Ran
            // git status"), where Claude Code folds them ("Ran 2 shell commands"): one
            // line each, all of them.
            if (steps) SessionTranscript.stepHeadings(row.entries).joinToString("\n") else TranscriptFold.summary(row.entries, agent, running),
            fontFamily = FontFamily.Monospace,
            fontSize = 12.sp,
            color = meta,
            maxLines = if (steps) Int.MAX_VALUE else 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false),
        )
        // A failure shows while folded.
        if (failed > 0) {
            Text("⚠︎ $failed", fontFamily = FontFamily.Monospace, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = MaterialTheme.colorScheme.error)
        }
    }
}

/** The fill a tool's output sits on; a long output's rows make one block of it. */
@Composable
private fun outputFill(): Color = MaterialTheme.colorScheme.surfaceContainerHigh

/** The corners of a tool's output block, rounder than a row's, as the app's panes are. */
private val OutputCorner = 16.dp

/** A message bubble's corners. */
private val BubbleShape = RoundedCornerShape(20.dp)

/**
 * A fold's chevron: it points at what it folds and turns down as the fold
 * opens, as the browser's chevrons do. Mirrored right to left, it points at
 * the content and still turns down.
 */
@Composable
private fun FoldChevron(expanded: Boolean, tint: Color, size: androidx.compose.ui.unit.Dp) {
    val down = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -90f else 90f
    val rotation by animateFloatAsState(if (expanded) down else 0f, label = "chevron")
    Icon(
        Icons.AutoMirrored.Outlined.KeyboardArrowRight,
        contentDescription = null,
        tint = tint,
        modifier = Modifier.size(size).rotate(rotation),
    )
}

/**
 * A long tool output's first row: how many lines it has. A tap opens it in
 * full or folds it to its first lines again. Mirrors `.outputHead` on iOS.
 */
@Composable
private fun OutputHead(row: TranscriptFold.Row.OutputHead, onToggle: () -> Unit) {
    val action = stringResource(if (row.open) R.string.agent_collapse else R.string.agent_expand)
    val tint = if (row.failed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f)
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 16.dp, top = 6.dp)
            .background(outputFill(), RoundedCornerShape(topStart = OutputCorner, topEnd = OutputCorner))
            .clickable(onClickLabel = action, onClick = onToggle)
            .padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 3.dp)
            .testTag("xfiles_agent_output_${row.index}"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        FoldChevron(row.open, tint, 14.dp)
        Text(
            pluralStringResource(R.plurals.agent_output_lines, row.lines, row.lines),
            fontFamily = FontFamily.Monospace,
            fontSize = 12.sp,
            color = tint,
            maxLines = 1,
        )
    }
}

/**
 * Of a long tool output, its first lines while folded (a tap opens it), or a
 * stretch of it while open, under its head as one block.
 */
@Composable
private fun OutputPart(row: TranscriptFold.Row.Output, find: RowFind?, onOpen: () -> Unit) {
    val shape = if (row.last) RoundedCornerShape(bottomStart = OutputCorner, bottomEnd = OutputCorner) else RectangleShape
    FoundText(
        AnnotatedString(expandTabs(row.text)),
        find,
        fontFamily = FontFamily.Monospace,
        fontSize = 12.sp,
        color = if (row.failed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = if (row.folded) ToolOutput.previewLines(row.failed) else Int.MAX_VALUE,
        overflow = if (row.folded) TextOverflow.Ellipsis else TextOverflow.Clip,
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 16.dp, bottom = if (row.last) 6.dp else 0.dp)
            .background(outputFill(), shape)
            .then(if (row.folded) Modifier.clickable(onClick = onOpen) else Modifier)
            .padding(start = 12.dp, end = 12.dp, bottom = if (row.last) 12.dp else 0.dp)
            .testTag(if (row.folded) "xfiles_agent_output_preview_${row.index}" else "xfiles_agent_output_part_${row.index}_${row.part.start}"),
    )
}

/**
 * A tool's output with its tabs as a terminal sets them, every 8 columns:
 * Compose draws a tab as nothing, which ran a Read's line numbers into the
 * lines ("2MARK06" for "2⇥MARK06").
 */
internal fun expandTabs(text: String): String {
    if ('\t' !in text) return text
    val out = StringBuilder(text.length + 16)
    var column = 0
    for (c in text) {
        when (c) {
            '\t' -> {
                val spaces = 8 - column % 8
                repeat(spaces) { out.append(' ') }
                column += spaces
            }
            '\n' -> { out.append(c); column = 0 }
            else -> { out.append(c); column++ }
        }
    }
    return out.toString()
}

/** Where the conversation was compacted, between the turns; a tap shows the summary. */
@Composable
private fun CompactionLine(row: TranscriptFold.Row.Compaction, codex: Boolean = false, onToggle: () -> Unit) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val hasSummary = row.summary.isNotEmpty()
    val action = stringResource(if (row.expanded) R.string.agent_collapse else R.string.agent_expand)
    Row(
        Modifier
            .fillMaxWidth()
            .padding(top = 14.dp)
            .then(if (hasSummary) Modifier.clickable(onClickLabel = action, onClick = onToggle) else Modifier)
            .padding(horizontal = 16.dp, vertical = 8.dp)
            .testTag("xfiles_agent_compaction_${row.index}"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (hasSummary) FoldChevron(row.expanded, meta, 16.dp)
        Text(
            // From the left, as the terminal sets "✻ Conversation compacted".
            (if (codex) "• " else "✻ ") +
                stringResource(if (row.automatic) R.string.agent_transcript_compacted_auto else R.string.agent_transcript_compacted),
            style = MaterialTheme.typography.bodySmall,
            fontWeight = FontWeight.SemiBold,
            color = meta,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** The summary that replaced a compacted conversation, opened under its line. */
@Composable
private fun CompactionSummary(text: String, find: RowFind?) {
    SelectionContainer {
        MarkdownText(
            text,
            find,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp, vertical = 6.dp)
                .background(outputFill(), RoundedCornerShape(OutputCorner))
                .padding(12.dp)
                .testTag("xfiles_agent_compaction_summary"),
            // Code inside sits a tone above the block, so it still shows.
            codeFill = MaterialTheme.colorScheme.surfaceContainerHighest,
        )
    }
}

/**
 * The title of a running session, with a chevron: a tap shows what its
 * terminal shows around the input box, read when it opens and every 2 s
 * while it is open. A dialog up hides the box; what was read last stays.
 */
@Composable
private fun TerminalStatusTitle(title: String, agent: HerdrAgent, kind: AgentKind, remote: AgentRemote) {
    var open by remember { mutableStateOf(false) }
    var lines by remember { mutableStateOf<List<String>?>(null) }
    var read by remember { mutableStateOf(false) }
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val hint = stringResource(R.string.agent_terminal_status)
    Box {
        Row(
            Modifier
                .clickable(onClickLabel = hint) {
                    lines = null
                    read = false
                    open = true
                }
                .testTag("xfiles_agent_title_status"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                title,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false).testTag("xfiles_agent_session_title"),
            )
            Icon(
                Icons.Outlined.ExpandCircleDown,
                contentDescription = null,
                tint = meta,
                modifier = Modifier.padding(start = 6.dp).size(18.dp),
            )
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            LaunchedEffect(agent.id) {
                while (true) {
                    val screen = withContext(Dispatchers.IO) { runCatching { remote.screen(agent) }.getOrDefault("") }
                    val found = AgentScreens.statusLines(kind, screen)
                    if (found != null) lines = found
                    read = true
                    delay(2_000)
                }
            }
            Box(Modifier.widthIn(min = 200.dp, max = 560.dp).padding(horizontal = 16.dp, vertical = 10.dp)) {
                if (!read) {
                    CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                } else {
                    Text(
                        // No font on Android carries "⏵" (U+23F5, Claude Code's mode
                        // marks, "⏵⏵ bypass permissions on"): the nearest it has.
                        lines?.takeIf { it.isNotEmpty() }?.joinToString("\n")?.replace('⏵', '▸') ?: "—",
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        color = meta,
                        modifier = Modifier.testTag("xfiles_agent_terminal_status"),
                    )
                }
            }
        }
    }
}

/**
 * What the line a transcript ends in says while its agent works: "Working ·
 * 1m 12s", or Claude Code's own "✽ Processing… (2m 5s · ↓ 9.2k tokens)" read
 * off its screen, with the lines under it there (`⎿ Tip: …`).
 */
private data class Activity(
    val label: String,
    val time: String?,
    /** Between the label and the time: " · ", or " " for Claude Code's own line. */
    val separator: String = " · ",
    val notes: List<String> = emptyList(),
    /** What the terminal draws under the call in progress (a subagent's latest steps, a command's output so far). */
    val progress: List<String> = emptyList(),
    /** The steps the terminal draws as under way over its working line, top first: calls made together run side by side. */
    val steps: List<ClaudeScreens.Step> = emptyList(),
    /** Whose spinner turns beside it: Claude Code's, Codex's "•" blinking with "◦", Grok's or the Antigravity CLI's dots. */
    val spinner: AgentKind = AgentKind.CLAUDE,
)

/**
 * Claude Code's spinner, from its code (2.1.327): "·", "✢", "✳", "✶", "✻", "✽" and back, a frame
 * each 120 ms. "✳" is also an emoji; the selector after it asks for the plain symbol.
 */
private val CLAUDE_SPINNER = listOf("·", "✢", "✳\uFE0E", "✶", "✻", "✽").let { it + it.reversed() }

/** Codex's: "•" blinking with "◦", each 600 ms. */
private val CODEX_SPINNER = listOf("•", "◦")

/** Grok Build's braille dots (1.0.92), read off its screen; each 80 ms. */
private val GROK_SPINNER = listOf("⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏")

/** The Antigravity CLI's braille dots (1.5.22), read off its screen; each 80 ms. */
private val AGY_SPINNER = listOf("⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷")

/** The marks a working line read off the screen starts with. */
private val SPINNER_MARKS = setOf('·', '✢', '*', '✳', '✶', '✻', '✽', '•', '◦')

/** The size the spinner mark draws at, as Claude Code's mark sits beside its words. */
private val SPINNER_SIZE = 15.sp

/**
 * The CLI's own spinner mark, turning, in a box of one size, its middle level with the middle of
 * [words]' capitals.
 *
 * The frames come from different fonts (the dot from the monospace font, the stars from a symbol
 * font), each with its own size, place on the line and line height. Laid out as text, every frame
 * moved the box and the line under it; drawn here, each frame is centred on its own ink in the same
 * box, so it only grows and shrinks in place, as at the desk.
 */
@Composable
private fun RowScope.SpinnerMark(kind: AgentKind, words: TextStyle) {
    val frames = when (kind) {
        AgentKind.CLAUDE -> CLAUDE_SPINNER
        AgentKind.CODEX -> CODEX_SPINNER
        AgentKind.GROK -> GROK_SPINNER
        AgentKind.AGY -> AGY_SPINNER
    }
    var frame by remember(kind) { mutableIntStateOf(0) }
    LaunchedEffect(kind) {
        val interval = when (kind) {
            AgentKind.CLAUDE -> 120L
            AgentKind.CODEX -> 600L
            AgentKind.GROK, AgentKind.AGY -> 80L
        }
        while (true) {
            delay(interval)
            // None while nothing draws, as in the background.
            withFrameMillis { }
            frame++
        }
    }
    val density = LocalDensity.current
    val color = MaterialTheme.colorScheme.primary
    val paint = remember(density, color) {
        android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            textSize = with(density) { SPINNER_SIZE.toPx() }
            this.color = color.toArgb()
        }
    }
    // How far over the words' baseline the middle of their capitals is.
    val capMiddle = remember(density, words.fontSize) {
        val capital = android.graphics.Rect()
        android.graphics.Paint().apply {
            typeface = Typeface.DEFAULT
            textSize = with(density) { words.fontSize.toPx() }
        }.getTextBounds("H", 0, 1, capital)
        capital.height() / 2
    }
    val ink = remember { android.graphics.Rect() }
    val box = with(density) { DpSize(SPINNER_SIZE.toDp(), (SPINNER_SIZE * 1.4f).toDp()) }
    Box(
        Modifier
            .size(box)
            // Its middle on the words' capitals, whatever the frame.
            .alignBy { it.measuredHeight / 2 + capMiddle }
            .drawBehind {
                // Read here, so a new frame only draws again.
                val glyph = frames[frame % frames.size]
                paint.getTextBounds(glyph, 0, glyph.length, ink)
                drawIntoCanvas {
                    it.nativeCanvas.drawText(glyph, center.x - ink.exactCenterX(), center.y - ink.exactCenterY(), paint)
                }
            }
            .testTag("xfiles_agent_spinner"),
    )
}

/**
 * The line a transcript ends in while its agent works: a spinner, "Working"
 * and for how long, the way Claude Code draws it under its last answer.
 */
@Composable
private fun ActivityLine(activity: Activity) {
    val (shownLabel, time, separator) = activity
    // The mark read off the screen gives way to the one turning here.
    val label = if (shownLabel.length > 1 && shownLabel[0] in SPINNER_MARKS && shownLabel[1] == ' ') shownLabel.substring(2) else shownLabel
    val notes = activity.progress + activity.notes
    val steps = activity.steps.flatMap { listOf(it.title) + it.under }
    val words = (steps + listOf(time?.let { "$label, $it" } ?: label) + notes).joinToString(", ")
    val primary = MaterialTheme.colorScheme.primary
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 10.dp)
            .testTag("xfiles_agent_activity")
            // Read as one line; the spinner says nothing of its own.
            .clearAndSetSemantics { contentDescription = words },
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        // The steps under way stand over the working line, as in the terminal.
        activity.steps.forEach { StepLine(it) }
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            SpinnerMark(activity.spinner, MaterialTheme.typography.bodyMedium)
            Column(Modifier.alignByBaseline()) {
                Text(
                    buildAnnotatedString {
                        withStyle(SpanStyle(color = primary, fontWeight = FontWeight.SemiBold)) { append(label) }
                        time?.let { withStyle(SpanStyle(color = meta)) { append(separator + it) } }
                    },
                    style = MaterialTheme.typography.bodyMedium,
                )
                UnderLines(notes)
            }
        }
    }
}

/**
 * A step under way as the terminal draws it: its line behind the grey dot of
 * a step that runs (drawn always; the terminal blinks it), and the lines
 * under it ("⎿ $ cargo test (7s)").
 */
@Composable
private fun StepLine(step: ClaudeScreens.Step) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val markWidth = with(LocalDensity.current) { SPINNER_SIZE.toDp() }
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            "●",
            style = MaterialTheme.typography.bodyMedium,
            color = meta.copy(alpha = 0.6f),
            textAlign = TextAlign.Center,
            modifier = Modifier.width(markWidth).alignByBaseline(),
        )
        Column(Modifier.alignByBaseline()) {
            Text(step.title, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurface)
            UnderLines(step.under)
        }
    }
}

private const val UNDER_MARK = "⎿"

/**
 * The lines the terminal draws under a step or the working line, set as it
 * sets them: "⎿" in a column of its own, and every wrapped or further line
 * under the words, not under the mark. Joined into the line above, a long
 * command wrapped back under the "⎿" and its output's next lines started
 * there too.
 */
@Composable
private fun UnderLines(lines: List<String>) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val hangs = lines.any { it.startsWith(UNDER_MARK) }
    lines.forEach { line ->
        val marked = line.startsWith(UNDER_MARK)
        Row(Modifier.fillMaxWidth()) {
            if (hangs) {
                Text(
                    if (marked) UNDER_MARK else "",
                    style = MaterialTheme.typography.bodySmall,
                    color = meta,
                    maxLines = 1,
                    // As wide as the notes' "⎿" column.
                    modifier = Modifier.width(22.dp).alignByBaseline(),
                )
            }
            Text(
                if (marked) line.removePrefix(UNDER_MARK).trimStart() else line,
                style = MaterialTheme.typography.bodySmall,
                color = meta,
                modifier = Modifier.weight(1f).alignByBaseline(),
            )
        }
    }
}

/**
 * What the agent still runs in the background, under the conversation, as
 * Claude Code lists it under its footer: a heading, then a line each.
 */
@Composable
private fun BackgroundWork(lines: List<String>) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val heading = stringResource(R.string.agent_background)
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 10.dp)
            .testTag("xfiles_agent_background")
            // Read as one: the heading, then each line.
            .clearAndSetSemantics { contentDescription = (listOf(heading) + lines).joinToString(", ") },
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(heading, style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.SemiBold, color = meta)
        lines.forEach { Text(it, style = MaterialTheme.typography.bodySmall, color = meta) }
    }
}

/** A menu row that acts at once, with what it shows now (or why it waits) under its name. */
@Composable
private fun LiveActionItem(title: String, detail: String?, enabled: Boolean, tag: String, onClick: () -> Unit) {
    DropdownMenuItem(
        text = {
            Column(Modifier.padding(vertical = 6.dp)) {
                Text(title)
                detail?.let {
                    Text(
                        it,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.testTag(tag + "_value"),
                    )
                }
            }
        },
        enabled = enabled,
        onClick = onClick,
        modifier = Modifier.testTag(tag),
    )
}

/** A menu row that opens one start option's choices; the current one under its name. */
@Composable
private fun StartOptionMenuItem(title: String, value: String?, tag: String, onClick: () -> Unit) {
    DropdownMenuItem(
        text = {
            Column(Modifier.padding(vertical = 6.dp)) {
                Text(title)
                value?.let {
                    Text(
                        it,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.testTag("${tag}_value"),
                    )
                }
            }
        },
        trailingIcon = { Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, contentDescription = null) },
        onClick = onClick,
        modifier = Modifier.testTag(tag),
    )
}

/** A log written this recently may still be open elsewhere, so Continue asks first. */
private const val RECENT_WRITE_MS = 30 * 60 * 1000L

/**
 * Over a bare terminal screen: what it is, and, where Herdr's session hook is
 * missing, the way to the whole conversation.
 */
@Composable
private fun ScreenHeader(offer: Boolean, installing: Boolean, onOffer: () -> Unit) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier.fillMaxWidth().heightIn(min = 40.dp).padding(horizontal = 12.dp).testTag("xfiles_agent_screen_header"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Icon(Icons.Outlined.Terminal, contentDescription = null, tint = meta, modifier = Modifier.size(16.dp))
        // The label is measured first and keeps its words; the button takes what is left.
        Text(stringResource(R.string.agent_screen_label), style = MaterialTheme.typography.bodySmall, color = meta, maxLines = 1)
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
            if (offer) {
                if (installing) {
                    LoadingIndicator(Modifier.size(SmallIndicator))
                } else {
                    TextButton(onClick = onOffer, modifier = Modifier.testTag("xfiles_agent_whole_conversation")) {
                        Text(
                            stringResource(R.string.agent_whole_conversation),
                            style = MaterialTheme.typography.labelLarge,
                            textAlign = TextAlign.End,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun TranscriptEntry(
    entry: SessionTranscript.Entry,
    kind: AgentKind,
    find: RowFind?,
    index: Int = 0,
    /**
     * A row cut to a few lines shows whole: a tool call's input in its own
     * lines, a long thought, a long note. Nothing is cut without a way to read it all.
     */
    inputOpen: Boolean = false,
    /** The log is Codex's, whose turn ends in its own words ("Worked" is also a Claude verb). */
    codex: Boolean = false,
    /** The log is Grok Build's, whose turn ends stand bare ("Worked for 7.3s"). */
    grok: Boolean = false,
    onToggleInput: () -> Unit = {},
) {
    val speaker = MaterialTheme.typography.labelMedium
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        when (val what = entry.kind) {
            SessionTranscript.Entry.Kind.User -> {
                Text(stringResource(R.string.agent_transcript_you), style = speaker, color = meta)
                SelectionContainer {
                    FoundText(
                        AnnotatedString(entry.text),
                        find,
                        style = MaterialTheme.typography.bodyLarge,
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(MaterialTheme.colorScheme.surfaceContainerHighest, BubbleShape)
                            .padding(horizontal = 14.dp, vertical = 12.dp),
                    )
                }
            }
            SessionTranscript.Entry.Kind.Assistant -> {
                // With the time and model Claude Code's detailed view heads an answer with.
                val context = LocalContext.current
                val heading = entry.reply?.let { reply ->
                    listOfNotNull(
                        reply.atMillis?.let { doneTime(it, DateFormat.is24HourFormat(context)) },
                        reply.model?.takeIf { it.isNotEmpty() },
                    ).joinToString(" · ")
                }.orEmpty()
                Text(
                    buildAnnotatedString {
                        append(kind.speakerName)
                        if (heading.isNotEmpty()) {
                            withStyle(SpanStyle(fontSize = MaterialTheme.typography.labelSmall.fontSize, fontWeight = FontWeight.Normal)) {
                                append(" · $heading")
                            }
                        }
                    },
                    style = speaker,
                    color = meta,
                    modifier = Modifier.testTag("xfiles_agent_speaker_$index"),
                )
                SelectionContainer { MarkdownText(entry.text, find, MaterialTheme.typography.bodyLarge) }
            }
            // What the agent thought, grey and slanted as the terminal dims it, with
            // its Markdown (Codex's bold headings) still read. Whole, as Claude Code
            // shows it.
            SessionTranscript.Entry.Kind.Thinking -> {
                val style = MaterialTheme.typography.bodyLarge.copy(color = meta, fontStyle = FontStyle.Italic)
                SelectionContainer(Modifier.fillMaxWidth().testTag("xfiles_agent_thought_$index")) {
                    MarkdownText(entry.text, find, style)
                }
            }
            is SessionTranscript.Entry.Kind.Tool -> {
                // Folded, the input on one line, cut at a few; a tap shows the
                // whole of it in its own lines, another folds it again.
                var overflows by remember(entry.text) { mutableStateOf(false) }
                val label = stringResource(if (inputOpen) R.string.agent_collapse else R.string.agent_expand)
                FoundText(
                    buildAnnotatedString {
                        withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(what.name) }
                        append("  ")
                        append(if (inputOpen) entry.text else SessionTranscriptScanner.oneLine(entry.text))
                    },
                    find,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp,
                    color = meta,
                    maxLines = if (inputOpen) Int.MAX_VALUE else 3,
                    overflow = TextOverflow.Ellipsis,
                    onOverflow = { if (!inputOpen) overflows = it },
                    modifier = Modifier
                        .fillMaxWidth()
                        .testTag("xfiles_agent_tool_$index")
                        .clickable(enabled = inputOpen || overflows, onClickLabel = label, onClick = onToggleInput),
                )
            }
            is SessionTranscript.Entry.Kind.ToolResult -> FoundText(
                AnnotatedString(expandTabs(entry.text)),
                find,
                fontFamily = FontFamily.Monospace,
                fontSize = 12.sp,
                color = if (what.failed) MaterialTheme.colorScheme.error else meta,
                modifier = Modifier
                    .fillMaxWidth()
                    .background(outputFill(), RoundedCornerShape(OutputCorner))
                    .padding(12.dp),
            )
            // From the left, after the mark the terminal sets before it ("⎿  Read
            // notes.md (2 lines)", "● Task … completed"); wrapped and further lines
            // under the text, not the mark. Several lines (a command's output, a
            // hook's error) in the terminal's columns, whole.
            SessionTranscript.Entry.Kind.Note -> Row(Modifier.fillMaxWidth()) {
                val several = entry.text.contains('\n')
                val mono = if (several) FontFamily.Monospace else null
                val size = if (several) 12.sp else MaterialTheme.typography.bodySmall.fontSize
                entry.mark?.let { mark ->
                    // The mark in a column of its own ("⎿" and two spaces, any other
                    // and one, as the terminal sets them): every line of the text,
                    // wrapped or not, starts under the text.
                    Text(
                        mark,
                        style = MaterialTheme.typography.bodySmall,
                        fontFamily = mono,
                        fontSize = size,
                        color = meta.copy(alpha = 0.55f),
                        maxLines = 1,
                        modifier = Modifier.width(if (mark == "⎿") 22.dp else 14.dp).alignByBaseline(),
                    )
                }
                if (several) {
                    FoundText(
                        AnnotatedString(entry.text),
                        find,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        color = meta,
                        modifier = Modifier.weight(1f).alignByBaseline().testTag("xfiles_agent_command_output"),
                    )
                } else {
                    // A long note folds to a few lines; a tap shows the rest.
                    var overflows by remember(entry.text) { mutableStateOf(false) }
                    val label = stringResource(if (inputOpen) R.string.agent_collapse else R.string.agent_expand)
                    FoundText(
                        AnnotatedString(entry.text),
                        find,
                        style = MaterialTheme.typography.bodySmall,
                        color = meta,
                        maxLines = if (inputOpen) Int.MAX_VALUE else 4,
                        overflow = TextOverflow.Ellipsis,
                        onOverflow = { if (!inputOpen) overflows = it },
                        modifier = Modifier
                            .weight(1f)
                            .alignByBaseline()
                            .testTag("xfiles_agent_note_$index")
                            .clickable(enabled = inputOpen || overflows, onClickLabel = label, onClick = onToggleInput),
                    )
                }
            }
            // As the terminal ends a turn: Claude Code's "✻ Cogitated for 1m 2s ·
            // done 6:05 PM", Codex's "─ Worked for 1m 50s • 2:39 PM ─", Grok Build's
            // bare "Worked for 7.3s" (its clock is on the messages).
            is SessionTranscript.Entry.Kind.Turn -> {
                val context = LocalContext.current
                val twentyFour = DateFormat.is24HourFormat(context)
                val line = when {
                    grok -> entry.text
                    codex -> "─ " + entry.text + what.atMillis?.let { " • " + codexTime(it, twentyFour) }.orEmpty() + " ─"
                    else -> "✻ " + entry.text + what.atMillis?.let { " · done " + doneTime(it, twentyFour) }.orEmpty()
                }
                // From the left, as the terminal sets it.
                FoundText(
                    AnnotatedString(line),
                    find,
                    style = MaterialTheme.typography.bodySmall,
                    color = meta,
                    modifier = Modifier.fillMaxWidth().testTag("xfiles_agent_turn_$index"),
                )
            }
            // Claude Code's own words about the session, between the turns.
            is SessionTranscript.Entry.Kind.Compacted -> FoundText(
                AnnotatedString(entry.text),
                find,
                style = MaterialTheme.typography.bodySmall,
                color = meta,
                maxLines = 4,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

/**
 * When a turn ended, as Claude Code writes it after "done": the time today,
 * the weekday and time this week, the date before that; in the phone's
 * language and its 12- or 24-hour clock.
 */
internal fun doneTime(
    atMillis: Long,
    twentyFourHour: Boolean,
    now: Long = System.currentTimeMillis(),
    zone: ZoneId = ZoneId.systemDefault(),
    locale: Locale = Locale.getDefault(),
): String {
    val at = Instant.ofEpochMilli(atMillis).atZone(zone)
    val days = ChronoUnit.DAYS.between(at.toLocalDate(), Instant.ofEpochMilli(now).atZone(zone).toLocalDate())
    val time = if (twentyFourHour) "Hmm" else "hmma"
    val skeleton = when {
        days == 0L -> time
        days in 1..6 -> "EEEE$time"
        else -> "EEEEMMMd$time"
    }
    val pattern = DateFormat.getBestDateTimePattern(locale, skeleton)
    return DateTimeFormatter.ofPattern(pattern, locale).format(at)
}

/**
 * When a Codex turn ended, as Codex writes it: the time today, "Aug 24 at
 * 2:39 PM" this year, "Aug 24, 2025 at 2:39 PM" before.
 */
internal fun codexTime(
    atMillis: Long,
    twentyFourHour: Boolean,
    now: Long = System.currentTimeMillis(),
    zone: ZoneId = ZoneId.systemDefault(),
    locale: Locale = Locale.getDefault(),
): String {
    val at = Instant.ofEpochMilli(atMillis).atZone(zone)
    val today = Instant.ofEpochMilli(now).atZone(zone)
    val time = DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, if (twentyFourHour) "Hmm" else "hmma"), locale).format(at)
    if (at.toLocalDate() == today.toLocalDate()) return time
    val day = DateFormat.getBestDateTimePattern(locale, if (at.year == today.year) "MMMd" else "yMMMd")
    return DateTimeFormatter.ofPattern(day, locale).format(at) + " at " + time
}

/**
 * A message sent from here that the log does not have yet: the person's own
 * row, lighter, with where it is beside the speaker. The log's row takes its
 * place once the agent has it.
 */
@Composable
private fun OutgoingEntry(sent: AgentOutbox.Message, index: Int, find: RowFind?) {
    val meta = MaterialTheme.colorScheme.onSurfaceVariant
    val status = stringResource(
        when (sent.state) {
            AgentOutbox.State.WAITING, AgentOutbox.State.SENDING -> R.string.agent_message_sending
            AgentOutbox.State.SENT -> R.string.agent_message_sent
            AgentOutbox.State.QUEUED -> R.string.agent_message_queued
        },
    )
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp).testTag("xfiles_agent_outgoing_$index"),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(
            buildAnnotatedString {
                append(stringResource(R.string.agent_transcript_you))
                withStyle(SpanStyle(color = meta.copy(alpha = 0.7f), fontWeight = FontWeight.Normal)) { append(" · $status") }
            },
            style = MaterialTheme.typography.labelMedium,
            color = meta,
            modifier = Modifier.testTag("xfiles_agent_outgoing_status"),
        )
        FoundText(
            AnnotatedString(sent.text),
            find,
            style = MaterialTheme.typography.bodyLarge,
            color = meta,
            modifier = Modifier
                .fillMaxWidth()
                .background(MaterialTheme.colorScheme.surfaceContainerHighest, BubbleShape)
                .padding(horizontal = 14.dp, vertical = 12.dp),
        )
    }
}

/** What a slash command sent to Codex printed, and where it goes in the log. */
private data class CommandOutput(val after: Int, val command: String, val text: String)

/**
 * The log with what Codex's slash commands printed where they were sent: the
 * command as the person's message, its output as a note, as Claude Code's own
 * commands show.
 */
private fun withCommandOutputs(entries: List<SessionTranscript.Entry>, outputs: List<CommandOutput>): List<SessionTranscript.Entry> {
    if (outputs.isEmpty()) return entries
    val out = entries.toMutableList()
    for (output in outputs.asReversed()) {
        val at = output.after.coerceIn(0, out.size)
        out.addAll(
            at,
            listOf(
                SessionTranscript.Entry(SessionTranscript.Entry.Kind.User, output.command),
                SessionTranscript.Entry(SessionTranscript.Entry.Kind.Note, output.text),
            ),
        )
    }
    return out
}
