import UIKit

/// The hosts the person added. A tap shows the agents on one.
@MainActor
final class HostsViewController: UITableViewController {
    private let model: ExampleModel
    private var hosts: [SavedHost] = []

    init(model: ExampleModel) {
        self.model = model
        super.init(style: .insetGrouped)
        title = "Hosts"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func viewDidLoad() {
        super.viewDidLoad()
        let add = UIBarButtonItem(systemItem: .add, primaryAction: UIAction { [weak self] _ in self?.add() })
        add.accessibilityLabel = "Add Host"
        add.accessibilityIdentifier = "example-add-host"
        navigationItem.rightBarButtonItem = add
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "host")
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        reload()
    }

    private func reload() {
        hosts = model.store.all()
        tableView.reloadData()
        tableView.backgroundView = hosts.isEmpty
            ? MessageView(
                title: "No hosts yet",
                detail: "Add a machine you reach over SSH. Its coding agents show here, and the sessions Herdr keeps running there."
            )
            : nil
    }

    private func add() {
        let form = HostFormViewController(host: nil) { [weak self] saved in
            guard let self else { return }
            model.store.save(saved)
            reload()
            navigationController?.pushViewController(AgentsViewController(model: model, host: saved), animated: true)
        }
        present(UINavigationController(rootViewController: form), animated: true)
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        hosts.count
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let host = hosts[indexPath.row]
        let cell = tableView.dequeueReusableCell(withIdentifier: "host", for: indexPath)
        var content = UIListContentConfiguration.subtitleCell()
        content.text = host.name
        content.secondaryText = host.summary
        content.secondaryTextProperties.color = .secondaryLabel
        cell.contentConfiguration = content
        cell.accessoryType = .disclosureIndicator
        cell.accessibilityIdentifier = "example-host"
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        navigationController?.pushViewController(AgentsViewController(model: model, host: hosts[indexPath.row]), animated: true)
    }

    override func tableView(
        _ tableView: UITableView,
        trailingSwipeActionsConfigurationForRowAt indexPath: IndexPath
    ) -> UISwipeActionsConfiguration? {
        let host = hosts[indexPath.row]
        let remove = UIContextualAction(style: .destructive, title: "Remove") { [weak self] _, _, finished in
            self?.confirmRemoving(host)
            finished(false)
        }
        return UISwipeActionsConfiguration(actions: [remove])
    }

    private func confirmRemoving(_ host: SavedHost) {
        let alert = UIAlertController(
            title: nil,
            message: "Remove \(host.name)? Its sign-in and trusted key are forgotten on this phone. Nothing changes on the host.",
            preferredStyle: .alert
        )
        alert.addAction(UIAlertAction(title: "Cancel", style: .cancel))
        alert.addAction(UIAlertAction(title: "Remove", style: .destructive) { [weak self] _ in
            self?.model.remove(host)
            self?.reload()
        })
        present(alert, animated: true)
    }
}

/// Where a host is and how to sign in. Save hands the host back.
@MainActor
final class HostFormViewController: UITableViewController {
    private enum Field: Int, CaseIterable {
        case name, address, port, user, password

        var title: String {
            switch self {
            case .name: "Name"
            case .address: "Address"
            case .port: "Port"
            case .user: "User"
            case .password: "Password"
            }
        }
    }

    private let initial: SavedHost?
    private let onSave: (SavedHost) -> Void
    private var values: [Field: String]
    private var herdr: Bool
    private lazy var saveButton = UIBarButtonItem(
        title: "Save",
        primaryAction: UIAction { [weak self] _ in self?.save() }
    )

    init(host: SavedHost?, onSave: @escaping (SavedHost) -> Void) {
        initial = host
        self.onSave = onSave
        values = [
            .name: host?.name ?? "",
            .address: host?.address ?? "",
            .port: String(host?.port ?? 22),
            .user: host?.user ?? "",
            .password: host?.password ?? "",
        ]
        herdr = host?.herdr ?? true
        super.init(style: .insetGrouped)
        title = host == nil ? "Add Host" : "Edit Host"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override func viewDidLoad() {
        super.viewDidLoad()
        navigationItem.leftBarButtonItem = UIBarButtonItem(
            systemItem: .cancel,
            primaryAction: UIAction { [weak self] _ in self?.dismiss(animated: true) }
        )
        saveButton.style = .done
        saveButton.accessibilityIdentifier = "example-save-host"
        navigationItem.rightBarButtonItem = saveButton
        tableView.keyboardDismissMode = .interactive
        updateSave()
    }

    private var port: Int? {
        Int(values[.port, default: ""]).flatMap { (1...65535).contains($0) ? $0 : nil }
    }

    private func value(_ field: Field) -> String {
        values[field, default: ""].trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func updateSave() {
        saveButton.isEnabled = !value(.address).isEmpty && !value(.user).isEmpty && port != nil
            && !values[.password, default: ""].isEmpty
    }

    private func save() {
        guard let port else { return }
        let address = value(.address)
        let moved = initial.map { $0.address != address || $0.port != port } ?? false
        var host = initial ?? SavedHost(name: "", address: "", user: "", password: "")
        host.name = value(.name).isEmpty ? address : value(.name)
        host.address = address
        host.port = port
        host.user = value(.user)
        host.password = values[.password, default: ""]
        host.herdr = herdr
        // A host that moved shows its key again before it is trusted.
        if moved { host.fingerprint = "" }
        let onSave = self.onSave
        dismiss(animated: true) { onSave(host) }
    }

    override func numberOfSections(in tableView: UITableView) -> Int { 2 }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        section == 0 ? Field.allCases.count : 1
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        section == 1 ? "Off: only the sessions' history shows." : nil
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        cell.selectionStyle = .none
        guard indexPath.section == 0, let field = Field(rawValue: indexPath.row) else {
            var content = cell.defaultContentConfiguration()
            content.text = "Herdr keeps sessions running"
            cell.contentConfiguration = content
            let toggle = UISwitch()
            toggle.isOn = herdr
            toggle.accessibilityIdentifier = "example-herdr"
            toggle.addAction(UIAction { [weak self, weak toggle] _ in self?.herdr = toggle?.isOn ?? true }, for: .valueChanged)
            cell.accessoryView = toggle
            return cell
        }
        let label = UILabel()
        label.text = field.title
        label.font = .preferredFont(forTextStyle: .body)
        label.setContentHuggingPriority(.required, for: .horizontal)
        label.widthAnchor.constraint(equalToConstant: 96).isActive = true
        let text = UITextField()
        text.text = values[field]
        text.font = .preferredFont(forTextStyle: .body)
        text.clearButtonMode = .whileEditing
        text.autocapitalizationType = .none
        text.autocorrectionType = .no
        text.spellCheckingType = .no
        text.accessibilityIdentifier = "example-\(field.title.lowercased())"
        switch field {
        case .name: text.placeholder = "Shown in the list"
        case .address:
            text.placeholder = "host.example.com"
            text.keyboardType = .URL
        case .port: text.keyboardType = .numberPad
        case .user: text.placeholder = "Required"
        case .password:
            text.placeholder = "Required"
            text.isSecureTextEntry = true
            text.textContentType = .password
        }
        text.addAction(UIAction { [weak self, weak text] _ in
            self?.values[field] = text?.text ?? ""
            self?.updateSave()
        }, for: .editingChanged)
        let row = UIStackView(arrangedSubviews: [label, text])
        row.spacing = 12
        row.translatesAutoresizingMaskIntoConstraints = false
        cell.contentView.addSubview(row)
        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.leadingAnchor),
            row.trailingAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.trailingAnchor),
            row.topAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.topAnchor),
            row.bottomAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.bottomAnchor),
            row.heightAnchor.constraint(greaterThanOrEqualToConstant: 28),
        ])
        return cell
    }
}

/// A list's empty or failed state: a few words, and a button when there is
/// something to try.
@MainActor
final class MessageView: UIView {
    init(title: String?, detail: String, action: (title: String, run: () -> Void)? = nil) {
        super.init(frame: .zero)
        let stack = UIStackView()
        stack.axis = .vertical
        stack.alignment = .center
        stack.spacing = 8
        stack.translatesAutoresizingMaskIntoConstraints = false
        if let title {
            let label = UILabel()
            label.text = title
            label.font = .preferredFont(forTextStyle: .headline)
            stack.addArrangedSubview(label)
        }
        let label = UILabel()
        label.text = detail
        label.font = .preferredFont(forTextStyle: .subheadline)
        label.textColor = .secondaryLabel
        label.textAlignment = .center
        label.numberOfLines = 0
        label.accessibilityIdentifier = "example-message"
        stack.addArrangedSubview(label)
        if let action {
            var configuration = UIButton.Configuration.bordered()
            configuration.title = action.title
            let button = UIButton(configuration: configuration, primaryAction: UIAction { _ in action.run() })
            stack.setCustomSpacing(16, after: label)
            stack.addArrangedSubview(button)
        }
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerYAnchor.constraint(equalTo: centerYAnchor),
            stack.leadingAnchor.constraint(equalTo: layoutMarginsGuide.leadingAnchor, constant: 24),
            stack.trailingAnchor.constraint(equalTo: layoutMarginsGuide.trailingAnchor, constant: -24),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }
}
