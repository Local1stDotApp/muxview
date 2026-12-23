#if canImport(UIKit)
import MuxviewCore
import UIKit

/// The list a page came from, which its way back shows.
@MainActor
struct OpenList {
    let key: String
    let make: () -> UIViewController

    init(key: String, make: @escaping () -> UIViewController) {
        self.key = key
        self.make = make
    }

    init(context: AgentContext) {
        key = "list/" + (context.remote?.host.id ?? "") + "/" + context.kind.rawValue
        make = { AgentHomeViewController(context: context) }
    }
}

extension OpenPage {
    /// A conversation, in a navigation controller of its own: its title bar,
    /// menu and dialogs move with it.
    convenience init(session: AgentSessionViewController) {
        let nav = UINavigationController(rootViewController: session)
        let context = session.context
        self.init(screen: nav, mark: .agent(context.kind), key: "", title: context.kind.displayName, server: context.hostName)
        // A conversation is found by what it shows now (`AgentContext.open`): a
        // /new changes it.
        key = "session/" + String(UInt(bitPattern: ObjectIdentifier(self).hashValue), radix: 36)
        list = OpenList(context: context)
        serverId = context.remote?.host.id ?? ""
        session.page = self
        session.tellPage()
        takesSwipe = { [weak self] point, view in self?.session?.takesSwipe(at: point, in: view) == true }
        bar = { [weak self] in self?.session?.floatingBar }
        contentEnd = { [weak self] in self?.session?.contentEnd }
        showDots = { [weak self] in self?.session?.showDots($0) }
        showBack = { [weak self] in self?.session?.showBack($0) }
        takeFocus = { [weak self] in self?.session?.takeFocus() }
        onLeft = { [weak self] in self?.session?.askForReviewOnLeaving(from: $0) }
        follows = { [weak self] in
            guard let session = self?.session, let agent = session.followed else { return nil }
            return (session.context, agent)
        }
        onLiveAgent = { [weak self] agent, asking in
            guard let self else { return }
            let waits = agent.map { $0.status == .blocked || (asking && $0.status.acceptsPrompt) } == true
            self.tell(agent.map { waits ? .blocked : $0.status })
        }
    }

    /// What the conversation's agent does, in the page's mark and its words.
    func tell(_ status: HerdrAgentStatus?) {
        tone = status == .blocked ? .waiting : status == .working ? .working : .idle
        self.status = status.map { AgentRowStyle.statusText($0).text }
        agentStatus = status
    }

    /// The conversation shown now; a `/new` puts another in its place.
    var session: AgentSessionViewController? {
        (screen as? UINavigationController)?.viewControllers.first as? AgentSessionViewController
    }
}

public extension OpenPage {
    /// What a conversation's page shows, for an app that lists what is open.
    struct Conversation: Equatable, Sendable {
        public let kind: AgentKind
        /// The running agent it follows, by `HerdrAgent.id`.
        public let agent: String?
        /// The session's id, once it has one.
        public let session: String?
        /// Nil until the conversation has a title of its own.
        public let title: String?
    }

    var conversation: Conversation? {
        session.map { Conversation(kind: $0.context.kind, agent: $0.followed?.id, session: $0.sessionId, title: $0.ownTitle) }
    }
}

public extension AgentApp {
    /// The conversation of a running agent: the one of `pages` that shows it,
    /// or a new page. `session`: what the app has read of its session.
    static func page(
        of agent: HerdrAgent, session: AgentSession?, home: AgentHome, host: any AgentAppHost, among pages: [OpenPage]
    ) -> OpenPage {
        MuxviewL10n.appName = host.appName
        let context = AgentContext(home: home, host: host)
        return context.page(showing: session, agent: agent, among: pages)
            ?? OpenPage(session: AgentSessionViewController(context: context, session: session, agent: agent))
    }

    /// How the agent's list says what an agent does.
    static func statusText(_ status: HerdrAgentStatus) -> (text: String, color: UIColor) { AgentRowStyle.statusText(status) }

    /// Stands for the title of a conversation that has none.
    static var untitled: String { MuxviewL10n.string("agent_untitled") }

    /// The agent's list as an open page, for an app that shows its pages as
    /// tabs. The conversations it opens go to the host's `openPages`.
    static func page(home: AgentHome, host: any AgentAppHost) -> OpenPage {
        MuxviewL10n.appName = host.appName
        let context = AgentContext(home: home, host: host)
        let list = AgentHomeViewController(context: context)
        list.showsClose = false
        let page = OpenPage(
            screen: UINavigationController(rootViewController: list), mark: .app(home.kind),
            key: OpenList(context: context).key, title: home.kind.displayName, server: context.hostName
        )
        page.serverId = host.remote?.host.id ?? ""
        page.takesSwipe = { [weak list] point, view in
            guard let bar = list?.navigationController?.navigationBar else { return false }
            return bar.bounds.contains(bar.convert(point, from: view))
        }
        return page
    }

    /// The key of the page `page(home:host:)` makes.
    static func pageKey(home: AgentHome, serverId: String) -> String { "list/" + serverId + "/" + home.kind.rawValue }

    /// The New Session form over `presenter`, from outside the agent's list:
    /// an app's own New menu. The session opens in the host's `openPages`, or
    /// in the navigation controller `presenter` is in.
    static func presentNewSession(home: AgentHome, host: any AgentAppHost, from presenter: UIViewController) {
        MuxviewL10n.appName = host.appName
        let context = AgentContext(home: home, host: host)
        let known = KnownProjects()
        let form = AgentNewSessionViewController(context: context, projects: { known.projects }, selected: nil)
        form.onStarted = { [weak presenter] agent, prompt, tappedAt in
            Task { await context.closeIdleTabs(keep: [agent.id], force: true) }
            if let presenter { context.open(started: agent, with: prompt, at: tappedAt, from: presenter) }
        }
        let nav = UINavigationController(rootViewController: form)
        nav.modalPresentationStyle = .formSheet
        presenter.present(nav, animated: true)
        guard let remote = context.remote else { return }
        Task { [weak form] in
            // The folders the agent worked in, as its list has them.
            guard let found = try? await BlockingWork.run(priority: .userInitiated, { try remote.sessions(home: home) }) else { return }
            known.projects = AgentSessionScan.projects(found)
            form?.projectsChanged()
        }
    }

    /// The mark an agent draws in its terminal, for the app's tabs.
    static func markImage(_ mark: OpenPage.Mark, side: CGFloat, scale: CGFloat) -> UIImage? {
        OpenMarks.image(mark, side: side, scale: scale)
    }
}

/// The projects a form offers, read while it is up.
@MainActor
private final class KnownProjects {
    var projects: [AgentProject] = []
}

/// A page's mark: the agent's own, a terminal's, or an app's.
@MainActor
enum OpenMarks {
    static func image(_ mark: OpenPage.Mark, side: CGFloat, scale: CGFloat) -> UIImage? {
        switch mark {
        case .agent(let kind), .app(let kind):
            return AgentMarkImage.image(for: kind, side: side, scale: max(1, scale))
        case .terminal:
            return symbol("terminal", side: side)
        case .symbol(let name):
            return symbol(name, side: side)
        }
    }

    private static func symbol(_ name: String, side: CGFloat) -> UIImage? {
        UIImage(systemName: name, withConfiguration: UIImage.SymbolConfiguration(pointSize: side * 0.78, weight: .medium))
    }
}
#endif
