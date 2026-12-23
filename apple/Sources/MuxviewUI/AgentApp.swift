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
    /// The page in front is closed once the list under it is back.
    private var closesBehind = false
    /// The swipe back while the row is on screen, and the system's own rules
    /// for it, which hold on every other.
    private var backGates: [(gesture: UIGestureRecognizer, gate: BackGate, system: (any UIGestureRecognizerDelegate)?)] = []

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
        delegate = self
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
    /// The page stays open, unless there is nothing to come back to on it or
    /// `closing` it is what the person asked for, as a terminal's own Close does.
    private func goBack(from page: OpenPage, closing: Bool = false) {
        let done = { [row] in if closing || page.isOver() { row.close(page) } }
        if let origin = page.openedFrom, origin !== page, row.pages.contains(where: { $0 === origin }) {
            row.select(origin, then: done)
        } else if page.openedFromFiles || viewControllers.count < 2 {
            page.onLeft(self)
            dismiss(animated: true, completion: done)
        } else {
            closesBehind = closing
            popViewController(animated: true)
        }
    }

    /// The list is on screen again, by ‹ or by the swipe back.
    private func leftRow() {
        defer { closesBehind = false }
        guard let page = row.current else { return }
        page.onLeft(self)
        if closesBehind || page.isOver() { row.close(page) }
    }

    /// Closes `page` for good and goes back to where it was opened.
    public func closeAndGoBack(_ page: OpenPage) {
        guard row.current === page, topViewController === row else {
            row.close(page)
            return
        }
        goBack(from: page, closing: true)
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

extension AgentAppNavigationController: UINavigationControllerDelegate {
    public func navigationController(_ navigation: UINavigationController, didShow screen: UIViewController, animated: Bool) {
        let isRow = screen === row
        guard isRow == backGates.isEmpty else { return }
        letSwipeBack(over: isRow)
        if !isRow { leftRow() }
    }

    /// The swipe back goes on working over the row, which has no title bar the
    /// system knows of: each page brings its own.
    private func letSwipeBack(over isRow: Bool) {
        guard isRow else {
            for entry in backGates { entry.gesture.delegate = entry.system }
            backGates = []
            return
        }
        var gestures = [interactivePopGestureRecognizer]
        if #available(iOS 26.0, *) { gestures.append(interactiveContentPopGestureRecognizer) }
        backGates = gestures.compactMap { $0 }.map { gesture in
            let system = gesture.delegate, gate = BackGate(system: system) { [weak self] in self?.swipesBack == true }
            gesture.delegate = gate
            return (gesture, gate, system)
        }
    }

    private var swipesBack: Bool {
        // A terminal takes sideways drags itself.
        topViewController === row && viewControllers.count > 1 && transitionCoordinator == nil
            && row.current?.isTerminal == false && !row.showsOverview
    }
}

/// Answers for the system's swipe back whether there is somewhere to go. The
/// rest stays the system's to say, such as which other gesture goes first.
@MainActor
private final class BackGate: NSObject, UIGestureRecognizerDelegate {
    private weak var system: (any UIGestureRecognizerDelegate)?
    private let isOpen: () -> Bool

    init(system: (any UIGestureRecognizerDelegate)?, isOpen: @escaping () -> Bool) {
        self.system = system
        self.isOpen = isOpen
    }

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool { isOpen() }
    func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool { isOpen() }

    private func passesOn(_ selector: Selector) -> Bool {
        // Asked about every touch before anything else, the system says no
        // without a title bar of its own.
        !NSStringFromSelector(selector).hasSuffix("shouldReceiveEvent:") && system?.responds(to: selector) == true
    }

    override func responds(to selector: Selector!) -> Bool { super.responds(to: selector) || passesOn(selector) }
    override func forwardingTarget(for selector: Selector!) -> Any? { passesOn(selector) ? system : nil }
}
#endif
