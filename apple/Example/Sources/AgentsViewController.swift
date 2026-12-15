import MuxviewCore
import MuxviewUI
import UIKit

/// The coding agents on one host. The first visit asks whether to trust the
/// host's key; a tap on an agent opens Muxview's screens for it.
@MainActor
final class AgentsViewController: UITableViewController {
    private let model: ExampleModel
    private var host: SavedHost
    private var remote: AgentRemote?
    private var homes: [AgentHome] = []
    private var looking: Task<Void, Never>?

    init(model: ExampleModel, host: SavedHost) {
        self.model = model
        self.host = host
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = host.name
        navigationItem.largeTitleDisplayMode = .never
        let edit = UIBarButtonItem(systemItem: .edit, primaryAction: UIAction { [weak self] _ in self?.edit() })
        edit.accessibilityIdentifier = "example-edit-host"
        navigationItem.rightBarButtonItem = edit
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "agent")
        look()
    }

    /// Asks the host which agents it has; the person waits on a spinner.
    private func look() {
        looking?.cancel()
        homes = []
        tableView.reloadData()
        let spinner = UIActivityIndicatorView(style: .medium)
        spinner.startAnimating()
        tableView.backgroundView = spinner
        let remote = AgentRemote(host: model.connection(host))
        self.remote = remote
        looking = Task { [weak self] in
            let result = await Task.detached { Result { try remote.probeServer().homes } }.value
            guard let self, !Task.isCancelled else { return }
            switch result {
            case .success(let found): show(found)
            case .failure(let key as UnknownHostKey): askToTrust(key)
            case .failure(let error): showMessage(error.localizedDescription, button: "Try Again")
            }
        }
    }

    private func show(_ found: [AgentHome]) {
        homes = found
        tableView.backgroundView = nil
        tableView.reloadData()
        if found.isEmpty {
            showMessage(
                "No coding agents on \(host.name): no ~/.claude, ~/.codex, ~/.grok or ~/.gemini/antigravity-cli.",
                button: "Look Again"
            )
        }
    }

    private func showMessage(_ text: String, button: String) {
        tableView.backgroundView = MessageView(title: nil, detail: text, action: (button, { [weak self] in self?.look() }))
    }

    /// The host's key, the first time or when it changed. Trusted, it is kept
    /// with the host and the look starts again.
    private func askToTrust(_ key: UnknownHostKey) {
        tableView.backgroundView = nil
        let changed = !host.fingerprint.isEmpty
        let title = changed ? "\(host.name)'s key changed" : "Trust \(host.name)?"
        let message = changed
            ? "It now shows this \(key.type) key:\n\(key.fingerprint)\n\nA changed key can mean someone is between you and the host. Trust it only if you know why it changed."
            : "It shows this \(key.type) key:\n\(key.fingerprint)\n\nCompare it with the host's own (ssh-keygen -lf on the host's key file) before you trust it."
        let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "Cancel", style: .cancel) { [weak self] _ in
            self?.navigationController?.popViewController(animated: true)
        })
        alert.addAction(UIAlertAction(title: "Trust", style: changed ? .destructive : .default) { [weak self] _ in
            guard let self else { return }
            host.fingerprint = key.fingerprint
            model.store.save(host)
            look()
        })
        present(alert, animated: true)
    }

    private func edit() {
        let form = HostFormViewController(host: host) { [weak self] saved in
            guard let self else { return }
            model.store.save(saved)
            host = saved
            title = saved.name
            look()
        }
        present(UINavigationController(rootViewController: form), animated: true)
    }

    private func open(_ home: AgentHome) {
        guard let remote else { return }
        let app = ExampleAppHost(
            ssh: model.connection(host),
            remote: remote,
            home: home,
            memory: model.memory(host, home)
        ) { [weak self] in
            self?.dismiss(animated: true)
        }
        let screens = AgentApp.viewController(home: home, host: app)
        screens.modalPresentationStyle = .fullScreen
        present(screens, animated: true)
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        homes.count
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let home = homes[indexPath.row]
        let cell = tableView.dequeueReusableCell(withIdentifier: "agent", for: indexPath)
        var content = UIListContentConfiguration.subtitleCell()
        content.text = home.kind.displayName
        content.secondaryText = home.path + (home.binaryInstalled ? "" : "\nIts command is not on PATH: history only.")
        content.secondaryTextProperties.color = .secondaryLabel
        cell.contentConfiguration = content
        cell.accessoryType = .disclosureIndicator
        cell.accessibilityIdentifier = "example-agent-\(home.kind.rawValue)"
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        open(homes[indexPath.row])
    }
}
