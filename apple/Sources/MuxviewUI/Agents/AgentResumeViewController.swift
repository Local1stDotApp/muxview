#if canImport(UIKit)
import MuxviewCore
import UIKit

/// The folder's other sessions, for a conversation's `/resume`: a pick goes
/// back to one.
@MainActor
final class AgentResumeViewController: UITableViewController, UISearchResultsUpdating {
    /// Goes back to a session, and gives what shows it once the list is away.
    typealias Pick = (AgentSession) async throws -> (() -> Void)?

    private enum Row {
        case session(AgentSession, HerdrAgent?)
        case loading(more: Bool)
        case note(String, id: String)
    }

    private let conversation: AgentConversation
    private let onPick: Pick
    /// Takes a pick's failure once the list is away.
    private let onLateFailure: (Error) -> Void
    private let searchController = UISearchController(searchResultsController: nil)
    private var words: String
    private var limit = AgentHomeViewController.pageSize
    /// What was found for `words`; nil until the server answers.
    private var found: AgentConversation.Resumable?
    private var failure: String?
    /// Counts what was asked for: an answer to anything but the last is dropped.
    private var asked = 0
    private var loading = false
    private var debounce: Timer?
    /// The session picked, while the agent goes back to it.
    private var picked: String?
    private var sections: [(title: String?, rows: [Row])] = []

    /// Shows the list over `presenter`, with `words` in its search field.
    static func present(
        conversation: AgentConversation, words: String, from presenter: UIViewController,
        onLateFailure: @escaping (Error) -> Void, onPick: @escaping Pick
    ) {
        let nav = UINavigationController(rootViewController: AgentResumeViewController(
            conversation: conversation, words: words, onLateFailure: onLateFailure, onPick: onPick
        ))
        nav.modalPresentationStyle = .formSheet
        presenter.present(nav, animated: true)
    }

    private init(
        conversation: AgentConversation, words: String, onLateFailure: @escaping (Error) -> Void, onPick: @escaping Pick
    ) {
        self.conversation = conversation
        self.words = words
        self.onLateFailure = onLateFailure
        self.onPick = onPick
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = MuxviewL10n.string("agent_resume_title")
        tableView.backgroundColor = VisualTokens.canvas
        tableView.accessibilityIdentifier = "agent-resume"
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "row")
        let cancel = UIBarButtonItem(barButtonSystemItem: .cancel, target: self, action: #selector(cancel))
        cancel.accessibilityIdentifier = "agent-resume-cancel"
        navigationItem.leftBarButtonItem = cancel
        searchController.obscuresBackgroundDuringPresentation = false
        searchController.searchBar.placeholder = MuxviewL10n.string("agent_search_sessions")
        searchController.searchBar.searchTextField.accessibilityIdentifier = "agent-resume-search"
        searchController.searchBar.text = words
        searchController.searchResultsUpdater = self
        navigationItem.preferredSearchBarPlacement = .stacked
        navigationItem.hidesSearchBarWhenScrolling = false
        navigationItem.searchController = searchController
        load()
    }

    @objc private func cancel() {
        leave()
    }

    /// Closes the sheet, with its search field in use or not.
    private func leave(then done: (() -> Void)? = nil) {
        presentingViewController?.dismiss(animated: true, completion: done)
    }

    // MARK: - Data

    func updateSearchResults(for searchController: UISearchController) {
        let typed = (searchController.searchBar.text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard typed != words else { return }
        words = typed
        limit = AgentHomeViewController.pageSize
        found = nil
        failure = nil
        asked += 1
        rebuild()
        debounce?.invalidate()
        debounce = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: false) { [weak self] _ in
            Task { @MainActor in self?.load() }
        }
    }

    private func load() {
        asked += 1
        loading = true
        rebuild()
        let (turn, conversation, words, limit) = (asked, conversation, words, limit)
        Task { [weak self] in
            let result: Result<AgentConversation.Resumable, Error>
            do {
                result = .success(try await BlockingWork.run(priority: .userInitiated) {
                    try conversation.resumable(words, limit: limit)
                })
            } catch {
                result = .failure(error)
            }
            guard let self, self.asked == turn else { return }
            self.loading = false
            switch result {
            case .success(let found): self.found = found
            case .failure(let error): self.failure = error.localizedDescription
            }
            self.rebuild()
        }
    }

    /// The sessions under their days, as the agent's own list has them.
    private func rebuild() {
        sections = []
        var day: Date?
        for session in found?.sessions ?? [] {
            let start = Calendar.current.startOfDay(for: session.mtime)
            if start != day {
                day = start
                sections.append((AgentHomeViewController.dayFormatter.string(from: start), []))
            }
            sections[sections.count - 1].rows.append(.session(session, found?.running[session.id.lowercased()]))
        }
        if let failure {
            sections.append((nil, [.note(failure, id: "agent-resume-failed")]))
        } else if found == nil || found?.more == true {
            sections.append((nil, [.loading(more: found != nil)]))
        } else if sections.isEmpty {
            let none = MuxviewL10n.string(words.isEmpty ? "agent_resume_none" : "agent_search_none")
            sections.append((nil, [.note(none, id: "agent-resume-none")]))
        }
        tableView.reloadData()
    }

    // MARK: - Table

    override func numberOfSections(in tableView: UITableView) -> Int { sections.count }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        sections[section].rows.count
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        sections[section].title
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: "row", for: indexPath)
        cell.backgroundColor = VisualTokens.groupedCell
        cell.accessoryType = .none
        cell.accessoryView = nil
        cell.selectionStyle = .none
        var content = UIListContentConfiguration.subtitleCell()
        content.textProperties.numberOfLines = 2
        content.textToSecondaryTextVerticalPadding = 3
        switch sections[indexPath.section].rows[indexPath.row] {
        case .session(let session, let agent):
            AgentRowStyle.configure(&content, session: session, agent: agent, projectName: nil)
            cell.selectionStyle = .default
            cell.accessoryType = .disclosureIndicator
            if session.id == picked { cell.accessoryView = AgentRowSpinner.view() }
            cell.accessibilityIdentifier = "agent-resume-\(session.id.prefix(8))"
        case .loading(let more):
            content.text = MuxviewL10n.string(more ? "agent_sessions_loading_more" : "agent_loading")
            content.textProperties.color = VisualTokens.metaLabel
            cell.accessoryView = AgentRowSpinner.view()
            cell.accessibilityIdentifier = "agent-resume-loading"
        case .note(let text, let id):
            content.text = text
            content.textProperties.color = VisualTokens.metaLabel
            content.textProperties.numberOfLines = 0
            cell.accessibilityIdentifier = id
        }
        cell.contentConfiguration = content
        return cell
    }

    override func tableView(_ tableView: UITableView, willDisplay cell: UITableViewCell, forRowAt indexPath: IndexPath) {
        guard case .loading(more: true) = sections[indexPath.section].rows[indexPath.row] else { return }
        // The next page, once this pass of the table is over.
        DispatchQueue.main.async { [weak self] in
            guard let self, !self.loading, self.found?.more == true else { return }
            self.limit += AgentHomeViewController.pageSize
            self.load()
        }
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        guard picked == nil, case .session(let session, _) = sections[indexPath.section].rows[indexPath.row] else { return }
        picked = session.id
        tableView.reloadData()
        Task { [weak self, onPick, onLateFailure] in
            var arrive: (() -> Void)?
            var failure: Error?
            do {
                arrive = try await onPick(session)
            } catch {
                failure = error
            }
            // Pulled at just now, the sheet may still spring back.
            while let nav = self?.navigationController, nav.isBeingDismissed, nav.viewIfLoaded?.window != nil {
                try? await Task.sleep(nanoseconds: 50_000_000)
            }
            // Dismissed meanwhile: nothing opens over what the person went on to.
            guard let self, self.viewIfLoaded?.window != nil else {
                if let failure { onLateFailure(failure) }
                return
            }
            self.picked = nil
            self.tableView.reloadData()
            if let failure {
                AgentAlert.show(failure, from: self)
            } else {
                self.leave(then: arrive)
            }
        }
    }
}
#endif
