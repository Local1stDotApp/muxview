#if canImport(UIKit)
import MuxviewCore
import UIKit

/// Sessions, projects and setup of one agent: its folder read as an app.
/// History comes from the log files; what is running now comes from Herdr.
@MainActor
final class AgentHomeViewController: UITableViewController, UISearchResultsUpdating {
    private enum Tab: Int, CaseIterable {
        case sessions, projects, setup

        var title: String {
            switch self {
            case .sessions: return MuxviewL10n.string("agent_sessions")
            case .projects: return MuxviewL10n.string("agent_projects")
            case .setup: return MuxviewL10n.string("agent_setup")
            }
        }

        /// The tab's icon where it stands in an iPhone Duo's side strip.
        var symbol: String {
            switch self {
            case .sessions: return "bubble.left.and.text.bubble.right"
            case .projects: return "folder"
            case .setup: return "gearshape"
            }
        }
    }

    private enum Banner { case installHerdr }

    private enum SetupItem {
        /// CLAUDE.md or AGENTS.md, opened in the text viewer.
        case instructions
        case documents(AgentDocumentKind)
        case plugins
        case model
        case permissions
        case codexApprovals
        case codexSandbox
        /// settings.json or config.toml as the file it is.
        case settingsFile
        case keepRunning
        case showFiles
    }

    private enum Row {
        case banner(Banner)
        case session(AgentSession, HerdrAgent?)
        case liveOnly(HerdrAgent)
        case project(AgentProject)
        case setup(SetupItem)
        case note(String)
        case loading
        /// The end of the rows shown so far; the next page comes as it scrolls in.
        case loadingMore
        /// A session found by a search, with the words around the match.
        case result(AgentSession, HerdrAgent?, snippet: String?)
        /// Under the results while older logs are still being searched.
        case searchProgress(done: Int, total: Int)

        var isLoadingMore: Bool {
            if case .loadingMore = self { return true }
            return false
        }
    }

    /// A search of the sessions' titles and logs.
    private enum SearchState: Equatable {
        case idle
        case running(done: Int, total: Int)
        case finished
        case failed(String)
    }

    private struct Section {
        var title: String?
        var rows: [Row]
        var footer: String?
    }

    private enum LoadState {
        case loading
        case loaded
        case failed(String)
    }

    private let context: AgentContext
    private var currentTab: Tab = .sessions
    private var sessions: [AgentSession] = [] {
        // The New Session form open meanwhile takes the projects as they come.
        didSet { newSessionForm?.projectsChanged() }
    }
    private weak var newSessionForm: AgentNewSessionViewController?
    private var loadState: LoadState = .loading
    private var live: AgentLiveState? {
        didSet { context.herdrMissing = live == .notInstalled }
    }
    /// Counts and current values for the Setup rows; nil until the server answers.
    private var setup: AgentSetupSummary?
    private var loadingSetup = false
    private var sections: [Section] = []
    private var pollTimer: Timer?
    private var sweeping = false
    private var polling = false
    private var livePolls = 0
    /// How much each finished or idle agent still runs in the background,
    /// by agent id, as the bottom of its screen shows it.
    private var backgrounds: [String: Int] = [:]
    /// Agents whose screen shows a picker Herdr reads as idle (Codex's
    /// "Implement this plan?"), by agent id.
    private var asking: Set<String> = []
    private let tabs = UISegmentedControl(items: Tab.allCases.map(\.title))
    /// The tabs as one bar item at the bottom (iOS 26 and later).
    private var tabsItem: UIBarButtonItem?
    /// Whether the tabs stand in an iPhone Duo's side strip as icon items.
    private var tabsInStrip = false
    private let details: AgentSessionDetailLoader
    /// Sessions shown in the list, a page at a time; their titles are read
    /// as they come into view.
    private var shownSessions = AgentHomeViewController.pageSize
    static let pageSize = 50
    private let searchController = UISearchController(searchResultsController: nil)
    private var searchQuery = ""
    private var searchState: SearchState = .idle
    /// Logs that matched, by session id, with the words around the match.
    private var searchHits: [String: AgentSessionSearch.Hit] = [:]
    private var searchTask: Task<Void, Never>?
    private var searchDebounce: Timer?

    init(context: AgentContext) {
        self.context = context
        details = AgentSessionDetailLoader(context: context)
        super.init(style: .insetGrouped)
        details.onLoaded = { [weak self] loaded in
            guard let self else { return }
            self.sessions = AgentSessionDetailLoader.merge(loaded, into: self.sessions)
            self.rebuild()
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = context.kind.displayName
        view.backgroundColor = VisualTokens.canvas
        tableView.backgroundColor = VisualTokens.canvas
        // On iPad the rows keep a readable width instead of spanning the screen.
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.accessibilityIdentifier = "agent-home"
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "row")
        tableView.register(AgentBannerCell.self, forCellReuseIdentifier: AgentBannerCell.reuseId)

        tabs.selectedSegmentIndex = currentTab.rawValue
        tabs.addTarget(self, action: #selector(tabChanged), for: .valueChanged)
        tabs.accessibilityIdentifier = "agent-tabs"
        tabs.translatesAutoresizingMaskIntoConstraints = false
        if #available(iOS 26.0, *) {
            // iOS 26: the tabs float at the bottom in the glass toolbar, in
            // reach of a thumb, and the list starts under the title.
            let wide = tabs.widthAnchor.constraint(equalToConstant: 300)
            wide.priority = .defaultHigh
            wide.isActive = true
            tabs.widthAnchor.constraint(greaterThanOrEqualToConstant: 240).isActive = true
            let item = UIBarButtonItem(customView: tabs)
            // The control draws its own capsule; the toolbar's glass around it
            // showed as a second ring.
            item.hidesSharedBackground = true
            tabsItem = item
            toolbarItems = [.flexibleSpace(), item, .flexibleSpace()]
            updateTabPlacement()
        } else {
            let header = UIView(frame: CGRect(x: 0, y: 0, width: 0, height: 48))
            header.addSubview(tabs)
            NSLayoutConstraint.activate([
                tabs.leadingAnchor.constraint(equalTo: header.layoutMarginsGuide.leadingAnchor, constant: 8),
                tabs.trailingAnchor.constraint(equalTo: header.layoutMarginsGuide.trailingAnchor, constant: -8),
                tabs.centerYAnchor.constraint(equalTo: header.centerYAnchor),
            ])
            tableView.tableHeaderView = header
        }

        navigationItem.leftBarButtonItem = UIBarButtonItem(
            barButtonSystemItem: .close, target: self, action: #selector(close)
        )
        navigationItem.leftBarButtonItem?.accessibilityIdentifier = "agent-close"
        refreshControl = UIRefreshControl()
        refreshControl?.addTarget(self, action: #selector(pulledToRefresh), for: .valueChanged)
        searchController.searchResultsUpdater = self
        searchController.obscuresBackgroundDuringPresentation = false
        searchController.searchBar.placeholder = MuxviewL10n.string("agent_search_sessions")
        searchController.searchBar.searchTextField.accessibilityIdentifier = "agent-search"
        navigationItem.preferredSearchBarPlacement = .stacked
        navigationItem.hidesSearchBarWhenScrolling = false
        updateSearchBar()
        updateBarButtons()
        rebuild()
        loadSessions()
    }

    /// The search field belongs to the Sessions tab.
    private func updateSearchBar() {
        let wanted = currentTab == .sessions ? searchController : nil
        guard navigationItem.searchController !== wanted else { return }
        navigationItem.searchController = wanted
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        // The tabs' toolbar belongs to this screen only; a session pushed over
        // it has the bottom to itself.
        if toolbarItems != nil { navigationController?.setToolbarHidden(false, animated: animated) }
        // Coming back from a session: its title and time may have changed.
        if case .loaded = loadState { loadSessions() }
        // Coming back from a form: counts and values may have changed.
        if currentTab == .setup { loadSetup() }
        pollLive()
        pollTimer?.invalidate()
        pollTimer = Timer.scheduledTimer(withTimeInterval: 3, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.pollLive() }
        }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        if toolbarItems != nil { navigationController?.setToolbarHidden(true, animated: animated) }
        pollTimer?.invalidate()
        pollTimer = nil
    }

    // MARK: - Bar

    /// A server without Herdr or Rex cannot start a session; its card says
    /// how to install Herdr instead.
    private var canStart: Bool {
        context.remote?.liveAllowed == true && context.home.binaryInstalled && live != .notInstalled
    }

    // Made once. Fresh items on every rebuild (each poll, each batch of
    // titles) were laid out anew each time, and until then VoiceOver and UI
    // tests found them in the bar's corner, over the close button.
    // Only what the app around the screens offers: without a browser or a
    // terminal, no menu.
    private lazy var moreButton: UIBarButtonItem? = {
        var actions: [UIAction] = []
        if context.canShowFiles {
            actions.append(UIAction(
                title: MuxviewL10n.string("agent_show_files"),
                subtitle: AgentDisplay.path("~/" + context.kind.folderName),
                image: UIImage(systemName: "folder")
            ) { [weak self] _ in
                guard let self else { return }
                self.context.showInFiles(path: self.context.home.path)
            })
        }
        if context.canOpenTerminal {
            actions.append(UIAction(
                title: MuxviewL10n.string("agent_open_terminal"),
                image: UIImage(systemName: "terminal")
            ) { [weak self] _ in self?.context.openTerminal() })
        }
        guard !actions.isEmpty else { return nil }
        let more = UIBarButtonItem(image: AgentBarIcons.more, menu: UIMenu(children: actions))
        more.accessibilityIdentifier = "agent-more"
        return more
    }()

    private lazy var newButton: UIBarButtonItem = {
        let new = UIBarButtonItem(
            image: UIImage(systemName: "square.and.pencil"),
            style: .plain, target: self, action: #selector(newSession)
        )
        new.accessibilityLabel = MuxviewL10n.string("agent_new_session")
        new.accessibilityIdentifier = "agent-new"
        return new
    }()

    private func updateBarButtons() {
        let items = [moreButton, canStart ? newButton : nil].compactMap { $0 }
        guard navigationItem.rightBarButtonItems != items else { return }
        navigationItem.rightBarButtonItems = items
    }

    @objc private func close() {
        context.host.close()
    }

    override func viewWillLayoutSubviews() {
        super.viewWillLayoutSubviews()
        updateTabPlacement()
    }

    /// On an iPhone Duo's cover screen, and on its inner screen in landscape, iOS
    /// stands icon bar items in the vertical bar down one side and leaves custom
    /// views at the bottom. There the tabs become three icon items, so they stand in
    /// that strip with the screen's other buttons; elsewhere they stay a segmented
    /// control at the bottom.
    private func updateTabPlacement() {
        guard #available(iOS 26.0, *), let tabsItem else { return }
        let inStrip = FloatingGlassChrome.verticalBarOnRight(in: view) != nil
        guard inStrip != tabsInStrip else { return }
        tabsInStrip = inStrip
        if inStrip {
            toolbarItems = Tab.allCases.map { tab in
                let item = UIBarButtonItem(
                    image: UIImage(systemName: tab.symbol),
                    primaryAction: UIAction { [weak self] _ in self?.select(tab) }
                )
                item.accessibilityLabel = tab.title
                item.accessibilityIdentifier = "agent-tab-\(tab)"
                item.tag = tab.rawValue
                return item
            }
            updateStripTabStyles()
        } else {
            toolbarItems = [.flexibleSpace(), tabsItem, .flexibleSpace()]
        }
    }

    /// The current tab's icon item is prominent, as a selected tab.
    private func updateStripTabStyles() {
        guard #available(iOS 26.0, *), tabsInStrip else { return }
        for item in toolbarItems ?? [] {
            let selected = item.tag == currentTab.rawValue
            item.style = selected ? .prominent : .plain
            item.accessibilityTraits = selected ? [.button, .selected] : .button
        }
    }

    private func select(_ tab: Tab) {
        guard tab != currentTab else { return }
        tabs.selectedSegmentIndex = tab.rawValue
        tabChanged()
    }

    @objc private func tabChanged() {
        currentTab = Tab(rawValue: tabs.selectedSegmentIndex) ?? .sessions
        updateStripTabStyles()
        if currentTab != .sessions, searchController.isActive { searchController.isActive = false }
        updateSearchBar()
        rebuild()
        if currentTab == .setup { loadSetup() }
    }

    // MARK: - Search

    func updateSearchResults(for searchController: UISearchController) {
        let query = (searchController.searchBar.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard query != searchQuery else { return }
        searchQuery = query
        searchDebounce?.invalidate()
        searchTask?.cancel()
        searchTask = nil
        searchHits = [:]
        guard AgentSessionSearch.isSearchable(query) else {
            searchState = .idle
            rebuild()
            return
        }
        // Titles match at once; the logs once the typing pauses.
        searchState = .running(done: 0, total: sessions.count)
        rebuild()
        searchDebounce = Timer.scheduledTimer(withTimeInterval: 0.4, repeats: false) { [weak self] _ in
            Task { @MainActor in self?.searchLogs(query) }
        }
    }

    private var isSearching: Bool { currentTab == .sessions && AgentSessionSearch.isSearchable(searchQuery) }

    /// Searches the logs on the server, newest first, a batch at a time; the
    /// list shows each batch's matches as they come.
    private func searchLogs(_ query: String) {
        guard query == searchQuery, let remote = context.remote else { return }
        let sessions = self.sessions
        var byPath: [String: AgentSession] = [:]
        for session in sessions {
            for path in session.parts { byPath[path] = session }
        }
        let batches = AgentSessionSearch.batches(sessions)
        searchState = .running(done: 0, total: sessions.count)
        rebuild()
        searchTask = Task { [weak self] in
            var searched = Set<String>()
            for batch in batches {
                let hits: [AgentSessionSearch.Hit]
                do {
                    hits = try await BlockingWork.run(priority: .userInitiated) {
                        let output = String(
                            decoding: try remote.runPacked(AgentSessionSearch.script(query: query, paths: batch), timeout: 180),
                            as: UTF8.self
                        )
                        // Only where the conversation shows the words, as Find will.
                        return AgentSessionSearch.parse(output).hits.compactMap { hit in
                            AgentSessionSearch.verify(hit, query: query).map { AgentSessionSearch.Hit(path: hit.path, snippet: $0) }
                        }
                    }
                } catch {
                    guard let self, !Task.isCancelled, self.searchQuery == query else { return }
                    self.searchState = .failed(error.localizedDescription)
                    self.rebuild()
                    return
                }
                guard let self, !Task.isCancelled, self.searchQuery == query else { return }
                for hit in hits {
                    guard let session = byPath[hit.path] else { continue }
                    // The newest file of a session is searched first; its words stay.
                    if self.searchHits[session.id] == nil { self.searchHits[session.id] = hit }
                }
                for path in batch { if let session = byPath[path] { searched.insert(session.id) } }
                self.searchState = .running(done: searched.count, total: sessions.count)
                self.rebuild()
            }
            guard let self, !Task.isCancelled, self.searchQuery == query else { return }
            self.searchState = .finished
            self.rebuild()
        }
    }

    private func searchSections() -> [Section] {
        var rows: [Row] = []
        let live = AgentLiveMatch.match(sessions: sessions, agents: liveAgents, kind: context.kind).bySession
        for session in sessions {
            let hit = searchHits[session.id]
            guard hit != nil || AgentSessionSearch.titleMatches(session, query: searchQuery) else { continue }
            rows.append(.result(session, live[session.id], snippet: hit?.snippet))
        }
        var out: [Section] = []
        if !rows.isEmpty { out.append(Section(title: nil, rows: rows)) }
        switch searchState {
        case .running(let done, let total):
            out.append(Section(title: nil, rows: [.searchProgress(done: done, total: total)]))
        case .failed(let message):
            out.append(Section(title: nil, rows: [.note(MuxviewL10n.format("agent_search_failed", message))]))
        case .finished where rows.isEmpty:
            out.append(Section(title: nil, rows: [.note(MuxviewL10n.string("agent_search_none"))]))
        case .idle, .finished:
            break
        }
        return out
    }

    /// Counts and current values for the Setup rows, in one `exec`.
    private func loadSetup() {
        guard !loadingSetup, let remote = context.remote else { return }
        loadingSetup = true
        let home = context.home
        Task { [weak self] in
            let summary = try? await BlockingWork.run(priority: .userInitiated) {
                AgentSetupSummary.parse(try remote.run(AgentSetupSummary.command(home: home), timeout: 30))
            }
            guard let self else { return }
            self.loadingSetup = false
            if let summary = summary ?? nil {
                self.setup = summary
                if self.currentTab == .setup { self.rebuild() }
            }
            // The model row names Codex's models as its list does.
            if await self.context.refreshCodexModels(), self.currentTab == .setup { self.rebuild() }
        }
    }

    @objc private func pulledToRefresh() {
        loadSessions()
        pollLive()
    }

    @objc private func newSession() {
        presentNewSession(project: nil)
    }

    func presentNewSession(project: AgentProject?) {
        let form = AgentNewSessionViewController(
            context: context,
            projects: { [weak self] in AgentSessionScan.projects(self?.sessions ?? []) },
            selected: project
        )
        newSessionForm = form
        form.onStarted = { [weak self] agent, prompt, tappedAt in
            guard let self else { return }
            // A tab was just opened: a good moment to close the idle ones.
            let context = self.context
            Task { await context.closeIdleTabs(keep: [agent.id], force: true) }
            self.pollLive()
            self.navigationController?.pushViewController(
                AgentSessionViewController(context: self.context, session: nil, agent: agent, startedWith: prompt, startedAt: tappedAt),
                animated: true
            )
        }
        let nav = UINavigationController(rootViewController: form)
        nav.modalPresentationStyle = .formSheet
        present(nav, animated: true)
    }

    // MARK: - Data

    private func loadSessions() {
        guard let remote = context.remote else {
            loadState = .failed(MuxviewL10n.string("agent_connection_not_found"))
            rebuild()
            return
        }
        let home = context.home
        let known = context.knownSessions
        Task { [weak self] in
            do {
                let found = try await BlockingWork.run(priority: .userInitiated) { try remote.sessions(home: home, known: known) }
                guard let self else { return }
                self.context.remember(found)
                self.sessions = found
                self.loadState = .loaded
            } catch is CancellationError {
                return
            } catch {
                guard let self else { return }
                if self.sessions.isEmpty { self.loadState = .failed(error.localizedDescription) }
            }
            self?.refreshControl?.endRefreshing()
            self?.rebuild()
        }
    }

    private func pollLive() {
        guard !polling, let remote = context.remote else { return }
        guard remote.liveAllowed else {
            if live != nil {
                live = nil
                rebuild()
            }
            return
        }
        polling = true
        livePolls += 1
        let readsScreens = livePolls % 2 == 1
        let kind = context.kind
        let home = context.home
        sweepIdleTabs()
        Task { [weak self] in
            var state = try? await BlockingWork.run(priority: .utility) { try remote.liveState() }
            // A /new typed at the desk leaves Herdr, without its hook, naming the
            // session before; the list shows the one the pane runs now.
            if kind == .claude, case .running(let agents)? = state,
               let followed = try? await BlockingWork.run(priority: .utility, { remote.followClears(home: home, in: agents) }) {
                state = .running(followed)
            }
            // Herdr calls an agent that ended its turn finished, even while it
            // runs work in the background, and a Codex waiting at one of its
            // pickers idle; their screens say. Every other poll.
            var screens: [String: AgentRestingScreen]?
            if readsScreens, case .running(let agents)? = state {
                let resting = agents.filter { $0.kind == kind && $0.status.acceptsPrompt }
                screens = resting.isEmpty ? [:] : (try? await BlockingWork.run(priority: .utility) {
                    try remote.restingScreens(of: resting)
                })
            }
            guard let self else { return }
            self.polling = false
            var changed = false
            if let screens {
                let counts = screens.mapValues(\.background).filter { $0.value > 0 }
                let asking = Set(screens.filter(\.value.asking).keys)
                if counts != self.backgrounds || asking != self.asking {
                    self.backgrounds = counts
                    self.asking = asking
                    changed = true
                }
            }
            if let state {
                let shown = Self.marking(state, asking: self.asking)
                if shown != self.live {
                    self.live = shown
                    changed = true
                }
            }
            if changed { self.rebuild() }
        }
    }

    /// Closes the tabs that sat idle past the prompt cache, a few minutes
    /// apart at most; the list then shows those sessions as not running.
    private func sweepIdleTabs() {
        guard !sweeping else { return }
        sweeping = true
        let context = self.context
        Task { [weak self] in
            let closed = await context.closeIdleTabs()
            guard let self else { return }
            self.sweeping = false
            if !closed.isEmpty { self.pollLive() }
        }
    }

    /// Herdr's agents, with a Codex that waits at a picker shown as waiting.
    private static func marking(_ state: AgentLiveState, asking: Set<String>) -> AgentLiveState {
        guard !asking.isEmpty, case .running(let agents) = state else { return state }
        return .running(agents.map { asking.contains($0.id) && $0.status.acceptsPrompt ? $0.with(status: .blocked) : $0 })
    }

    private var liveAgents: [HerdrAgent] {
        if case .running(let agents) = live { return agents }
        return []
    }

    // MARK: - Sections

    private func rebuild() {
        switch currentTab {
        case .sessions: sections = sessionSections()
        case .projects: sections = projectSections()
        case .setup: sections = setupSections()
        }
        updateBarButtons()
        tableView.reloadData()
    }

    private func bannerSection() -> Section? {
        // The app only opens where Herdr keeps sessions running, but the
        // server may not have the program yet.
        if live == .notInstalled {
            return Section(title: nil, rows: [.banner(.installHerdr)])
        }
        // Herdr's session hook is not offered here: it changes the agent's own
        // settings, so a running session's page asks for it when the person
        // wants that session's whole conversation.
        return nil
    }

    private func sessionSections() -> [Section] {
        if isSearching, !sessions.isEmpty { return searchSections() }
        var out: [Section] = []
        if let banner = bannerSection() { out.append(banner) }

        let match = AgentLiveMatch.match(sessions: sessions, agents: liveAgents, kind: context.kind)
        var now: [Row] = []
        var liveIds = Set<String>()
        for session in sessions {
            if let agent = match.bySession[session.id] {
                now.append(.session(session, agent))
                liveIds.insert(session.id)
            }
        }
        // Running, with a session id, but its log is not listed yet.
        let listed = Set(sessions.map(\.id))
        for (id, agent) in match.bySession.sorted(by: { $0.key < $1.key }) where !listed.contains(id) {
            now.append(.liveOnly(agent))
        }
        now.append(contentsOf: match.unmatched.map(Row.liveOnly))
        // What needs the person comes first.
        now.sort { rank($0) < rank($1) }
        if !now.isEmpty { out.append(Section(title: MuxviewL10n.string("agent_now"), rows: now)) }

        switch loadState {
        case .loading where sessions.isEmpty:
            out.append(Section(title: nil, rows: [.loading]))
            return out
        case .failed(let message) where sessions.isEmpty:
            out.append(Section(title: nil, rows: [.note(message)]))
            return out
        default:
            break
        }

        let older = sessions.filter { !liveIds.contains($0.id) }
        let rest = older.prefix(shownSessions)
        if rest.isEmpty, now.isEmpty {
            out.append(Section(title: nil, rows: [.note(MuxviewL10n.string("agent_no_sessions"))]))
            return out
        }
        let calendar = Calendar.current
        var day: Date?
        for session in rest {
            let start = calendar.startOfDay(for: session.mtime)
            if start != day {
                day = start
                out.append(Section(title: Self.dayFormatter.string(from: start), rows: []))
            }
            out[out.count - 1].rows.append(.session(session, nil))
        }
        if older.count > rest.count { out.append(Section(title: nil, rows: [.loadingMore])) }
        return out
    }

    private func rank(_ row: Row) -> Int {
        let status: HerdrAgentStatus
        switch row {
        case .session(_, let agent): status = agent?.status ?? .unknown
        case .liveOnly(let agent): status = agent.status
        default: return 9
        }
        switch status {
        case .blocked: return 0
        case .done: return 1
        case .working: return 2
        case .idle, .unknown: return 3
        }
    }

    private func projectSections() -> [Section] {
        if case .loading = loadState, sessions.isEmpty { return [Section(title: nil, rows: [.loading])] }
        let projects = AgentSessionScan.projects(sessions)
        if projects.isEmpty {
            return [Section(title: nil, rows: [.note(MuxviewL10n.string("agent_no_sessions"))])]
        }
        return [Section(title: nil, rows: projects.map(Row.project))]
    }

    private func setupSections() -> [Section] {
        let kind = context.kind
        let counted: (AgentDocumentKind) -> Bool = { [setup] kind in (setup?.count(kind) ?? 0) > 0 }
        var instructions: [Row] = [.setup(.instructions)]
        var extend: [Row] = [.setup(.documents(.skill))]
        var settings: [Row] = []
        switch kind {
        case .claude:
            settings.append(.setup(.model))
            instructions.append(.setup(.documents(.memory)))
            // Rules and commands are older or rarer; they show once there are some.
            if counted(.rule) { instructions.append(.setup(.documents(.rule))) }
            extend.append(.setup(.documents(.subagent)))
            if counted(.command) { extend.append(.setup(.documents(.command))) }
            if !installedPlugins.isEmpty { extend.append(.setup(.plugins)) }
            settings.append(.setup(.permissions))
        case .codex:
            settings.append(.setup(.model))
            // Codex writes memories only where the feature is on; the row shows once there are some.
            if counted(.memory) { instructions.append(.setup(.documents(.memory))) }
            if !(setup?.codexPlugins.isEmpty ?? true) { extend.append(.setup(.plugins)) }
            settings.append(.setup(.codexApprovals))
            settings.append(.setup(.codexSandbox))
        case .grok:
            // Its settings are config.toml as it is; XFiles has no forms for them.
            if counted(.rule) { instructions.append(.setup(.documents(.rule))) }
            if counted(.subagent) { extend.append(.setup(.documents(.subagent))) }
        case .agy:
            break
        }
        if context.host.keepSessions != nil { settings.append(.setup(.keepRunning)) }
        settings.append(.setup(.settingsFile))
        var sections = [
            Section(title: MuxviewL10n.string("agent_instructions"), rows: instructions),
            Section(title: MuxviewL10n.string("agent_extend"), rows: extend),
            Section(
                title: MuxviewL10n.string("agent_settings"),
                rows: settings,
                footer: MuxviewL10n.format("agent_saved_to", AgentDisplay.path("~/" + kind.folderName), context.hostName)
            ),
        ]
        if context.canShowFiles { sections.append(Section(title: nil, rows: [.setup(.showFiles)])) }
        return sections
    }

    private var claudeSettings: AgentClaudeSettings? {
        guard context.kind == .claude, let data = setup?.settings else { return nil }
        return try? AgentClaudeSettings(settings: data)
    }

    private var codexConfig: String? {
        guard context.kind == .codex else { return nil }
        return setup?.settings.map { String(decoding: $0, as: UTF8.self) } ?? (setup == nil ? nil : "")
    }

    private var installedPlugins: [String] {
        setup?.installedPlugins.map(AgentPlugins.installed) ?? []
    }

    private static let dayFormatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateStyle = .medium
        formatter.timeStyle = .none
        formatter.doesRelativeDateFormatting = true
        return formatter
    }()

    // MARK: - Table

    override func numberOfSections(in tableView: UITableView) -> Int { sections.count }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        sections[section].rows.count
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        sections[section].title
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        sections[section].footer
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let row = sections[indexPath.section].rows[indexPath.row]
        if case .banner(let banner) = row {
            let cell = tableView.dequeueReusableCell(withIdentifier: AgentBannerCell.reuseId, for: indexPath) as! AgentBannerCell
            configure(cell, banner: banner)
            return cell
        }
        let cell = tableView.dequeueReusableCell(withIdentifier: "row", for: indexPath)
        cell.backgroundColor = VisualTokens.groupedCell
        cell.accessoryType = .none
        cell.accessoryView = nil
        cell.selectionStyle = .default
        cell.accessibilityIdentifier = nil
        var content = UIListContentConfiguration.subtitleCell()
        content.textProperties.numberOfLines = 2
        content.secondaryTextProperties.color = VisualTokens.metaLabel
        content.textToSecondaryTextVerticalPadding = 3
        switch row {
        case .banner:
            break
        case .session(let session, let agent):
            AgentRowStyle.configure(
                &content, session: session, agent: agent, projectName: projectName(session),
                background: agent.flatMap { backgrounds[$0.id] } ?? 0
            )
            cell.accessoryType = .disclosureIndicator
            cell.accessibilityIdentifier = "agent-session-\(session.id.prefix(8))"
        case .liveOnly(let agent):
            AgentRowStyle.configure(&content, liveOnly: agent, background: backgrounds[agent.id] ?? 0)
            cell.accessoryType = .disclosureIndicator
            cell.accessibilityIdentifier = "agent-live-\(agent.paneId)"
        case .project(let project):
            content.text = project.name
            content.secondaryText = project.cwd.map(AgentDisplay.path)
            content.image = UIImage(systemName: "folder")
            content.imageProperties.tintColor = VisualTokens.folderTint
            let count = UILabel()
            count.text = "\(project.sessions.count)"
            count.font = .preferredFont(forTextStyle: .body)
            count.textColor = VisualTokens.metaLabel
            count.sizeToFit()
            cell.accessoryView = count
            cell.accessibilityValue = MuxviewL10n.plural("agent_session_count", count: project.sessions.count)
        case .setup(let item):
            configure(&content, cell: cell, setup: item)
        case .note(let text):
            content.text = text
            content.textProperties.color = VisualTokens.metaLabel
            content.textProperties.numberOfLines = 0
            cell.selectionStyle = .none
        case .loading, .loadingMore:
            content.text = MuxviewL10n.string(row.isLoadingMore ? "agent_sessions_loading_more" : "agent_loading")
            content.textProperties.color = VisualTokens.metaLabel
            let spinner = UIActivityIndicatorView(style: .medium)
            spinner.startAnimating()
            cell.accessoryView = spinner
            cell.selectionStyle = .none
            if row.isLoadingMore { cell.accessibilityIdentifier = "agent-loading-more" }
        case .result(let session, let agent, let snippet):
            AgentRowStyle.configure(
                &content, session: session, agent: agent, projectName: projectName(session),
                background: agent.flatMap { backgrounds[$0.id] } ?? 0
            )
            if let snippet {
                AgentRowStyle.addSnippet(&content, snippet, query: searchQuery)
            }
            cell.accessoryType = .disclosureIndicator
            cell.accessibilityIdentifier = "agent-result-\(session.id.prefix(8))"
        case .searchProgress(let done, let total):
            content.text = MuxviewL10n.format("agent_search_progress", min(done, total), total)
            content.textProperties.color = VisualTokens.metaLabel
            content.textProperties.font = .preferredFont(forTextStyle: .footnote)
            let spinner = UIActivityIndicatorView(style: .medium)
            spinner.startAnimating()
            cell.accessoryView = spinner
            cell.selectionStyle = .none
            cell.accessibilityIdentifier = "agent-search-progress"
        }
        cell.contentConfiguration = content
        return cell
    }

    private func projectName(_ session: AgentSession) -> String {
        let cwd = session.cwd ?? knownCwd[session.projectKey]
        // A Codex log's own folder is the day it ran, not a project.
        guard session.hasProject || cwd != nil else { return "" }
        return AgentSessionScan.projectName(cwd: cwd, key: session.projectKey)
    }

    override func tableView(_ tableView: UITableView, willDisplay cell: UITableViewCell, forRowAt indexPath: IndexPath) {
        guard indexPath.section < sections.count, indexPath.row < sections[indexPath.section].rows.count else { return }
        switch sections[indexPath.section].rows[indexPath.row] {
        case .session(let session, _), .result(let session, _, _):
            details.want(session)
        case .project(let project):
            // The project's name and folder come from its newest log.
            if let newest = project.sessions.first { details.want(newest) }
        case .loadingMore:
            // The next page, once this pass of the table is over.
            DispatchQueue.main.async { [weak self] in
                guard let self, self.currentTab == .sessions, !self.isSearching else { return }
                self.shownSessions += Self.pageSize
                self.rebuild()
            }
        default:
            break
        }
    }

    /// The working folder of each project, from whichever of its logs named it.
    private var knownCwd: [String: String] {
        var map: [String: String] = [:]
        for session in sessions {
            if let cwd = session.cwd, map[session.projectKey] == nil { map[session.projectKey] = cwd }
        }
        return map
    }

    private func configure(_ content: inout UIListContentConfiguration, cell: UITableViewCell, setup item: SetupItem) {
        if case .showFiles = item {
            content.text = MuxviewL10n.string("agent_show_files")
            content.secondaryText = AgentDisplay.path("~/" + context.kind.folderName)
            content.textProperties.color = VisualTokens.accent
            return
        }
        // Title on the left, the current value or count on the right, like Settings.
        content = .valueCell()
        content.secondaryTextProperties.color = VisualTokens.metaLabel
        content.imageProperties.tintColor = VisualTokens.documentTint
        cell.accessoryType = .disclosureIndicator
        let count: (AgentDocumentKind) -> String? = { [setup] kind in
            guard let setup else { return nil }
            let n = setup.count(kind) + (kind == .skill ? setup.syncedSkills : 0)
            return kind == .memory ? MuxviewL10n.plural("agent_notes_count", count: n) : "\(n)"
        }
        switch item {
        case .instructions:
            content.text = MuxviewL10n.string("agent_global_instructions")
            content.secondaryText = context.kind == .agy ? "~/.gemini/GEMINI.md" : instructionsFileName
            content.image = UIImage(systemName: "doc.text")
            cell.accessibilityIdentifier = "agent-setup-instructions"
        case .documents(let kind):
            content.text = kind.listTitle
            content.secondaryText = count(kind)
            content.image = UIImage(systemName: Self.symbol(kind))
            cell.accessibilityIdentifier = "agent-setup-\(kind.rawValue)"
        case .plugins:
            content.text = MuxviewL10n.string("agent_plugins")
            content.secondaryText = "\(context.kind == .codex ? setup?.codexPlugins.count ?? 0 : installedPlugins.count)"
            content.image = UIImage(systemName: "puzzlepiece.extension")
            cell.accessibilityIdentifier = "agent-setup-plugins"
        case .model:
            content.text = MuxviewL10n.string("agent_model")
            if setup != nil {
                let model = context.kind == .claude
                    ? claudeSettings?.selectedModel
                    : codexConfig.flatMap { CodexConfigToml.value(CodexConfigToml.model, in: $0) }
                content.secondaryText = context.modelTitle(model)
            }
            content.image = UIImage(systemName: "cpu")
            cell.accessibilityIdentifier = "agent-setup-model"
        case .permissions:
            content.text = MuxviewL10n.string("agent_permissions")
            if setup != nil {
                let mode = claudeSettings?.permissionMode
                content.secondaryText = AgentSettingsCopy.modeTitle(mode == "manual" ? "default" : mode)
            }
            content.image = UIImage(systemName: "hand.raised")
            cell.accessibilityIdentifier = "agent-permissions-row"
        case .codexApprovals:
            content.text = MuxviewL10n.string("agent_approvals")
            content.secondaryText = codexValueTitle(CodexConfigToml.approvalPolicy)
            content.image = UIImage(systemName: "checkmark.shield")
            cell.accessibilityIdentifier = "agent-setup-approvals"
        case .codexSandbox:
            content.text = MuxviewL10n.string("agent_sandbox")
            content.secondaryText = codexValueTitle(CodexConfigToml.sandboxMode)
            content.image = UIImage(systemName: "shippingbox")
            cell.accessibilityIdentifier = "agent-setup-sandbox"
        case .settingsFile:
            content.text = context.kind.settingsFileName
            content.image = UIImage(systemName: "doc.badge.gearshape")
            cell.accessibilityIdentifier = "agent-setup-settings-file"
        case .keepRunning:
            content.text = MuxviewL10n.string("agent_keep_sessions")
            content.secondaryText = context.host.keepSessions?.value
            content.image = UIImage(systemName: "terminal")
            cell.accessibilityIdentifier = "agent-keep-running"
        case .showFiles:
            break
        }
    }

    /// The value a Codex picker row shows; "Custom" when the file sets it another way.
    private func codexValueTitle(_ key: String) -> String? {
        guard let config = codexConfig else { return nil }
        guard CodexConfigToml.editable(key, in: config) else { return MuxviewL10n.string("agent_codex_custom") }
        return AgentSettingsCopy.codexTitle(CodexConfigToml.value(key, in: config), key: key)
    }

    /// Codex reads AGENTS.override.md instead of AGENTS.md when it has text.
    private var instructionsFileName: String {
        context.kind == .codex && setup?.codexOverride == true ? "AGENTS.override.md" : context.kind.instructionsFileName
    }

    private static func symbol(_ kind: AgentDocumentKind) -> String {
        switch kind {
        case .skill: return "sparkles"
        case .subagent: return "person.2"
        case .command: return "command"
        case .memory: return "brain"
        case .rule: return "list.bullet.rectangle"
        }
    }

    private func configure(_ cell: AgentBannerCell, banner: Banner) {
        switch banner {
        case .installHerdr:
            cell.configure(
                title: MuxviewL10n.format("agent_mux_tip_missing_title", MuxviewL10n.string("agent_mux_herdr")),
                body: MuxviewL10n.format("agent_keep_body", context.hostName),
                action: context.host.keepSessions == nil ? nil : MuxviewL10n.string("agent_mux_tip_how_install"),
                busy: false
            ) { [weak self] in self?.presentKeepRunning() }
            cell.accessibilityIdentifier = "agent-banner-herdr"
        }
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        switch sections[indexPath.section].rows[indexPath.row] {
        case .session(let session, let agent):
            navigationController?.pushViewController(
                AgentSessionViewController(context: context, session: session, agent: agent), animated: true
            )
        case .liveOnly(let agent):
            navigationController?.pushViewController(
                AgentSessionViewController(context: context, session: nil, agent: agent), animated: true
            )
        case .result(let session, let agent, _):
            // The session opens with the words found, as Find shows them.
            navigationController?.pushViewController(
                AgentSessionViewController(context: context, session: session, agent: agent, find: searchQuery), animated: true
            )
        case .project(let project):
            let page = AgentProjectViewController(context: context, project: project, home: self)
            navigationController?.pushViewController(page, animated: true)
        case .setup(let item):
            open(item, row: tableView.cellForRow(at: indexPath))
        case .banner, .note, .loading, .loadingMore, .searchProgress:
            break
        }
    }

    // MARK: - Actions

    private func open(_ item: SetupItem, row: UITableViewCell?) {
        let home = context.home.path
        switch item {
        case .instructions:
            let path = context.kind == .codex
                ? (home as NSString).appendingPathComponent(instructionsFileName)
                : context.kind.instructionsPath(home: home)
            context.openFile(path: path, from: self, row: row)
        case .settingsFile:
            context.openFile(
                path: (home as NSString).appendingPathComponent(context.kind.settingsFileName),
                from: self, row: row
            )
        case .documents(let kind):
            navigationController?.pushViewController(
                AgentDocumentListViewController(context: context, kind: kind, projectNames: projectNamesByFolder),
                animated: true
            )
        case .plugins where context.kind == .codex:
            navigationController?.pushViewController(
                CodexPluginsViewController(context: context, plugins: setup?.codexPlugins ?? []),
                animated: true
            )
        case .plugins:
            navigationController?.pushViewController(
                AgentPluginsViewController(
                    context: context,
                    installed: installedPlugins,
                    enabled: claudeSettings?.enabledPlugins ?? [:]
                ),
                animated: true
            )
        case .model:
            pushModelPicker()
        case .permissions:
            navigationController?.pushViewController(AgentPermissionsViewController(context: context), animated: true)
        case .codexApprovals:
            pushCodexPicker(key: CodexConfigToml.approvalPolicy)
        case .codexSandbox:
            pushCodexPicker(key: CodexConfigToml.sandboxMode)
        case .keepRunning:
            presentKeepRunning()
        case .showFiles:
            context.showInFiles(path: home)
        }
    }

    /// Memory notes are kept per project folder; the lists name them like the Projects tab.
    private var projectNamesByFolder: [String: String] {
        var names: [String: String] = [:]
        for project in AgentSessionScan.projects(sessions) {
            names[(project.key as NSString).lastPathComponent] = project.name
        }
        return names
    }

    private func pushModelPicker() {
        let context = self.context
        let picker: AgentChoiceViewController
        switch context.kind {
        case .claude:
            let settings = claudeSettings ?? AgentClaudeSettings()
            picker = AgentChoiceViewController(
                title: MuxviewL10n.string("agent_model"),
                footer: MuxviewL10n.format("agent_saved_to", "settings.json", context.hostName),
                options: settings.offeredModels.map { AgentChoiceViewController.Option(
                    value: $0,
                    title: AgentSettingsCopy.modelTitle($0),
                    detail: AgentSettingsCopy.modelDetail($0, agent: context.kind)
                ) },
                selected: settings.selectedModel,
                allowsOther: true,
                identifier: "agent-model"
            ) { model in
                try await AgentSettingsCopy.editSettings(context) { try AgentClaudeSettings.applying(model: model, to: $0) }
            }
        case .codex:
            let current = codexConfig.flatMap { CodexConfigToml.value(CodexConfigToml.model, in: $0) }
            // The models Codex's `/model` lists, in its words; Other… takes any other name.
            let listed = (context.codexModels?.listed ?? []).map { model in
                AgentChoiceViewController.Option(value: model.slug, title: model.displayName, detail: model.summary)
            }
            picker = AgentChoiceViewController(
                title: MuxviewL10n.string("agent_model"),
                footer: MuxviewL10n.format("agent_saved_to", "config.toml", context.hostName),
                options: [.init(value: nil, title: AgentSettingsCopy.modelTitle(nil), detail: AgentSettingsCopy.modelDetail(nil, agent: .codex))] + listed,
                selected: current,
                allowsOther: true,
                identifier: "agent-model"
            ) { model in
                try await AgentSettingsCopy.editConfig(context) { CodexConfigToml.setting(CodexConfigToml.model, to: model, in: $0) }
            }
        case .grok, .agy:
            // No Model row: their settings files are opened as they are.
            return
        }
        navigationController?.pushViewController(picker, animated: true)
    }

    private func pushCodexPicker(key: String) {
        let context = self.context
        // Set another way (a table, or default_permissions over the sandbox): the file is the place to change it.
        if let config = codexConfig, !CodexConfigToml.editable(key, in: config) {
            context.openFile(path: (context.home.path as NSString).appendingPathComponent("config.toml"), from: self)
            return
        }
        let current = codexConfig.flatMap { CodexConfigToml.value(key, in: $0) }
        let values: [String?] = [nil] + (key == CodexConfigToml.approvalPolicy ? CodexConfigToml.approvalPolicies : CodexConfigToml.sandboxModes)
        let picker = AgentChoiceViewController(
            title: MuxviewL10n.string(key == CodexConfigToml.approvalPolicy ? "agent_approvals" : "agent_sandbox"),
            footer: MuxviewL10n.format("agent_saved_to", "config.toml", context.hostName),
            options: values.map { .init(
                value: $0,
                title: AgentSettingsCopy.codexTitle($0, key: key),
                detail: AgentSettingsCopy.codexDetail($0, key: key)
            ) },
            selected: current,
            identifier: key == CodexConfigToml.approvalPolicy ? "agent-approvals" : "agent-sandbox"
        ) { value in
            try await AgentSettingsCopy.editConfig(context) { CodexConfigToml.setting(key, to: value, in: $0) }
        }
        navigationController?.pushViewController(picker, animated: true)
    }

    /// The app's guide to keeping sessions running here, which also says how
    /// to install Herdr.
    private func presentKeepRunning() {
        guard let setting = context.host.keepSessions, presentedViewController == nil else { return }
        setting.open(self) { [weak self] in self?.keepSessionsChanged() }
    }

    /// The app's choice for this host changed and Herdr is still it: look again.
    private func keepSessionsChanged() {
        live = nil
        rebuild()
        pollLive()
    }
}

/// One project: its folder, and the sessions that ran there.
@MainActor
final class AgentProjectViewController: UITableViewController {
    private let context: AgentContext
    private var project: AgentProject
    private weak var home: AgentHomeViewController?
    private var actions: [(title: String, symbol: String, run: () -> Void)] = []
    private let details: AgentSessionDetailLoader

    init(context: AgentContext, project: AgentProject, home: AgentHomeViewController) {
        self.context = context
        self.project = project
        self.home = home
        details = AgentSessionDetailLoader(context: context)
        super.init(style: .insetGrouped)
        details.onLoaded = { [weak self] loaded in
            guard let self else { return }
            let old = self.project
            self.project = AgentProject(
                key: old.key, cwd: old.cwd, name: old.name,
                sessions: AgentSessionDetailLoader.merge(loaded, into: old.sessions)
            )
            self.tableView.reloadData()
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = project.name
        tableView.backgroundColor = VisualTokens.canvas
        // On iPad the rows keep a readable width instead of spanning the screen.
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "row")
        tableView.accessibilityIdentifier = "agent-project"
        if let cwd = project.cwd {
            if context.canShowFiles {
                actions.append((MuxviewL10n.string("agent_show_in_files"), "folder", { [weak self] in
                    self?.context.showInFiles(path: cwd)
                }))
            }
            if context.remote?.liveAllowed == true, context.home.binaryInstalled, !context.herdrMissing {
                actions.append((MuxviewL10n.string("agent_new_session"), "square.and.pencil", { [weak self] in
                    guard let self else { return }
                    self.home?.presentNewSession(project: self.project)
                }))
            }
        }
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        reload()
    }

    /// Back from a session, or from starting one here: the list is read again.
    private func reload() {
        guard let remote = context.remote else { return }
        let home = context.home
        let key = project.key
        let known = context.knownSessions
        Task { [weak self] in
            let found = try? await BlockingWork.run(priority: .userInitiated) { try remote.sessions(home: home, known: known) }
            guard let self, let found else { return }
            self.context.remember(found)
            guard let fresh = AgentSessionScan.projects(found).first(where: { $0.key == key }),
                  fresh != self.project
            else { return }
            self.project = fresh
            self.tableView.reloadData()
        }
    }

    override func tableView(_ tableView: UITableView, willDisplay cell: UITableViewCell, forRowAt indexPath: IndexPath) {
        guard !isActions(indexPath.section), indexPath.row < project.sessions.count else { return }
        details.want(project.sessions[indexPath.row])
    }

    override func numberOfSections(in tableView: UITableView) -> Int { actions.isEmpty ? 1 : 2 }

    private func isActions(_ section: Int) -> Bool { !actions.isEmpty && section == 0 }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        isActions(section) ? actions.count : project.sessions.count
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        isActions(section) ? nil : MuxviewL10n.plural("agent_session_count", count: project.sessions.count)
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        isActions(section) ? project.cwd : nil
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: "row", for: indexPath)
        cell.backgroundColor = VisualTokens.groupedCell
        var content = UIListContentConfiguration.subtitleCell()
        if isActions(indexPath.section) {
            let action = actions[indexPath.row]
            content.text = action.title
            content.textProperties.color = VisualTokens.accent
            content.image = UIImage(systemName: action.symbol)
            content.imageProperties.tintColor = VisualTokens.accent
            cell.accessoryType = .none
        } else {
            content.textProperties.numberOfLines = 2
            content.secondaryTextProperties.color = VisualTokens.metaLabel
            AgentRowStyle.configure(&content, session: project.sessions[indexPath.row], agent: nil, projectName: nil)
            cell.accessoryType = .disclosureIndicator
        }
        cell.contentConfiguration = content
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        if isActions(indexPath.section) {
            actions[indexPath.row].run()
        } else {
            navigationController?.pushViewController(
                AgentSessionViewController(context: context, session: project.sessions[indexPath.row], agent: nil),
                animated: true
            )
        }
    }
}

/// How a session reads in a list: its title, then state, project and time.
@MainActor
enum AgentRowStyle {
    static let waitingColor = UIColor { traits in
        traits.userInterfaceStyle == .dark
            ? UIColor(red: 1.0, green: 0.62, blue: 0.30, alpha: 1)
            : UIColor(red: 0.66, green: 0.28, blue: 0.04, alpha: 1) // #A8480A
    }

    static func statusText(_ status: HerdrAgentStatus) -> (text: String, color: UIColor) {
        switch status {
        case .blocked: return (MuxviewL10n.string("agent_waiting"), waitingColor)
        case .working: return (MuxviewL10n.string("agent_working"), VisualTokens.accent)
        case .done: return (MuxviewL10n.string("agent_finished"), VisualTokens.metaLabel)
        case .idle, .unknown: return (MuxviewL10n.string("agent_ready"), VisualTokens.metaLabel)
        }
    }

    private static let timeFormatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.dateStyle = .none
        formatter.timeStyle = .short
        return formatter
    }()

    /// `background`: how much the agent still runs in the background, for
    /// one that ended its turn ("Finished · 2 in the background").
    static func configure(
        _ content: inout UIListContentConfiguration,
        session: AgentSession,
        agent: HerdrAgent?,
        projectName: String?,
        background: Int = 0
    ) {
        // A title not read yet shows as a quiet mark, not as "Untitled".
        content.text = session.displayTitle ?? (session.needsDetails ? "…" : MuxviewL10n.string("agent_untitled"))
        var parts: [String] = []
        if let projectName, !projectName.isEmpty { parts.append(projectName) }
        parts.append(timeFormatter.string(from: session.mtime))
        setSecondary(&content, status: agent?.status, background: background, rest: parts)
    }

    /// The words a search found under the row's own line, the match in bold.
    static func addSnippet(_ content: inout UIListContentConfiguration, _ snippet: String, query: String) {
        let font = UIFont.preferredFont(forTextStyle: .footnote)
        let line = NSMutableAttributedString(attributedString: content.secondaryAttributedText ?? NSAttributedString())
        let words = NSMutableAttributedString(string: (line.length > 0 ? "\n" : "") + "…" + snippet + "…", attributes: [
            .font: font, .foregroundColor: UIColor.secondaryLabel,
        ])
        let bold = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: font.pointSize, weight: .semibold))
        for range in TranscriptSearch.ranges(of: query, in: words.string as NSString) {
            words.addAttributes([.font: bold, .foregroundColor: UIColor.label], range: range)
        }
        line.append(words)
        content.secondaryAttributedText = line
        content.secondaryTextProperties.numberOfLines = 4
    }

    static func configure(_ content: inout UIListContentConfiguration, liveOnly agent: HerdrAgent, background: Int = 0) {
        content.text = agent.sessionTitle ?? MuxviewL10n.string("agent_untitled")
        let folder = agent.cwd.map { ($0 as NSString).lastPathComponent } ?? ""
        setSecondary(&content, status: agent.status, background: background, rest: folder.isEmpty ? [] : [folder])
    }

    private static func setSecondary(
        _ content: inout UIListContentConfiguration,
        status: HerdrAgentStatus?,
        background: Int,
        rest: [String]
    ) {
        let font = UIFont.preferredFont(forTextStyle: .footnote)
        let line = NSMutableAttributedString()
        if let status {
            var shown = statusText(status)
            if background > 0, status.acceptsPrompt {
                shown.text = MuxviewL10n.format("agent_status_background", shown.text, background)
            }
            line.append(NSAttributedString(string: shown.text, attributes: [
                .font: UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: font.pointSize, weight: .semibold)),
                .foregroundColor: shown.color,
            ]))
        }
        let tail = rest.joined(separator: " · ")
        if !tail.isEmpty {
            line.append(NSAttributedString(
                string: (line.length > 0 ? " · " : "") + tail,
                attributes: [.font: font, .foregroundColor: VisualTokens.metaLabel]
            ))
        }
        content.secondaryAttributedText = line
    }
}

/// A card that explains what is missing and offers the one step that adds it.
final class AgentBannerCell: UITableViewCell {
    static let reuseId = "agent-banner"
    private let titleLabel = UILabel()
    private let bodyLabel = UILabel()
    private let button = UIButton(configuration: .borderedProminent())
    private var onTap: (() -> Void)?

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        selectionStyle = .none
        backgroundColor = VisualTokens.groupedCell
        titleLabel.font = .preferredFont(forTextStyle: .headline)
        titleLabel.numberOfLines = 0
        titleLabel.adjustsFontForContentSizeCategory = true
        bodyLabel.font = .preferredFont(forTextStyle: .subheadline)
        bodyLabel.textColor = VisualTokens.metaLabel
        bodyLabel.numberOfLines = 0
        bodyLabel.adjustsFontForContentSizeCategory = true
        button.configuration?.cornerStyle = .capsule
        button.configuration?.baseBackgroundColor = VisualTokens.accent
        button.addAction(UIAction { [weak self] _ in self?.onTap?() }, for: .touchUpInside)
        let stack = UIStackView(arrangedSubviews: [titleLabel, bodyLabel, button])
        stack.axis = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.setCustomSpacing(12, after: bodyLabel)
        stack.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: contentView.topAnchor, constant: 16),
            stack.bottomAnchor.constraint(equalTo: contentView.bottomAnchor, constant: -16),
            stack.leadingAnchor.constraint(equalTo: contentView.layoutMarginsGuide.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: contentView.layoutMarginsGuide.trailingAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// No `action`: the card only says what is missing.
    func configure(title: String, body: String, action: String?, busy: Bool, onTap: @escaping () -> Void) {
        titleLabel.text = title
        bodyLabel.text = body
        button.isHidden = action == nil
        button.configuration?.title = action
        button.configuration?.showsActivityIndicator = busy
        button.isEnabled = !busy
        self.onTap = onTap
    }
}

#endif
