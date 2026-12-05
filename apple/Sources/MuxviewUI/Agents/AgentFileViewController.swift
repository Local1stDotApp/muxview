#if canImport(UIKit)
import MuxviewCore
import UIKit

/// One of the agent's text files (CLAUDE.md, settings.json, config.toml), as
/// it is, for an app with no viewer of its own (`AgentAppHost.openFile`). A
/// file that is not there yet opens empty and is made on Save. Save refuses
/// to write over a file that changed on the host since it was read.
/// Mirrors `AgentFileScreen` in Muxview's agent-ui on Android.
@MainActor
final class AgentFileViewController: UITableViewController, UITextViewDelegate {
    private enum State {
        case loading
        case ready
        case failed(String)
    }

    /// The file changed on the host after it was read.
    private struct Changed: Error {}

    private let context: AgentContext
    private let path: String
    private var state = State.loading
    private var saved = ""
    /// When the file last changed as it was read; nil when it was not there.
    private var readAt: Date?
    private var saving = false
    private let textView = UITextView()
    private let placeholder = UILabel()

    init(context: AgentContext, path: String) {
        self.context = context
        self.path = path
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private var name: String { (path as NSString).lastPathComponent }

    private var isDirty: Bool {
        if case .ready = state { return textView.text != saved }
        return false
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        FloatingGlassChrome.softenEdges(of: tableView)
        title = name
        tableView.backgroundColor = VisualTokens.canvas
        tableView.cellLayoutMarginsFollowReadableWidth = true
        tableView.keyboardDismissMode = .interactive
        tableView.accessibilityIdentifier = "agent-file"

        // Settings and instructions are typed as they are: no smart quotes,
        // dashes, capitals or corrections.
        textView.font = UIFontMetrics(forTextStyle: .body)
            .scaledFont(for: .monospacedSystemFont(ofSize: 15, weight: .regular))
        textView.adjustsFontForContentSizeCategory = true
        textView.isScrollEnabled = false
        textView.backgroundColor = .clear
        textView.textContainerInset = UIEdgeInsets(top: 11, left: 0, bottom: 11, right: 0)
        textView.textContainer.lineFragmentPadding = 0
        textView.smartQuotesType = .no
        textView.smartDashesType = .no
        textView.smartInsertDeleteType = .no
        textView.autocapitalizationType = .none
        textView.autocorrectionType = .no
        textView.spellCheckingType = .no
        textView.delegate = self
        textView.accessibilityIdentifier = "agent-file-text"
        textView.accessibilityLabel = name

        placeholder.text = MuxviewL10n.string("agent_markdown_placeholder")
        placeholder.font = .preferredFont(forTextStyle: .body)
        placeholder.adjustsFontForContentSizeCategory = true
        placeholder.textColor = .placeholderText

        updateBar()
        load()
    }

    private func load() {
        state = .loading
        tableView.reloadData()
        let files = context.files
        let path = self.path
        Task { [weak self] in
            do {
                // The time first: a change made while the bytes come in then
                // counts as a change at Save.
                let at = try await files.modifiedAt(path)
                let data = try await files.read(path)
                guard let self else { return }
                self.readAt = at
                self.saved = data.map { String(decoding: $0, as: UTF8.self) } ?? ""
                self.textView.text = self.saved
                self.state = .ready
            } catch {
                self?.state = .failed(error.localizedDescription)
            }
            self?.updateBar()
            self?.tableView.reloadData()
        }
    }

    @objc private func save() {
        guard isDirty, !saving else { return }
        saving = true
        updateBar()
        view.endEditing(true)
        let files = context.files
        let path = self.path
        let text = textView.text ?? ""
        let readAt = self.readAt
        Task { [weak self] in
            do {
                if try await files.modifiedAt(path) != readAt { throw Changed() }
                try await files.write(
                    Data(text.utf8),
                    folder: (path as NSString).deletingLastPathComponent,
                    name: (path as NSString).lastPathComponent,
                    makeFolder: false
                )
                guard let self else { return }
                self.saved = text
                self.navigationController?.popViewController(animated: true)
            } catch {
                guard let self else { return }
                self.saving = false
                self.updateBar()
                if error is Changed {
                    AgentAlert.show(message: MuxviewL10n.format("agent_file_changed", self.name, self.context.hostName), from: self)
                } else {
                    AgentAlert.show(error, from: self)
                }
            }
        }
    }

    @objc private func discard() {
        textView.text = saved
        textViewDidChange(textView)
        view.endEditing(true)
    }

    /// With changes pending the back button gives way to Discard, so leaving
    /// cannot drop them without a word.
    private func updateBar() {
        navigationItem.hidesBackButton = isDirty
        navigationItem.leftBarButtonItem = isDirty
            ? UIBarButtonItem(title: MuxviewL10n.string("agent_discard"), style: .plain, target: self, action: #selector(discard))
            : nil
        navigationItem.leftBarButtonItem?.accessibilityIdentifier = "agent-file-discard"
        if saving {
            navigationItem.rightBarButtonItem = UIBarButtonItem(customView: AgentRowSpinner.view())
        } else if case .ready = state {
            let item = UIBarButtonItem(title: MuxviewL10n.string("agent_save"), style: .done, target: self, action: #selector(save))
            item.isEnabled = isDirty
            item.accessibilityIdentifier = "agent-file-save"
            navigationItem.rightBarButtonItem = item
        } else {
            navigationItem.rightBarButtonItem = nil
        }
    }

    func textViewDidChange(_ textView: UITextView) {
        placeholder.isHidden = !showsPlaceholder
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

    /// An empty Markdown file says what goes in it.
    private var showsPlaceholder: Bool {
        (textView.text ?? "").isEmpty && (path as NSString).pathExtension.lowercased() == "md"
    }

    // MARK: - Table

    override func numberOfSections(in tableView: UITableView) -> Int { 1 }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int { 1 }

    override func tableView(_ tableView: UITableView, titleForFooterInSection section: Int) -> String? {
        guard case .ready = state else { return nil }
        return MuxviewL10n.format("agent_saved_to", displayPath, context.hostName)
    }

    private var displayPath: String {
        let home = context.home.path
        guard path.hasPrefix(home) else { return AgentDisplay.path(path) }
        return AgentDisplay.path("~/" + context.kind.folderName + path.dropFirst(home.count))
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .default, reuseIdentifier: nil)
        cell.backgroundColor = VisualTokens.groupedCell
        cell.selectionStyle = .none
        switch state {
        case .loading:
            var content = UIListContentConfiguration.cell()
            content.text = MuxviewL10n.string("agent_loading")
            content.textProperties.color = VisualTokens.metaLabel
            cell.contentConfiguration = content
            cell.accessoryView = AgentRowSpinner.view()
        case .failed(let message):
            var content = UIListContentConfiguration.cell()
            content.text = message
            content.textProperties.numberOfLines = 0
            content.textProperties.color = VisualTokens.metaLabel
            cell.contentConfiguration = content
        case .ready:
            textView.removeFromSuperview()
            textView.translatesAutoresizingMaskIntoConstraints = false
            cell.contentView.addSubview(textView)
            let height = textView.heightAnchor.constraint(greaterThanOrEqualToConstant: 240)
            height.priority = .defaultHigh
            placeholder.removeFromSuperview()
            placeholder.translatesAutoresizingMaskIntoConstraints = false
            cell.contentView.addSubview(placeholder)
            NSLayoutConstraint.activate([
                textView.topAnchor.constraint(equalTo: cell.contentView.topAnchor),
                textView.bottomAnchor.constraint(equalTo: cell.contentView.bottomAnchor),
                textView.leadingAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.leadingAnchor),
                textView.trailingAnchor.constraint(equalTo: cell.contentView.layoutMarginsGuide.trailingAnchor),
                height,
                placeholder.leadingAnchor.constraint(equalTo: textView.leadingAnchor),
                placeholder.topAnchor.constraint(equalTo: textView.topAnchor, constant: 11),
            ])
            placeholder.isHidden = !showsPlaceholder
        }
        return cell
    }
}
#endif
