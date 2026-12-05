#if canImport(UIKit)
import MuxviewCore
import UIKit

/// An agent's message box that also takes pasted images and files: Paste
/// hands them to `onPasteAttachments` instead of dropping them.
@MainActor
final class AgentPromptTextView: UITextView {
    var onPasteAttachments: (() -> Void)?

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(paste(_:)), onPasteAttachments != nil, isEditable,
           AgentPasteboard.clipboardHasAttachments {
            return true
        }
        return super.canPerformAction(action, withSender: sender)
    }

    override func paste(_ sender: Any?) {
        if let onPasteAttachments, isEditable, Self.clipboardIsAttachment {
            onPasteAttachments()
            return
        }
        super.paste(sender)
    }

    /// An image wins over the text that often comes with it (a copied web
    /// image carries its address); a file only when there is no text.
    private static var clipboardIsAttachment: Bool {
        let board = UIPasteboard.general
        if board.hasImages { return true }
        return !board.hasStrings && AgentPasteboard.clipboardHasAttachments
    }
}

/// The paperclip beside an agent's message box. Photos, files or what is on
/// the clipboard go to the server the way the terminal's paste does, and
/// their paths into the message at the caret, where the person sees them
/// before sending. See `AgentAttachments`.
@MainActor
final class AgentAttachmentControl {
    let button = UIButton(configuration: .plain())
    private let picker = AgentAttachmentPicker()
    private let kind: AgentKind
    private let remote: () -> AgentRemote?
    private weak var field: AgentPromptTextView?
    private weak var presenter: UIViewController?
    private var task: Task<Void, Never>?

    /// Files are loading or uploading; the message is not complete yet.
    private(set) var uploading = false {
        didSet {
            update()
            onUploadingChange?()
        }
    }
    var onUploadingChange: (() -> Void)?
    var isEnabled = true {
        didSet { update() }
    }

    init(
        kind: AgentKind,
        presenter: UIViewController,
        field: AgentPromptTextView,
        remote: @escaping () -> AgentRemote?
    ) {
        self.kind = kind
        self.presenter = presenter
        self.field = field
        self.remote = remote

        var config = UIButton.Configuration.plain()
        config.image = UIImage(systemName: "paperclip")
        // The paperclip runs tall and slanted, so it reads larger than other
        // symbols at the same size: at the body text's size it sits level
        // with the words beside it.
        config.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(pointSize: 17, weight: .regular)
        config.baseForegroundColor = VisualTokens.accent
        config.contentInsets = .zero
        button.configuration = config
        button.menu = picker.menu()
        button.showsMenuAsPrimaryAction = true
        button.accessibilityLabel = MuxviewL10n.string("agent_terminal_attach")
        button.accessibilityIdentifier = "agent-attach"
        button.setContentHuggingPriority(.required, for: .horizontal)

        picker.presenter = presenter
        picker.onPicked = { [weak self] load in
            self?.upload(timeout: AgentPasteTimeout.pickerLoad, load)
        }
        field.onPasteAttachments = { [weak self] in
            self?.upload(timeout: AgentPasteTimeout.clipboardLoad) {
                try await AgentPasteboard.load()
            }
        }
    }

    private func update() {
        button.configuration?.showsActivityIndicator = uploading
        button.isEnabled = isEnabled && !uploading
        button.accessibilityValue = uploading ? MuxviewL10n.string("agent_loading") : nil
    }

    private func upload(timeout: Duration, _ load: @escaping AgentAttachmentPicker.Loader) {
        guard !uploading else {
            presentError(MuxviewL10n.string("agent_terminal_paste_busy"))
            return
        }
        guard let remote = remote() else {
            presentError(MuxviewL10n.string("agent_terminal_paste_not_connected"))
            return
        }
        uploading = true
        let kind = kind
        task = Task { [weak self] in
            do {
                let files = try await Self.load(load, timeout: timeout)
                guard !files.isEmpty else { throw AgentPasteError.empty }
                let named = files.map { (name: $0.name, data: $0.data) }
                let paths = try await BlockingWork.run(priority: .userInitiated) {
                    try remote.upload(named)
                }
                guard let self else { return }
                self.uploading = false
                self.insert(paths.map { AgentAttachments.reference(path: $0, kind: kind) }.joined(separator: " "))
            } catch is CancellationError {
                self?.uploading = false
            } catch {
                guard let self else { return }
                self.uploading = false
                if let paste = (error as? AgentPasteError) ?? (error as? AgentAttachmentError).map(AgentPasteError.init),
                   let text = paste.errorDescription {
                    self.presentError(text)
                } else {
                    self.presentError(MuxviewL10n.string("agent_terminal_paste_failed") + "\n" + error.localizedDescription)
                }
            }
        }
    }

    private static func load(
        _ load: @escaping AgentAttachmentPicker.Loader,
        timeout: Duration
    ) async throws -> [AgentPastedFile] {
        try await withThrowingTaskGroup(of: [AgentPastedFile].self) { group in
            group.addTask { try await load() }
            group.addTask {
                try await Task.sleep(for: timeout)
                throw AgentPasteError.timedOut
            }
            defer { group.cancelAll() }
            return try await group.next() ?? []
        }
    }

    private func insert(_ reference: String) {
        guard let field, !reference.isEmpty else { return }
        let result = AgentAttachments.inserting(reference, into: field.text ?? "", at: field.selectedRange)
        field.text = result.text
        field.selectedRange = NSRange(location: result.cursor, length: 0)
        field.delegate?.textViewDidChange?(field)
        UIAccessibility.post(notification: .announcement, argument: reference)
    }

    private func presentError(_ message: String) {
        guard var top = presenter else { return }
        while let shown = top.presentedViewController, !shown.isBeingDismissed { top = shown }
        let alert = UIAlertController(title: nil, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: MuxviewL10n.string("agent_ok"), style: .default))
        top.present(alert, animated: true)
    }
}
#endif
