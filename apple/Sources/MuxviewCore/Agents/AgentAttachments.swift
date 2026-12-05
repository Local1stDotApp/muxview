import Foundation

/// Images and files the person adds to a message. The agent runs on the
/// server and cannot see the phone's clipboard, so each file is uploaded the
/// way the terminal's paste does (`/tmp/xfiles-<token>-<name>`, 0600) and the
/// message names it. Claude Code takes an `@/path` mention as the file itself,
/// an image included, without asking to read outside the project; Codex is
/// given the path.
public enum AgentAttachments {
    /// Where the files go. Every login shares it, hence `fileMode`.
    public static let directory = "/tmp"

    /// `/tmp` is shared; what was on the phone must not be world-readable.
    public static let fileMode = 0o600

    /// Each file is read into memory and written in one go.
    public static let maxBytes = 32 * 1024 * 1024

    /// The longest file name most servers' file systems take, in bytes.
    static let maxFileNameBytes = 255

    /// A name with no blanks, so the mention ends where the path does.
    public static func remoteName(_ preferred: String) -> String {
        sanitize(preferred)
            .components(separatedBy: .whitespacesAndNewlines)
            .filter { !$0.isEmpty }
            .joined(separator: "_")
    }

    /// Sets one upload's names apart from every other upload's.
    public static func token() -> String {
        UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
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
    /// unique without listing the folder. Two files of the same name get
    /// " (1)", " (2)" before the extension.
    public static func plan(
        directory: String,
        files: [(name: String, byteCount: Int)],
        token: String = token()
    ) throws -> [String] {
        guard directory != "/" else { throw AgentAttachmentError.noFolder }
        guard !files.isEmpty else { throw AgentAttachmentError.empty }
        var taken = Set<String>()
        return try files.map { file in
            let preferred = fitFileName("xfiles-\(token)-\(sanitize(remoteName(file.name)))")
            if file.byteCount > maxBytes {
                throw AgentAttachmentError.tooLarge(name: preferred, bytes: file.byteCount)
            }
            if file.byteCount <= 0 { throw AgentAttachmentError.empty }
            return join(directory: directory, name: unique(preferred, taken: &taken))
        }
    }

    /// What goes into the message for a file at `path`.
    public static func reference(path: String, kind: AgentKind) -> String {
        let blank = path.contains { $0.isWhitespace }
        switch kind {
        case .claude: return blank ? "@\"\(path)\"" : "@" + path
        // The others take a path in the message as one; the model reads it.
        case .codex, .grok, .agy: return blank ? "\"\(path)\"" : path
        }
    }

    /// `reference` placed at `range` of `text`, set apart from the words around it.
    public static func inserting(_ reference: String, into text: String, at range: NSRange) -> (text: String, cursor: Int) {
        let ns = text as NSString
        let location = min(max(0, range.location), ns.length)
        let length = min(max(0, range.length), ns.length - location)
        let before = ns.substring(to: location)
        let after = ns.substring(from: location + length)
        let lead = before.isEmpty || before.last?.isWhitespace == true ? "" : " "
        let trail = after.first?.isWhitespace == true ? "" : " "
        let inserted = lead + reference + trail
        return (before + inserted + after, (before as NSString).length + (inserted as NSString).length)
    }

    // MARK: - Names

    /// The last path component, with separators and control characters that
    /// break a path replaced; "paste" when nothing is left.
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

    static func limitUTF8(_ string: String, maxBytes: Int) -> String {
        guard maxBytes > 0 else { return "" }
        if string.utf8.count <= maxBytes { return string }
        var end = string.endIndex
        while end > string.startIndex, string[..<end].utf8.count > maxBytes {
            end = string.index(before: end)
        }
        return String(string[..<end])
    }

    /// Keeps the extension and drops bytes from the stem until the name fits.
    static func fitFileName(_ name: String, maxBytes: Int = maxFileNameBytes) -> String {
        if name.utf8.count <= maxBytes { return name }
        let ns = name as NSString
        let ext = ns.pathExtension
        let suffix = ext.isEmpty ? "" : ".\(ext)"
        let suffixBytes = suffix.utf8.count
        if suffixBytes >= maxBytes { return limitUTF8(name, maxBytes: maxBytes) }
        let base = ext.isEmpty ? name : ns.deletingPathExtension
        let stem = limitUTF8(base, maxBytes: maxBytes - suffixBytes)
        if stem.isEmpty { return limitUTF8("paste" + suffix, maxBytes: maxBytes) }
        return stem + suffix
    }

    /// Keeps `" (N)"` first, then the extension, then the stem, all within
    /// the longest name.
    static func collisionName(base: String, marker: String, suffix: String) -> String {
        if marker.utf8.count >= maxFileNameBytes {
            return limitUTF8(marker, maxBytes: maxFileNameBytes)
        }
        var rest = maxFileNameBytes - marker.utf8.count
        let fittedSuffix: String
        if suffix.utf8.count <= rest {
            fittedSuffix = suffix
            rest -= suffix.utf8.count
        } else {
            fittedSuffix = limitUTF8(suffix, maxBytes: rest)
            rest = 0
        }
        return limitUTF8(base, maxBytes: rest) + marker + fittedSuffix
    }

    static func unique(_ preferred: String, taken: inout Set<String>) -> String {
        let sanitized = fitFileName(sanitize(preferred))
        if taken.insert(sanitized).inserted { return sanitized }
        let ns = sanitized as NSString
        let ext = ns.pathExtension
        let suffix = ext.isEmpty ? "" : ".\(ext)"
        let base = ext.isEmpty ? sanitized : ns.deletingPathExtension
        var i = 1
        while true {
            let candidate = collisionName(base: base, marker: " (\(i))", suffix: suffix)
            if taken.insert(candidate).inserted { return candidate }
            i += 1
        }
    }

    static func join(directory: String, name: String) -> String {
        if directory == "/" { return "/\(name)" }
        if directory.hasSuffix("/") { return directory + name }
        return "\(directory)/\(name)"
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
