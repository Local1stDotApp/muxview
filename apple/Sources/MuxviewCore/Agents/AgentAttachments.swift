import Foundation
import MuxviewFFI

/// Images and files the person adds to a message. The agent runs on the
/// server and cannot see the phone's clipboard, so each file is uploaded the
/// way the terminal's paste does (`/tmp/xfiles-<token>-<name>`, 0600) and the
/// message names it. Claude Code takes an `@/path` mention as the file itself,
/// an image included, without asking to read outside the project; Codex is
/// given the path.
public enum AgentAttachments {
    private static let constants = attachmentConstants()

    /// Where the files go. Every login shares it, hence `fileMode`.
    public static let directory = constants.directory

    /// `/tmp` is shared; what was on the phone must not be world-readable.
    public static let fileMode = Int(constants.fileMode)

    /// Each file is read into memory and written in one go.
    public static let maxBytes = Int(constants.maxBytes)

    /// A name with no blanks, so the mention ends where the path does.
    public static func remoteName(_ preferred: String) -> String {
        attachmentRemoteName(preferred: preferred)
    }

    /// Sets one upload's names apart from every other upload's.
    public static func token() -> String {
        attachmentToken()
    }

    /// The folder the files go to: `/tmp`, or the home folder on a server
    /// without one. Never the root.
    public static func folder(tmpAvailable: Bool, home: String) throws -> String {
        if tmpAvailable { return directory }
        let resolved = home.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !resolved.isEmpty, resolved != "/" else { throw AgentAttachmentError.noFolder }
        return resolved
    }

    /// Where each file goes, in order: `xfiles-<token>-<name>` in `directory`,
    /// unique without listing the folder, each name within what a server's
    /// file system takes (Muxview's core names them, as on Android).
    public static func plan(
        directory: String,
        files: [(name: String, byteCount: Int)],
        token: String = token()
    ) throws -> [String] {
        guard directory != "/" else { throw AgentAttachmentError.noFolder }
        guard !files.isEmpty else { throw AgentAttachmentError.empty }
        let paths = attachmentPlan(directory: directory, names: files.map(\.name), token: token)
        for (file, path) in zip(files, paths) {
            if file.byteCount > maxBytes {
                throw AgentAttachmentError.tooLarge(name: (path as NSString).lastPathComponent, bytes: file.byteCount)
            }
            if file.byteCount <= 0 { throw AgentAttachmentError.empty }
        }
        return paths
    }

    /// What goes into the message for a file at `path`.
    public static func reference(path: String, kind: AgentKind) -> String {
        attachmentReference(path: path, kind: kind.ffi)
    }

    /// `reference` placed at `range` of `text`, set apart from the words around it.
    public static func inserting(_ reference: String, into text: String, at range: NSRange) -> (text: String, cursor: Int) {
        let inserted = attachmentInserting(
            reference: reference, text: text,
            start: Int32(clamping: range.location), end: Int32(clamping: range.location + range.length)
        )
        return (inserted.text, Int(inserted.cursor))
    }
}

/// Why files could not go up. Nothing was written to the server then.
public enum AgentAttachmentError: Error, Equatable, Sendable, LocalizedError {
    /// No files, or a file with nothing in it.
    case empty
    /// `name` is larger than `AgentAttachments.maxBytes`.
    case tooLarge(name: String, bytes: Int)
    /// The server has no `/tmp` and no home folder other than the root.
    case noFolder

    public var errorDescription: String? {
        switch self {
        case .empty:
            return "Couldn't paste that file."
        case .tooLarge(let name, _):
            return "\(name) is larger than \(AgentAttachments.maxBytes / (1024 * 1024)) MB."
        case .noFolder:
            return "Can't paste into the filesystem root."
        }
    }
}
