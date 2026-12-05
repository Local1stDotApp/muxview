#if canImport(UIKit)
import PhotosUI
import UIKit
import UniformTypeIdentifiers

/// The paperclip's menu: photos, files, or what is on the clipboard. It
/// shows the pickers and hands back a loader for what was chosen; the
/// paperclip uploads the files and puts their mentions into the message.
/// A copy of XFiles' terminal attach menu: keep the two in step.
@MainActor
final class AgentAttachmentPicker: NSObject, PHPickerViewControllerDelegate, UIDocumentPickerDelegate {
    typealias Loader = @MainActor @Sendable () async throws -> [AgentPastedFile]

    /// Photos picked in one go. Each is read into memory before it uploads.
    static let photoLimit = 10

    weak var presenter: UIViewController?
    var onPicked: ((@escaping Loader) -> Void)?

    func menu() -> UIMenu {
        // Only when there is something to paste; text goes through Paste.
        let paste = UIDeferredMenuElement.uncached { [weak self] done in
            guard AgentPasteboard.clipboardHasAttachments else { return done([]) }
            done([UIAction(
                title: MuxviewL10n.string("agent_terminal_attach_paste"),
                image: UIImage(systemName: "doc.on.clipboard")
            ) { _ in
                self?.onPicked? { try await AgentPasteboard.load() }
            }])
        }
        let photos = UIAction(
            title: MuxviewL10n.string("agent_terminal_attach_photos"),
            image: UIImage(systemName: "photo.on.rectangle")
        ) { [weak self] _ in
            self?.pickPhotos()
        }
        // The terminal's identifiers, which XFiles' UI tests use for both menus.
        photos.accessibilityIdentifier = "ssh-terminal-attach-photos"
        let files = UIAction(
            title: MuxviewL10n.string("agent_terminal_attach_files"),
            image: UIImage(systemName: "folder")
        ) { [weak self] _ in
            self?.pickFiles()
        }
        files.accessibilityIdentifier = "ssh-terminal-attach-files"
        return UIMenu(
            title: MuxviewL10n.string("agent_terminal_attach_hint"),
            children: [paste, photos, files]
        )
    }

    private func pickPhotos() {
        guard let presenter, presenter.presentedViewController == nil else { return }
        // No library permission: the picker runs out of process and hands
        // over only what was picked.
        var config = PHPickerConfiguration()
        config.filter = .images
        config.selectionLimit = Self.photoLimit
        config.preferredAssetRepresentationMode = .current
        let picker = PHPickerViewController(configuration: config)
        picker.delegate = self
        presenter.present(picker, animated: true)
    }

    private func pickFiles() {
        guard let presenter, presenter.presentedViewController == nil else { return }
        // Copies, so the files stay readable after the picker has gone.
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
        picker.allowsMultipleSelection = true
        picker.delegate = self
        presenter.present(picker, animated: true)
    }

    // MARK: - Pickers

    /// Also called with no results for Cancel and a swipe down.
    func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
        let providers = results.map(\.itemProvider)
        picker.dismiss(animated: true) { [weak self] in
            guard let self, !providers.isEmpty else { return }
            self.onPicked? { try await AgentPasteboard.load(providers: providers) }
        }
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard !urls.isEmpty else { return }
        onPicked? { try await AgentPasteboard.load(fileURLs: urls) }
    }
}
#endif
