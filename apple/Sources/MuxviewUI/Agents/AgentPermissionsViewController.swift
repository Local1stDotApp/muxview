#if canImport(UIKit)
import MuxviewCore
import UIKit

/// Claude Code's permission settings as a form over `~/.claude/settings.json`:
/// the default mode and the allow / deny rules. Nothing is written until Save.
@MainActor
final class AgentPermissionsViewController: UITableViewController {
    private enum Section: Int, CaseIterable { case mode, allow, deny, file }

    private enum State {
        case loading
        case ready
        case unreadable(String)
    }

    private let context: AgentContext
    private var state: State = .loading
    private var saved = AgentPermissions()
    private var draft = AgentPermissions()
    private var saving = false

    init(context: AgentContext) {
        self.context = context
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private var path: String {
        (context.home.path as NSString).appendingPathComponent(context.kind.settingsFileName)
    }

    private var isDirty: Bool { draft != saved }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = MuxviewL10n.string("agent_permissions")
        tableView.backgroundColor = VisualTokens.canvas
        // On iPad the rows keep a readable width instead of spanning the screen.
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "row")
        tableView.accessibilityIdentifier = "agent-permissions"
        updateBar()
        load()
    }

    // MARK: - File

    /// The file's bytes, or empty when it does not exist yet.
    private func read() async throws -> Data {
        try await context.files.read(path) ?? Data()
    }

    private func load() {
        Task { [weak self] in
            guard let self else { return }
            do {
                let permissions = try AgentPermissions(settings: try await self.read())
                self.saved = permissions
                self.draft = permissions
                self.state = .ready
            } catch {
                self.state = .unreadable(error.localizedDescription)
            }
            self.updateBar()
            self.tableView.reloadData()
        }
    }

    @objc private func save() {
        guard isDirty, !saving else { return }
        saving = true
        updateBar()
        let draft = self.draft
        let name = context.kind.settingsFileName
        let files = context.files
        let folder = context.home.path
        Task { [weak self] in
            guard let self else { return }
            do {
                // Read again: the file may have changed on the server since the form opened.
                let next = try draft.applying(to: try await self.read())
                try await files.write(next, folder: folder, name: name, makeFolder: false)
                self.saved = draft
            } catch {
                let alert = UIAlertController(title: nil, message: error.localizedDescription, preferredStyle: .alert)
                alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
                self.present(alert, animated: true)
            }
            self.saving = false
            self.updateBar()
            self.tableView.reloadData()
        }
    }

    @objc private func discard() {
        draft = saved
        updateBar()
        tableView.reloadData()
    }

    /// With changes pending the back button gives way to Discard, so leaving
    /// cannot drop them without a word.
    private func updateBar() {
        navigationItem.hidesBackButton = isDirty
        navigationItem.leftBarButtonItem = isDirty
            ? UIBarButtonItem(title: MuxviewL10n.string("agent_discard"), style: .plain, target: self, action: #selector(discard))
            : nil
        navigationItem.leftBarButtonItem?.accessibilityIdentifier = "agent-permissions-discard"
        if saving {
            let spinner = UIActivityIndicatorView(style: .medium)
            spinner.startAnimating()
            navigationItem.rightBarButtonItem = UIBarButtonItem(customView: spinner)
        } else {
            let item = UIBarButtonItem(title: MuxviewL10n.string("agent_save"), style: .done, target: self, action: #selector(save))
            item.isEnabled = isDirty
            item.accessibilityIdentifier = "agent-permissions-save"
            navigationItem.rightBarButtonItem = item
        }
    }

    private func changed() {
        updateBar()
        tableView.reloadData()
    }

    // MARK: - Table

    private var isReady: Bool {
        if case .ready = state { return true }
        return false
    }

    override func numberOfSections(in tableView: UITableView) -> Int {
        isReady ? Section.allCases.count : 1
    }

    private func section(_ index: Int) -> Section {
        isReady ? (Section(rawValue: index) ?? .file) : .file
    }

    private func rules(_ section: Section) -> [String] {
        section == .allow ? draft.allow : draft.deny
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection index: Int) -> Int {
        switch section(index) {
        case .mode: return draft.offeredModes.count
        case .allow, .deny: return rules(section(index)).count + 1
        case .file: return isReady ? 1 : 2
        }
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection index: Int) -> String? {
        guard isReady else { return nil }
        switch section(index) {
        case .mode: return MuxviewL10n.string("agent_default_mode")
        case .allow: return MuxviewL10n.string("agent_always_allow")
        case .deny: return MuxviewL10n.string("agent_never_allow")
        case .file: return nil
        }
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection index: Int) -> String? {
        guard isReady else { return nil }
        switch section(index) {
        case .deny: return MuxviewL10n.string("agent_rules_footer")
        case .file: return MuxviewL10n.format("agent_permissions_footer", context.hostName)
        default: return nil
        }
    }

    private static func modeTitle(_ mode: String?) -> String {
        AgentSettingsCopy.modeTitle(mode)
    }

    /// What the mode does, for the ones XFiles knows.
    private static func modeDetail(_ mode: String?) -> String? {
        AgentSettingsCopy.modeDetail(mode)
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: "row", for: indexPath)
        cell.backgroundColor = VisualTokens.groupedCell
        cell.accessoryType = .none
        cell.accessoryView = nil
        cell.selectionStyle = .default
        cell.accessibilityIdentifier = nil
        var content = UIListContentConfiguration.cell()
        switch section(indexPath.section) {
        case .mode:
            let mode = draft.offeredModes[indexPath.row]
            content.text = Self.modeTitle(mode)
            content.secondaryText = Self.modeDetail(mode)
            content.secondaryTextProperties.color = VisualTokens.metaLabel
            if mode == draft.selectedMode { cell.accessoryType = .checkmark }
            cell.accessibilityIdentifier = "agent-mode-\(mode ?? "unset")"
        case .allow, .deny:
            let list = rules(section(indexPath.section))
            if indexPath.row < list.count {
                content.text = list[indexPath.row]
                content.textProperties.font = UIFontMetrics(forTextStyle: .body)
                    .scaledFont(for: .monospacedSystemFont(ofSize: 15, weight: .regular))
                content.textProperties.numberOfLines = 0
                cell.selectionStyle = .none
            } else {
                content.text = MuxviewL10n.string("agent_add_rule")
                content.textProperties.color = VisualTokens.accent
                cell.accessibilityIdentifier = section(indexPath.section) == .allow ? "agent-add-allow" : "agent-add-deny"
            }
        case .file:
            if !isReady, indexPath.row == 0 {
                switch state {
                case .loading:
                    content.text = MuxviewL10n.string("agent_loading")
                    cell.accessoryView = AgentRowSpinner.view()
                case .unreadable(let message):
                    content.text = MuxviewL10n.string("agent_permissions_unreadable")
                    content.secondaryText = message
                case .ready: break
                }
                content.textProperties.color = VisualTokens.metaLabel
                content.textProperties.numberOfLines = 0
                cell.selectionStyle = .none
            } else {
                content.text = MuxviewL10n.string("agent_view_file")
                content.textProperties.color = VisualTokens.accent
            }
        }
        cell.contentConfiguration = content
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        switch section(indexPath.section) {
        case .mode:
            let picked = draft.offeredModes[indexPath.row]
            // "manual" in the file is the Manual row already; tapping it changes nothing.
            guard picked != draft.selectedMode else { return }
            draft.mode = picked
            changed()
        case .allow, .deny:
            let which = section(indexPath.section)
            if indexPath.row == rules(which).count { askForRule(which) }
        case .file:
            if isReady || indexPath.row == 1 {
                context.openFile(path: path, from: self)
            }
        }
    }

    override func tableView(
        _ tableView: UITableView,
        trailingSwipeActionsConfigurationForRowAt indexPath: IndexPath
    ) -> UISwipeActionsConfiguration? {
        let which = section(indexPath.section)
        guard isReady, which == .allow || which == .deny, indexPath.row < rules(which).count else { return nil }
        let delete = UIContextualAction(style: .destructive, title: MuxviewL10n.string("agent_delete")) { [weak self] _, _, done in
            guard let self else { return done(false) }
            if which == .allow {
                self.draft.allow.remove(at: indexPath.row)
            } else {
                self.draft.deny.remove(at: indexPath.row)
            }
            self.changed()
            done(true)
        }
        return UISwipeActionsConfiguration(actions: [delete])
    }

    private func askForRule(_ which: Section) {
        let alert = UIAlertController(
            title: MuxviewL10n.string(which == .allow ? "agent_always_allow" : "agent_never_allow"),
            message: nil,
            preferredStyle: .alert
        )
        alert.addTextField { field in
            field.placeholder = which == .allow ? "Bash(git log:*)" : "Read(./.env)"
            field.autocapitalizationType = .none
            field.autocorrectionType = .no
            field.smartQuotesType = .no
            field.smartDashesType = .no
            field.font = .monospacedSystemFont(ofSize: 15, weight: .regular)
            field.accessibilityIdentifier = "agent-rule-field"
        }
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default) { [weak self, weak alert] _ in
            guard let self, let text = alert?.textFields?.first?.text else { return }
            if which == .allow {
                if let rule = AgentPermissions.cleaned(text, existing: self.draft.allow) { self.draft.allow.append(rule) }
            } else {
                if let rule = AgentPermissions.cleaned(text, existing: self.draft.deny) { self.draft.deny.append(rule) }
            }
            self.changed()
        })
        present(alert, animated: true)
    }
}
#endif
