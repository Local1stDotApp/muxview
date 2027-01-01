#if canImport(UIKit)
import MuxviewCore
import UIKit

/// What every agent screen needs: the agent's folder, and the app around the
/// screens with its server, memory and files.
@MainActor
final class AgentContext {
    let home: AgentHome
    let host: any AgentAppHost
    /// The server answered that it has no `herdr`: nothing can start or
    /// continue a session there. Set by whichever page polled Herdr last.
    var herdrMissing = false
    /// Sessions whose logs have been read, by path. Reading the list again
    /// asks the server only about logs that changed since.
    private(set) var knownSessions: [String: AgentSession] = [:]

    init(home: AgentHome, host: any AgentAppHost) {
        self.home = home
        self.host = host
    }

    func remember(_ sessions: [AgentSession]) {
        for session in sessions where session.detailsLoaded {
            knownSessions[session.path] = session
        }
    }

    var kind: AgentKind { home.kind }

    var files: any AgentFiles { host.files }

    /// A fresh client each time: the app's settings for the server may have changed.
    var remote: AgentRemote? { host.remote }

    var hostName: String { host.remote?.host.name ?? "" }

    /// How the app starts this agent on this server: New Session and Continue
    /// share it, and it is kept until the person picks again.
    var startOptions: AgentStartOptions {
        get { host.memory.startOptions }
        set {
            // Another Codex or Grok Build model may not take the effort picked for the last one.
            host.memory.startOptions = codexModels.map { newValue.known(for: kind, codex: $0) } ?? newValue
        }
    }

    /// The models Codex or Grok Build here listed when last asked
    /// (`refreshCodexModels`); nil for the other agents, or before the list
    /// was read.
    var codexModels: CodexModelCatalog? { host.memory.models }

    /// When each server's list was last read this run, by server and agent.
    private static var codexModelsReadAt: [String: Date] = [:]

    /// Reads Codex's or Grok Build's model list again, at most every few
    /// minutes unless `force`d, and keeps it. True when it changed.
    @discardableResult
    func refreshCodexModels(force: Bool = false) async -> Bool {
        guard kind == .codex || kind == .grok, let remote else { return false }
        let key = remote.host.id + "/" + kind.rawValue
        if !force, let at = Self.codexModelsReadAt[key], Date().timeIntervalSince(at) < 300 { return false }
        Self.codexModelsReadAt[key] = Date()
        let home = self.home
        guard let read = try? await BlockingWork.run(priority: .utility, { try remote.codexModels(home: home) }),
              read != codexModels
        else { return false }
        host.memory.models = read
        return true
    }

    /// A model's name as the agent shows it: "Opus" for `opus`, "GPT-6-Luna"
    /// for `gpt-6-luna`, "Grok 4.7 Fast" for `grok-4.7-build-fast`.
    func modelTitle(_ model: String?) -> String {
        guard kind == .codex || kind == .grok, let model else { return AgentSettingsCopy.modelTitle(model) }
        return CodexModelCatalog.displayName(model, in: codexModels)
    }

    /// The unsent message of one session on this device.
    func draft(session: String) -> String {
        host.memory.draft(session: session)
    }

    func setDraft(_ text: String, session: String) {
        host.memory.setDraft(text, session: session)
    }

    /// The app closed the session's Herdr tab after it sat idle; a message
    /// typed into it resumes it.
    func closedIdle(session: String) -> Bool {
        host.memory.closedIdle(session: session)
    }

    func forgetClosedIdle(session: String) {
        host.memory.forgetClosedIdle(session: session)
    }

    /// Closes the tabs the app opened on this server whose agents have sat
    /// idle past their prompt cache (`AgentIdleTabs`), and returns their
    /// session ids. A few minutes apart at most, unless `force`d, as right
    /// after a tab was opened. `keep`: agent or session ids to leave alone.
    @discardableResult
    func closeIdleTabs(keep: Set<String> = [], force: Bool = false) async -> [String] {
        guard let remote else { return [] }
        let home = self.home
        let closed = (try? await BlockingWork.run(priority: .utility) {
            try remote.closeIdleTabs(home: home, keep: keep, force: force)
        }) ?? []
        host.memory.noteClosedIdle(closed)
        return closed
    }

    /// Whether the app has a file browser to show a path in.
    var canShowFiles: Bool { host.showFiles != nil }

    /// Leaves the agent app and shows `path` in the app's file browser.
    func showInFiles(path: String) {
        host.showFiles?(path)
    }

    /// Whether the app has a terminal to open.
    var canOpenTerminal: Bool { host.openTerminal != nil }

    /// The app's terminal on this server; with `herdrSession`, attached to
    /// that Herdr session (where an agent runs) instead of the server's own.
    func openTerminal(herdrSession: String? = nil, from presenter: UIViewController) {
        host.openTerminal?(herdrSession, presenter)
    }

    /// Opens a conversation, or the open page that already shows it. `find`:
    /// words to show in it, from a search.
    func open(_ session: AgentSession?, agent: HerdrAgent?, find: String? = nil, from presenter: UIViewController) {
        guard let pages = pages(from: presenter) else { return }
        if let open = page(showing: session, agent: agent, among: pages.pages) {
            if let find { open.session?.find(find) }
            pages.show(open, from: presenter)
            return
        }
        pages.show(
            OpenPage(session: AgentSessionViewController(context: self, session: session, agent: agent, find: find)), from: presenter
        )
    }

    /// The one of `pages` that shows the conversation.
    func page(showing session: AgentSession?, agent: HerdrAgent?, among pages: [OpenPage]) -> OpenPage? {
        let server = remote?.host.id
        return pages.first { page in
            guard let screen = page.session else { return false }
            return screen.context.kind == kind && screen.context.remote?.host.id == server && screen.shows(session, agent: agent)
        }
    }

    /// Opens the conversation of an agent just started here.
    func open(started agent: HerdrAgent, with prompt: String?, at tappedAt: Date, from presenter: UIViewController) {
        pages(from: presenter)?.show(
            OpenPage(session: AgentSessionViewController(
                context: self, session: nil, agent: agent, startedWith: prompt, startedAt: tappedAt
            )),
            from: presenter
        )
    }

    /// `page` moves to session `id`: another page that shows it closes, so
    /// that one conversation never has two.
    func closeOthers(showing id: String, than page: OpenPage?, in agent: HerdrAgent, from presenter: UIViewController) {
        guard let pages = pages(from: presenter) else { return }
        self.page(showing: nil, agent: agent.running(sessionId: id), among: pages.pages.filter { $0 !== page }).map(pages.close)
    }

    /// Where conversations open: the app's tabs, or the row of these screens.
    /// A conversation has a navigation controller of its own inside the row.
    private func pages(from presenter: UIViewController) -> (any OpenPages)? {
        if let tabs = host.openPages { return tabs }
        var screens = presenter.navigationController
        while let outer = screens, !(outer is AgentAppNavigationController) { screens = outer.navigationController }
        return screens as? AgentAppNavigationController
    }

    /// Opens one of the agent's files over `presenter`: in the app's own
    /// viewer when it has one, else on Muxview's text page. `row` spins while
    /// the app looks for the file.
    func openFile(path: String, from presenter: UIViewController, row: UITableViewCell? = nil) {
        guard let open = host.openFile else {
            presenter.navigationController?.pushViewController(AgentFileViewController(context: self, path: path), animated: true)
            return
        }
        let previous = row?.accessoryView
        row?.accessoryView = AgentRowSpinner.view()
        Task {
            await open(path, presenter)
            if row?.accessoryView is UIActivityIndicatorView { row?.accessoryView = previous }
        }
    }
}
#endif
