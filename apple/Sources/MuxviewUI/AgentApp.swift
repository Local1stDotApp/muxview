#if canImport(UIKit)
import MuxviewCore
import UIKit

/// One agent's folder on one host, opened as an app: its sessions, projects
/// and setup. History comes from the agent's log files; what runs now comes
/// from Herdr.
@MainActor
public enum AgentApp {
    /// The agent's screens in their own navigation controller, ready to
    /// present full screen. The screens keep `host` while they are open.
    /// `row`: the pages open so far, which the app keeps from one visit to the
    /// next; without one they last as long as these screens.
    public static func viewController(
        home: AgentHome, host: any AgentAppHost, row: OpenRowViewController? = nil
    ) -> AgentAppNavigationController {
        MuxviewL10n.appName = host.appName
        return AgentAppNavigationController(
            list: OpenList(context: AgentContext(home: home, host: host)), row: row ?? OpenRowViewController()
        )
    }

    /// The row of open pages by itself, showing `page`: a terminal opened from
    /// the app's files. A swipe on to a conversation puts its list under it.
    public static func viewController(showing page: OpenPage, in row: OpenRowViewController) -> AgentAppNavigationController {
        AgentAppNavigationController(page: page, row: row)
    }
}

/// The agent app's container on a phone: an agent's list at the bottom, and
/// the row of open pages over it. Reports its dismissal however it happens,
/// so the app around it never keeps open an agent app that is no longer on
/// screen; the row's pages stay open.
@MainActor
public final class AgentAppNavigationController: UINavigationController {
    public var onDismiss: (() -> Void)?
    public let row: OpenRowViewController
    /// The lists shown so far, so that coming back to one finds its place.
    private var lists: [String: UIViewController] = [:]
    /// The list at the bottom now.
    private var listKey: String?
    private var popGates: [PopGate] = []

    init(list: OpenList, row: OpenRowViewController) {
        self.row = row
        super.init(nibName: nil, bundle: nil)
        listKey = list.key
        setViewControllers([screen(of: list)], animated: false)
        takeRow()
    }

    init(page: OpenPage, row: OpenRowViewController) {
        self.row = row
        super.init(nibName: nil, bundle: nil)
        takeRow()
        page.openedFromFiles = true
        row.insert(page)
        row.select(page, animated: false)
        setViewControllers([row], animated: false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private func screen(of list: OpenList) -> UIViewController {
        if let known = lists[list.key] { return known }
        let made = list.make()
        lists[list.key] = made
        return made
    }

    /// The row moves here from the screens that showed it before.
    private func takeRow() {
        if let old = row.navigationController, old !== self {
            old.setViewControllers(old.viewControllers.filter { $0 !== row }, animated: false)
        }
        row.onBack = { [weak self] page in self?.goBack(from: page) }
        row.onSettled = { [weak self] page in self?.settled(on: page) }
        row.onEmpty = { [weak self] in self?.leaveRow() }
    }

    override public func viewDidLoad() {
        super.viewDidLoad()
        // A hidden title bar turns the swipe back off; the row has its own bar.
        var gestures = [interactivePopGestureRecognizer]
        if #available(iOS 26.0, *) { gestures.append(interactiveContentPopGestureRecognizer) }
        popGates = gestures.compactMap { gesture in
            guard let gesture else { return nil }
            let gate = PopGate(navigation: self, system: gesture.delegate)
            gesture.delegate = gate
            return gate
        }
    }

    override public func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        if isBeingDismissed {
            onDismiss?()
        }
    }

    override public var childForStatusBarStyle: UIViewController? {
        topViewController === row ? row : super.childForStatusBarStyle
    }

    // MARK: - Ways back

    /// Back to where `page` was opened: another page, the files, or a list.
    /// The page stays open.
    private func goBack(from page: OpenPage) {
        goBack(from: page) { [row] in if page.isOver() { row.close(page) } }
    }

    private func goBack(from page: OpenPage, then done: @escaping () -> Void) {
        if let origin = page.openedFrom, origin !== page, row.pages.contains(where: { $0 === origin }) {
            row.select(origin, then: done)
            return
        }
        page.onLeft(self)
        if page.openedFromFiles || viewControllers.count < 2 {
            dismiss(animated: true, completion: done)
            return
        }
        popViewController(animated: true)
        guard let transitionCoordinator else {
            done()
            return
        }
        transitionCoordinator.animate(alongsideTransition: nil) { _ in done() }
    }

    /// Closes `page` for good and goes back to where it was opened, as a
    /// terminal's own Close does.
    public func closeAndGoBack(_ page: OpenPage) {
        guard row.current === page, topViewController === row else {
            row.close(page)
            return
        }
        goBack(from: page) { [row] in row.close(page) }
    }

    /// The last page closed.
    private func leaveRow() {
        guard topViewController === row else { return }
        if viewControllers.count > 1 {
            popViewController(animated: true)
        } else {
            dismiss(animated: true)
        }
    }

    /// Under the page on screen lies the list its way back shows.
    private func settled(on page: OpenPage) {
        setNeedsStatusBarAppearanceUpdate()
        guard topViewController === row, let list = page.list, list.key != listKey else { return }
        listKey = list.key
        setViewControllers([screen(of: list), row], animated: false)
    }
}

extension AgentAppNavigationController: OpenPages {
    public var pages: [OpenPage] { row.pages }

    public func show(_ page: OpenPage, from presenter: UIViewController?) {
        let onRow = topViewController === row
        let known = row.pages.contains { $0 === page }
        page.openedFromFiles = false
        page.openedFrom = onRow && row.current !== page ? row.current : nil
        if page.list == nil, let listKey { page.list = lists[listKey].map { list in OpenList(key: listKey) { list } } }
        if !known { row.insert(page, after: onRow ? row.current : nil) }
        if onRow {
            row.select(page)
        } else {
            row.select(page, animated: false)
            pushViewController(row, animated: true)
        }
    }
}

/// Lets the swipe back work over the row, whose own title bars the system
/// does not count; on any other screen the system's own rules hold.
@MainActor
private final class PopGate: NSObject, UIGestureRecognizerDelegate {
    private weak var navigation: AgentAppNavigationController?
    private weak var system: (any UIGestureRecognizerDelegate)?

    init(navigation: AgentAppNavigationController, system: (any UIGestureRecognizerDelegate)?) {
        self.navigation = navigation
        self.system = system
    }

    func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
        guard let navigation, navigation.topViewController === navigation.row else {
            return system?.gestureRecognizerShouldBegin?(recognizer) ?? true
        }
        // A terminal takes sideways drags itself.
        return navigation.viewControllers.count > 1 && navigation.transitionCoordinator == nil
            && navigation.row.current?.isTerminal == false && !navigation.row.showsOverview
    }

    override func responds(to selector: Selector!) -> Bool {
        super.responds(to: selector) || system?.responds(to: selector) == true
    }

    override func forwardingTarget(for selector: Selector!) -> Any? {
        system?.responds(to: selector) == true ? system : nil
    }
}
#endif
