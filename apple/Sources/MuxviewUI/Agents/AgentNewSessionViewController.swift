#if canImport(UIKit)
import MuxviewCore
import UIKit

/// Starts an agent in a new Herdr pane: what to do, in which folder (one it
/// has worked in, or any other on the server), with which permission mode,
/// model and effort, and for Claude Code whether Ultracode is on.
@MainActor
final class AgentNewSessionViewController: UITableViewController, UITextViewDelegate {
    /// The agent as started, the message it was started with, and when
    /// Start was tapped (a Codex begins its thread after that).
    var onStarted: ((HerdrAgent, String?, Date) -> Void)?

    private enum Row { case project, permissions, model, effort, ultracode }

    private let context: AgentContext
    /// Folders the agent has worked in, newest first, as the list knows them
    /// now: a list still loading when the form opened fills in.
    private let projectSource: () -> [AgentProject]
    private var projects: [AgentProject] { projectSource().filter { $0.cwd != nil } }
    private var selected: AgentProject?
    /// The person picked the folder (a project or the home folder) here.
    private var picked = false
    /// Kept for the server as soon as it is picked, so Continue uses it too.
    private var options: AgentStartOptions
    private var starting = false
    private let field = AgentPromptTextView()
    /// Photos, files and pasted images go to the server; their paths into the message.
    private lazy var attachments = AgentAttachmentControl(
        kind: context.kind, presenter: self, field: field, remote: { [weak self] in self?.context.remote }
    )
    private let placeholder = UILabel()

    init(context: AgentContext, projects: @escaping () -> [AgentProject], selected: AgentProject?) {
        self.context = context
        projectSource = projects
        picked = selected != nil
        self.selected = selected ?? projects().first { $0.cwd != nil }
        options = context.startOptions
        super.init(style: .insetGrouped)
    }

    private var rows: [Row] {
        guard AgentStartOptions.applies(to: context.kind) else { return [.project] }
        // Codex's and Grok Build's models come from the list each keeps; without one, its settings decide.
        let picked: [Row] = AgentStartOptions.models(for: context.kind, codex: context.codexModels).isEmpty
            ? [.project, .permissions, .effort] : [.project, .permissions, .model, .effort]
        return context.kind == .claude ? picked + [.ultracode] : picked
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = MuxviewL10n.string("agent_new_session")
        tableView.backgroundColor = VisualTokens.canvas
        tableView.keyboardDismissMode = .interactive
        tableView.accessibilityIdentifier = "agent-new-session"
        navigationItem.leftBarButtonItem = UIBarButtonItem(
            barButtonSystemItem: .cancel, target: self, action: #selector(cancel)
        )
        updateStartButton()

        field.font = .preferredFont(forTextStyle: .body)
        field.adjustsFontForContentSizeCategory = true
        field.backgroundColor = .clear
        field.isScrollEnabled = false
        field.textContainerInset = UIEdgeInsets(top: 12, left: 0, bottom: 12, right: 0)
        field.textContainer.lineFragmentPadding = 0
        field.delegate = self
        field.accessibilityIdentifier = "agent-new-prompt"
        placeholder.text = MuxviewL10n.format("agent_prompt_placeholder", context.kind.speakerName)
        placeholder.font = .preferredFont(forTextStyle: .body)
        placeholder.textColor = .placeholderText
        field.accessibilityLabel = placeholder.text
        attachments.onUploadingChange = { [weak self] in self?.updateStartButton() }
        if context.kind == .codex || context.kind == .grok {
            // The agent's model list, read again in case it changed since.
            Task { [weak self] in
                guard let self, await self.context.refreshCodexModels() else { return }
                self.tableView.reloadSections(IndexSet(integer: 1), with: .none)
            }
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        field.becomeFirstResponder()
    }

    private func updateStartButton() {
        if starting {
            let spinner = UIActivityIndicatorView(style: .medium)
            spinner.startAnimating()
            navigationItem.rightBarButtonItem = UIBarButtonItem(customView: spinner)
            return
        }
        let start = UIBarButtonItem(
            title: MuxviewL10n.string("agent_start"), style: .done, target: self, action: #selector(start)
        )
        start.accessibilityIdentifier = "agent-new-start"
        // A file still uploading has no path in the message yet.
        start.isEnabled = !attachments.uploading
        navigationItem.rightBarButtonItem = start
    }

    /// The folder the agent starts in: the chosen project, or the login's home.
    private var workingFolder: String {
        selected?.cwd ?? context.home.loginHome
    }

    // MARK: - Table

    override func numberOfSections(in tableView: UITableView) -> Int { 2 }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        section == 0 ? 1 : rows.count
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        guard section == 1, let remote = context.remote, remote.liveAllowed else { return nil }
        // The agent's own /new keeps the tab; idle tabs close by themselves.
        guard let herdr = remote.herdr else {
            // Where the host keeps no Herdr, the session opens in Rex.
            let note = MuxviewL10n.format("agent_new_note_rex", context.kind.displayName, context.hostName)
            return note + "\n\n" + MuxviewL10n.string("agent_new_tip_clear_rex")
        }
        let note = MuxviewL10n.format("agent_new_note", context.kind.displayName, context.hostName, herdr.session)
        return note + "\n\n" + MuxviewL10n.string("agent_new_tip_clear")
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        cell.backgroundColor = VisualTokens.groupedCell
        if indexPath.section == 0 {
            cell.selectionStyle = .none
            field.translatesAutoresizingMaskIntoConstraints = false
            placeholder.translatesAutoresizingMaskIntoConstraints = false
            let attach = attachments.button
            attach.translatesAutoresizingMaskIntoConstraints = false
            cell.contentView.addSubview(field)
            cell.contentView.addSubview(placeholder)
            cell.contentView.addSubview(attach)
            NSLayoutConstraint.activate([
                field.topAnchor.constraint(equalTo: cell.contentView.topAnchor),
                attach.topAnchor.constraint(equalTo: field.bottomAnchor),
                // The 20 pt clip sits in a 44 pt target; its left edge lines up with the text.
                attach.leadingAnchor.constraint(equalTo: field.leadingAnchor, constant: -12),
                attach.widthAnchor.constraint(equalToConstant: 44),
                attach.heightAnchor.constraint(equalToConstant: 44),
                attach.bottomAnchor.constraint(equalTo: cell.contentView.bottomAnchor, constant: -2),
                field.leadingAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.leadingAnchor),
                field.trailingAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.trailingAnchor),
                field.heightAnchor.constraint(greaterThanOrEqualToConstant: 96),
                placeholder.topAnchor.constraint(equalTo: field.topAnchor, constant: 12),
                placeholder.leadingAnchor.constraint(equalTo: field.leadingAnchor),
            ])
            return cell
        }
        var content = UIListContentConfiguration.valueCell()
        let label: String
        let menu: UIMenu
        let id: String
        let known = options.known(for: context.kind, codex: context.codexModels)
        switch rows[indexPath.row] {
        case .project:
            label = MuxviewL10n.string("agent_project")
            content.secondaryText = selected?.name ?? MuxviewL10n.string("agent_home_folder")
            menu = projectMenu()
            id = "agent-new-project"
        case .permissions:
            label = MuxviewL10n.string("agent_permissions")
            content.secondaryText = AgentSettingsCopy.modeTitle(known.mode)
            menu = AgentStartMenus.permissions(options, kind: context.kind) { [weak self] mode in
                self?.change { $0.mode = mode }
            }
            id = "agent-new-permissions"
        case .model:
            label = MuxviewL10n.string("agent_model")
            content.secondaryText = context.modelTitle(known.model)
            menu = AgentStartMenus.model(options, context: context) { [weak self] model in
                self?.change { $0.model = model }
            }
            id = "agent-new-model"
        case .effort:
            label = MuxviewL10n.string("agent_effort")
            content.secondaryText = AgentSettingsCopy.effortTitle(known.effort)
            menu = AgentStartMenus.effort(options, context: context) { [weak self] level in
                self?.change { $0.effort = level }
            }
            id = "agent-new-effort"
        case .ultracode:
            showUltracode(in: cell)
            return cell
        }
        content.text = label
        cell.contentConfiguration = content
        cell.accessibilityIdentifier = id
        let picker = UIButton(type: .system)
        picker.setImage(UIImage(systemName: "chevron.up.chevron.down"), for: .normal)
        picker.tintColor = VisualTokens.metaLabel
        picker.showsMenuAsPrimaryAction = true
        picker.menu = menu
        picker.sizeToFit()
        picker.accessibilityLabel = label
        picker.accessibilityValue = content.secondaryText
        picker.accessibilityIdentifier = id + "-picker"
        cell.accessoryView = picker
        return cell
    }

    /// Claude Code's Ultracode: on or off, beside the effort it leaves as it is.
    private func showUltracode(in cell: UITableViewCell) {
        cell.selectionStyle = .none
        var content = UIListContentConfiguration.subtitleCell()
        content.text = MuxviewL10n.string("agent_ultracode")
        content.secondaryText = MuxviewL10n.string("agent_ultracode_detail")
        content.secondaryTextProperties.color = VisualTokens.metaLabel
        cell.contentConfiguration = content
        cell.accessibilityIdentifier = "agent-new-ultracode"
        let toggle = UISwitch()
        toggle.isOn = options.known(for: context.kind).ultracode
        toggle.accessibilityLabel = content.text
        toggle.accessibilityHint = content.secondaryText
        toggle.accessibilityIdentifier = "agent-new-ultracode-switch"
        toggle.addAction(UIAction { [weak self] action in
            guard let toggle = action.sender as? UISwitch else { return }
            // The switch shows it already; drawn again it would stop halfway.
            self?.keep { $0.ultracode = toggle.isOn }
        }, for: .valueChanged)
        cell.accessoryView = toggle
    }

    /// Sets an option, keeps it for the server, and shows it.
    private func change(_ edit: (inout AgentStartOptions) -> Void) {
        keep(edit)
        tableView.reloadSections(IndexSet(integer: 1), with: .none)
    }

    private func keep(_ edit: (inout AgentStartOptions) -> Void) {
        edit(&options)
        context.startOptions = options
        options = context.startOptions
    }

    private func projectMenu() -> UIMenu {
        var offered = Array(projects.prefix(30))
        // A folder picked from the server, not worked in yet, heads the list.
        if let selected, !offered.contains(where: { $0.key == selected.key }) { offered.insert(selected, at: 0) }
        var choices = offered.map { project in
            UIAction(
                title: project.name,
                subtitle: project.cwd.map(AgentDisplay.path),
                state: project.key == selected?.key ? .on : .off
            ) { [weak self] _ in self?.select(project) }
        }
        choices.append(UIAction(
            title: MuxviewL10n.string("agent_home_folder"),
            subtitle: AgentDisplay.path(context.home.loginHome),
            state: selected == nil ? .on : .off
        ) { [weak self] _ in self?.select(nil) })
        let other = UIAction(
            title: MuxviewL10n.string("agent_other_folder"), image: UIImage(systemName: "folder")
        ) { [weak self] _ in self?.pickFolder() }
        return UIMenu(children: [
            UIMenu(options: .displayInline, children: choices), UIMenu(options: .displayInline, children: [other]),
        ])
    }

    /// Any folder on the server, or a new one, from beside the one selected.
    private func pickFolder() {
        view.endEditing(true)
        let near = selected?.cwd.map { ($0 as NSString).deletingLastPathComponent } ?? workingFolder
        AgentFolderPickerViewController.present(context: context, at: near, from: self) { [weak self] path in
            guard let self else { return }
            let name = path == "/" ? "/" : (path as NSString).lastPathComponent
            self.select(
                path == self.context.home.loginHome ? nil
                    : self.projects.first { $0.cwd == path } ?? AgentProject(key: path, cwd: path, name: name, sessions: [])
            )
        }
    }

    private func select(_ project: AgentProject?) {
        selected = project
        picked = true
        tableView.reloadSections(IndexSet(integer: 1), with: .none)
    }

    /// The list found more sessions: their projects join the menu, and the
    /// newest is taken unless a folder was picked here.
    func projectsChanged() {
        guard isViewLoaded, !starting else { return }
        // Batches of titles come often; an open menu closes only for new folders.
        let now = projects.prefix(30).map(\.key)
        guard now != shownProjects else { return }
        shownProjects = now
        if !picked, selected == nil { selected = projects.first }
        tableView.reloadSections(IndexSet(integer: 1), with: .none)
    }

    /// The projects the menu offered when last built.
    private lazy var shownProjects: [String] = projects.prefix(30).map(\.key)

    func textViewDidChange(_ textView: UITextView) {
        placeholder.isHidden = !textView.text.isEmpty
        // The cell follows the text's height.
        UIView.performWithoutAnimation {
            tableView.beginUpdates()
            tableView.endUpdates()
        }
    }

    // MARK: - Actions

    @objc private func cancel() {
        dismiss(animated: true)
    }

    @objc private func start() {
        guard !starting, let remote = context.remote else { return }
        let prompt = field.text.trimmingCharacters(in: .whitespacesAndNewlines)
        let kind = context.kind
        let cwd = workingFolder
        let label = String((selected?.name ?? kind.displayName).prefix(24))
        // Checked against Codex's list: an effort the model lacks stays off its command line.
        let options = options.known(for: kind, codex: context.codexModels)
        let tappedAt = Date()
        starting = true
        field.isEditable = false
        attachments.isEnabled = false
        updateStartButton()
        Task { [weak self] in
            do {
                let agent = try await BlockingWork.run(priority: .userInitiated) {
                    // The message follows once the agent is at its prompt (the session screen sends it).
                    try remote.start(kind: kind, cwd: cwd, label: label, options: options)
                }
                guard let self else { return }
                let done = self.onStarted
                self.dismiss(animated: true) { done?(agent, prompt.isEmpty ? nil : prompt, tappedAt) }
            } catch {
                guard let self else { return }
                self.starting = false
                self.field.isEditable = true
                self.attachments.isEnabled = true
                self.updateStartButton()
                let alert = UIAlertController(title: nil, message: error.localizedDescription, preferredStyle: .alert)
                alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
                self.present(alert, animated: true)
            }
        }
    }
}

/// The pickers for how XFiles starts an agent: its permission mode, model
/// and effort, each with "Not set" first, which adds nothing, and Claude
/// Code's Ultracode, on or off.
@MainActor
enum AgentStartMenus {
    /// "Claude Code uses its own default." under Not set.
    private static func unsetDetail(_ kind: AgentKind) -> String {
        kind == .claude ? MuxviewL10n.string("agent_mode_unset_detail") : MuxviewL10n.format("agent_unset_detail", kind.displayName)
    }

    /// `image` and the current value as subtitle make it a submenu row.
    static func permissions(
        _ options: AgentStartOptions,
        kind: AgentKind,
        image: UIImage? = nil,
        pick: @escaping (String?) -> Void
    ) -> UIMenu {
        let current = options.known(for: kind).mode
        let modes: [String?] = [nil] + AgentStartOptions.modes(for: kind)
        let menu = UIMenu(title: MuxviewL10n.string("agent_permissions"), image: image, children: modes.map { mode in
            UIAction(
                title: AgentSettingsCopy.modeTitle(mode),
                subtitle: mode == nil ? unsetDetail(kind) : AgentSettingsCopy.modeDetail(mode, kind: kind),
                state: mode == current ? .on : .off
            ) { _ in pick(mode) }
        })
        if image != nil { menu.subtitle = AgentSettingsCopy.modeTitle(current) }
        return menu.showingDetailsWhole()
    }

    /// Given on the command line, the model holds for that session only.
    /// Codex's are the ones its `/model` lists, with its own words under them.
    static func model(
        _ options: AgentStartOptions,
        context: AgentContext,
        image: UIImage? = nil,
        pick: @escaping (String?) -> Void
    ) -> UIMenu {
        let kind = context.kind
        let codex = context.codexModels
        let current = options.known(for: kind, codex: codex).model
        let models: [String?] = [nil] + AgentStartOptions.models(for: kind, codex: codex)
        let menu = UIMenu(title: MuxviewL10n.string("agent_model"), image: image, children: models.map { model in
            UIAction(
                title: context.modelTitle(model),
                subtitle: model == nil ? unsetDetail(kind)
                    : kind == .codex || kind == .grok ? codex?.model(model ?? "")?.summary : AgentSettingsCopy.modelDetail(model, agent: kind),
                state: model == current ? .on : .off
            ) { _ in pick(model) }
        })
        if image != nil { menu.subtitle = context.modelTitle(current) }
        return menu
    }

    /// For Codex and Grok Build, the efforts the picked model takes.
    static func effort(
        _ options: AgentStartOptions,
        context: AgentContext,
        image: UIImage? = nil,
        pick: @escaping (String?) -> Void
    ) -> UIMenu {
        let kind = context.kind
        let codex = context.codexModels
        let known = options.known(for: kind, codex: codex)
        let current = known.effort
        let levels: [String?] = [nil] + AgentStartOptions.efforts(for: kind, model: known.model, codex: codex)
        let menu = UIMenu(title: MuxviewL10n.string("agent_effort"), image: image, children: levels.map { level in
            UIAction(
                title: AgentSettingsCopy.effortTitle(level),
                subtitle: level == nil ? unsetDetail(kind) : nil,
                state: level == current ? .on : .off
            ) { _ in pick(level) }
        })
        if image != nil { menu.subtitle = AgentSettingsCopy.effortTitle(current) }
        return menu
    }

    /// Checked while Claude Code starts with Ultracode on; a tap turns it over.
    static func ultracode(_ options: AgentStartOptions, pick: @escaping (Bool) -> Void) -> UIAction {
        let on = options.known(for: .claude).ultracode
        return UIAction(
            title: MuxviewL10n.string("agent_ultracode"),
            subtitle: MuxviewL10n.string("agent_ultracode_detail"),
            image: UIImage(systemName: "flowchart"),
            state: on ? .on : .off
        ) { _ in pick(!on) }
    }
}

extension UIMenu {
    /// This menu with the words under its rows whole. A menu cuts them after
    /// three lines, which in the longer languages left out that Ultracode
    /// uses more tokens and that Bypass is only for a server to restore.
    func showingDetailsWhole() -> UIMenu {
        if #available(iOS 17.4, *) {
            let preferences = UIMenuDisplayPreferences()
            preferences.maximumNumberOfTitleLines = 30
            displayPreferences = preferences
        }
        return self
    }
}
#endif
