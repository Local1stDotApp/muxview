#if canImport(UIKit)
import UIKit

/// The tip about the swipe: the app keeps whether it was shown.
@MainActor
public struct OpenTip {
    public let isDue: () -> Bool
    public let shown: () -> Void
    /// The person moved along the row, or closed the tip.
    public let learned: () -> Void

    public init(isDue: @escaping () -> Bool, shown: @escaping () -> Void, learned: @escaping () -> Void) {
        self.isDue = isDue
        self.shown = shown
        self.learned = learned
    }

    /// Kept in the app's defaults: shown once.
    public static func inDefaults(_ defaults: UserDefaults = .standard, key: String = "agentOpenSwipeTip") -> OpenTip {
        OpenTip(
            isDue: { !defaults.bool(forKey: key) },
            shown: { defaults.set(true, forKey: key) },
            learned: { defaults.set(true, forKey: key) }
        )
    }
}

/// "Swipe the bar to move between the 2 things you have open", just above the bar it is about.
final class OpenTipView: UIView {
    var onClose: (() -> Void)?
    let text: String

    init(count: Int) {
        text = MuxviewL10n.format("agent_open_swipe_tip", count)
        super.init(frame: .zero)
        accessibilityIdentifier = "open-tip"
        backgroundColor = UIColor { $0.userInterfaceStyle == .dark
            ? UIColor(red: 0.23, green: 0.22, blue: 0.20, alpha: 1) : UIColor(red: 0.949, green: 0.941, blue: 0.925, alpha: 1)
        }
        layer.cornerRadius = 18
        layer.cornerCurve = .continuous
        layer.shadowColor = UIColor.black.cgColor
        layer.shadowOpacity = 0.28
        layer.shadowRadius = 16
        layer.shadowOffset = CGSize(width: 0, height: 8)

        let arrows = UIImageView(image: UIImage(systemName: "arrow.left.and.right"))
        arrows.tintColor = VisualTokens.accent
        arrows.preferredSymbolConfiguration = UIImage.SymbolConfiguration(textStyle: .headline)
        arrows.setContentHuggingPriority(.required, for: .horizontal)
        arrows.setContentCompressionResistancePriority(.required, for: .horizontal)
        let label = UILabel()
        label.text = text
        label.font = .preferredFont(forTextStyle: .subheadline)
        label.adjustsFontForContentSizeCategory = true
        label.numberOfLines = 0
        label.textColor = .label
        let row = UIStackView(arrangedSubviews: [arrows, label])
        row.spacing = 12
        row.alignment = .center
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)
        NSLayoutConstraint.activate([
            row.topAnchor.constraint(equalTo: topAnchor, constant: 12),
            row.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -12),
            row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 14),
            row.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -14),
        ])
        isAccessibilityElement = true
        accessibilityLabel = text
        addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tapped)))
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    @objc private func tapped() { onClose?() }
}
#endif
