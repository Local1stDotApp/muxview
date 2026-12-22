#if canImport(UIKit)
import MuxviewCore
import UIKit

/// Everything open at a glance, a card for each: a tap goes there, × closes
/// it. On a wide screen the cards are grouped by server, and one dragged onto
/// a half of the screen opens in that pane.
@MainActor
public final class OpenOverviewViewController: UIViewController {
    public struct Source {
        let pages: () -> [OpenPage]
        let current: () -> OpenPage?
        let newMenu: () -> [UIMenuElement]
        /// Where the page shows now, for the way out of its card; nil when it
        /// covers the overview's own area.
        public var frame: (OpenPage) -> CGRect? = { _ in nil }

        public init(
            pages: @escaping () -> [OpenPage], current: @escaping () -> OpenPage?, newMenu: @escaping () -> [UIMenuElement]
        ) {
            self.pages = pages
            self.current = current
            self.newMenu = newMenu
        }
    }

    /// The page picked, and what to run once it is in place: the card has
    /// grown over it by then.
    public var onPick: ((OpenPage, _ landed: @escaping (@escaping () -> Void) -> Void) -> Void)?
    public var onClose: ((OpenPage) -> Void)?
    /// Done while no page is on screen to go back to.
    public var onLeave: (() -> Void)?
    /// A card dropped on a half of the screen. Nil: cards aren't dragged.
    public var onDrop: ((OpenPage, _ onLeftHalf: Bool) -> Void)?

    private let source: Source
    private var collection: UICollectionView!
    private var data: UICollectionViewDiffableDataSource<String, ObjectIdentifier>!
    private let countLabel = UILabel()
    private let titleLabel = UILabel()
    private let doneButton = UIButton(configuration: .plain())
    private var newBar: UIView?
    private var newButton: UIView?
    private let halves = [UIView(), UIView()]
    private let dropHint = UILabel()

    public init(source: Source) {
        self.source = source
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    private var wide: Bool { traitCollection.horizontalSizeClass == .regular }

    override public func viewDidLoad() {
        super.viewDidLoad()
        view.accessibilityIdentifier = "open-overview"
        view.accessibilityViewIsModal = true
        view.backgroundColor = UIColor { $0.userInterfaceStyle == .dark
            ? UIColor(red: 0.075, green: 0.070, blue: 0.062, alpha: 1) : UIColor(red: 0.929, green: 0.910, blue: 0.875, alpha: 1)
        }
        buildCollection()
        buildHeader()
        buildNewBar()
        if onDrop != nil { buildHalves() }
        reload(animated: false)
    }

    // MARK: - Layout

    private func buildCollection() {
        let layout = UICollectionViewCompositionalLayout { [weak self] section, environment in
            let width = environment.container.effectiveContentSize.width
            let wide = self?.wide == true
            let spacing: CGFloat = wide ? 20 : 12
            // A phone on its side: the cards are flat, as its pages are, so that a row of them fits.
            let low = environment.container.contentSize.height < 500
            let edge: CGFloat = wide ? 40 : 16
            // Two on a phone; on a wide screen as many as keep a card readable.
            let least: CGFloat = low ? 180 : 290
            let columns = wide || low ? max(2, Int((width - edge * 2 + spacing) / (least + spacing))) : width > 600 ? 3 : 2
            let cell = (width - edge * 2 - spacing * CGFloat(columns - 1)) / CGFloat(columns)
            let item = NSCollectionLayoutItem(layoutSize: .init(widthDimension: .absolute(cell), heightDimension: .fractionalHeight(1)))
            let group = NSCollectionLayoutGroup.horizontal(
                layoutSize: .init(widthDimension: .fractionalWidth(1), heightDimension: .absolute(cell * (low ? 0.8 : wide ? 1.1 : 1.36))),
                repeatingSubitem: item, count: columns
            )
            group.interItemSpacing = .fixed(spacing)
            let block = NSCollectionLayoutSection(group: group)
            block.interGroupSpacing = spacing
            block.contentInsets = NSDirectionalEdgeInsets(top: 4, leading: edge, bottom: 20, trailing: edge)
            if self?.headed == true {
                block.boundarySupplementaryItems = [NSCollectionLayoutBoundarySupplementaryItem(
                    layoutSize: .init(widthDimension: .fractionalWidth(1), heightDimension: .estimated(36)),
                    elementKind: UICollectionView.elementKindSectionHeader, alignment: .top
                )]
            }
            return block
        }
        collection = UICollectionView(frame: view.bounds, collectionViewLayout: layout)
        collection.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        collection.backgroundColor = .clear
        collection.alwaysBounceVertical = true
        collection.delegate = self
        collection.accessibilityIdentifier = "open-cards"
        FloatingGlassChrome.softenEdges(of: collection)
        view.addSubview(collection)
        if onDrop != nil {
            collection.dragDelegate = self
            collection.dragInteractionEnabled = true
        }
        let cell = UICollectionView.CellRegistration<OpenCardCell, ObjectIdentifier> { [weak self] cell, _, id in
            guard let self, let page = self.page(id) else { return }
            cell.show(page, current: page === self.source.current()) { [weak self] in self?.close(page) }
        }
        let header = UICollectionView.SupplementaryRegistration<UICollectionViewListCell>(
            elementKind: UICollectionView.elementKindSectionHeader
        ) { [weak self] view, _, path in
            var content = UIListContentConfiguration.groupedHeader()
            content.text = self?.data.sectionIdentifier(for: path.section)
            content.textProperties.transform = .none
            content.textProperties.font = .preferredFont(forTextStyle: .headline)
            content.textProperties.color = .label
            view.contentConfiguration = content
            view.backgroundConfiguration = .clear()
        }
        data = UICollectionViewDiffableDataSource(collectionView: collection) { collection, path, id in
            collection.dequeueConfiguredReusableCell(using: cell, for: path, item: id)
        }
        data.supplementaryViewProvider = { collection, _, path in
            collection.dequeueConfiguredReusableSupplementary(using: header, for: path)
        }
    }

    private func buildHeader() {
        titleLabel.text = MuxviewL10n.string("agent_open_title")
        titleLabel.font = UIFontMetrics(forTextStyle: .title1).scaledFont(for: .systemFont(ofSize: wide ? 34 : 28, weight: .bold))
        titleLabel.adjustsFontForContentSizeCategory = true
        titleLabel.accessibilityTraits = .header
        countLabel.adjustsFontForContentSizeCategory = true
        countLabel.accessibilityIdentifier = "open-overview-count"
        let words = UIStackView(arrangedSubviews: [titleLabel, countLabel])
        words.axis = .vertical
        words.spacing = 2
        words.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(words)

        var look = AgentSessionViewController.glassConfiguration()
        look.title = MuxviewL10n.string("agent_done")
        look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { attributes in
            var attributes = attributes
            attributes.font = UIFont.preferredFont(forTextStyle: .headline)
            return attributes
        }
        look.baseForegroundColor = .label
        look.cornerStyle = .capsule
        look.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 18, bottom: 0, trailing: 18)
        doneButton.configuration = look
        doneButton.accessibilityIdentifier = "open-overview-done"
        doneButton.addAction(UIAction { [weak self] _ in self?.dismissToCurrent() }, for: .touchUpInside)
        doneButton.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(doneButton)
        NSLayoutConstraint.activate([
            words.leadingAnchor.constraint(equalTo: view.areaBesideWindowControls.leadingAnchor, constant: wide ? 40 : 20),
            words.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 8),
            words.trailingAnchor.constraint(lessThanOrEqualTo: doneButton.leadingAnchor, constant: -12),
            doneButton.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: wide ? -40 : -16),
            doneButton.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 6),
            doneButton.heightAnchor.constraint(greaterThanOrEqualToConstant: 44),
        ])
        header = words
        if #available(iOS 26.0, *) {
            // The cards fade as they pass under the words.
            let edge = UIScrollEdgeElementContainerInteraction()
            edge.scrollView = collection
            edge.edge = .top
            words.addInteraction(edge)
        }
    }

    private var header: UIView!

    /// New Session and Terminal, floating at the bottom in reach of a thumb.
    private func buildNewBar() {
        let menus = source.newMenu()
        guard !menus.isEmpty else { return }
        guard !wide else { return buildNewButton(menus) }
        let glass = FloatingGlassChrome.makeEffectView(cornerRadius: 26)
        FloatingGlassChrome.applyLegacyShadowIfNeeded(to: glass.layer)
        let row = UIStackView()
        row.distribution = .fillEqually
        row.translatesAutoresizingMaskIntoConstraints = false
        for (index, menu) in menus.enumerated() {
            var look = UIButton.Configuration.plain()
            look.title = menu.title
            look.image = (menu as? UIMenu)?.image ?? (menu as? UIAction)?.image
            look.imagePadding = 6
            look.baseForegroundColor = .label
            look.titleLineBreakMode = .byTruncatingTail
            look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { attributes in
                var attributes = attributes
                attributes.font = UIFontMetrics(forTextStyle: .callout).scaledFont(for: .systemFont(ofSize: 16, weight: .semibold), maximumPointSize: 22)
                return attributes
            }
            let button = UIButton(configuration: look)
            button.accessibilityIdentifier = "open-new-\(index)"
            if let menu = menu as? UIMenu {
                button.menu = menu
                button.showsMenuAsPrimaryAction = true
            } else if let action = menu as? UIAction {
                button.addAction(action, for: .touchUpInside)
            }
            row.addArrangedSubview(button)
        }
        glass.contentView.addSubview(row)
        view.addSubview(glass)
        NSLayoutConstraint.activate([
            row.topAnchor.constraint(equalTo: glass.contentView.topAnchor),
            row.bottomAnchor.constraint(equalTo: glass.contentView.bottomAnchor),
            row.leadingAnchor.constraint(equalTo: glass.contentView.leadingAnchor, constant: 6),
            row.trailingAnchor.constraint(equalTo: glass.contentView.trailingAnchor, constant: -6),
            glass.heightAnchor.constraint(equalToConstant: 52),
            glass.centerXAnchor.constraint(equalTo: view.safeAreaLayoutGuide.centerXAnchor),
            glass.leadingAnchor.constraint(greaterThanOrEqualTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 16),
            glass.widthAnchor.constraint(greaterThanOrEqualToConstant: menus.count > 1 ? 300 : 180),
            glass.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: view.safeAreaInsets.bottom > 0 ? 0 : -8),
        ])
        newBar = glass
    }

    /// On a wide screen New sits beside Done.
    private func buildNewButton(_ menus: [UIMenuElement]) {
        var look = AgentSessionViewController.glassConfiguration()
        look.image = UIImage(systemName: "plus")
        look.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(pointSize: 17, weight: .semibold)
        look.baseForegroundColor = .label
        look.cornerStyle = .capsule
        let button = UIButton(configuration: look)
        button.menu = UIMenu(children: menus)
        button.showsMenuAsPrimaryAction = true
        button.accessibilityLabel = menus.map(\.title).joined(separator: ", ")
        button.accessibilityIdentifier = "open-new"
        button.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(button)
        NSLayoutConstraint.activate([
            button.trailingAnchor.constraint(equalTo: doneButton.leadingAnchor, constant: -10),
            button.centerYAnchor.constraint(equalTo: doneButton.centerYAnchor),
            button.heightAnchor.constraint(equalTo: doneButton.heightAnchor),
            button.widthAnchor.constraint(greaterThanOrEqualToConstant: 44),
        ])
        newButton = button
    }

    /// The two halves a dragged card opens in, lit up under the finger.
    private func buildHalves() {
        for half in halves {
            half.isUserInteractionEnabled = false
            half.backgroundColor = VisualTokens.accent.withAlphaComponent(0.14)
            half.layer.borderColor = VisualTokens.accent.cgColor
            half.layer.borderWidth = 2
            half.layer.cornerRadius = 24
            half.layer.cornerCurve = .continuous
            half.alpha = 0
            view.addSubview(half)
        }
        view.addInteraction(UIDropInteraction(delegate: self))
        dropHint.text = MuxviewL10n.string("agent_open_drag_hint")
        dropHint.font = .preferredFont(forTextStyle: .footnote)
        dropHint.adjustsFontForContentSizeCategory = true
        dropHint.textColor = VisualTokens.metaLabel
        dropHint.textAlignment = .center
        dropHint.numberOfLines = 0
        dropHint.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(dropHint)
        NSLayoutConstraint.activate([
            dropHint.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            dropHint.leadingAnchor.constraint(greaterThanOrEqualTo: view.leadingAnchor, constant: 24),
            dropHint.bottomAnchor.constraint(equalTo: newBar?.topAnchor ?? view.safeAreaLayoutGuide.bottomAnchor, constant: -12),
        ])
    }

    override public func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let top = header.frame.maxY - view.safeAreaInsets.top + 14
        let bottom = newBar.map { view.bounds.height - $0.frame.minY - view.safeAreaInsets.bottom + 12 } ?? 12
        let insets = UIEdgeInsets(top: top, left: 0, bottom: bottom + (onDrop == nil ? 0 : 28), right: 0)
        if collection.contentInset != insets { collection.contentInset = insets }
        let area = view.bounds.inset(by: UIEdgeInsets(top: 12, left: 12, bottom: 12, right: 12))
        for (index, half) in halves.enumerated() where half.superview != nil {
            half.frame = CGRect(x: index == 0 ? area.minX : view.bounds.midX + 6, y: area.minY, width: area.width / 2 - 6, height: area.height)
        }
    }

    // MARK: - Data

    private func page(_ id: ObjectIdentifier) -> OpenPage? { source.pages().first { ObjectIdentifier($0) == id } }

    /// Grouped by server once there is more than one and room for the names.
    private var headed: Bool { wide && Set(source.pages().map(\.server)).count > 1 }

    public func reload(animated: Bool = true) {
        guard isViewLoaded else { return }
        let pages = source.pages()
        var snapshot = NSDiffableDataSourceSnapshot<String, ObjectIdentifier>()
        if headed {
            for page in pages {
                if !snapshot.sectionIdentifiers.contains(page.server) { snapshot.appendSections([page.server]) }
                snapshot.appendItems([ObjectIdentifier(page)], toSection: page.server)
            }
        } else {
            snapshot.appendSections([""])
            snapshot.appendItems(pages.map(ObjectIdentifier.init))
        }
        let known = Set(data.snapshot().itemIdentifiers)
        snapshot.reconfigureItems(snapshot.itemIdentifiers.filter(known.contains))
        data.apply(snapshot, animatingDifferences: animated && view.window != nil)

        let waiting = pages.count { $0.tone == .waiting }
        let words = NSMutableAttributedString(
            string: MuxviewL10n.plural("agent_open_count", count: pages.count),
            attributes: [.font: UIFont.preferredFont(forTextStyle: .footnote), .foregroundColor: VisualTokens.metaLabel]
        )
        if waiting > 0 {
            words.append(NSAttributedString(string: " · ", attributes: [
                .font: UIFont.preferredFont(forTextStyle: .footnote), .foregroundColor: VisualTokens.metaLabel,
            ]))
            words.append(NSAttributedString(string: MuxviewL10n.plural("agent_open_waiting", count: waiting), attributes: [
                .font: UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: 13, weight: .semibold)),
                .foregroundColor: AgentRowStyle.waitingColor,
            ]))
        }
        countLabel.attributedText = words
    }

    private func close(_ page: OpenPage) {
        onClose?(page)
        reload()
    }

    // MARK: - In and out

    /// The page on screen shrinks into its card.
    public func open(from screen: UIView) {
        view.layoutIfNeeded()
        guard let current = source.current(), let card = card(of: current), let picture = current.picture else {
            view.alpha = 0
            UIView.animate(withDuration: 0.2) { self.view.alpha = 1 }
            return
        }
        let start = screen.superview.map { view.convert(screen.frame, from: $0) } ?? view.bounds
        let flying = Self.flying(picture, of: current, frame: start)
        view.addSubview(flying)
        let target = view.convert(card.pictureFrame, from: card)
        card.alpha = 0
        let still = [collection, header, doneButton, newBar, newButton, dropHint].compactMap { $0 as UIView? }
        still.forEach { $0.alpha = 0 }
        UIView.animate(withDuration: 0.36, delay: 0, usingSpringWithDamping: 0.92, initialSpringVelocity: 0) {
            Self.fly(flying, of: current, to: target, corner: OpenCardCell.corner)
            still.forEach { $0.alpha = 1 }
        } completion: { _ in
            card.alpha = 1
            flying.removeFromSuperview()
            UIAccessibility.post(notification: .screenChanged, argument: self.titleLabel)
        }
    }

    /// Back to the page the overview was opened over.
    public func dismissToCurrent() {
        if let current = source.current() { pick(current) } else { onLeave?() }
    }

    /// The card grows into the page's place.
    private func pick(_ page: OpenPage) {
        let card = card(of: page)
        onPick?(page) { [weak self] done in
            guard let self else { return done() }
            guard let card, let picture = page.picture else {
                UIView.animate(withDuration: 0.2) { self.view.alpha = 0 } completion: { _ in done() }
                return
            }
            let flying = Self.flying(picture, of: page, frame: self.view.bounds)
            Self.fly(flying, of: page, to: self.view.convert(card.pictureFrame, from: card), corner: OpenCardCell.corner)
            self.view.addSubview(flying)
            card.alpha = 0
            self.view.isUserInteractionEnabled = false
            let frame = self.source.frame(page) ?? self.view.bounds
            UIView.animate(withDuration: 0.34, delay: 0, usingSpringWithDamping: 1, initialSpringVelocity: 0) {
                Self.fly(flying, of: page, to: frame, corner: 0)
                for part in [self.collection, self.header, self.doneButton, self.newBar, self.newButton, self.dropHint] {
                    (part as UIView?)?.alpha = 0
                }
                self.view.backgroundColor = .clear
            } completion: { _ in done() }
        }
    }

    private func card(of page: OpenPage) -> OpenCardCell? {
        guard let path = data.indexPath(for: ObjectIdentifier(page)) else { return nil }
        if collection.cellForItem(at: path) == nil {
            collection.scrollToItem(at: path, at: .centeredVertically, animated: false)
            collection.layoutIfNeeded()
        }
        return collection.cellForItem(at: path) as? OpenCardCell
    }

    /// The picture in a box that clips it as the cards do.
    private static func flying(_ picture: UIImage, of page: OpenPage, frame: CGRect) -> UIView {
        let box = UIView(frame: frame)
        box.clipsToBounds = true
        box.layer.cornerCurve = .continuous
        let image = UIImageView(image: picture)
        box.addSubview(image)
        fly(box, of: page, to: frame, corner: 0)
        return box
    }

    private static func fly(_ box: UIView, of page: OpenPage, to frame: CGRect, corner: CGFloat) {
        box.frame = frame
        box.layer.cornerRadius = corner
        guard let image = box.subviews.first as? UIImageView, let size = image.image?.size, size.width > 0 else { return }
        image.frame = OpenCardCell.pictureRect(size, end: page.pictureEnd, in: box.bounds)
    }
}

extension OpenOverviewViewController: UICollectionViewDelegate, UICollectionViewDragDelegate, UIDropInteractionDelegate {
    public func collectionView(_ collectionView: UICollectionView, didSelectItemAt indexPath: IndexPath) {
        collectionView.deselectItem(at: indexPath, animated: false)
        guard let id = data.itemIdentifier(for: indexPath), let page = page(id) else { return }
        pick(page)
    }

    public func collectionView(
        _ collectionView: UICollectionView, itemsForBeginning session: any UIDragSession, at indexPath: IndexPath
    ) -> [UIDragItem] {
        guard let id = data.itemIdentifier(for: indexPath), let page = page(id) else { return [] }
        return [OpenPageDrag.item(page)]
    }

    public func dropInteraction(_ interaction: UIDropInteraction, canHandle session: any UIDropSession) -> Bool {
        OpenPageDrag.page(in: session) != nil
    }

    public func dropInteraction(_ interaction: UIDropInteraction, sessionDidUpdate session: any UIDropSession) -> UIDropProposal {
        light(half: session.location(in: view).x < view.bounds.midX ? 0 : 1)
        return UIDropProposal(operation: .move)
    }

    public func dropInteraction(_ interaction: UIDropInteraction, sessionDidExit session: any UIDropSession) { light(half: nil) }
    public func dropInteraction(_ interaction: UIDropInteraction, sessionDidEnd session: any UIDropSession) { light(half: nil) }

    public func dropInteraction(_ interaction: UIDropInteraction, performDrop session: any UIDropSession) {
        guard let page = OpenPageDrag.page(in: session) else { return }
        onDrop?(page, session.location(in: view).x < view.bounds.midX)
    }

    private func light(half lit: Int?) {
        UIView.animate(withDuration: 0.15) {
            for (index, half) in self.halves.enumerated() { half.alpha = index == lit ? 1 : 0 }
        }
    }
}

/// An open page carried by a finger, inside the app only.
@MainActor
public enum OpenPageDrag {
    public static func item(_ page: OpenPage) -> UIDragItem {
        let item = UIDragItem(itemProvider: NSItemProvider())
        item.localObject = page
        return item
    }

    public static func page(in session: any UIDropSession) -> OpenPage? {
        guard session.localDragSession != nil else { return nil }
        return session.items.lazy.compactMap { $0.localObject as? OpenPage }.first
    }
}

/// One open page: how it last looked, what it is, what it does, and ×.
private final class OpenCardCell: UICollectionViewCell {
    static let corner: CGFloat = 16
    private let shot = UIView()
    private let image = UIImageView()
    private let mark = UIImageView()
    private let title = UILabel()
    private let status = UILabel()
    private let closeButton = UIButton(type: .system)
    private var onClose: (() -> Void)?
    private var pictureEnd: CGFloat = 1

    /// The page's picture inside the cell.
    var pictureFrame: CGRect { convert(shot.bounds, from: shot) }

    override init(frame: CGRect) {
        super.init(frame: frame)
        shot.clipsToBounds = true
        shot.layer.cornerRadius = Self.corner
        shot.layer.cornerCurve = .continuous
        shot.backgroundColor = VisualTokens.canvas
        shot.translatesAutoresizingMaskIntoConstraints = false
        shot.addSubview(image)
        contentView.addSubview(shot)

        mark.contentMode = .scaleAspectFit
        mark.tintColor = .label
        mark.setContentHuggingPriority(.required, for: .horizontal)
        title.font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: 13, weight: .semibold), maximumPointSize: 20)
        title.adjustsFontForContentSizeCategory = true
        status.font = UIFontMetrics(forTextStyle: .caption1).scaledFont(for: .systemFont(ofSize: 12), maximumPointSize: 18)
        status.adjustsFontForContentSizeCategory = true
        for label in [title, status] { label.lineBreakMode = .byTruncatingTail }
        let words = UIStackView(arrangedSubviews: [title, status])
        words.axis = .vertical
        let row = UIStackView(arrangedSubviews: [mark, words])
        row.spacing = 6
        row.alignment = .center
        row.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(row)

        var look = UIButton.Configuration.gray()
        look.image = UIImage(systemName: "xmark")
        look.preferredSymbolConfigurationForImage = UIImage.SymbolConfiguration(pointSize: 10, weight: .bold)
        look.cornerStyle = .capsule
        look.baseForegroundColor = .label
        look.background.visualEffect = UIBlurEffect(style: .systemThinMaterial)
        look.background.backgroundColor = .clear
        look.contentInsets = .zero
        // The mark is small; the finger gets 44 points around it.
        closeButton.configuration = look
        closeButton.translatesAutoresizingMaskIntoConstraints = false
        closeButton.addAction(UIAction { [weak self] _ in self?.onClose?() }, for: .touchUpInside)
        contentView.addSubview(closeButton)

        NSLayoutConstraint.activate([
            shot.topAnchor.constraint(equalTo: contentView.topAnchor),
            shot.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
            shot.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
            row.topAnchor.constraint(equalTo: shot.bottomAnchor, constant: 6),
            row.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: 4),
            row.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -4),
            row.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
            mark.widthAnchor.constraint(equalToConstant: 18),
            mark.heightAnchor.constraint(equalToConstant: 18),
            closeButton.topAnchor.constraint(equalTo: shot.topAnchor, constant: 8),
            closeButton.trailingAnchor.constraint(equalTo: shot.trailingAnchor, constant: -8),
            closeButton.widthAnchor.constraint(equalToConstant: 28),
            closeButton.heightAnchor.constraint(equalToConstant: 28),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    func show(_ page: OpenPage, current: Bool, onClose: @escaping () -> Void) {
        self.onClose = onClose
        image.image = page.picture
        pictureEnd = page.pictureEnd
        mark.image = OpenMarks.image(page.mark, side: 18, scale: traitCollection.displayScale)
        title.text = page.title
        status.text = [page.status, page.detail.isEmpty ? nil : page.detail].compactMap { $0 }.joined(separator: " · ")
        // Every card's picture ends at the same line, with something to say or not.
        if status.text?.isEmpty != false { status.text = " " }
        status.textColor = page.tone == .waiting ? AgentRowStyle.waitingColor : VisualTokens.metaLabel
        shot.layer.borderWidth = page.tone == .waiting ? 2.5 : current ? 2.5 : 0.5
        shot.layer.borderColor = (page.tone == .waiting ? OpenColors.waiting : current ? VisualTokens.accent : UIColor.separator)
            .resolvedColor(with: traitCollection).cgColor
        closeButton.accessibilityLabel = MuxviewL10n.string("agent_close") + ", " + page.title
        closeButton.accessibilityIdentifier = "open-card-close"
        // The card and its × are two things to VoiceOver, not one.
        contentView.accessibilityElements = [shot, closeButton]
        shot.isAccessibilityElement = true
        shot.accessibilityTraits = current ? [.button, .selected] : .button
        shot.accessibilityLabel = page.spokenName
        shot.accessibilityValue = page.detail
        shot.accessibilityIdentifier = "open-card"
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        contentView.layoutIfNeeded()
        guard let size = image.image?.size, size.width > 0 else { return }
        image.frame = Self.pictureRect(size, end: pictureEnd, in: shot.bounds)
    }

    /// × takes a touch a little outside its circle.
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        let inClose = closeButton.convert(point, from: self)
        if closeButton.bounds.insetBy(dx: -8, dy: -8).contains(inClose) { return closeButton }
        return super.hitTest(point, with: event)
    }

    /// As wide as the card, down to where the page's newest thing ends: the
    /// last words matter most. A page with little on it shows from its top,
    /// and a card as tall as the page all of it.
    static func pictureRect(_ size: CGSize, end: CGFloat, in box: CGRect) -> CGRect {
        let height = size.height * box.width / size.width
        return CGRect(x: 0, y: min(0, max(box.height - height, box.height - height * end)), width: box.width, height: height)
    }
}
#endif
