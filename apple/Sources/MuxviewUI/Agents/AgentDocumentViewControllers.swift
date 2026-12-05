#if canImport(UIKit)
import MuxviewCore
import UIKit

extension AgentDocumentKind {
    var listTitle: String {
        switch self {
        case .skill: return MuxviewL10n.string("agent_skills")
        case .subagent: return MuxviewL10n.string("agent_subagents")
        case .command: return MuxviewL10n.string("agent_commands")
        case .memory: return MuxviewL10n.string("agent_memory")
        case .rule: return MuxviewL10n.string("agent_rules")
        }
    }

    /// The header over the Markdown text of one document.
    var bodyTitle: String {
        switch self {
        case .skill: return MuxviewL10n.string("agent_instructions")
        case .subagent: return MuxviewL10n.string("agent_system_prompt")
        case .command: return MuxviewL10n.string("agent_prompt")
        case .memory: return MuxviewL10n.string("agent_note")
        case .rule: return MuxviewL10n.string("agent_rule")
        }
    }

    var newTitle: String {
        self == .subagent ? MuxviewL10n.string("agent_new_subagent") : MuxviewL10n.string("agent_new_skill")
    }
}

/// Skills, subagents, commands, memory notes or rules: one row each, read
/// with one `exec`, opened as a form.
@MainActor
final class AgentDocumentListViewController: UITableViewController {
    private struct Group {
        var title: String?
        var footer: String?
        var items: [AgentDocumentSummary]
    }

    private enum State {
        case loading
        case ready
        case failed(String)
    }

    private let context: AgentContext
    private let kind: AgentDocumentKind
    /// Memory notes are grouped by project; these are the projects' names by folder.
    private let projectNames: [String: String]
    private var state: State = .loading
    private var groups: [Group] = []
    private var loading = false

    init(context: AgentContext, kind: AgentDocumentKind, projectNames: [String: String] = [:]) {
        self.context = context
        self.kind = kind
        self.projectNames = projectNames
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = kind.listTitle
        tableView.backgroundColor = VisualTokens.canvas
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "row")
        tableView.accessibilityIdentifier = "agent-documents"
        refreshControl = UIRefreshControl()
        refreshControl?.addTarget(self, action: #selector(reload), for: .valueChanged)
        if kind.canCreate {
            let add = UIBarButtonItem(barButtonSystemItem: .add, target: self, action: #selector(create))
            add.accessibilityLabel = kind.newTitle
            add.accessibilityIdentifier = "agent-documents-add"
            navigationItem.rightBarButtonItem = add
        }
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        // Back from a form: what it saved or deleted shows at once.
        reload()
    }

    @objc private func reload() {
        guard !loading, let remote = context.remote else {
            refreshControl?.endRefreshing()
            return
        }
        loading = true
        let kind = self.kind
        let home = context.home
        Task { [weak self] in
            var failure: String?
            var found: [AgentDocumentSummary]?
            do {
                let output = try await BlockingWork.run(priority: .userInitiated) {
                    try remote.run(AgentDocuments.listCommand(kind: kind, home: home), timeout: 30)
                }
                found = AgentDocuments.parseList(output, kind: kind, home: home)
                if found == nil { failure = MuxviewL10n.string("agent_list_incomplete") }
            } catch {
                failure = error.localizedDescription
            }
            guard let self else { return }
            self.loading = false
            self.refreshControl?.endRefreshing()
            if let found {
                self.groups = self.group(found)
                self.state = .ready
            } else if case .ready = self.state {
                // Keep what is shown; say why it did not refresh.
                if let failure { AgentAlert.show(message: failure, from: self) }
            } else {
                self.state = .failed(failure ?? "")
            }
            self.tableView.reloadData()
        }
    }

    private func group(_ items: [AgentDocumentSummary]) -> [Group] {
        switch kind {
        case .skill:
            let own = items.filter { !$0.readOnly }
            let synced = items.filter(\.readOnly)
            var out = [Group(title: nil, footer: nil, items: own)]
            if !synced.isEmpty {
                out.append(Group(
                    title: MuxviewL10n.string("agent_synced_section"),
                    footer: MuxviewL10n.string("agent_synced_footer"),
                    items: synced
                ))
            }
            return out
        case .memory:
            var byProject: [String: [AgentDocumentSummary]] = [:]
            for item in items { byProject[item.group ?? "", default: []].append(item) }
            return byProject.keys.sorted().map { key in
                Group(
                    title: projectNames[key] ?? AgentSessionScan.projectName(cwd: nil, key: key),
                    footer: nil,
                    items: byProject[key] ?? []
                )
            }
        default:
            return [Group(title: nil, footer: nil, items: items)]
        }
    }

    @objc private func create() {
        navigationController?.pushViewController(
            AgentDocumentEditorViewController(context: context, kind: kind, mode: .create),
            animated: true
        )
    }

    // MARK: - Table

    private var isEmpty: Bool { groups.allSatisfy(\.items.isEmpty) }

    override func numberOfSections(in tableView: UITableView) -> Int {
        guard case .ready = state, !isEmpty else { return 1 }
        return groups.count
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        guard case .ready = state, !isEmpty else { return 1 }
        return groups[section].items.count
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        guard case .ready = state, !isEmpty else { return nil }
        return groups[section].title
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        guard case .ready = state, !isEmpty else { return nil }
        return groups[section].footer
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = tableView.dequeueReusableCell(withIdentifier: "row", for: indexPath)
        cell.backgroundColor = VisualTokens.groupedCell
        cell.accessoryView = nil
        cell.accessoryType = .none
        cell.selectionStyle = .default
        cell.accessibilityIdentifier = nil
        var content = UIListContentConfiguration.subtitleCell()
        content.secondaryTextProperties.color = VisualTokens.metaLabel
        content.secondaryTextProperties.numberOfLines = 2
        content.textToSecondaryTextVerticalPadding = 3
        switch state {
        case .loading:
            content.text = MuxviewL10n.string("agent_loading")
            content.textProperties.color = VisualTokens.metaLabel
            cell.accessoryView = AgentRowSpinner.view()
            cell.selectionStyle = .none
        case .failed(let message):
            content.text = message.isEmpty ? MuxviewL10n.string("agent_list_incomplete") : message
            content.textProperties.color = VisualTokens.metaLabel
            content.textProperties.numberOfLines = 0
            cell.selectionStyle = .none
        case .ready where isEmpty:
            content.text = MuxviewL10n.string("agent_none_yet")
            content.textProperties.color = VisualTokens.metaLabel
            cell.selectionStyle = .none
        case .ready:
            let item = groups[indexPath.section].items[indexPath.row]
            content.text = item.name
            content.secondaryText = item.description ?? item.excerpt
            if item.readOnly {
                content.image = UIImage(systemName: "lock")
                content.imageProperties.tintColor = VisualTokens.metaLabel
            }
            cell.accessoryType = .disclosureIndicator
            cell.accessibilityIdentifier = "agent-doc-\(item.name)"
        }
        cell.contentConfiguration = content
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        guard case .ready = state, !isEmpty else { return }
        let item = groups[indexPath.section].items[indexPath.row]
        navigationController?.pushViewController(
            AgentDocumentEditorViewController(context: context, kind: kind, mode: .edit(item)),
            animated: true
        )
    }
}

/// One skill, subagent, command, memory note or rule as a form: its name,
/// description and Markdown text. Nothing is written until Save, and Save
/// reads the file again so keys the form does not show are kept.
@MainActor
final class AgentDocumentEditorViewController: UITableViewController, UITextViewDelegate, UITextFieldDelegate {
    enum Mode {
        case create
        case edit(AgentDocumentSummary)
    }

    private enum Row {
        case status
        case name
        case description
        case body
        case viewFile
        case showFiles
        case delete
    }

    private enum State {
        case loading
        case ready
        case failed(String)
    }

    private let context: AgentContext
    private let kind: AgentDocumentKind
    private let mode: Mode
    private var state: State
    private var sections: [[Row]] = []
    private var saving = false
    private var deleting = false

    private var savedName = ""
    private var savedDescription = ""
    private var savedBody = ""
    private var problem: String?

    private let nameField = UITextField()
    private let problemLabel = UILabel()
    private let descriptionView = UITextView()
    private let bodyView = UITextView()
    private let bodyPlaceholder = UILabel()

    init(context: AgentContext, kind: AgentDocumentKind, mode: Mode) {
        self.context = context
        self.kind = kind
        self.mode = mode
        if case .create = mode { state = .ready } else { state = .loading }
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private var summary: AgentDocumentSummary? {
        if case .edit(let summary) = mode { return summary }
        return nil
    }

    private var isCreating: Bool { summary == nil }
    private var readOnly: Bool { summary?.readOnly ?? false }
    private var showsName: Bool { kind.namesFile }
    private var name: String { nameField.text?.trimmingCharacters(in: .whitespaces) ?? "" }
    private var descriptionText: String { descriptionView.text.trimmingCharacters(in: .whitespacesAndNewlines) }

    private var isDirty: Bool {
        (showsName && name != savedName) || descriptionText != savedDescription || bodyView.text != savedBody
    }

    private var nameProblem: String? {
        guard showsName, isCreating || name != savedName else { return nil }
        return AgentDocuments.nameProblem(name, kind: kind).map { MuxviewL10n.string($0) }
    }

    /// Claude Code needs a subagent's description, and Codex skips a skill without one.
    private var needsDescription: Bool {
        kind == .subagent || (kind == .skill && context.kind == .codex)
    }

    private var canSave: Bool {
        guard case .ready = state, !readOnly, !saving, !deleting, isDirty, nameProblem == nil else { return false }
        return !needsDescription || !descriptionText.isEmpty
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = summary?.name ?? kind.newTitle
        tableView.backgroundColor = VisualTokens.canvas
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.keyboardDismissMode = .interactive
        tableView.accessibilityIdentifier = "agent-document"
        setUpFields()
        rebuild()
        updateBar()
        if case .loading = state { load() }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        if isCreating, nameField.text?.isEmpty ?? true { nameField.becomeFirstResponder() }
    }

    private func setUpFields() {
        nameField.font = .preferredFont(forTextStyle: .body)
        nameField.adjustsFontForContentSizeCategory = true
        nameField.placeholder = kind == .subagent ? "code-reviewer" : "release-notes"
        nameField.autocapitalizationType = .none
        nameField.autocorrectionType = .no
        nameField.spellCheckingType = .no
        nameField.smartDashesType = .no
        nameField.clearButtonMode = .whileEditing
        nameField.returnKeyType = .next
        nameField.delegate = self
        nameField.accessibilityIdentifier = "agent-doc-name"
        nameField.accessibilityLabel = MuxviewL10n.string("agent_name")
        nameField.addTarget(self, action: #selector(nameChanged), for: .editingChanged)

        problemLabel.font = .preferredFont(forTextStyle: .footnote)
        problemLabel.adjustsFontForContentSizeCategory = true
        problemLabel.textColor = .systemRed
        problemLabel.numberOfLines = 0
        problemLabel.isHidden = true

        for view in [descriptionView, bodyView] {
            view.font = .preferredFont(forTextStyle: .body)
            view.adjustsFontForContentSizeCategory = true
            view.isScrollEnabled = false
            view.backgroundColor = .clear
            view.textContainerInset = UIEdgeInsets(top: 11, left: 0, bottom: 11, right: 0)
            view.textContainer.lineFragmentPadding = 0
            // Markdown and YAML: straight quotes and dashes, as typed.
            view.smartQuotesType = .no
            view.smartDashesType = .no
            view.delegate = self
        }
        descriptionView.accessibilityIdentifier = "agent-doc-description"
        descriptionView.accessibilityLabel = MuxviewL10n.string("agent_description")
        bodyView.accessibilityIdentifier = "agent-doc-body"
        bodyView.accessibilityLabel = kind.bodyTitle
        bodyView.autocapitalizationType = .sentences

        bodyPlaceholder.text = MuxviewL10n.string("agent_markdown_placeholder")
        bodyPlaceholder.font = .preferredFont(forTextStyle: .body)
        bodyPlaceholder.textColor = .placeholderText

        let editable = !readOnly
        nameField.isEnabled = editable
        descriptionView.isEditable = editable
        bodyView.isEditable = editable
    }

    private func rebuild() {
        switch state {
        case .loading, .failed:
            sections = [[.status]]
        case .ready:
            var out: [[Row]] = []
            if showsName { out.append([.name]) }
            out.append([.description])
            out.append([.body])
            var actions: [Row] = []
            if !isCreating {
                actions.append(.viewFile)
                if context.canShowFiles { actions.append(.showFiles) }
                if !readOnly, kind != .memory { actions.append(.delete) }
            }
            if !actions.isEmpty { out.append(actions) }
            sections = out
        }
    }

    // MARK: - File

    private func load() {
        guard let summary else { return }
        Task { [weak self] in
            guard let self else { return }
            do {
                guard let data = try await self.context.files.read(summary.path) else {
                    throw AgentFileMissing(path: summary.path)
                }
                let document = AgentFrontmatterDocument(text: String(decoding: data, as: UTF8.self))
                self.savedName = summary.name
                self.savedDescription = (document.value("description") ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                self.savedBody = document.body
                self.nameField.text = self.savedName
                self.descriptionView.text = self.savedDescription
                self.bodyView.text = self.savedBody
                self.bodyPlaceholder.isHidden = !self.savedBody.isEmpty
                self.state = .ready
            } catch {
                self.state = .failed(error.localizedDescription)
            }
            self.rebuild()
            self.updateBar()
            self.tableView.reloadData()
        }
    }

    @objc private func save() {
        guard canSave else { return }
        view.endEditing(true)
        saving = true
        updateBar()
        let name = self.name
        let description = descriptionText
        let body = bodyView.text ?? ""
        Task { [weak self] in
            guard let self else { return }
            do {
                if let summary = self.summary {
                    try await self.saveChanges(to: summary, name: name, description: description, body: body)
                } else {
                    try await self.createNew(name: name, description: description, body: body)
                }
                self.savedName = name
                self.savedDescription = description
                self.savedBody = body
                // Saved, the editor leaves with its spinner, as on Android: put
                // back as it was, its Save showed again on the way out.
                self.navigationController?.popViewController(animated: true)
            } catch let taken as NameTaken {
                self.saving = false
                self.show(problem: taken.message)
                self.updateBar()
            } catch {
                self.saving = false
                self.updateBar()
                AgentAlert.show(error, from: self)
            }
        }
    }

    private struct NameTaken: Error {
        var message: String { MuxviewL10n.string("agent_name_taken") }
    }

    private func createNew(name: String, description: String, body: String) async throws {
        let location = AgentDocuments.newLocation(kind: kind, home: context.home, name: name)
        let file = (location.folder as NSString).appendingPathComponent(location.file)
        let item = kind == .skill ? location.folder : file
        if try await context.files.exists(item) { throw NameTaken() }
        let text = AgentDocuments.newText(kind: kind, name: name, description: description, body: body)
        try await context.files.write(Data(text.utf8), folder: location.folder, name: location.file, makeFolder: true)
    }

    private func saveChanges(to summary: AgentDocumentSummary, name: String, description: String, body: String) async throws {
        var path = summary.path
        // A skill's folder and a subagent's file are named after it; they follow a new name.
        if showsName, name != savedName {
            let item = summary.itemPath
            let itemName = (item as NSString).lastPathComponent
            let wanted = kind == .skill ? name : name + ".md"
            let namedAfterIt = kind == .skill ? itemName == savedName : itemName == savedName + ".md"
            if namedAfterIt {
                let target = ((item as NSString).deletingLastPathComponent as NSString).appendingPathComponent(wanted)
                if try await context.files.exists(target) { throw NameTaken() }
                let renamed = try await context.files.rename(item, to: wanted)
                path = kind == .skill ? (renamed as NSString).appendingPathComponent("SKILL.md") : renamed
            }
        }
        // Read again: only what the form changed is replaced.
        let current = try await context.files.read(path).map { String(decoding: $0, as: UTF8.self) } ?? ""
        var document = AgentFrontmatterDocument(text: current)
        if showsName, name != savedName { document.set("name", to: name) }
        if description != savedDescription { document.set("description", to: description.isEmpty ? nil : description) }
        if body != savedBody { document.body = body }
        try await context.files.write(
            Data(document.text.utf8),
            folder: (path as NSString).deletingLastPathComponent,
            name: (path as NSString).lastPathComponent,
            makeFolder: false
        )
    }

    @objc private func discard() {
        nameField.text = savedName
        descriptionView.text = savedDescription
        bodyView.text = savedBody
        bodyPlaceholder.isHidden = !savedBody.isEmpty
        show(problem: nil)
        view.endEditing(true)
        updateBar()
        tableView.reloadData()
    }

    @objc private func cancelCreate() {
        navigationController?.popViewController(animated: true)
    }

    private func confirmDelete() {
        guard let summary else { return }
        let message = context.files.deletesToBin
            ? MuxviewL10n.format("agent_delete_to_bin", summary.name, context.hostName)
            : MuxviewL10n.format("agent_delete_for_good", summary.name)
        let alert = UIAlertController(title: nil, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        let delete = UIAlertAction(title: MuxviewL10n.string("agent_delete"), style: .destructive) { [weak self] _ in
            self?.delete(summary)
        }
        alert.addAction(delete)
        present(alert, animated: true)
    }

    private func delete(_ summary: AgentDocumentSummary, permanently: Bool = false, askNewBin: Bool = true) {
        deleting = true
        updateBar()
        tableView.reloadData()
        Task { [weak self] in
            guard let self else { return }
            do {
                // A bin whose folder is not there yet is made only after the person says yes.
                if askNewBin, !permanently, let bin = try await self.context.files.newBin(for: summary.itemPath) {
                    self.deleting = false
                    self.updateBar()
                    self.tableView.reloadData()
                    self.askNewBin(bin, for: summary)
                    return
                }
                try await self.context.files.trash(summary.itemPath, permanently: permanently)
                // Deleted, the editor leaves as it is, still busy.
                self.navigationController?.popViewController(animated: true)
            } catch {
                self.deleting = false
                self.updateBar()
                self.tableView.reloadData()
                AgentAlert.show(error, from: self)
            }
        }
    }

    /// The question the app asks before it makes a bin folder, in its words.
    private func askNewBin(_ bin: AgentNewBin, for summary: AgentDocumentSummary) {
        let files = context.files
        let alert = UIAlertController(title: bin.title, message: bin.message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_cancel"), style: .cancel))
        let use = UIAlertAction(title: MuxviewL10n.string("agent_use_recycle_bin"), style: .default) { [weak self] _ in
            files.agree(to: bin)
            self?.delete(summary, askNewBin: false)
        }
        alert.addAction(use)
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_delete_permanently"), style: .destructive) { [weak self] _ in
            self?.delete(summary, permanently: true)
        })
        alert.preferredAction = use
        alert.view.accessibilityIdentifier = "new-bin-question"
        present(alert, animated: true)
    }

    // MARK: - Bar

    /// With changes pending the back button gives way to Discard, so leaving
    /// cannot drop them without a word.
    private func updateBar() {
        if isCreating {
            navigationItem.hidesBackButton = true
            let cancel = UIBarButtonItem(barButtonSystemItem: .cancel, target: self, action: #selector(cancelCreate))
            cancel.accessibilityIdentifier = "agent-doc-cancel"
            navigationItem.leftBarButtonItem = cancel
        } else {
            navigationItem.hidesBackButton = isDirty
            navigationItem.leftBarButtonItem = isDirty
                ? UIBarButtonItem(title: MuxviewL10n.string("agent_discard"), style: .plain, target: self, action: #selector(discard))
                : nil
            navigationItem.leftBarButtonItem?.accessibilityIdentifier = "agent-doc-discard"
        }
        if readOnly {
            navigationItem.rightBarButtonItem = nil
        } else if saving {
            navigationItem.rightBarButtonItem = UIBarButtonItem(customView: AgentRowSpinner.view())
        } else {
            let item = UIBarButtonItem(title: MuxviewL10n.string("agent_save"), style: .done, target: self, action: #selector(save))
            item.isEnabled = canSave
            item.accessibilityIdentifier = "agent-doc-save"
            navigationItem.rightBarButtonItem = item
        }
    }

    private func show(problem text: String?) {
        problem = text
        problemLabel.text = text
        problemLabel.isHidden = text == nil
        UIView.performWithoutAnimation {
            tableView.beginUpdates()
            tableView.endUpdates()
        }
    }

    @objc private func nameChanged() {
        show(problem: nameField.text?.isEmpty ?? true ? nil : nameProblem)
        updateBar()
    }

    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
        descriptionView.becomeFirstResponder()
        return false
    }

    func textViewDidChange(_ textView: UITextView) {
        if textView === bodyView { bodyPlaceholder.isHidden = !textView.text.isEmpty }
        updateBar()
        // The cell grows with its text; keep the caret in sight.
        UIView.performWithoutAnimation {
            tableView.beginUpdates()
            tableView.endUpdates()
        }
        if let range = textView.selectedTextRange {
            let caret = textView.caretRect(for: range.end)
            tableView.scrollRectToVisible(textView.convert(caret, to: tableView).insetBy(dx: 0, dy: -12), animated: false)
        }
    }

    // MARK: - Table

    override func numberOfSections(in tableView: UITableView) -> Int { sections.count }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        sections[section].count
    }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        switch sections[section].first {
        case .name: return MuxviewL10n.string("agent_name")
        case .description: return MuxviewL10n.string("agent_description")
        case .body: return kind.bodyTitle
        default: return nil
        }
    }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        switch sections[section].first {
        case .name:
            return readOnly ? nil : MuxviewL10n.string("agent_name_rule")
        case .description:
            switch kind {
            case .skill: return MuxviewL10n.format("agent_skill_description_footer", context.kind.speakerName)
            case .subagent: return MuxviewL10n.format("agent_subagent_description_footer", context.kind.speakerName)
            default: return nil
            }
        case .body:
            if readOnly { return MuxviewL10n.string("agent_synced_footer") }
            let path = summary?.path ?? {
                let location = AgentDocuments.newLocation(kind: kind, home: context.home, name: name.isEmpty ? "…" : name)
                return (location.folder as NSString).appendingPathComponent(location.file)
            }()
            return MuxviewL10n.format("agent_saved_to", displayPath(path), context.hostName)
        default:
            return nil
        }
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let row = sections[indexPath.section][indexPath.row]
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        cell.backgroundColor = VisualTokens.groupedCell
        switch row {
        case .status:
            var content = UIListContentConfiguration.cell()
            if case .failed(let message) = state {
                content.text = message
                content.textProperties.numberOfLines = 0
            } else {
                content.text = MuxviewL10n.string("agent_loading")
                cell.accessoryView = AgentRowSpinner.view()
            }
            content.textProperties.color = VisualTokens.metaLabel
            cell.contentConfiguration = content
            cell.selectionStyle = .none
        case .name:
            let stack = UIStackView(arrangedSubviews: [nameField, problemLabel])
            stack.axis = .vertical
            stack.spacing = 4
            embed(stack, in: cell, minHeight: 44, vertical: 10)
            cell.selectionStyle = .none
        case .description:
            embed(descriptionView, in: cell, minHeight: 64)
            cell.selectionStyle = .none
        case .body:
            embed(bodyView, in: cell, minHeight: 180)
            bodyPlaceholder.translatesAutoresizingMaskIntoConstraints = false
            cell.contentView.addSubview(bodyPlaceholder)
            NSLayoutConstraint.activate([
                bodyPlaceholder.leadingAnchor.constraint(equalTo: bodyView.leadingAnchor),
                bodyPlaceholder.topAnchor.constraint(equalTo: bodyView.topAnchor, constant: 11),
            ])
            bodyPlaceholder.isHidden = !(bodyView.text ?? "").isEmpty
            cell.selectionStyle = .none
        case .viewFile, .showFiles, .delete:
            var content = UIListContentConfiguration.cell()
            switch row {
            case .viewFile:
                content.text = MuxviewL10n.string("agent_view_file")
                content.image = UIImage(systemName: "doc.text")
                cell.accessibilityIdentifier = "agent-doc-view-file"
            case .showFiles:
                content.text = MuxviewL10n.string("agent_show_files")
                content.secondaryText = summary.map { displayPath($0.itemPath) }
                content.secondaryTextProperties.color = VisualTokens.metaLabel
                content.image = UIImage(systemName: "folder")
                cell.accessibilityIdentifier = "agent-doc-show-files"
            default:
                content.text = MuxviewL10n.string("agent_delete")
                content.textProperties.color = .systemRed
                content.image = UIImage(systemName: "trash")
                content.imageProperties.tintColor = .systemRed
                cell.accessibilityIdentifier = "agent-doc-delete"
                if deleting { cell.accessoryView = AgentRowSpinner.view() }
            }
            if row != .delete {
                content.textProperties.color = VisualTokens.accent
                content.imageProperties.tintColor = VisualTokens.accent
            }
            cell.contentConfiguration = content
        }
        return cell
    }

    /// `~/.claude/skills/x/SKILL.md`: the way the person knows the folder.
    private func displayPath(_ path: String) -> String {
        let home = context.home.path
        guard path.hasPrefix(home) else { return AgentDisplay.path(path) }
        return AgentDisplay.path("~/" + context.kind.folderName + path.dropFirst(home.count))
    }

    private func embed(_ view: UIView, in cell: UITableViewCell, minHeight: CGFloat, vertical: CGFloat = 0) {
        view.removeFromSuperview()
        view.translatesAutoresizingMaskIntoConstraints = false
        cell.contentView.addSubview(view)
        let height = view.heightAnchor.constraint(greaterThanOrEqualToConstant: minHeight - 2 * vertical)
        height.priority = .defaultHigh
        NSLayoutConstraint.activate([
            view.topAnchor.constraint(equalTo: cell.contentView.topAnchor, constant: vertical),
            view.bottomAnchor.constraint(equalTo: cell.contentView.bottomAnchor, constant: -vertical),
            view.leadingAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.trailingAnchor),
            height,
        ])
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        guard let summary else { return }
        switch sections[indexPath.section][indexPath.row] {
        case .viewFile:
            context.openFile(path: summary.path, from: self, row: tableView.cellForRow(at: indexPath))
        case .showFiles:
            context.showInFiles(path: summary.itemPath)
        case .delete:
            if !deleting { confirmDelete() }
        default:
            break
        }
    }
}
#endif
