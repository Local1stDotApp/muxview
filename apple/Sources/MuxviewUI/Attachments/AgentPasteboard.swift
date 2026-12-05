#if canImport(UIKit)
import Foundation
import ImageIO
import MuxviewCore
import UIKit
import UniformTypeIdentifiers

/// A file read from the clipboard or a picker, ready to go to the server.
struct AgentPastedFile: Sendable {
    var name: String
    var data: Data
}

/// Why picked or pasted files could not be read or sent.
enum AgentPasteError: Error, Equatable, LocalizedError {
    case empty
    case tooLarge(name: String, bytes: Int)
    case notConnected
    case loadFailed
    case noFolder
    case timedOut

    var errorDescription: String? {
        switch self {
        case .empty, .loadFailed:
            return MuxviewL10n.string("agent_terminal_paste_failed")
        case .tooLarge(let name, _):
            return MuxviewL10n.format("agent_terminal_paste_too_large", name, AgentAttachments.maxBytes / (1024 * 1024))
        case .notConnected:
            return MuxviewL10n.string("agent_terminal_paste_not_connected")
        case .noFolder:
            return MuxviewL10n.string("agent_terminal_paste_root")
        case .timedOut:
            return MuxviewL10n.string("agent_terminal_paste_timed_out")
        }
    }

    /// An upload the agent code refused, in the same words.
    init(_ refused: AgentAttachmentError) {
        switch refused {
        case .empty: self = .empty
        case .tooLarge(let name, let bytes): self = .tooLarge(name: name, bytes: bytes)
        case .noFolder: self = .noFolder
        }
    }
}

/// How long reading what was picked may take.
enum AgentPasteTimeout {
    /// An item provider's load can hang with no callback.
    static let clipboardLoad: Duration = .seconds(20)
    /// A picked photo may first download from iCloud.
    static let pickerLoad: Duration = .seconds(90)
}

/// Reads images and files from the system clipboard, the photo picker or the
/// file picker. Type identifiers are looked at on the main actor; image
/// transcoding and file reads run off it. The same rules as XFiles'
/// terminal paste, whose loader this is a copy of: keep the two in step.
enum AgentPasteboard {
    /// Types only, so asking never shows the system's paste prompt.
    @MainActor
    static var clipboardHasAttachments: Bool {
        UIPasteboard.general.hasImages || UIPasteboard.general.itemProviders.contains {
            $0.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier)
                || $0.hasItemConformingToTypeIdentifier(UTType.image.identifier)
        }
    }

    /// What is on the clipboard: call it from a paste the person asked for.
    @MainActor
    static func load() async throws -> [AgentPastedFile] {
        let providers = UIPasteboard.general.itemProviders
        let sawFileURL = providers.contains {
            $0.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier)
        }
        let files = try await load(providers: providers)
        if !files.isEmpty { return files }
        // Leftover image bytes are a Quick Look stand-in when the item was a file.
        if sawFileURL { throw AgentPasteError.loadFailed }
        return try await loadLegacyPasteboardBytes()
    }

    /// Clipboard items, or the photo picker's results.
    @MainActor
    static func load(providers: [NSItemProvider]) async throws -> [AgentPastedFile] {
        let sawFileURL = providers.contains {
            $0.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier)
        }
        var files: [AgentPastedFile] = []
        var imageIndex = 0
        for provider in providers {
            let hasFileURL = provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier)
            if sawFileURL && !hasFileURL { continue }
            if let file = try await loadProvider(provider, imageIndex: &imageIndex) {
                files.append(file)
            }
        }
        return files
    }

    /// The file picker's copies. Folders are skipped.
    static func load(fileURLs: [URL]) async throws -> [AgentPastedFile] {
        try await BlockingWork.run(priority: .userInitiated) {
            try fileURLs.compactMap { url in
                try Task.checkCancellation()
                return try copyPastedFile(url, suggestedName: nil, originalURL: url)
            }
        }
    }

    @MainActor
    private static func loadProvider(
        _ provider: NSItemProvider,
        imageIndex: inout Int
    ) async throws -> AgentPastedFile? {
        try Task.checkCancellation()
        if provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) {
            do {
                return try await loadFileURL(provider)
            } catch is CancellationError {
                throw CancellationError()
            } catch let error as AgentPasteError {
                if case .tooLarge = error { throw error }
                throw AgentPasteError.loadFailed
            } catch {
                throw AgentPasteError.loadFailed
            }
        }
        guard let identifier = AgentPasteImagePick.preferredTypeIdentifier(
            registered: provider.registeredTypeIdentifiers,
            conformsToImage: provider.hasItemConformingToTypeIdentifier(UTType.image.identifier)
        ), let type = UTType(identifier) else {
            return nil
        }
        do {
            try Task.checkCancellation()
            let data = try await loadData(provider, type: type)
            if data.count > AgentAttachments.maxBytes {
                let name = AgentPasteNaming.sanitize(provider.suggestedName ?? "image")
                throw AgentPasteError.tooLarge(name: name, bytes: data.count)
            }
            imageIndex += 1
            return try await normalizeImage(
                data,
                typeIdentifier: identifier,
                suggestedName: provider.suggestedName,
                sequence: imageIndex
            )
        } catch is CancellationError {
            throw CancellationError()
        } catch let error as AgentPasteError {
            if case .tooLarge = error { throw error }
            return nil
        } catch {
            return nil
        }
    }

    @MainActor
    private static func loadData(_ provider: NSItemProvider, type: UTType) async throws -> Data {
        let box = ProviderLoadGateBox<Data>()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                let gate = ProviderLoadGate(continuation)
                box.attach(gate)
                let progress = provider.loadDataRepresentation(for: type) { data, error in
                    if let error {
                        gate.resume(throwing: error)
                    } else if let data, !data.isEmpty {
                        gate.resume(returning: data)
                    } else {
                        gate.resume(throwing: AgentPasteError.loadFailed)
                    }
                }
                gate.setProgress(progress)
                if Task.isCancelled { gate.cancel() }
            }
        } onCancel: {
            box.cancel()
        }
    }

    @MainActor
    private static func loadFileURL(_ provider: NSItemProvider) async throws -> AgentPastedFile? {
        let typeIdentifier = AgentPasteFilePick.fileRepresentationTypeIdentifier(
            registered: provider.registeredTypeIdentifiers
        )
        let suggested = provider.suggestedName
        let originalURL: URL?
        do {
            originalURL = try await originalFileURL(provider)
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            originalURL = nil
        }
        if let originalURL {
            do {
                try Task.checkCancellation()
                return try await BlockingWork.run(priority: .userInitiated) {
                    try copyPastedFile(originalURL, suggestedName: suggested, originalURL: originalURL)
                }
            } catch is CancellationError {
                throw CancellationError()
            } catch let error as AgentPasteError {
                if case .tooLarge = error { throw error }
            } catch {}
        }
        try Task.checkCancellation()
        let fileBox = ProviderLoadGateBox<AgentPastedFile?>()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                let gate = ProviderLoadGate<AgentPastedFile?>(continuation)
                fileBox.attach(gate)
                let progress = provider.loadFileRepresentation(forTypeIdentifier: typeIdentifier) { url, error in
                    if let error {
                        gate.resume(throwing: error)
                        return
                    }
                    guard let url else {
                        gate.resume(returning: nil)
                        return
                    }
                    do {
                        gate.resume(returning: try copyPastedFile(url, suggestedName: suggested, originalURL: originalURL))
                    } catch {
                        gate.resume(throwing: error)
                    }
                }
                gate.setProgress(progress)
                if Task.isCancelled { gate.cancel() }
            }
        } onCancel: {
            fileBox.cancel()
        }
    }

    @MainActor
    private static func originalFileURL(_ provider: NSItemProvider) async throws -> URL? {
        guard provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) else {
            return nil
        }
        let box = ProviderLoadGateBox<URL?>()
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                let gate = ProviderLoadGate<URL?>(continuation)
                box.attach(gate)
                provider.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, error in
                    if let error {
                        gate.resume(throwing: error)
                    } else if let url = item as? URL {
                        gate.resume(returning: Optional(url))
                    } else if let data = item as? Data, let url = URL(dataRepresentation: data, relativeTo: nil) {
                        gate.resume(returning: Optional(url))
                    } else {
                        gate.resume(returning: nil)
                    }
                }
                if Task.isCancelled { gate.cancel() }
            }
        } onCancel: {
            box.cancel()
        }
    }

    @MainActor
    private static func loadLegacyPasteboardBytes() async throws -> [AgentPastedFile] {
        let board = UIPasteboard.general
        let types = board.types
        let candidates = [
            UTType.png.identifier,
            UTType.jpeg.identifier,
            UTType.gif.identifier,
            UTType.heic.identifier,
        ]
        for identifier in candidates {
            guard types.contains(identifier) else { continue }
            guard let data = board.data(forPasteboardType: identifier), !data.isEmpty else { continue }
            return [try await normalizeImage(data, typeIdentifier: identifier, suggestedName: nil, sequence: 1)]
        }
        throw AgentPasteError.empty
    }

    private static func normalizeImage(
        _ data: Data,
        typeIdentifier: String,
        suggestedName: String?,
        sequence: Int
    ) async throws -> AgentPastedFile {
        if data.count > AgentAttachments.maxBytes {
            let name = AgentPasteNaming.sanitize(suggestedName ?? "image")
            throw AgentPasteError.tooLarge(name: name, bytes: data.count)
        }
        let converted = try await BlockingWork.run(priority: .userInitiated) {
            try AgentPasteImageTranscoder.normalize(data, typeIdentifier: typeIdentifier)
        }
        let name = AgentPasteNaming.preferredImageName(
            suggested: suggestedName,
            ext: converted.ext,
            date: Date(),
            sequence: sequence
        )
        return AgentPastedFile(name: name, data: converted.data)
    }
}

/// Copies while the temporary or security-scoped file is still there. No
/// mmap: the scope ends when this returns.
private func copyPastedFile(_ url: URL, suggestedName: String?, originalURL: URL?) throws -> AgentPastedFile? {
    let accessed = url.startAccessingSecurityScopedResource()
    defer { if accessed { url.stopAccessingSecurityScopedResource() } }
    let values = try url.resourceValues(forKeys: [.isDirectoryKey])
    if values.isDirectory == true { return nil }
    let data = try AgentPasteFileRead.ownedData(from: url, maxBytes: AgentAttachments.maxBytes)
    return AgentPastedFile(
        name: AgentPasteNaming.preferredFileName(suggested: suggestedName, originalURL: originalURL, tempURL: url),
        data: data
    )
}

/// Resumes once, so a cancelled Progress and the provider's callback cannot both resume.
private final class ProviderLoadGate<T: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var continuation: CheckedContinuation<T, Error>?
    private var progress: Progress?

    init(_ continuation: CheckedContinuation<T, Error>) {
        self.continuation = continuation
    }

    func setProgress(_ progress: Progress) {
        lock.lock()
        self.progress = progress
        let finished = continuation == nil
        lock.unlock()
        if finished { progress.cancel() }
    }

    func resume(returning value: T) {
        lock.lock()
        let pending = continuation
        continuation = nil
        lock.unlock()
        pending?.resume(returning: value)
    }

    func resume(throwing error: Error) {
        lock.lock()
        let pending = continuation
        continuation = nil
        lock.unlock()
        pending?.resume(throwing: error)
    }

    func cancel() {
        lock.lock()
        let pending = continuation
        let progressToCancel = progress
        continuation = nil
        lock.unlock()
        progressToCancel?.cancel()
        pending?.resume(throwing: CancellationError())
    }
}

private final class ProviderLoadGateBox<T: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var gate: ProviderLoadGate<T>?

    func attach(_ gate: ProviderLoadGate<T>) {
        lock.lock()
        self.gate = gate
        lock.unlock()
    }

    func cancel() {
        lock.lock()
        let attached = gate
        lock.unlock()
        attached?.cancel()
    }
}

/// PNG, JPEG and GIF go as they are; any other image (HEIC, WebP) as JPEG.
enum AgentPasteImageTranscoder {
    static func normalize(_ data: Data, typeIdentifier: String) throws -> (data: Data, ext: String) {
        if typeIdentifier == UTType.png.identifier { return (data, "png") }
        if typeIdentifier == UTType.jpeg.identifier { return (data, "jpg") }
        if typeIdentifier == UTType.gif.identifier { return (data, "gif") }
        return (try transcode(data, to: UTType.jpeg), "jpg")
    }

    private static func transcode(_ data: Data, to type: UTType) throws -> Data {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else {
            throw AgentPasteError.loadFailed
        }
        let destData = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(destData, type.identifier as CFString, 1, nil) else {
            throw AgentPasteError.loadFailed
        }
        let options: [CFString: Any] = [kCGImageDestinationLossyCompressionQuality: 0.9]
        CGImageDestinationAddImageFromSource(destination, source, 0, options as CFDictionary)
        guard CGImageDestinationFinalize(destination) else {
            throw AgentPasteError.loadFailed
        }
        return destData as Data
    }
}

/// The first exact image type a provider lists. Providers list the original
/// payload before conversions (HEIC before PNG).
enum AgentPasteImagePick {
    static let genericImage = "public.image"
    static let exactTypeIdentifiers: Set<String> = [
        "public.jpeg", "public.png", "com.compuserve.gif", "org.webmproject.webp", "public.heic", "public.heif",
    ]

    static func preferredTypeIdentifier(registered: [String], conformsToImage: Bool) -> String? {
        for id in registered where exactTypeIdentifiers.contains(id) {
            return id
        }
        return conformsToImage ? genericImage : nil
    }
}

/// The content type to load a file as: not a URL and not a Quick Look
/// thumbnail, so a copy from the Files app yields the document itself.
enum AgentPasteFilePick {
    static let data = "public.data"
    static let fileURL = "public.file-url"
    static let url = "public.url"
    static let uiImage = "com.apple.uikit.image"

    static func preferredTypeIdentifier(registered: [String]) -> String? {
        for id in registered where isDocumentType(id) && id != data {
            return id
        }
        let wouldCoercePreview = registered.contains { id in
            !isDocumentType(id) && id != fileURL && id != url
        }
        if wouldCoercePreview { return nil }
        return data
    }

    /// Image copies from the Files app have no document type; `public.data`
    /// still yields the original file.
    static func fileRepresentationTypeIdentifier(registered: [String]) -> String {
        preferredTypeIdentifier(registered: registered) ?? data
    }

    static func isDocumentType(_ id: String) -> Bool {
        if id == fileURL || id == url { return false }
        if id == AgentPasteImagePick.genericImage { return false }
        if id == uiImage { return false }
        if AgentPasteImagePick.exactTypeIdentifiers.contains(id) { return false }
        let lower = id.lowercased()
        if lower.contains("thumbnail") || lower.contains("preview") { return false }
        return true
    }
}

enum AgentPasteNaming {
    /// `loadFileRepresentation`'s temporary names are not the original.
    static func preferredFileName(suggested: String?, originalURL: URL?, tempURL: URL) -> String {
        let candidates = [suggested, originalURL?.lastPathComponent, tempURL.lastPathComponent]
        for candidate in candidates {
            let trimmed = candidate?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            if !trimmed.isEmpty { return sanitize(trimmed) }
        }
        return "paste"
    }

    static func sanitize(_ raw: String) -> String {
        var name = (raw as NSString).lastPathComponent
        name = name.replacingOccurrences(of: "/", with: "_")
        name = name.replacingOccurrences(of: "\0", with: "_")
        name = name.replacingOccurrences(of: "\n", with: "_")
        name = name.replacingOccurrences(of: "\r", with: "_")
        name = name.replacingOccurrences(of: ":", with: "-")
        name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if name.isEmpty || name == "." || name == ".." { return "paste" }
        return name
    }

    static func generatedImageName(date: Date, sequence: Int, ext: String) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = TimeZone.current
        formatter.dateFormat = "yyyyMMdd-HHmmss"
        let stamp = formatter.string(from: date)
        let safeExt = ext.trimmingCharacters(in: CharacterSet.alphanumerics.inverted).lowercased()
        let suffix = safeExt.isEmpty ? "png" : safeExt
        if sequence <= 1 { return "IMG_\(stamp).\(suffix)" }
        return "IMG_\(stamp)-\(sequence).\(suffix)"
    }

    static func preferredImageName(suggested: String?, ext: String, date: Date, sequence: Int) -> String {
        let trimmed = suggested?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if trimmed.isEmpty {
            return generatedImageName(date: date, sequence: sequence, ext: ext)
        }
        let sanitized = sanitize(trimmed)
        let currentExt = (sanitized as NSString).pathExtension.lowercased()
        if currentExt == ext.lowercased() { return sanitized }
        let base = (sanitized as NSString).deletingPathExtension
        let stem = base.isEmpty ? sanitize(trimmed) : base
        return "\(stem).\(ext)"
    }
}

/// Copies a local file into memory, failing as soon as it passes `maxBytes`.
enum AgentPasteFileRead {
    static func ownedData(from url: URL, maxBytes: Int) throws -> Data {
        let values = try url.resourceValues(forKeys: [.isDirectoryKey, .fileSizeKey])
        if values.isDirectory == true {
            throw AgentPasteError.loadFailed
        }
        if let size = values.fileSize {
            if size > maxBytes {
                throw AgentPasteError.tooLarge(name: url.lastPathComponent, bytes: size)
            }
            if size <= 0 { throw AgentPasteError.loadFailed }
            return try Data(contentsOf: url)
        }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        var data = Data()
        while true {
            let chunk = try handle.read(upToCount: 64 * 1024) ?? Data()
            if chunk.isEmpty { break }
            let next = data.count + chunk.count
            if next > maxBytes {
                throw AgentPasteError.tooLarge(name: url.lastPathComponent, bytes: next)
            }
            data.append(chunk)
        }
        if data.isEmpty { throw AgentPasteError.loadFailed }
        return data
    }
}
#endif
