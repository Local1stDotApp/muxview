#if canImport(UIKit)
import CoreText
import MuxviewCore
import UIKit

/// Draws an agent's [AgentMark] into an icon-sized image.
///
/// Block art keeps the CLI's own colours and is drawn original; text is a
/// template image so it takes the label colour like the terminal's foreground.
@MainActor
public enum AgentMarkImage {
    private static var cache: [String: UIImage] = [:]

    /// `side`: the icon box, in points.
    public static func image(for kind: AgentKind, side: CGFloat, scale: CGFloat) -> UIImage {
        let key = "\(kind.rawValue)|\(side)|\(scale)"
        if let cached = cache[key] { return cached }
        let image: UIImage
        switch AgentMark.of(kind) {
        case .blocks(let art):
            image = blocks(art, side: side, scale: scale).withRenderingMode(.alwaysOriginal)
        case .pixels(let art):
            image = pixels(art, side: side, scale: scale).withRenderingMode(.alwaysOriginal)
        case .text(let text):
            image = self.text(text, side: side, scale: scale).withRenderingMode(.alwaysTemplate)
        }
        cache[key] = image
        return image
    }

    /// How much of the icon box a mark may span, like the widest row symbols.
    private static let fill: CGFloat = 0.94
    /// Text marks are solid strokes, so they span less to weigh the same as block art.
    private static let textFill: CGFloat = 0.8

    private static func blocks(_ art: TerminalBlockArt, side: CGFloat, scale: CGFloat) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = scale
        format.opaque = false
        let size = CGSize(width: side, height: side)
        guard let bounds = art.paintedBounds else {
            return UIGraphicsImageRenderer(size: size, format: format).image { _ in }
        }
        // A terminal pixel is a quadrant of a cell: twice as tall as it is wide.
        let fitWidth = side * fill / CGFloat(bounds.width)
        let fitHeight = side * fill / CGFloat(bounds.height * 2)
        var pixel = min(fitWidth, fitHeight)
        // Whole device pixels keep the edges crisp, unless that shrinks the mark a lot.
        let snapped = (pixel * scale).rounded(.down) / scale
        if snapped >= pixel * 0.85 { pixel = snapped }
        let width = pixel * CGFloat(bounds.width)
        let height = pixel * 2 * CGFloat(bounds.height)
        let originX = ((side - width) / 2 * scale).rounded() / scale
        let originY = ((side - height) / 2 * scale).rounded() / scale

        return UIGraphicsImageRenderer(size: size, format: format).image { _ in
            let paths: [TerminalBlockArt.Tone: UIBezierPath] = [.foreground: UIBezierPath(), .background: UIBezierPath()]
            for run in art.runs {
                paths[run.tone]?.append(UIBezierPath(rect: CGRect(
                    x: originX + CGFloat(run.x - bounds.x) * pixel,
                    y: originY + CGFloat(run.y - bounds.y) * pixel * 2,
                    width: CGFloat(run.length) * pixel,
                    height: pixel * 2
                )))
            }
            // One fill per tone, so neighbouring runs leave no hairline seams.
            UIColor(rgb: art.background).setFill()
            paths[.background]?.fill()
            UIColor(rgb: art.foreground).setFill()
            paths[.foreground]?.fill()
        }
    }

    /// Square pixels, each in its own colour, as the terminal paints half
    /// blocks and braille dots.
    private static func pixels(_ art: TerminalPixelArt, side: CGFloat, scale: CGFloat) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = scale
        format.opaque = false
        let size = CGSize(width: side, height: side)
        guard let bounds = art.paintedBounds else {
            return UIGraphicsImageRenderer(size: size, format: format).image { _ in }
        }
        var pixel = side * fill / CGFloat(max(bounds.width, bounds.height))
        let snapped = (pixel * scale).rounded(.down) / scale
        if snapped >= pixel * 0.85 { pixel = snapped }
        let originX = ((side - pixel * CGFloat(bounds.width)) / 2 * scale).rounded() / scale
        let originY = ((side - pixel * CGFloat(bounds.height)) / 2 * scale).rounded() / scale

        return UIGraphicsImageRenderer(size: size, format: format).image { _ in
            // Runs of one colour, and one fill per colour, so neighbours leave no seams.
            var paths: [UInt32: UIBezierPath] = [:]
            for y in bounds.y..<(bounds.y + bounds.height) {
                var x = bounds.x
                while x < bounds.x + bounds.width {
                    guard let color = art.pixel(x: x, y: y) else { x += 1; continue }
                    var end = x + 1
                    while end < bounds.x + bounds.width, art.pixel(x: end, y: y) == color { end += 1 }
                    let path = paths[color] ?? UIBezierPath()
                    path.append(UIBezierPath(rect: CGRect(
                        x: originX + CGFloat(x - bounds.x) * pixel,
                        y: originY + CGFloat(y - bounds.y) * pixel,
                        width: CGFloat(end - x) * pixel,
                        height: pixel
                    )))
                    paths[color] = path
                    x = end
                }
            }
            for (color, path) in paths {
                UIColor(rgb: color).setFill()
                path.fill()
            }
        }
    }

    private static func text(_ text: String, side: CGFloat, scale: CGFloat) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = scale
        format.opaque = false
        let size = CGSize(width: side, height: side)
        // Size the glyphs by their ink, then centre the ink, not the line box:
        // `_` hangs below the baseline and `>` sits above it.
        let probe = NSAttributedString(string: text, attributes: [.font: font(size: 100)])
        let ink = CTLineGetBoundsWithOptions(CTLineCreateWithAttributedString(probe), .useGlyphPathBounds)
        guard ink.width > 0, ink.height > 0 else {
            return UIGraphicsImageRenderer(size: size, format: format).image { _ in }
        }
        let pointSize = 100 * min(side * textFill / ink.width, side * textFill / ink.height)
        let attributed = NSAttributedString(string: text, attributes: [
            .font: font(size: pointSize),
            .foregroundColor: UIColor.black,
        ])
        let line = CTLineCreateWithAttributedString(attributed)
        let bounds = CTLineGetBoundsWithOptions(line, .useGlyphPathBounds)
        return UIGraphicsImageRenderer(size: size, format: format).image { context in
            let cg = context.cgContext
            // Core Text draws with y up.
            cg.translateBy(x: 0, y: side)
            cg.scaleBy(x: 1, y: -1)
            cg.textPosition = CGPoint(
                x: (side - bounds.width) / 2 - bounds.minX,
                y: (side - bounds.height) / 2 - bounds.minY
            )
            CTLineDraw(line, cg)
        }
    }

    private static func font(size: CGFloat) -> UIFont {
        UIFont.monospacedSystemFont(ofSize: size, weight: .medium)
    }
}

private extension UIColor {
    convenience init(rgb: UInt32) {
        self.init(
            red: CGFloat((rgb >> 16) & 0xFF) / 255,
            green: CGFloat((rgb >> 8) & 0xFF) / 255,
            blue: CGFloat(rgb & 0xFF) / 255,
            alpha: 1
        )
    }
}
#endif
