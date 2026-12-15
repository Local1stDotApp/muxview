import Foundation
import MuxviewFFI

// The remote's records as they cross to the Rust core and back; the core's
// own types have the same names there, so they go by MuxviewFFI.

/// The app's host as the core reaches it, its failures parked in `failure`.
final class HostBridge: FfiAgentHost, @unchecked Sendable {
    let failure = HostFailure()
    private let host: any AgentHost

    init(_ host: any AgentHost) {
        self.host = host
    }

    func id() -> String { host.id }

    func name() -> String { host.name }

    func usesHerdr() -> Bool { host.usesHerdr }

    func usesRex() -> Bool { host.usesRex }

    func exec(command: String, timeoutMillis: Int64) throws -> Data {
        try failure.hosting { try host.exec(command, timeout: TimeInterval(timeoutMillis) / 1000) }
    }
}

final class Cancelled: FfiCancelled, @unchecked Sendable {
    private let check: () -> Bool

    init(_ check: @escaping () -> Bool) {
        self.check = check
    }

    func cancelled() -> Bool { check() }
}

/// Whole seconds for the core, rounded up so a wait is never cut short.
func coreSeconds(_ timeout: TimeInterval) -> Int32 {
    Int32(clamping: Int(timeout.rounded(.up)))
}

extension AgentKind {
    init(_ kind: FfiAgentKind) {
        self = switch kind {
        case .claude: .claude
        case .codex: .codex
        case .grok: .grok
        case .agy: .agy
        }
    }
}

extension AgentHome {
    init(_ home: FfiAgentHome) {
        self.init(kind: AgentKind(home.kind), path: home.path, binaryInstalled: home.binaryInstalled)
    }
}

extension AgentServer {
    init(_ server: FfiAgentServer) {
        self.init(homes: server.homes.map(AgentHome.init), rex: server.rex)
    }
}

extension AgentSession {
    init(_ session: FfiAgentSession) {
        self.init(
            id: session.id, agent: AgentKind(session.agent), path: session.path,
            mtime: Date(timeIntervalSince1970: session.mtime), size: session.size,
            title: session.title, lastPrompt: session.lastPrompt, firstPrompt: session.firstPrompt,
            cwd: session.cwd, detailsLoaded: session.detailsLoaded
        )
        earlierParts = session.earlierParts
    }

    var ffi: FfiAgentSession {
        FfiAgentSession(
            id: id, agent: agent.ffi, path: path, mtime: mtime.timeIntervalSince1970, size: size,
            title: title, lastPrompt: lastPrompt, firstPrompt: firstPrompt, cwd: cwd,
            detailsLoaded: detailsLoaded, earlierParts: earlierParts
        )
    }
}

extension HerdrAgentStatus {
    init(_ status: MuxviewFFI.HerdrAgentStatus) {
        self = switch status {
        case .idle: .idle
        case .working: .working
        case .blocked: .blocked
        case .done: .done
        case .unknown: .unknown
        }
    }

    var ffi: MuxviewFFI.HerdrAgentStatus {
        switch self {
        case .idle: .idle
        case .working: .working
        case .blocked: .blocked
        case .done: .done
        case .unknown: .unknown
        }
    }
}

extension HerdrAgent {
    init(_ agent: MuxviewFFI.HerdrAgent) {
        self.init(
            paneId: agent.paneId, name: agent.name, agent: agent.agent, status: HerdrAgentStatus(agent.status),
            cwd: agent.cwd, title: agent.title, sessionId: agent.sessionId, sessionPath: agent.sessionPath,
            session: agent.session, tabId: agent.tabId, focused: agent.focused, processId: agent.processId.map(Int.init)
        )
    }

    var ffi: MuxviewFFI.HerdrAgent {
        MuxviewFFI.HerdrAgent(
            paneId: paneId, name: name, agent: agent, status: status.ffi, cwd: cwd, title: title,
            sessionId: sessionId, sessionPath: sessionPath, session: session, tabId: tabId, focused: focused,
            processId: processId.map { Int32(clamping: $0) }
        )
    }
}

extension AgentLiveState {
    init(_ state: MuxviewFFI.AgentLiveState) {
        self = switch state {
        case .running(let agents): .running(agents.map(HerdrAgent.init))
        case .notRunning: .notRunning
        case .notInstalled: .notInstalled
        }
    }
}

extension HerdrIntegrationState {
    init(_ state: MuxviewFFI.HerdrIntegrationState) {
        self = switch state {
        case .notInstalled: .notInstalled
        case .current: .current
        case .outdated: .outdated
        }
    }
}

extension ClaudeInputBox {
    init(_ box: MuxviewFFI.ClaudeInputBox) {
        self.init(text: box.text, lines: Int(box.lines), suggestion: box.suggestion)
    }
}

extension AgentDialogRead {
    init(_ read: MuxviewFFI.AgentDialogRead) {
        self.init(text: read.text, layout: read.layout.map(AgentDialogLayout.init))
    }
}

extension AgentDialogLayout {
    init(_ layout: MuxviewFFI.AgentDialogLayout) {
        self.init(
            parts: layout.parts.map(Part.init),
            choices: layout.choices.map(Choice.init),
            footer: layout.footer
        )
    }
}

extension AgentDialogLayout.Choice {
    var ffi: AgentDialogLayoutChoice {
        AgentDialogLayoutChoice(
            key: key, label: label, note: note, hint: hint, detail: detail,
            marked: marked, checked: checked, setApart: setApart, position: Int32(clamping: position)
        )
    }

    init(_ choice: AgentDialogLayoutChoice) {
        self.init(
            key: choice.key, label: choice.label, note: choice.note, hint: choice.hint, detail: choice.detail,
            marked: choice.marked, checked: choice.checked, setApart: choice.setApart, position: Int(choice.position)
        )
    }
}

extension AgentDialogLayout.Part {
    init(_ part: AgentDialogLayoutPart) {
        self = switch part {
        case .tabs(let text): .tabs(text)
        case .title(let text, let note): .title(text, note: note)
        case .text(let text): .text(text)
        case .code(let lines): .code(lines.map(AgentDialogLayout.CodeLine.init))
        case .question(let text): .question(text)
        }
    }
}

extension AgentDialogLayout.CodeLine {
    init(_ line: AgentDialogLayoutCodeLine) {
        self = switch line {
        case .plain(let text): .plain(text)
        case .added(let text): .added(text)
        case .removed(let text): .removed(text)
        }
    }
}

extension ClaudeScreens.Question {
    init(_ question: ClaudeScreensQuestion) {
        self.init(
            title: question.title, message: question.message,
            choices: question.choices.map { ClaudeScreens.Question.Choice(key: $0.key, label: $0.label) }
        )
    }
}

extension ClaudeSwitchOutcome {
    init(_ outcome: MuxviewFFI.ClaudeSwitchOutcome) {
        self = switch outcome {
        case .done(let effort): .done(effort: effort)
        case .question(let question, let effort): .question(ClaudeScreens.Question(question), effort: effort)
        }
    }
}

extension ClaudeScreens.Background {
    init(_ background: ClaudeScreensBackground) {
        self.init(
            shells: Int(background.shells),
            agents: background.agents.map {
                ClaudeScreens.Background.Agent(name: $0.name, activity: $0.activity, elapsed: $0.elapsed)
            }
        )
    }
}

extension ClaudeLiveSettings {
    init(_ settings: MuxviewFFI.ClaudeLiveSettings) {
        self.init(mode: settings.mode, effort: settings.effort, background: ClaudeScreens.Background(settings.background))
    }
}

extension AgentRestingScreen {
    init(_ screen: MuxviewFFI.AgentRestingScreen) {
        self.init(background: Int(screen.background), asking: screen.asking)
    }
}

extension ClaudeScreens.Activity {
    var ffi: ClaudeScreensActivity {
        ClaudeScreensActivity(
            verb: verb, elapsed: elapsed.map { Int32(clamping: $0) }, details: details, notes: notes,
            codex: codex, trailing: trailing, progress: progress,
            steps: steps.map { ClaudeScreensStep(title: $0.title, under: $0.under) }
        )
    }

    init(_ activity: ClaudeScreensActivity) {
        self.init(
            verb: activity.verb, elapsed: activity.elapsed.map(Int.init), details: activity.details,
            notes: activity.notes, progress: activity.progress,
            steps: activity.steps.map { ClaudeScreens.Step(title: $0.title, under: $0.under) },
            codex: activity.codex, trailing: activity.trailing
        )
    }
}

extension ClaudeScreens.SideQuestion {
    init(_ question: ClaudeScreensSideQuestion) {
        self.init(
            text: question.text, question: question.question, answer: question.answer, scrolls: question.scrolls,
            keys: question.keys.map { ClaudeScreens.SideQuestion.Key(label: $0.label, key: $0.key, action: $0.action) }
        )
    }
}

extension AgentLiveChoice {
    init(_ choice: MuxviewFFI.AgentLiveChoice) {
        self = switch choice {
        case .model: .model
        case .window: .window
        case .effort: .effort
        }
    }

    var ffi: MuxviewFFI.AgentLiveChoice {
        switch self {
        case .model: .model
        case .window: .window
        case .effort: .effort
        }
    }
}

extension AgentLiveLook {
    init(_ look: MuxviewFFI.AgentLiveLook) {
        self.init(mode: look.mode, model: look.model, effort: look.effort)
    }
}

extension AgentLiveStep {
    init(_ step: MuxviewFFI.AgentLiveStep) {
        self.init(choice: AgentLiveChoice(step.choice), rows: step.rows, current: step.current.map(Int.init), mark: step.mark)
    }

    var ffi: MuxviewFFI.AgentLiveStep {
        MuxviewFFI.AgentLiveStep(choice: choice.ffi, rows: rows, current: current.map { Int32(clamping: $0) }, mark: mark)
    }
}

extension AgentLiveOutcome {
    init(_ outcome: MuxviewFFI.AgentLiveOutcome) {
        self = switch outcome {
        case .step(let step): .step(AgentLiveStep(step))
        case .done(let look): .done(look.map(AgentLiveLook.init))
        }
    }
}

extension CodexScreens.Footer {
    init(_ footer: CodexScreensFooter) {
        self.init(model: footer.model, effort: footer.effort, plan: footer.plan)
    }
}

extension CodexScreens.Picker {
    init(_ picker: CodexScreensPicker) {
        self.init(
            title: picker.title,
            rows: picker.rows.map {
                CodexScreens.Picker.Row(
                    number: Int($0.number), label: $0.label, detail: $0.detail,
                    isCurrent: $0.isCurrent, isDefault: $0.isDefault
                )
            },
            cursor: picker.cursor.map(Int.init),
            offersSessionOnly: picker.offersSessionOnly,
            enterSavesDefault: picker.enterSavesDefault
        )
    }

    var ffi: CodexScreensPicker {
        CodexScreensPicker(
            title: title,
            rows: rows.map {
                CodexScreensPickerRow(
                    number: Int32(clamping: $0.number), label: $0.label, detail: $0.detail,
                    isCurrent: $0.isCurrent, isDefault: $0.isDefault
                )
            },
            cursor: cursor.map { Int32(clamping: $0) },
            offersSessionOnly: offersSessionOnly,
            enterSavesDefault: enterSavesDefault
        )
    }
}

extension CodexScreens.Look {
    init(_ look: CodexScreensLook) {
        self.init(dialog: look.dialog, background: look.background.map(Int.init), footer: look.footer.map(CodexScreens.Footer.init))
    }
}

extension CodexPickStep {
    init(_ step: MuxviewFFI.CodexPickStep) {
        self = switch step {
        case .picker(let picker): .picker(CodexScreens.Picker(picker))
        case .done(let footer): .done(footer.map(CodexScreens.Footer.init))
        }
    }
}
