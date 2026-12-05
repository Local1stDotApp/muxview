#if canImport(UIKit)
import MuxviewCore
import UIKit

/// Turns parsed Markdown blocks into attributed text for a TextKit 1 view.
/// Block chrome that text attributes cannot express (code fills, quote bars,
/// rules) is tagged with `decorationKey` and drawn by `MarkdownLayoutManager`.
/// Public for an app's own Markdown viewer, which then reads Markdown the
/// way the agent screens do.
public enum MarkdownRenderer {
    /// The link scheme of a task box's tap, `<scheme>:<line>`.
    public static let taskScheme = "xfiles-task"
    static let decorationKey = NSAttributedString.Key("xfiles.markdown.decoration")

    enum Decoration {
        static let code = "code"
        static let quote = "quote"
        static let rule = "rule"
        static let rowLine = "rowline"
    }

    /// - Parameters:
    ///   - width: the text container width, used to decide whether a table fits.
    ///   - tasksAreTappable: when false, task boxes render but carry no link.
    public static func render(_ blocks: [MarkdownBlock], width: CGFloat, tasksAreTappable: Bool) -> NSAttributedString {
        let out = NSMutableAttributedString()
        var serial = 0
        for (index, block) in blocks.enumerated() {
            serial += 1
            let isFirst = index == 0
            switch block {
            case .heading(let level, let text):
                let style = NSMutableParagraphStyle()
                style.paragraphSpacingBefore = isFirst ? 0 : (level <= 2 ? 18 : 12)
                style.paragraphSpacing = 8
                out.append(line(inline(text, font: headingFont(level), color: .label), style: style))
            case .paragraph(let text):
                let style = NSMutableParagraphStyle()
                style.paragraphSpacing = 12
                style.lineSpacing = 2
                out.append(line(inline(text, font: bodyFont, color: .label), style: style))
            case .listItem(let depth, let marker, let text):
                let nextIsItem: Bool = {
                    guard index + 1 < blocks.count, case .listItem = blocks[index + 1] else { return false }
                    return true
                }()
                out.append(listItem(depth: depth, marker: marker, text: text, last: !nextIsItem, tappable: tasksAreTappable))
            case .code(_, let text):
                out.append(spacer(10))
                let style = NSMutableParagraphStyle()
                style.firstLineHeadIndent = 12
                style.headIndent = 12
                style.tailIndent = -12
                style.lineSpacing = 2
                let body = NSMutableAttributedString(
                    string: (text.isEmpty ? " " : text) + "\n",
                    attributes: [
                        .font: codeFont,
                        .foregroundColor: UIColor.label,
                        .paragraphStyle: style,
                    ]
                )
                body.addAttribute(decorationKey, value: "\(Decoration.code):\(serial)", range: NSRange(location: 0, length: body.length))
                out.append(body)
                out.append(spacer(18))
            case .quote(let text):
                let style = NSMutableParagraphStyle()
                style.firstLineHeadIndent = 14
                style.headIndent = 14
                style.paragraphSpacing = 12
                style.lineSpacing = 2
                let body = NSMutableAttributedString(attributedString: line(inline(text, font: bodyFont, color: .secondaryLabel), style: style))
                body.addAttribute(decorationKey, value: "\(Decoration.quote):\(serial)", range: NSRange(location: 0, length: body.length))
                out.append(body)
            case .rule:
                let style = NSMutableParagraphStyle()
                style.paragraphSpacing = 8
                out.append(NSAttributedString(string: "\u{00A0}\n", attributes: [
                    .font: UIFont.systemFont(ofSize: 10),
                    .paragraphStyle: style,
                    decorationKey: Decoration.rule,
                ]))
            case .table(let header, let rows):
                out.append(table(header: header, rows: rows, width: width, serial: serial))
            }
        }
        return out
    }

    // MARK: - Fonts

    private static var bodyFont: UIFont { .preferredFont(forTextStyle: .body) }

    private static var codeFont: UIFont {
        UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .monospacedSystemFont(ofSize: 13, weight: .regular))
    }

    private static func headingFont(_ level: Int) -> UIFont {
        let style: UIFont.TextStyle
        let weight: UIFont.Weight
        switch level {
        case 1: style = .title1; weight = .bold
        case 2: style = .title2; weight = .semibold
        case 3: style = .title3; weight = .semibold
        default: style = .headline; weight = .semibold
        }
        let size = UIFont.preferredFont(forTextStyle: style).pointSize
        return .systemFont(ofSize: size, weight: weight)
    }

    // MARK: - Pieces

    private static func line(_ text: NSAttributedString, style: NSParagraphStyle) -> NSAttributedString {
        let out = NSMutableAttributedString(attributedString: text)
        out.append(NSAttributedString(string: "\n", attributes: text.length > 0 ? text.attributes(at: text.length - 1, effectiveRange: nil) : [:]))
        out.addAttribute(.paragraphStyle, value: style, range: NSRange(location: 0, length: out.length))
        return out
    }

    private static func spacer(_ height: CGFloat) -> NSAttributedString {
        let style = NSMutableParagraphStyle()
        style.minimumLineHeight = height
        style.maximumLineHeight = height
        return NSAttributedString(string: "\n", attributes: [.font: UIFont.systemFont(ofSize: 4), .paragraphStyle: style])
    }

    private static func listItem(
        depth: Int,
        marker: MarkdownBlock.Marker,
        text: String,
        last: Bool,
        tappable: Bool
    ) -> NSAttributedString {
        let font = bodyFont
        let base = CGFloat(min(depth, 8)) * 22
        let gutter: CGFloat
        let lead: NSAttributedString
        var labelColor = UIColor.label
        var link: URL?
        switch marker {
        case .bullet:
            gutter = 20
            lead = NSAttributedString(string: "•", attributes: [.font: font, .foregroundColor: UIColor.secondaryLabel])
        case .ordered(let number):
            let attributes: [NSAttributedString.Key: Any] = [
                .font: UIFont.monospacedDigitSystemFont(ofSize: font.pointSize, weight: .regular),
                .foregroundColor: UIColor.secondaryLabel,
            ]
            gutter = max(26, ceil((number as NSString).size(withAttributes: attributes).width) + 8)
            lead = NSAttributedString(string: number, attributes: attributes)
        case .task(let checked, let line):
            gutter = 32
            let symbol = UIImage(
                systemName: checked ? "checkmark.circle.fill" : "circle",
                withConfiguration: UIImage.SymbolConfiguration(font: .systemFont(ofSize: font.pointSize + 3))
            )
            let attachment = NSTextAttachment()
            attachment.image = symbol?.withRenderingMode(.alwaysTemplate)
            if let size = symbol?.size {
                // Sit the circle on the text's cap height rather than its baseline.
                attachment.bounds = CGRect(x: 0, y: (font.capHeight - size.height) / 2, width: size.width, height: size.height)
            }
            let box = NSMutableAttributedString(attachment: attachment)
            box.addAttribute(
                .foregroundColor,
                value: checked ? VisualTokens.accent : UIColor.tertiaryLabel,
                range: NSRange(location: 0, length: box.length)
            )
            lead = box
            if checked { labelColor = .secondaryLabel }
            if tappable { link = URL(string: "\(taskScheme):\(line)") }
        }

        let style = NSMutableParagraphStyle()
        style.firstLineHeadIndent = base
        style.headIndent = base + gutter
        style.tabStops = [NSTextTab(textAlignment: .natural, location: base + gutter)]
        style.defaultTabInterval = gutter
        style.lineSpacing = 2
        if case .task = marker {
            style.paragraphSpacing = last ? 12 : 10
            style.paragraphSpacingBefore = 4
        } else {
            style.paragraphSpacing = last ? 12 : 5
        }

        let out = NSMutableAttributedString(attributedString: lead)
        out.append(NSAttributedString(string: "\t", attributes: [.font: font]))
        out.append(inline(text, font: font, color: labelColor))
        if let link {
            // The whole row toggles, like a checkbox row in a list.
            out.addAttribute(.link, value: link, range: NSRange(location: 0, length: out.length))
        }
        out.append(NSAttributedString(string: "\n", attributes: [.font: font]))
        out.addAttribute(.paragraphStyle, value: style, range: NSRange(location: 0, length: out.length))
        return out
    }

    private static func table(header: [String], rows: [[String]], width: CGFloat, serial: Int) -> NSAttributedString {
        let columns = max(header.count, rows.map(\.count).max() ?? 0)
        guard columns > 0 else { return NSAttributedString() }
        let cellFont = UIFont.preferredFont(forTextStyle: .subheadline)
        let headFont = UIFont.systemFont(ofSize: UIFont.preferredFont(forTextStyle: .footnote).pointSize, weight: .semibold)
        func cell(_ row: [String], _ column: Int) -> String { column < row.count ? row[column] : "" }
        let headCells = (0..<columns).map { inline(cell(header, $0), font: headFont, color: .secondaryLabel) }
        let bodyCells = rows.map { row in (0..<columns).map { inline(cell(row, $0), font: cellFont, color: .label) } }

        let gap: CGFloat = 16
        var widths = [CGFloat](repeating: 0, count: columns)
        for cells in [headCells] + bodyCells {
            for (column, text) in cells.enumerated() {
                widths[column] = max(widths[column], ceil(text.size().width))
            }
        }
        let total = widths.reduce(0, +) + gap * CGFloat(columns - 1)
        let out = NSMutableAttributedString()

        guard total <= width else {
            // Too wide for columns: one "Header  value" group per row.
            for cells in bodyCells {
                for (column, text) in cells.enumerated() where text.length > 0 {
                    let style = NSMutableParagraphStyle()
                    style.paragraphSpacing = column == columns - 1 ? 10 : 2
                    let entry = NSMutableAttributedString(attributedString: headCells[column])
                    if entry.length > 0 { entry.append(NSAttributedString(string: "  ", attributes: [.font: headFont])) }
                    entry.append(text)
                    out.append(line(entry, style: style))
                }
            }
            return out
        }

        var stops: [NSTextTab] = []
        var x: CGFloat = 0
        for column in 0..<(columns - 1) {
            x += widths[column] + gap
            stops.append(NSTextTab(textAlignment: .natural, location: x))
        }
        for (rowIndex, cells) in ([headCells] + bodyCells).enumerated() {
            let style = NSMutableParagraphStyle()
            style.tabStops = stops
            style.paragraphSpacingBefore = 8
            style.paragraphSpacing = 8
            let row = NSMutableAttributedString()
            for (column, text) in cells.enumerated() {
                if column > 0 { row.append(NSAttributedString(string: "\t", attributes: [.font: cellFont])) }
                row.append(text)
            }
            if row.length == 0 { row.append(NSAttributedString(string: " ", attributes: [.font: cellFont])) }
            let rendered = NSMutableAttributedString(attributedString: line(row, style: style))
            rendered.addAttribute(
                decorationKey,
                value: "\(Decoration.rowLine):\(serial).\(rowIndex)",
                range: NSRange(location: 0, length: rendered.length)
            )
            out.append(rendered)
        }
        out.append(spacer(12))
        return out
    }

    // MARK: - Inline

    /// Bold, italic, code, strikethrough and links inside one block.
    static func inline(_ text: String, font: UIFont, color: UIColor) -> NSAttributedString {
        let options = AttributedString.MarkdownParsingOptions(
            interpretedSyntax: .inlineOnlyPreservingWhitespace,
            failurePolicy: .returnPartiallyParsedIfPossible
        )
        guard let parsed = try? AttributedString(markdown: text, options: options) else {
            return NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color])
        }
        let out = NSMutableAttributedString()
        for run in parsed.runs {
            var attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
            let intent = run.inlinePresentationIntent ?? []
            var traits: UIFontDescriptor.SymbolicTraits = []
            if intent.contains(.stronglyEmphasized) { traits.insert(.traitBold) }
            if intent.contains(.emphasized) { traits.insert(.traitItalic) }
            if intent.contains(.code) {
                attributes[.font] = UIFont.monospacedSystemFont(ofSize: font.pointSize * 0.9, weight: .regular)
                attributes[.backgroundColor] = UIColor.tertiarySystemFill
            } else if !traits.isEmpty,
                      let descriptor = font.fontDescriptor.withSymbolicTraits(font.fontDescriptor.symbolicTraits.union(traits)) {
                attributes[.font] = UIFont(descriptor: descriptor, size: font.pointSize)
            }
            if intent.contains(.strikethrough) {
                attributes[.strikethroughStyle] = NSUnderlineStyle.single.rawValue
            }
            if let url = run.link, let scheme = url.scheme?.lowercased(), ["http", "https", "mailto"].contains(scheme) {
                attributes[.link] = url
                attributes[.foregroundColor] = VisualTokens.accent
            }
            out.append(NSAttributedString(string: String(parsed.characters[run.range]), attributes: attributes))
        }
        return out
    }
}

/// Draws the block chrome tagged by `MarkdownRenderer.decorationKey`.
public final class MarkdownLayoutManager: NSLayoutManager {
    override public func drawBackground(forGlyphRange glyphsToShow: NSRange, at origin: CGPoint) {
        super.drawBackground(forGlyphRange: glyphsToShow, at: origin)
        guard let textStorage, let container = textContainers.first,
              let context = UIGraphicsGetCurrentContext()
        else { return }
        let whole = NSRange(location: 0, length: textStorage.length)
        let visible = characterRange(forGlyphRange: glyphsToShow, actualGlyphRange: nil)
        var drawn: Set<String> = []
        textStorage.enumerateAttribute(MarkdownRenderer.decorationKey, in: visible) { value, range, _ in
            guard let tag = value as? String, drawn.insert(tag).inserted else { return }
            // The visible slice may be part of a block; decorate the whole block.
            var full = NSRange()
            _ = textStorage.attribute(MarkdownRenderer.decorationKey, at: range.location, longestEffectiveRange: &full, in: whole)
            let glyphs = glyphRange(forCharacterRange: full, actualCharacterRange: nil)
            var rect = CGRect.null
            enumerateLineFragments(forGlyphRange: glyphs) { fragment, _, _, _, _ in
                rect = rect.union(fragment)
            }
            guard !rect.isNull else { return }
            rect = rect.offsetBy(dx: origin.x, dy: origin.y)
            rect.origin.x = origin.x
            rect.size.width = container.size.width
            let scale = max(1, UITraitCollection.current.displayScale)
            let hairline = 1 / scale

            context.saveGState()
            defer { context.restoreGState() }
            if tag.hasPrefix(MarkdownRenderer.Decoration.code) {
                UIColor.tertiarySystemFill.setFill()
                UIBezierPath(roundedRect: rect.insetBy(dx: 0, dy: -10), cornerRadius: 12).fill()
            } else if tag.hasPrefix(MarkdownRenderer.Decoration.quote) {
                UIColor.separator.setFill()
                // Leave out the paragraph spacing below the last quoted line.
                let bar = CGRect(x: rect.minX, y: rect.minY + 2, width: 3, height: max(4, rect.height - 14))
                UIBezierPath(roundedRect: bar, cornerRadius: 1.5).fill()
            } else if tag == MarkdownRenderer.Decoration.rule {
                UIColor.separator.setFill()
                context.fill(CGRect(x: rect.minX, y: rect.midY, width: rect.width, height: hairline))
            } else if tag.hasPrefix(MarkdownRenderer.Decoration.rowLine) {
                UIColor.separator.setFill()
                context.fill(CGRect(x: rect.minX, y: rect.maxY - hairline, width: rect.width, height: hairline))
            }
        }
    }
}
#endif
