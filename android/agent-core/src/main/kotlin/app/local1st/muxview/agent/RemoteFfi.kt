package app.local1st.muxview.agent

import app.local1st.muxview.agent.transcript.HostFailure
import app.local1st.muxview.ffi.ClaudeScreensStep as FfiClaudeScreensStep
import app.local1st.muxview.ffi.FfiAgentHost
import app.local1st.muxview.ffi.FfiAgentKind
import app.local1st.muxview.ffi.FfiAgentServer
import app.local1st.muxview.ffi.FfiAgentSession
import app.local1st.muxview.ffi.FfiCancelled
import app.local1st.muxview.ffi.AgentDialogLayout as FfiAgentDialogLayout
import app.local1st.muxview.ffi.AgentDialogLayoutChoice as FfiAgentDialogLayoutChoice
import app.local1st.muxview.ffi.AgentDialogLayoutCodeLine as FfiAgentDialogLayoutCodeLine
import app.local1st.muxview.ffi.AgentDialogLayoutPart as FfiAgentDialogLayoutPart
import app.local1st.muxview.ffi.AgentDialogRead as FfiAgentDialogRead
import app.local1st.muxview.ffi.AgentLiveChoice as FfiAgentLiveChoice
import app.local1st.muxview.ffi.AgentLiveLook as FfiAgentLiveLook
import app.local1st.muxview.ffi.AgentLiveOutcome as FfiAgentLiveOutcome
import app.local1st.muxview.ffi.AgentLiveState as FfiAgentLiveState
import app.local1st.muxview.ffi.AgentLiveStep as FfiAgentLiveStep
import app.local1st.muxview.ffi.AgentRestingScreen as FfiAgentRestingScreen
import app.local1st.muxview.ffi.ClaudeInputBox as FfiClaudeInputBox
import app.local1st.muxview.ffi.ClaudeLiveSettings as FfiClaudeLiveSettings
import app.local1st.muxview.ffi.ClaudeScreensActivity as FfiClaudeScreensActivity
import app.local1st.muxview.ffi.ClaudeScreensBackground as FfiClaudeScreensBackground
import app.local1st.muxview.ffi.ClaudeScreensQuestion as FfiClaudeScreensQuestion
import app.local1st.muxview.ffi.ClaudeScreensSideQuestion as FfiClaudeScreensSideQuestion
import app.local1st.muxview.ffi.ClaudeSwitchOutcome as FfiClaudeSwitchOutcome
import app.local1st.muxview.ffi.CodexPickStep as FfiCodexPickStep
import app.local1st.muxview.ffi.CodexScreensFooter as FfiCodexScreensFooter
import app.local1st.muxview.ffi.CodexScreensLook as FfiCodexScreensLook
import app.local1st.muxview.ffi.CodexScreensPicker as FfiCodexScreensPicker
import app.local1st.muxview.ffi.CodexScreensPickerRow as FfiCodexScreensPickerRow
import app.local1st.muxview.ffi.HerdrAgent as FfiHerdrAgent
import app.local1st.muxview.ffi.HerdrAgentStatus as FfiHerdrAgentStatus
import app.local1st.muxview.ffi.HerdrIntegrationState as FfiHerdrIntegrationState

// The remote's records as they cross to the Rust core and back; the core's
// own types have the same names there, so they go by these aliases.

/** The app's host as the core reaches it, its failures parked in [failure]. */
internal class HostBridge(private val host: AgentHost, private val failure: HostFailure) : FfiAgentHost {
    override fun id(): String = host.id

    override fun name(): String = host.name

    override fun usesHerdr(): Boolean = host.usesHerdr

    override fun usesRex(): Boolean = host.usesRex

    override fun exec(command: String, timeoutMillis: Long): ByteArray =
        failure.hosting { host.exec(command, timeoutMillis) }
}

internal class Cancelled(private val cancelled: () -> Boolean) : FfiCancelled {
    override fun cancelled(): Boolean = cancelled.invoke()
}

internal fun FfiAgentKind.toKind(): AgentKind = when (this) {
    FfiAgentKind.CLAUDE -> AgentKind.CLAUDE
    FfiAgentKind.CODEX -> AgentKind.CODEX
    FfiAgentKind.GROK -> AgentKind.GROK
    FfiAgentKind.AGY -> AgentKind.AGY
}

internal fun app.local1st.muxview.ffi.FfiAgentHome.toHome(): AgentHome = AgentHome(kind.toKind(), path, binaryInstalled)

internal fun FfiAgentServer.toServer(): AgentServer = AgentServer(homes.map { it.toHome() }, rex)

internal fun AgentSession.toFfi(): FfiAgentSession = FfiAgentSession(
    id, agent.toFfi(), path, mtime, size, title, lastPrompt, firstPrompt, cwd, detailsLoaded, earlierParts,
)

internal fun FfiAgentSession.toSession(): AgentSession = AgentSession(
    id = id,
    agent = agent.toKind(),
    path = path,
    mtime = mtime,
    size = size,
    title = title,
    lastPrompt = lastPrompt,
    firstPrompt = firstPrompt,
    cwd = cwd,
    detailsLoaded = detailsLoaded,
    earlierParts = earlierParts,
)

internal fun HerdrAgent.toFfi(): FfiHerdrAgent = FfiHerdrAgent(
    paneId, name, agent, FfiHerdrAgentStatus.valueOf(status.name), cwd, title, sessionId, sessionPath, session,
    tabId, focused, processId,
)

internal fun FfiHerdrAgent.toAgent(): HerdrAgent = HerdrAgent(
    paneId = paneId,
    name = name,
    agent = agent,
    status = HerdrAgentStatus.valueOf(status.name),
    cwd = cwd,
    title = title,
    sessionId = sessionId,
    sessionPath = sessionPath,
    session = session,
    tabId = tabId,
    focused = focused,
    processId = processId,
)

internal fun FfiAgentLiveState.toState(): AgentLiveState = when (this) {
    is FfiAgentLiveState.Running -> AgentLiveState.Running(agents.map { it.toAgent() })
    FfiAgentLiveState.NotRunning -> AgentLiveState.NotRunning
    FfiAgentLiveState.NotInstalled -> AgentLiveState.NotInstalled
}

internal fun FfiHerdrIntegrationState.toState(): HerdrIntegrationState = HerdrIntegrationState.valueOf(name)

internal fun FfiClaudeInputBox.toBox(): ClaudeInputBox = ClaudeInputBox(text, lines, suggestion)

internal fun FfiAgentDialogRead.toRead(): AgentDialogRead = AgentDialogRead(text, layout?.toLayout())

internal fun FfiAgentDialogLayout.toLayout(): AgentDialogLayout = AgentDialogLayout(
    parts = parts.map { it.toPart() },
    choices = choices.map { it.toChoice() },
    footer = footer,
)

private fun FfiAgentDialogLayoutChoice.toChoice() = AgentDialogLayout.Choice(
    key = key,
    label = label,
    note = note,
    hint = hint,
    detail = detail,
    marked = marked,
    checked = checked,
    setApart = setApart,
    position = position,
)

private fun FfiAgentDialogLayoutPart.toPart(): AgentDialogLayout.Part = when (this) {
    is FfiAgentDialogLayoutPart.Tabs -> AgentDialogLayout.Part.Tabs(text)
    is FfiAgentDialogLayoutPart.Title -> AgentDialogLayout.Part.Title(text, note)
    is FfiAgentDialogLayoutPart.Text -> AgentDialogLayout.Part.Text(text)
    is FfiAgentDialogLayoutPart.Code -> AgentDialogLayout.Part.Code(lines.map { it.toLine() })
    is FfiAgentDialogLayoutPart.Question -> AgentDialogLayout.Part.Question(text)
}

private fun FfiAgentDialogLayoutCodeLine.toLine(): AgentDialogLayout.CodeLine = when (this) {
    is FfiAgentDialogLayoutCodeLine.Plain -> AgentDialogLayout.CodeLine.Plain(text)
    is FfiAgentDialogLayoutCodeLine.Added -> AgentDialogLayout.CodeLine.Added(text)
    is FfiAgentDialogLayoutCodeLine.Removed -> AgentDialogLayout.CodeLine.Removed(text)
}

internal fun FfiClaudeScreensQuestion.toQuestion() = ClaudeScreens.Question(
    title,
    message,
    choices.map { ClaudeScreens.Question.Choice(it.key, it.label) },
)

internal fun FfiClaudeSwitchOutcome.toOutcome(): ClaudeSwitchOutcome = when (this) {
    is FfiClaudeSwitchOutcome.Done -> ClaudeSwitchOutcome.Done(effort)
    is FfiClaudeSwitchOutcome.Question -> ClaudeSwitchOutcome.Question(question.toQuestion(), effort)
}

internal fun FfiClaudeScreensBackground.toBackground() = ClaudeScreens.Background(
    shells,
    agents.map { ClaudeScreens.Background.Agent(it.name, it.activity, it.elapsed) },
)

internal fun FfiClaudeLiveSettings.toSettings() = ClaudeLiveSettings(mode, effort, background.toBackground())

internal fun AgentDialogLayout.Choice.toFfi() = FfiAgentDialogLayoutChoice(
    key = key,
    label = label,
    note = note,
    hint = hint,
    detail = detail,
    marked = marked,
    checked = checked,
    setApart = setApart,
    position = position,
)

internal fun ClaudeScreens.Activity.toFfi() = FfiClaudeScreensActivity(
    verb = verb,
    elapsed = elapsed,
    details = details,
    notes = notes,
    codex = codex,
    trailing = trailing,
    progress = progress,
    steps = steps.map { FfiClaudeScreensStep(it.title, it.under) },
)

internal fun FfiAgentRestingScreen.toScreen() = AgentRestingScreen(background, asking)

internal fun FfiClaudeScreensActivity.toActivity(): ClaudeScreens.Activity = ClaudeScreens.Activity(
    verb = verb,
    elapsed = elapsed,
    details = details,
    notes = notes,
    codex = codex,
    trailing = trailing,
    progress = progress,
    steps = steps.map { ClaudeScreens.Step(it.title, it.under) },
)

internal fun FfiClaudeScreensSideQuestion.toSideQuestion() = ClaudeScreens.SideQuestion(
    text = text,
    question = question,
    answer = answer,
    scrolls = scrolls,
    keys = keys.map { ClaudeScreens.SideQuestion.Key(it.label, it.key, it.action) },
)

internal fun AgentLiveChoice.toFfi(): FfiAgentLiveChoice = FfiAgentLiveChoice.valueOf(name)

internal fun FfiAgentLiveChoice.toChoice(): AgentLiveChoice = AgentLiveChoice.valueOf(name)

internal fun FfiAgentLiveLook.toLook() = AgentLiveLook(mode, model, effort)

internal fun AgentLiveStep.toFfi() = FfiAgentLiveStep(choice.toFfi(), rows, current, mark)

internal fun FfiAgentLiveStep.toStep() = AgentLiveStep(choice.toChoice(), rows, current, mark)

internal fun FfiAgentLiveOutcome.toOutcome(): AgentLiveOutcome = when (this) {
    is FfiAgentLiveOutcome.Step -> AgentLiveOutcome.Step(step.toStep())
    is FfiAgentLiveOutcome.Done -> AgentLiveOutcome.Done(look?.toLook())
}

internal fun FfiCodexScreensFooter.toFooter() = CodexScreens.Footer(model, effort, plan)

internal fun CodexScreens.Picker.toFfi() = FfiCodexScreensPicker(
    title,
    rows.map { FfiCodexScreensPickerRow(it.number, it.label, it.detail, it.isCurrent, it.isDefault) },
    cursor,
    offersSessionOnly,
    enterSavesDefault,
)

internal fun FfiCodexScreensPicker.toPicker() = CodexScreens.Picker(
    title,
    rows.map { CodexScreens.Picker.Row(it.number, it.label, it.detail, it.isCurrent, it.isDefault) },
    cursor,
    offersSessionOnly,
    enterSavesDefault,
)

internal fun FfiCodexScreensLook.toLook() = CodexScreens.Look(dialog, background, footer?.toFooter())

internal fun FfiCodexPickStep.toStep(): CodexPickStep = when (this) {
    is FfiCodexPickStep.Picker -> CodexPickStep.Picker(picker.toPicker())
    is FfiCodexPickStep.Done -> CodexPickStep.Done(footer?.toFooter())
}
