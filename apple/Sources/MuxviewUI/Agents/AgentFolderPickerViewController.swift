#if canImport(UIKit)
import MuxviewCore
import UIKit

/// Picks the folder a new session starts in: any folder on the server, or
/// one made here. Each folder is a screen of its own, so Back goes up, from
/// the folder the picker opens in to the top of the disk.
@MainActor
final class AgentFolderPickerViewController: UITableViewController {
    private enum State {
        case loading
        case ready
        case failed(String)
    }

    private enum Section: Int, CaseIterable { case new, folders }

    private let context: AgentContext
    private let path: String
    private let onPick: (String) -> Void
    private var state: State = .loading
    private var folders: [AgentFolder] = []
    private var loading = false
    private var making = false

    /// Shows the picker over `presenter`, open at `path`.
    static func present(
        context: AgentContext,
        at path: String,
        from presenter: UIViewController,
        onPick: @escaping (String) -> Void
    ) {
        var paths = [path]
        while let last = paths.last, last != "/", last.hasPrefix("/") {
            paths.append((last as NSString).deletingLastPathComponent)
        }
        let nav = UINavigationController()
        nav.modalPresentationStyle = .formSheet
        nav.setViewControllers(
            paths.reversed().map { AgentFolderPickerViewController(context: context, path: $0, onPick: onPick) },
            animated: false
        )
        presenter.present(nav, animated: true)
    }

    private init(context: AgentContext, path: String, onPick: @escaping (String) -> Void) {
        self.context = context
        self.path = path
        self.onPick = onPick
        super.init(style: .insetGrouped)
        // Set here: the screens under this one in the stack name themselves
        // in Back's menu before they are shown.
        title = path == "/" ? "/" : (path as NSString).lastPathComponent
        navigationItem.backButtonDisplayMode = .minimal
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        tableView.backgroundColor = VisualTokens.canvas
        tableView.accessibilityIdentifier = "agent-folders"
        let cancel = UIBarButtonItem(barButtonSystemItem: .cancel, target: self, action: #selector(cancel))
        cancel.accessibilityIdentifier = "agent-folder-cancel"
        navigationItem.leftItemsSupplementBackButton = true
        navigationItem.leftBarButtonItem = cancel
        let choose = UIBarButtonItem(
            title: MuxviewL10n.string("agent_choose"), style: .done, target: self, action: #selector(choose)
        )
        choose.accessibilityIdentifier = "agent-folder-choose"
        navigationItem.rightBarButtonItem = choose
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        // Back from a folder made here: it shows in the list.
        reload()
    }

    private func reload() {
        guard !loading, let remote = context.remote else { return }
        loading = true
        let path = self.path
        Task { [weak self] in
            var found: [AgentFolder]?
            var failure = ""
            do {
                found = try await BlockingWork.run(priority: .userInitiated) { try remote.folders(in: path) }
            } catch {
                failure = error.localizedDescription
            }
            guard let self else { return }
            self.loading = false
            if let found {
                self.folders = found
                self.state = .ready
            } else {
                self.folders = []
                self.state = .failed(failure)
            }
            self.update()
        }
    }

    private func update() {
        if case .failed = state {
            navigationItem.rightBarButtonItem?.isEnabled = false
        } else {
            navigationItem.rightBarButtonItem?.isEnabled = !making
        }
        tableView.reloadData()
    }

    // MARK: - Table

    override func numberOfSections(in tableView: UITableView) -> Int { Section.allCases.count }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        switch (Section(rawValue: section), state) {
        case (.new, .failed): return 0
        case (.new, _), (.folders, .loading), (.folders, .failed): return 1
        case (.folders, .ready): return max(1, folders.count)
        case (nil, _): return 0
        }
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        section == 0 ? AgentDisplay.path(path) : nil
    }

    override func tableView(
        _ tableView: UITableView, willDisplayHeaderView view: UIView, forSection section: Int
    ) {
        // A path is shown as it is written, never in capitals.
        guard let header = view as? UITableViewHeaderFooterView else { return }
        var content = header.defaultContentConfiguration()
        content.text = AgentDisplay.path(path)
        content.textProperties.transform = .none
        content.textProperties.lineBreakMode = .byTruncatingHead
        content.textProperties.numberOfLines = 2
        header.contentConfiguration = content
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        cell.backgroundColor = VisualTokens.groupedCell
        var content = cell.defaultContentConfiguration()
        if indexPath.section == Section.new.rawValue {
            content.text = MuxviewL10n.string("agent_new_folder")
            content.textProperties.color = VisualTokens.accent
            content.image = UIImage(systemName: "folder.badge.plus")
            content.imageProperties.tintColor = VisualTokens.accent
            cell.accessibilityIdentifier = "agent-folder-new"
            if making { cell.accessoryView = spinner() }
            cell.contentConfiguration = content
            return cell
        }
        switch state {
        case .loading:
            content.text = MuxviewL10n.string("agent_loading")
            content.textProperties.color = .secondaryLabel
            cell.selectionStyle = .none
            cell.accessoryView = spinner()
        case .failed(let message):
            content.text = message
            content.textProperties.color = .secondaryLabel
            cell.selectionStyle = .none
            cell.accessibilityIdentifier = "agent-folder-failed"
        case .ready where folders.isEmpty:
            content.text = MuxviewL10n.string("agent_no_folders")
            content.textProperties.color = .secondaryLabel
            cell.selectionStyle = .none
            cell.accessibilityIdentifier = "agent-folder-none"
        case .ready:
            let folder = folders[indexPath.row]
            let hidden = folder.name.hasPrefix(".")
            content.text = folder.name
            content.textProperties.color = hidden ? .secondaryLabel : .label
            content.image = UIImage(systemName: "folder")
            content.imageProperties.tintColor = VisualTokens.metaLabel
            cell.accessoryType = .disclosureIndicator
            cell.accessibilityIdentifier = "agent-folder-" + folder.name
        }
        cell.contentConfiguration = content
        return cell
    }

    private func spinner() -> UIActivityIndicatorView {
        let spinner = UIActivityIndicatorView(style: .medium)
        spinner.startAnimating()
        return spinner
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        if indexPath.section == Section.new.rawValue {
            askForName()
        } else if case .ready = state, folders.indices.contains(indexPath.row) {
            open(folders[indexPath.row].path)
        }
    }

    private func open(_ path: String) {
        navigationController?.pushViewController(
            AgentFolderPickerViewController(context: context, path: path, onPick: onPick), animated: true
        )
    }

    // MARK: - Actions

    private func askForName() {
        guard !making else { return }
        let alert = UIAlertController(
            title: MuxviewL10n.string("agent_new_folder"), message: nil, preferredStyle: .alert
        )
        let create = UIAlertAction(title: MuxviewL10n.string("agent_create"), style: .default) { [weak self, weak alert] _ in
            guard let name = alert?.textFields?.first?.text else { return }
            self?.make(name)
        }
        create.isEnabled = false
        alert.addTextField { field in
            field.placeholder = MuxviewL10n.string("agent_name")
            field.autocapitalizationType = .none
            field.autocorrectionType = .no
            field.smartDashesType = .no
            field.smartQuotesType = .no
            field.accessibilityIdentifier = "agent-folder-name"
            field.addAction(UIAction { [weak create] action in
                let text = (action.sender as? UITextField)?.text ?? ""
                create?.isEnabled = !text.trimmingCharacters(in: .whitespaces).isEmpty && !text.contains("/")
            }, for: .editingChanged)
        }
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        alert.addAction(create)
        alert.preferredAction = create
        present(alert, animated: true)
    }

    /// Makes the folder and opens it, where Choose takes it.
    private func make(_ name: String) {
        guard !making, let remote = context.remote else { return }
        making = true
        update()
        let parent = path
        Task { [weak self] in
            var made: String?
            var failure: String?
            do {
                made = try await BlockingWork.run(priority: .userInitiated) {
                    try remote.makeFolder(in: parent, name: name)
                }
            } catch {
                failure = error.localizedDescription
            }
            guard let self else { return }
            self.making = false
            self.update()
            // Left meanwhile: the folder is there, and nothing opens.
            guard self.navigationController?.topViewController === self else { return }
            if let made {
                self.open(made)
            } else if let failure {
                AgentAlert.show(message: failure, from: self)
            }
        }
    }

    @objc private func cancel() {
        dismiss(animated: true)
    }

    @objc private func choose() {
        onPick(path)
        dismiss(animated: true)
    }
}
#endif
