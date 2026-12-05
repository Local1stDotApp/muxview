import Foundation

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

    public static func parse(_ source: String) -> [MarkdownBlock] {
        let lines = splitLines(source)
        var blocks: [MarkdownBlock] = []
        var paragraph: [String] = []
        var quote: [String] = []

        func flush() {
            if !paragraph.isEmpty {
                blocks.append(.paragraph(paragraph.joined(separator: " ")))
                paragraph = []
            }
            if !quote.isEmpty {
                blocks.append(.quote(quote.joined(separator: " ")))
                quote = []
            }
        }

        var index = 0
        while index < lines.count {
            let raw = lines[index]
            let trimmed = raw.trimmingCharacters(in: .whitespaces)

            if let fence = fenceMarker(trimmed) {
                flush()
                let language = String(trimmed.dropFirst(fence.count)).trimmingCharacters(in: .whitespaces)
                var body: [String] = []
                index += 1
                while index < lines.count {
                    let candidate = lines[index].trimmingCharacters(in: .whitespaces)
                    if candidate.hasPrefix(fence), candidate.allSatisfy({ $0 == fence.first }) { break }
                    body.append(lines[index])
                    index += 1
                }
                blocks.append(.code(language: language.isEmpty ? nil : language, text: body.joined(separator: "\n")))
                index += 1
                continue
            }

            if trimmed.isEmpty {
                flush()
                index += 1
                continue
            }

            if let heading = heading(trimmed) {
                flush()
                blocks.append(heading)
                index += 1
                continue
            }

            if isRule(trimmed) {
                flush()
                blocks.append(.rule)
                index += 1
                continue
            }

            if trimmed.hasPrefix(">") {
                if !paragraph.isEmpty { flush() }
                quote.append(String(trimmed.dropFirst()).trimmingCharacters(in: .whitespaces))
                index += 1
                continue
            }

            if trimmed.hasPrefix("|"), index + 1 < lines.count, isTableDivider(lines[index + 1]) {
                flush()
                let header = tableCells(trimmed)
                var rows: [[String]] = []
                index += 2
                while index < lines.count {
                    let row = lines[index].trimmingCharacters(in: .whitespaces)
                    guard row.hasPrefix("|") else { break }
                    rows.append(tableCells(row))
                    index += 1
                }
                blocks.append(.table(header: header, rows: rows))
                continue
            }

            if let item = listItem(raw, line: index) {
                flush()
                blocks.append(item)
                index += 1
                continue
            }

            if !quote.isEmpty { flush() }
            // A wrapped line under a list item belongs to that item.
            if paragraph.isEmpty, raw.first == " " || raw.first == "\t",
               case .listItem(let depth, let marker, let text)? = blocks.last,
               index > 0, !lines[index - 1].trimmingCharacters(in: .whitespaces).isEmpty {
                blocks[blocks.count - 1] = .listItem(depth: depth, marker: marker, text: text + " " + trimmed)
            } else {
                paragraph.append(trimmed)
            }
            index += 1
        }
        flush()
        return blocks
    }

    /// Flips the task box on a zero-based source line. Nil when that line is
    /// not a task item (the file changed under the preview).
    public static func togglingTask(atLine line: Int, in source: String) -> String? {
        var lines = splitLines(source)
        guard lines.indices.contains(line),
              case .listItem(_, .task(let checked, _), _)? = listItem(lines[line], line: line),
              let open = lines[line].firstIndex(of: "[")
        else { return nil }
        let mark = lines[line].index(after: open)
        lines[line].replaceSubrange(mark...mark, with: checked ? " " : "x")
        let newline = source.contains("\r\n") ? "\r\n" : "\n"
        return lines.joined(separator: newline)
    }

    // MARK: - Lines

    private static func splitLines(_ source: String) -> [String] {
        source.replacingOccurrences(of: "\r\n", with: "\n")
            .split(separator: "\n", omittingEmptySubsequences: false)
            .map(String.init)
    }

    private static func fenceMarker(_ trimmed: String) -> String? {
        for fence in ["```", "~~~"] where trimmed.hasPrefix(fence) { return fence }
        return nil
    }

    private static func heading(_ trimmed: String) -> MarkdownBlock? {
        let hashes = trimmed.prefix { $0 == "#" }.count
        guard (1...6).contains(hashes) else { return nil }
        let rest = trimmed.dropFirst(hashes)
        guard rest.isEmpty || rest.first == " " else { return nil }
        var text = rest.trimmingCharacters(in: .whitespaces)
        // Closing hashes ("## Title ##") are decoration.
        while text.hasSuffix("#") { text.removeLast() }
        return .heading(level: hashes, text: text.trimmingCharacters(in: .whitespaces))
    }

    private static func isRule(_ trimmed: String) -> Bool {
        let compact = trimmed.filter { $0 != " " }
        guard compact.count >= 3, let first = compact.first, "-*_".contains(first) else { return false }
        return compact.allSatisfy { $0 == first }
    }

    private static func isTableDivider(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        guard trimmed.contains("-"), trimmed.contains("|") else { return false }
        return trimmed.allSatisfy { "|-: ".contains($0) }
    }

    private static func tableCells(_ row: String) -> [String] {
        var body = Substring(row)
        if body.hasPrefix("|") { body = body.dropFirst() }
        if body.hasSuffix("|") { body = body.dropLast() }
        return body.split(separator: "|", omittingEmptySubsequences: false)
            .map { $0.trimmingCharacters(in: .whitespaces) }
    }

    private static func listItem(_ raw: String, line: Int) -> MarkdownBlock? {
        var columns = 0
        var rest = Substring(raw)
        while let first = rest.first, first == " " || first == "\t" {
            columns += first == "\t" ? 4 : 1
            rest = rest.dropFirst()
        }
        let depth = columns / 2
        if let first = rest.first, "-*+".contains(first), rest.dropFirst().first == " " {
            let text = rest.dropFirst(2).trimmingCharacters(in: .whitespaces)
            for (box, checked) in [("[ ]", false), ("[x]", true), ("[X]", true)] where text.hasPrefix(box) {
                let label = text.dropFirst(box.count)
                guard label.isEmpty || label.first == " " else { continue }
                return .listItem(
                    depth: depth,
                    marker: .task(checked: checked, line: line),
                    text: label.trimmingCharacters(in: .whitespaces)
                )
            }
            return .listItem(depth: depth, marker: .bullet, text: text)
        }
        let digits = rest.prefix { $0.isNumber }
        guard !digits.isEmpty, digits.count <= 9 else { return nil }
        let after = rest.dropFirst(digits.count)
        guard let dot = after.first, dot == "." || dot == ")", after.dropFirst().first == " " else { return nil }
        return .listItem(
            depth: depth,
            marker: .ordered(String(digits) + "."),
            text: after.dropFirst(2).trimmingCharacters(in: .whitespaces)
        )
    }
}
