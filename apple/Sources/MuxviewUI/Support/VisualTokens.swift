#if canImport(UIKit)
import UIKit

/// The colours the agent screens use. A copy of the ones XFiles' browser
/// uses (its `XFilesVisualTokens`), so the screens look the same inside
/// XFiles: keep the two in step.
enum VisualTokens {
    /// The accent: buttons, links, checkmarks.
    static let accentLight = UIColor(red: 0.063, green: 0.376, blue: 0.941, alpha: 1) // #1060F0
    static let accentDark = UIColor(red: 0.380, green: 0.620, blue: 1.000, alpha: 1)

    /// The page: near-white warm cream.
    static var canvas: UIColor {
        dynamic(
            light: UIColor(red: 0.996, green: 0.988, blue: 0.973, alpha: 1), // #FEFCF8
            dark: UIColor(red: 0.118, green: 0.110, blue: 0.098, alpha: 1)   // #1E1C19
        )
    }

    /// A row of a grouped list, on the page.
    static var groupedCell: UIColor {
        dynamic(
            light: UIColor(red: 1.000, green: 1.000, blue: 0.996, alpha: 1), // #FFFFFE
            dark: UIColor(red: 0.165, green: 0.155, blue: 0.140, alpha: 1)
        )
    }

    /// A warm wash behind what has the focus.
    static var focusFill: UIColor {
        dynamic(
            light: UIColor(red: 0.973, green: 0.953, blue: 0.918, alpha: 1), // #F8F3EA
            dark: UIColor(red: 0.220, green: 0.200, blue: 0.160, alpha: 1)
        )
    }

    static var folderTint: UIColor {
        dynamic(
            light: UIColor(red: 0.310, green: 0.463, blue: 0.659, alpha: 1), // #4F76A8
            dark: UIColor(red: 0.557, green: 0.682, blue: 0.835, alpha: 1)   // #8EAED5
        )
    }

    static var documentTint: UIColor {
        dynamic(
            light: UIColor(red: 0.420, green: 0.400, blue: 0.360, alpha: 1),
            dark: UIColor(red: 0.720, green: 0.690, blue: 0.640, alpha: 1)
        )
    }

    static var accent: UIColor {
        dynamic(light: accentLight, dark: accentDark)
    }

    /// Secondary text: times, counts, details.
    static var metaLabel: UIColor {
        dynamic(
            light: UIColor(red: 0.420, green: 0.390, blue: 0.340, alpha: 0.78),
            dark: UIColor(white: 1, alpha: 0.55)
        )
    }

    private static func dynamic(light: UIColor, dark: UIColor) -> UIColor {
        UIColor { traits in
            traits.userInterfaceStyle == .dark ? dark : light
        }
    }
}
#endif
