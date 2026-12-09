#if canImport(UIKit)
import UIKit
import MuxviewCore

/// Claude Code's dialog drawn with the system's own controls: its title,
/// the code or diff it asks about, its question and a row for each choice,
/// from `AgentDialogLayout`. Every word the terminal shows is here; a row
/// sends what the terminal's key for that choice would.
final class AgentDialogView: UIView {
    var onChoice: ((AgentDialogLayout.Choice) -> Void)?

    /// Where the question starts, so a tall dialog opens there.
    private(set) weak var questionView: UIView?

    /// The card behind the dialog, on the question panel's glass.
    static var cardColor: UIColor { DialogPalette.card }

    private let stack = UIStackView()
    private var shown: AgentDialogLayout?
    private var choiceRows: [DialogChoiceRow] = []

    override init(frame: CGRect) {
        super.init(frame: frame)
        stack.axis = .vertical
        stack.spacing = 8
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: topAnchor, constant: 14),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -12),
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    /// Draws `layout`; `summary` is the dialog as its terminal shows it,
    /// read out in one go by VoiceOver before the rows. Returns whether
    /// the dialog changed.
    @discardableResult
    func show(_ layout: AgentDialogLayout, summary: String, enabled: Bool) -> Bool {
        defer { setEnabled(enabled) }
        guard layout != shown else {
            summaryLabel?.accessibilityLabel = summary
            return false
        }
        shown = layout
        rebuild(layout, summary: summary)
        return true
    }

    func setEnabled(_ enabled: Bool) {
        choiceRows.forEach { $0.isEnabled = enabled }
    }

    private weak var summaryLabel: UILabel?

    private func rebuild(_ layout: AgentDialogLayout, summary: String) {
        stack.arrangedSubviews.forEach { $0.removeFromSuperview() }
        choiceRows = []
        questionView = nil
        var labels: [UILabel] = []

        for part in layout.parts {
            let view: UIView
            switch part {
            case .tabs(let words):
                let label = DialogPalette.label(words, style: .footnote, color: DialogPalette.secondaryInk)
                labels.append(label)
                view = label
            case .title(let words, let note):
                let title = DialogPalette.label(words, style: .headline, color: DialogPalette.ink)
                labels.append(title)
                if let note {
                    let hint = DialogPalette.label(note, style: .caption2, color: DialogPalette.tertiaryInk)
                    labels.append(hint)
                    let pair = UIStackView(arrangedSubviews: [title, hint])
                    pair.axis = .vertical
                    pair.spacing = 2
                    view = pair
                } else {
                    view = title
                }
            case .text(let words):
                let label = DialogPalette.label(words, style: .subheadline, color: DialogPalette.secondaryInk)
                labels.append(label)
                view = label
            case .code(let lines):
                let block = CodeBlock(lines: lines)
                labels += block.labels
                view = block
            case .question(let words):
                let label = DialogPalette.label(words, style: .body, color: DialogPalette.ink, weight: .semibold)
                labels.append(label)
                questionView = label
                view = label
            }
            if let previous = stack.arrangedSubviews.last {
                // The question stands a little apart from what it asks about.
                stack.setCustomSpacing(questionView === view ? 12 : 8, after: previous)
            }
            stack.addArrangedSubview(view)
        }

        // The choices as a grouped list; a choice the terminal sets apart
        // with a rule ("Chat about this") starts a group of its own.
        let choices = UIStackView()
        choices.axis = .vertical
        choices.spacing = 10
        var group: ChoiceGroup?
        for choice in layout.choices {
            if group == nil || choice.setApart {
                let next = ChoiceGroup()
                choices.addArrangedSubview(next)
                group = next
            }
            let row = DialogChoiceRow(choice: choice)
            row.addAction(UIAction { [weak self] _ in self?.onChoice?(choice) }, for: .touchUpInside)
            group?.add(row)
            choiceRows.append(row)
        }
        if let last = stack.arrangedSubviews.last { stack.setCustomSpacing(12, after: last) }
        stack.addArrangedSubview(choices)
        if questionView == nil { questionView = choices }

        if let footer = layout.footer {
            let label = DialogPalette.label(footer, style: .caption1, color: DialogPalette.tertiaryInk)
            labels.append(label)
            stack.setCustomSpacing(10, after: choices)
            stack.addArrangedSubview(label)
        }

        // VoiceOver reads the dialog once, as the terminal has it, then
        // the rows; tests find it under the terminal card's name.
        let summaryLabel = (questionView as? UILabel) ?? labels.first
        for label in labels where label !== summaryLabel { label.isAccessibilityElement = false }
        summaryLabel?.accessibilityLabel = summary
        summaryLabel?.accessibilityIdentifier = "agent-dialog"
        self.summaryLabel = summaryLabel
    }
}

/// The card's colours. Inside the question panel's glass the system
/// recolours its own semantic colours (a fill behind label-coloured text
/// came out as a solid disc), so the card names its own, on the app's paper.
private enum DialogPalette {
    private static func dynamic(_ light: UIColor, _ dark: UIColor) -> UIColor {
        UIColor { $0.userInterfaceStyle == .dark ? dark : light }
    }

    private static func rgb(_ hex: UInt32, _ alpha: CGFloat = 1) -> UIColor {
        UIColor(red: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255, alpha: alpha)
    }

    static let card = dynamic(rgb(0xFFFFFE), rgb(0x2A2724))
    static let ink = dynamic(rgb(0x1C1B19), rgb(0xF4F1EA))
    static let secondaryInk = dynamic(rgb(0x5E5A53), rgb(0xBDB7AC))
    static let tertiaryInk = dynamic(rgb(0x77726A), rgb(0x9C978D))
    /// A choice group, and a row of it held down.
    static let group = dynamic(rgb(0xF6F2EA), rgb(0x35312C))
    static let pressed = dynamic(rgb(0xEAE3D6), rgb(0x433E37))
    static let separator = dynamic(rgb(0x786E5F, 0.20), rgb(0xFFFFFF, 0.10))
    /// The row Enter would pick.
    static let marked = dynamic(rgb(0x1060F0, 0.11), rgb(0x619EFF, 0.20))
    static let markedPressed = dynamic(rgb(0x1060F0, 0.20), rgb(0x619EFF, 0.30))
    static let badge = dynamic(rgb(0xE6DFD2), rgb(0x4A453E))
    static let chip = dynamic(rgb(0xEBE5DA), rgb(0x45403A))
    static let code = dynamic(rgb(0xF7F4EE), rgb(0x211F1C))
    static let added = dynamic(rgb(0x2FA650, 0.16), rgb(0x3FBF62, 0.22))
    static let removed = dynamic(rgb(0xE5483D, 0.14), rgb(0xF2665C, 0.22))

    static func label(_ text: String, style: UIFont.TextStyle, color: UIColor, weight: UIFont.Weight? = nil) -> UILabel {
        let label = UILabel()
        if let weight {
            let base = UIFont.preferredFont(forTextStyle: style)
            label.font = UIFontMetrics(forTextStyle: style).scaledFont(for: .systemFont(ofSize: base.pointSize, weight: weight))
        } else {
            label.font = .preferredFont(forTextStyle: style)
        }
        label.adjustsFontForContentSizeCategory = true
        label.textColor = color
        label.numberOfLines = 0
        label.text = text
        keepWhole(label)
        return label
    }

    /// The scroll view around the card would rather fit the card than
    /// scroll, at the priority a label gives way at; the card's text never
    /// gives way, so a tall dialog scrolls instead of losing its question.
    static func keepWhole(_ view: UIView) {
        view.setContentCompressionResistancePriority(.required, for: .vertical)
    }
}

/// The lines a dialog asks about, kept as the terminal shows them; a
/// diff's lines are tinted as Claude Code tints them.
private final class CodeBlock: UIView {
    private(set) var labels: [UILabel] = []

    init(lines: [AgentDialogLayout.CodeLine]) {
        super.init(frame: .zero)
        backgroundColor = DialogPalette.code
        layer.cornerRadius = 10
        layer.cornerCurve = .continuous
        clipsToBounds = true
        let rows = UIStackView()
        rows.axis = .vertical
        rows.translatesAutoresizingMaskIntoConstraints = false
        addSubview(rows)
        NSLayoutConstraint.activate([
            rows.topAnchor.constraint(equalTo: topAnchor, constant: 7),
            rows.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -7),
            rows.leadingAnchor.constraint(equalTo: leadingAnchor),
            rows.trailingAnchor.constraint(equalTo: trailingAnchor),
        ])
        let font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .monospacedSystemFont(ofSize: 12, weight: .regular))
        for line in lines {
            let label = UILabel()
            label.font = font
            label.adjustsFontForContentSizeCategory = true
            label.numberOfLines = 0
            // A long line breaks between words; a word wider than the block
            // still breaks inside it.
            label.lineBreakMode = .byWordWrapping
            label.textColor = DialogPalette.ink
            // An empty line keeps its height.
            label.text = line.text.isEmpty ? " " : line.text
            label.translatesAutoresizingMaskIntoConstraints = false
            DialogPalette.keepWhole(label)
            let row = UIView()
            switch line {
            case .added: row.backgroundColor = DialogPalette.added
            case .removed: row.backgroundColor = DialogPalette.removed
            case .plain: break
            }
            row.addSubview(label)
            NSLayoutConstraint.activate([
                label.topAnchor.constraint(equalTo: row.topAnchor, constant: 1),
                label.bottomAnchor.constraint(equalTo: row.bottomAnchor, constant: -1),
                label.leadingAnchor.constraint(equalTo: row.leadingAnchor, constant: 10),
                label.trailingAnchor.constraint(equalTo: row.trailingAnchor, constant: -10),
            ])
            rows.addArrangedSubview(row)
            labels.append(label)
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }
}

/// Choices in one rounded group, a hairline between them, as in a grouped list.
private final class ChoiceGroup: UIView {
    private let rows = UIStackView()

    init() {
        super.init(frame: .zero)
        backgroundColor = DialogPalette.group
        layer.cornerRadius = 12
        layer.cornerCurve = .continuous
        clipsToBounds = true
        rows.axis = .vertical
        rows.translatesAutoresizingMaskIntoConstraints = false
        addSubview(rows)
        NSLayoutConstraint.activate([
            rows.topAnchor.constraint(equalTo: topAnchor),
            rows.bottomAnchor.constraint(equalTo: bottomAnchor),
            rows.leadingAnchor.constraint(equalTo: leadingAnchor),
            rows.trailingAnchor.constraint(equalTo: trailingAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    func add(_ row: DialogChoiceRow) {
        if !rows.arrangedSubviews.isEmpty {
            // Under the label, not the badge, as a list's separator is inset.
            let line = UIView()
            line.isUserInteractionEnabled = false
            let hairline = UIView()
            hairline.backgroundColor = DialogPalette.separator
            hairline.translatesAutoresizingMaskIntoConstraints = false
            line.addSubview(hairline)
            NSLayoutConstraint.activate([
                line.heightAnchor.constraint(equalToConstant: 0.5),
                hairline.topAnchor.constraint(equalTo: line.topAnchor),
                hairline.bottomAnchor.constraint(equalTo: line.bottomAnchor),
                hairline.leadingAnchor.constraint(equalTo: line.leadingAnchor, constant: DialogChoiceRow.labelInset),
                hairline.trailingAnchor.constraint(equalTo: line.trailingAnchor),
            ])
            rows.addArrangedSubview(line)
        }
        rows.addArrangedSubview(row)
    }
}

/// One of the dialog's choices: its digit, its label, the words under it,
/// and the key the terminal names for it. The row Enter would pick is tinted.
private final class DialogChoiceRow: UIControl {
    /// Where the label starts: past the badge.
    static let labelInset: CGFloat = 14 + 24 + 12

    private let content = UIStackView()
    private let choice: AgentDialogLayout.Choice

    init(choice: AgentDialogLayout.Choice) {
        self.choice = choice
        super.init(frame: .zero)
        backgroundColor = choice.marked ? DialogPalette.marked : .clear

        content.axis = .horizontal
        content.alignment = .center
        content.spacing = 12
        content.isUserInteractionEnabled = false
        content.translatesAutoresizingMaskIntoConstraints = false
        addSubview(content)
        NSLayoutConstraint.activate([
            content.topAnchor.constraint(equalTo: topAnchor, constant: 11),
            content.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -11),
            content.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 14),
            content.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            heightAnchor.constraint(greaterThanOrEqualToConstant: 48),
        ])

        content.addArrangedSubview(Self.badge(for: choice))

        let words = UIStackView()
        words.axis = .vertical
        words.spacing = 2
        let label = DialogPalette.label(choice.label, style: .body,
                                        color: choice.marked ? VisualTokens.accent : DialogPalette.ink)
        words.addArrangedSubview(label)
        for line in [choice.note, choice.detail].compactMap({ $0 }) {
            words.addArrangedSubview(DialogPalette.label(line, style: .footnote, color: DialogPalette.secondaryInk))
        }
        words.setContentHuggingPriority(.defaultLow, for: .horizontal)
        words.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        content.addArrangedSubview(words)

        if let hint = choice.hint {
            let key = PaddedLabel()
            key.text = hint
            key.font = UIFontMetrics(forTextStyle: .caption2).scaledFont(for: .monospacedSystemFont(ofSize: 11, weight: .medium))
            key.adjustsFontForContentSizeCategory = true
            key.textColor = DialogPalette.secondaryInk
            key.backgroundColor = DialogPalette.chip
            key.layer.cornerRadius = 5
            key.layer.cornerCurve = .continuous
            key.layer.masksToBounds = true
            key.setContentHuggingPriority(.required, for: .horizontal)
            key.setContentCompressionResistancePriority(.required, for: .horizontal)
            DialogPalette.keepWhole(key)
            content.addArrangedSubview(key)
        }

        isAccessibilityElement = true
        accessibilityTraits = choice.checked == true ? [.button, .selected] : .button
        accessibilityLabel = [choice.label, choice.note, choice.detail].compactMap { $0 }.joined(separator: ", ")
        accessibilityIdentifier = choice.key.map { "agent-key-\($0)" } ?? "agent-choice-\(choice.position)"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    override var isHighlighted: Bool {
        didSet {
            if isHighlighted {
                backgroundColor = choice.marked ? DialogPalette.markedPressed : DialogPalette.pressed
            } else {
                backgroundColor = choice.marked ? DialogPalette.marked : .clear
            }
        }
    }

    override var isEnabled: Bool {
        didSet {
            content.alpha = isEnabled ? 1 : 0.45
            // The traits are set by hand, so UIKit doesn't add this one itself:
            // VoiceOver says a held choice is dimmed.
            if isEnabled {
                accessibilityTraits.remove(.notEnabled)
            } else {
                accessibilityTraits.insert(.notEnabled)
            }
        }
    }

    /// The choice's digit in a disc, or its box in a multi-select list; an
    /// entry without a digit gets a chevron.
    private static func badge(for choice: AgentDialogLayout.Choice) -> UIView {
        if let checked = choice.checked {
            let image = UIImageView(image: UIImage(systemName: checked ? "checkmark.square.fill" : "square"))
            image.tintColor = checked ? VisualTokens.accent : DialogPalette.tertiaryInk
            image.preferredSymbolConfiguration = UIImage.SymbolConfiguration(textStyle: .body)
            image.contentMode = .center
            image.translatesAutoresizingMaskIntoConstraints = false
            image.widthAnchor.constraint(equalToConstant: 24).isActive = true
            image.setContentHuggingPriority(.required, for: .horizontal)
            return image
        }
        let digit = UILabel()
        digit.text = choice.key ?? "›"
        digit.font = UIFontMetrics(forTextStyle: .footnote)
            .scaledFont(for: .monospacedDigitSystemFont(ofSize: 13, weight: .semibold))
        digit.adjustsFontForContentSizeCategory = true
        digit.textAlignment = .center
        digit.textColor = choice.marked ? .white : DialogPalette.secondaryInk
        digit.backgroundColor = choice.marked ? VisualTokens.accent : DialogPalette.badge
        digit.layer.cornerRadius = 12
        digit.layer.masksToBounds = true
        digit.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            digit.widthAnchor.constraint(equalToConstant: 24),
            digit.heightAnchor.constraint(equalToConstant: 24),
        ])
        digit.setContentHuggingPriority(.required, for: .horizontal)
        return digit
    }
}

/// A label with room around its text, for a key name on a small chip.
private final class PaddedLabel: UILabel {
    private let inset = UIEdgeInsets(top: 2, left: 6, bottom: 2, right: 6)

    override func drawText(in rect: CGRect) { super.drawText(in: rect.inset(by: inset)) }

    override var intrinsicContentSize: CGSize {
        let size = super.intrinsicContentSize
        return CGSize(width: size.width + inset.left + inset.right, height: size.height + inset.top + inset.bottom)
    }
}
#endif
