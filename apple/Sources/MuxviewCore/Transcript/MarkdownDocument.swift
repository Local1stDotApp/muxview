import Foundation
import MuxviewFFI

/// Block structure of a Markdown file. Inline markup stays in the block text
/// and is styled by the viewer.
public enum MarkdownBlock: Equatable, Sendable {
    public enum Marker: Equatable, Sendable {
        case bullet
        case ordered(String)
        /// A GitHub task item. `line` is the zero-based source line, so a tap
        /// can flip the box in the file.
        case task(checked: Bool, line: Int)
    }

    case heading(level: Int, text: String)
    case paragraph(String)
    case listItem(depth: Int, marker: Marker, text: String)
    case code(language: String?, text: String)
    case quote(String)
    case rule
    case table(header: [String], rows: [[String]])
}

public enum MarkdownDocument {
    public static let extensions: Set<String> = ["md", "markdown", "mdown", "mdx"]

    public static func isMarkdown(name: String) -> Bool {
        extensions.contains((name as NSString).pathExtension.lowercased())
    }

    /// The blocks of `source`. The parsing is Muxview's Rust core
    /// (`MarkdownDocument`).
    public static func parse(_ source: String) -> [MarkdownBlock] {
        markdownParse(source: source).map(MarkdownBlock.init)
    }

    /// Flips the task box on a zero-based source line. Nil when that line is
    /// not a task item (the file changed under the preview).
    public static func togglingTask(atLine line: Int, in source: String) -> String? {
        var lines = source.replacingOccurrences(of: "\r\n", with: "\n")
            .split(separator: "\n", omittingEmptySubsequences: false)
            .map(String.init)
        guard lines.indices.contains(line),
              case .listItem(_, .task(let checked, _), _)? = parse(lines[line]).first,
              let open = lines[line].firstIndex(of: "[")
        else { return nil }
        let mark = lines[line].index(after: open)
        lines[line].replaceSubrange(mark...mark, with: checked ? " " : "x")
        let newline = source.contains("\r\n") ? "\r\n" : "\n"
        return lines.joined(separator: newline)
    }
}

extension MarkdownBlock {
    init(_ block: FfiMarkdownBlock) {
        switch block {
        case .heading(let level, let text): self = .heading(level: Int(level), text: text)
        case .paragraph(let text): self = .paragraph(text)
        case .listItem(let depth, let marker, let text):
            let marker: Marker = switch marker {
            case .bullet: .bullet
            case .ordered(let number): .ordered(number)
            case .task(let checked, let line): .task(checked: checked, line: Int(line))
            }
            self = .listItem(depth: Int(depth), marker: marker, text: text)
        case .code(let language, let text): self = .code(language: language, text: text)
        case .quote(let text): self = .quote(text)
        case .rule: self = .rule
        case .table(let header, let rows): self = .table(header: header, rows: rows)
        }
    }
}
