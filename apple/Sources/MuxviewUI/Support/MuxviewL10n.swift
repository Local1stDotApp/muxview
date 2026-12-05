#if canImport(UIKit)
import Foundation
import os

/// The agent screens' strings, from this package's own tables: written out by
/// spec/l10n/generate.py from spec/l10n/strings.json, never edited here. Copy
/// that names the app around the screens says `{app}`, filled in with
/// `appName`. A key missing from a shipped language returns the key itself,
/// not English from another table.
enum MuxviewL10n {
    static let tableName = "Localizable"

    private static let app = OSAllocatedUnfairLock(initialState: "")

    /// The app around the screens, as its copy names it. Set when the
    /// screens open (`AgentApp`).
    static var appName: String {
        get { app.withLock { $0 } }
        set { app.withLock { $0 = newValue } }
    }

    static func string(_ key: String, locale: Locale = .autoupdatingCurrent) -> String {
        filled(localizationBundle(for: locale).localizedString(forKey: key, value: nil, table: tableName))
    }

    static func format(_ key: String, _ args: CVarArg...) -> String {
        String(format: string(key), locale: .autoupdatingCurrent, arguments: args)
    }

    static func format(_ key: String, locale: Locale, _ args: CVarArg...) -> String {
        String(format: string(key, locale: locale), locale: locale, arguments: args)
    }

    static func plural(_ key: String, count: Int, locale: Locale = .autoupdatingCurrent) -> String {
        String(format: string(key, locale: locale), locale: locale, count)
    }

    private static func filled(_ text: String) -> String {
        text.contains("{app}") ? text.replacingOccurrences(of: "{app}", with: appName) : text
    }

    static func localizationBundle(for locale: Locale) -> Bundle {
        for candidate in localeCandidates(locale) {
            if let path = resources.path(forResource: candidate, ofType: "lproj"),
               let localized = Bundle(path: path)
            {
                return localized
            }
        }
        return resources
    }

    /// Where the tables are: the package's resource bundle, or the framework
    /// itself when an app builds these sources as a framework of its own.
    static var resources: Bundle {
        #if SWIFT_PACKAGE
        Bundle.module
        #else
        Bundle(for: ResourcesToken.self)
        #endif
    }

    /// The table names to try for `locale`, most specific first: "zh-Hant"
    /// for Hong Kong, "pt-BR" for any Portuguese.
    static func localeCandidates(_ locale: Locale) -> [String] {
        var ids: [String] = []
        func add(_ raw: String?) {
            guard let raw, !raw.isEmpty else { return }
            let normalized = raw.replacingOccurrences(of: "_", with: "-")
            if !ids.contains(normalized) { ids.append(normalized) }
            if !ids.contains(raw) { ids.append(raw) }
        }

        add(locale.identifier)
        if let language = locale.language.languageCode?.identifier {
            if let script = locale.language.script?.identifier {
                add("\(language)-\(script)")
            }
            if let region = locale.region?.identifier {
                add("\(language)-\(region)")
                if language == "pt", region == "BR" { add("pt-BR") }
                if language == "zh" {
                    if region == "CN" || region == "SG" { add("zh-Hans") }
                    if region == "TW" || region == "HK" || region == "MO" { add("zh-Hant") }
                }
            }
            if language == "zh" {
                let id = locale.identifier.lowercased()
                if id.contains("hans") { add("zh-Hans") }
                if id.contains("hant") { add("zh-Hant") }
            }
            if language == "pt" { add("pt-BR") }
            if language == "zh" {
                add("zh-Hans")
                add("zh-Hant")
            }
            add(language)
        }
        return ids
    }
}

#if !SWIFT_PACKAGE
private final class ResourcesToken {}
#endif
#endif
