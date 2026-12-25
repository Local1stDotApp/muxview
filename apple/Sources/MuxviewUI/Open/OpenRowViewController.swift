#if canImport(UIKit)
import MuxviewCore
import UIKit

/// The open pages of a phone in one row, one on screen at a time. A sideways
/// drag on a page's bar moves the whole page and brings in the next one, the
/// way Safari's address bar moves between tabs; the dots in the header are the
/// row, and a tap on them, or a pinch, shows all of it at once.
///
/// The row outlives the screens that show it: the app keeps it, and its pages
/// stay open while the person is back in a list or the files.
@MainActor
public final class OpenRowViewController: UIViewController {
    public private(set) var pages: [OpenPage] = []
    public private(set) var current: OpenPage?

    /// The way back in the page's header.
    public var onBack: ((OpenPage) -> Void)?
    /// A page came to rest on screen.
    public var onSettled: ((OpenPage) -> Void)?
    /// The last page closed.
    public var onEmpty: (() -> Void)?
    /// A page was opened, closed or changed what it says about itself.
    public var onChange: (() -> Void)?
    /// What New offers in the overview; nothing hides it.
    public var newMenu: (() -> [UIMenuElement])?
    /// Whether the tip about the swipe is still to be shown, and that it was.
    public var tip: OpenTip?

    private lazy var follower = OpenPagesFollower { [weak self] in
        guard let self, self.viewIfLoaded?.window != nil else { return [] }
        return self.pages.filter { $0 !== self.current }
    }
    private var overview: OpenOverviewViewController?
    private var tipView: OpenTipView?

    private var afterMove: (() -> Void)?
    private let slide = OpenSlide()
    private lazy var pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched(_:)))

    public init() {
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override public func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor { $0.userInterfaceStyle == .dark ? .black : UIColor(red: 0.867, green: 0.839, blue: 0.792, alpha: 1) }
        view.accessibilityIdentifier = "open-row"
        view.clipsToBounds = true
        slide.attach(to: view)
        slide.current = { [weak self] in self?.overview == nil ? self?.current : nil }
        slide.neighbour = { [weak self] page, step in self?.page(step, along: page) }
        slide.place = { [weak self] in self?.place($0) }
        slide.unplace = { [weak self] in self?.unplace($0) }
        slide.changed = { [weak self] in self?.refreshHeaders() }
        slide.arrives = { [weak self] page in
            self?.current = page
            self?.hideTip(learned: true)
        }
        slide.rested = { [weak self] in self?.rested(on: $0) }
        pinch.delegate = self
        view.addGestureRecognizer(pinch)
    }

    override public func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        // Each page has a title bar of its own.
        navigationController?.setNavigationBarHidden(true, animated: animated)
        if let current { place(current) }
        refreshHeaders()
    }

    override public func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        follower.start()
        if let current { onSettled?(current) }
        // The keys work before anything is tapped.
        if current?.isSession == true { becomeFirstResponder() }
        showTipIfDue()
    }

    override public func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        finishMove()
        current?.takePicture()
        if let navigationController, navigationController.topViewController !== self {
            navigationController.setNavigationBarHidden(false, animated: animated)
        }
    }

    override public func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        follower.stop()
        closeOverview(animated: false)
        hideTip(learned: false)
    }

    override public func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        guard slide.moving.isEmpty else { return }
        current?.screen.viewIfLoaded.map { shown in
            guard shown.superview === view, shown.transform.isIdentity else { return }
            shown.frame = view.bounds
        }
    }

    // MARK: - The row

    /// Adds `page` right after `neighbour`, or at the end.
    public func insert(_ page: OpenPage, after neighbour: OpenPage? = nil) {
        guard !pages.contains(where: { $0 === page }) else { return }
        if let neighbour, let index = pages.firstIndex(where: { $0 === neighbour }) {
            pages.insert(page, at: index + 1)
        } else {
            pages.append(page)
        }
        page.onChange = { [weak self] _ in
            self?.refreshHeaders()
            self?.overview?.reload()
            self?.onChange?()
        }
        page.showBack { [weak self, weak page] in
            guard let self, let page else { return }
            self.onBack?(page)
        }
        refreshHeaders()
        onChange?()
    }

    /// Puts `page` on screen: at once while the row is out of sight, else as
    /// a step along the row.
    public func select(_ page: OpenPage, animated: Bool = true, then done: (() -> Void)? = nil) {
        go(to: page, animated: animated && overview == nil, then: done)
        closeOverview(animated: true)
    }

    private func go(to page: OpenPage, animated: Bool, then done: (() -> Void)?) {
        guard pages.contains(where: { $0 === page }) else { return }
        finishMove()
        let old = current
        guard old !== page else {
            done?()
            return
        }
        guard let old, isViewLoaded, view.window != nil, animated else {
            if let old { unplace(old) }
            current = page
            if isViewLoaded, view.window != nil {
                place(page)
                refreshHeaders()
                onSettled?(page)
            }
            done?()
            return
        }
        afterMove = done
        let forward = (pages.firstIndex { $0 === page } ?? 0) > (pages.firstIndex { $0 === old } ?? 0)
        slide.go(to: page, forward: forward)
    }

    /// Closes `page`. Its neighbour takes its place on screen.
    public func close(_ page: OpenPage) {
        finishMove()
        guard let index = pages.firstIndex(where: { $0 === page }) else { return }
        let wasCurrent = current === page
        if wasCurrent || pages.count <= 2 { hideTip(learned: false) }
        pages.remove(at: index)
        page.onChange = nil
        if wasCurrent {
            let next = index < pages.count ? pages[index] : pages.last
            current = next
            if let next, isViewLoaded, view.window != nil {
                place(next)
                view.sendSubviewToBack(next.screen.view)
            }
        }
        if let screen = page.screen.viewIfLoaded, screen.superview === view, view.window != nil, overview == nil, current != nil {
            UIView.animate(withDuration: 0.2) { screen.alpha = 0 } completion: { _ in
                screen.alpha = 1
                self.remove(page)
            }
        } else {
            remove(page)
        }
        refreshHeaders()
        overview?.reload()
        onChange?()
        if pages.isEmpty {
            onEmpty?()
        } else if wasCurrent, let current, view.window != nil {
            onSettled?(current)
        }
    }

    private func remove(_ page: OpenPage) {
        unplace(page)
        page.screen.willMove(toParent: nil)
        page.screen.removeFromParent()
        page.onClosed()
    }

    private func place(_ page: OpenPage) {
        let screen = page.screen
        if screen.parent !== self {
            addChild(screen)
            screen.didMove(toParent: self)
        }
        guard screen.view.superview !== view else { return }
        screen.view.transform = .identity
        screen.view.translatesAutoresizingMaskIntoConstraints = true
        screen.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        screen.view.frame = view.bounds
        if let overlay = overview?.view {
            view.insertSubview(screen.view, belowSubview: overlay)
        } else {
            view.addSubview(screen.view)
        }
        tipView.map(view.bringSubviewToFront)
    }

    /// Takes the page's view away; the page stays in the row.
    private func unplace(_ page: OpenPage) {
        guard let screen = page.screen.viewIfLoaded, screen.superview === view else { return }
        screen.transform = .identity
        screen.removeFromSuperview()
    }

    /// The dots of the pages on screen, and none for a row of one.
    private func refreshHeaders() {
        let shown = slide.moving + [current].compactMap { $0 }
        for page in pages {
            guard pages.count > 1, shown.contains(where: { $0 === page }) else {
                if pages.count < 2 { page.showDots(nil) }
                continue
            }
            let view = dots(of: page)
            view.update(pages: pages, current: page, dark: page.isDark)
            page.showDots(view)
        }
    }

    private var dotViews: [ObjectIdentifier: OpenDotsView] = [:]

    private func dots(of page: OpenPage) -> OpenDotsView {
        let id = ObjectIdentifier(page)
        dotViews = dotViews.filter { entry in pages.contains { ObjectIdentifier($0) == entry.key } }
        if let view = dotViews[id] { return view }
        let view = OpenDotsView()
        view.addAction(UIAction { [weak self] _ in self?.showOverview() }, for: .touchUpInside)
        dotViews[id] = view
        return view
    }

    // MARK: - Moving

    private func page(_ step: Int, along page: OpenPage) -> OpenPage? {
        guard let index = pages.firstIndex(where: { $0 === page }), pages.indices.contains(index + step) else { return nil }
        return pages[index + step]
    }

    private func finishMove() {
        guard isViewLoaded else { return }
        slide.finish()
    }

    private func rested(on page: OpenPage?) {
        refreshHeaders()
        if let page {
            UIAccessibility.post(notification: .screenChanged, argument: page.spokenName)
            onSettled?(page)
        }
        let done = afterMove
        afterMove = nil
        done?()
    }

    // MARK: - Everything open

    public var showsOverview: Bool { overview != nil }

    public func showOverview() {
        guard overview == nil, let current, view.window != nil else { return }
        finishMove()
        hideTip(learned: false)
        current.screen.view.endEditing(true)
        current.takePicture()
        let overview = OpenOverviewViewController(
            source: OpenOverviewViewController.Source(
                pages: { [weak self] in self?.pages ?? [] },
                current: { [weak self] in self?.current },
                newMenu: { [weak self] in self?.newMenu?() ?? [] }
            )
        )
        overview.onPick = { [weak self] page, picture in
            guard let self else { return }
            if page !== self.current {
                self.go(to: page, animated: false, then: nil)
            }
            picture { self.closeOverview(animated: false) }
        }
        overview.onClose = { [weak self] page in self?.close(page) }
        self.overview = overview
        addChild(overview)
        overview.view.frame = view.bounds
        overview.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(overview.view)
        overview.didMove(toParent: self)
        overview.open(from: current.screen.view)
        current.screen.view.accessibilityElementsHidden = true
    }

    private func closeOverview(animated: Bool) {
        guard let overview else { return }
        self.overview = nil
        let gone = {
            overview.willMove(toParent: nil)
            overview.view.removeFromSuperview()
            overview.removeFromParent()
        }
        if animated, view.window != nil {
            UIView.animate(withDuration: 0.22) { overview.view.alpha = 0 } completion: { _ in gone() }
        } else {
            gone()
        }
        for page in pages { page.screen.viewIfLoaded?.accessibilityElementsHidden = false }
        if current?.isSession == true { becomeFirstResponder() }
    }

    @objc private func pinched(_ pinch: UIPinchGestureRecognizer) {
        guard let shown = current?.screen.view, overview == nil else { return }
        switch pinch.state {
        case .began:
            finishMove()
            shown.endEditing(true)
        case .changed:
            let scale = min(1, max(0.6, pinch.scale))
            shown.transform = CGAffineTransform(scaleX: scale, y: scale)
        case .ended where pinch.scale < 0.82 || pinch.velocity < -1.2:
            showOverview()
            shown.transform = .identity
        case .ended, .cancelled, .failed:
            UIView.animate(withDuration: 0.25) { shown.transform = .identity }
        default:
            break
        }
    }

    // MARK: - The tip

    /// Once, when a second thing is open: how to move between them. On a
    /// page with a bar at its foot, which is what the tip is about; a terminal
    /// showing only its keys, which page sideways themselves, waits for the next.
    private func showTipIfDue() {
        guard tipView == nil, pages.count > 1, overview == nil, let tip, tip.isDue(),
              let bar = current?.bar(), bar.isDescendant(of: view)
        else { return }
        let bubble = OpenTipView(count: pages.count)
        bubble.onClose = { [weak self] in self?.hideTip(learned: true) }
        bubble.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(bubble)
        NSLayoutConstraint.activate([
            bubble.centerXAnchor.constraint(equalTo: view.safeAreaLayoutGuide.centerXAnchor),
            bubble.leadingAnchor.constraint(greaterThanOrEqualTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 24),
            bubble.widthAnchor.constraint(lessThanOrEqualToConstant: 380),
            bubble.bottomAnchor.constraint(equalTo: bar.topAnchor, constant: -12),
        ])
        tipView = bubble
        tip.shown()
        bubble.alpha = 0
        UIView.animate(withDuration: 0.25) { bubble.alpha = 1 }
        UIAccessibility.post(notification: .announcement, argument: bubble.text)
    }

    private func hideTip(learned: Bool) {
        if learned { tip?.learned() }
        guard let bubble = tipView else { return }
        tipView = nil
        UIView.animate(withDuration: 0.2) { bubble.alpha = 0 } completion: { _ in bubble.removeFromSuperview() }
    }

    // MARK: - Keys

    override public var canBecomeFirstResponder: Bool { true }

    /// Nothing is typed here. While this had the focus for its keys, iOS 27
    /// brought up the on-screen keyboard with every menu.
    override public var inputView: UIView? { noKeyboard }
    private let noKeyboard = UIView()

    override public var keyCommands: [UIKeyCommand]? {
        OpenKeys.commands(count: pages.count, offersNew: false, target: self, move: #selector(moveKey(_:)), pick: #selector(pickKey(_:)))
    }

    @objc private func moveKey(_ command: UIKeyCommand) {
        switch OpenKeys.action(of: command) {
        case .next: step(1)
        case .previous: step(-1)
        case .waiting: nextWaiting(after: current).map(reach)
        case .overview: overview == nil ? showOverview() : overview?.dismissToCurrent()
        case .close: current.map(close)
        case .newTerminal, .newSession, nil: break
        }
    }

    @objc private func pickKey(_ command: UIKeyCommand) {
        guard let number = command.input.flatMap(Int.init) else { return }
        // As in Safari, 9 is the last one.
        let index = number == 9 ? pages.count - 1 : number - 1
        if pages.indices.contains(index) { reach(pages[index]) }
    }

    private func step(_ delta: Int) {
        guard let current, let index = pages.firstIndex(where: { $0 === current }), pages.count > 1 else { return }
        reach(pages[(index + delta + pages.count) % pages.count])
    }

    /// A page reached by a key takes the typing that follows.
    private func reach(_ page: OpenPage) {
        closeOverview(animated: false)
        select(page) { [weak page] in page?.takeFocus() }
    }

    // MARK: - Status bar

    override public var childForStatusBarStyle: UIViewController? { current?.screen }
    override public var childForStatusBarHidden: UIViewController? { current?.screen }
    override public var childForHomeIndicatorAutoHidden: UIViewController? { current?.screen }
}

extension OpenRowViewController {
    /// The next page after the current one whose agent waits, around the end.
    private func nextWaiting(after page: OpenPage?) -> OpenPage? { OpenKeys.nextWaiting(in: pages, after: page) }
}

extension OpenRowViewController: UIGestureRecognizerDelegate {
    public func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        overview == nil && current?.isSession == true
    }
}
#endif
