import Foundation
import MuxviewFFI

/// One model Codex offers, as `~/.codex/models_cache.json` describes it.
public struct CodexModel: Codable, Equatable, Sendable {
    /// What `--model` and `config.toml` take (`gpt-6-luna`).
    public let slug: String
    /// The name Codex shows (`GPT-6-Luna`).
    public let displayName: String
    /// Codex's own line about it, in English.
    public let summary: String?
    /// `model_reasoning_effort` values it takes, lowest first.
    public let efforts: [String]
    public let defaultEffort: String?
    /// `/model` lists it. The others (a review model) serve Codex itself.
    public let listed: Bool

    public init(slug: String, displayName: String, summary: String? = nil, efforts: [String] = [], defaultEffort: String? = nil, listed: Bool = true) {
        self.slug = slug
        self.displayName = displayName
        self.summary = summary
        self.efforts = efforts
        self.defaultEffort = defaultEffort
        self.listed = listed
    }
}

/// The models Codex CLI (0.169) keeps in `~/.codex/models_cache.json`, the
/// list its `/model` shows. Codex fetches it from its servers; XFiles only
/// reads it, for the start options, the Setup model picker and the names
/// of models in a session. Grok Build (1.0.92) keeps the same kind of list
/// under the same name in `~/.grok`, read into this too for its start
/// options. The reading is Muxview's Rust core (`CodexModelCatalog`).
public struct CodexModelCatalog: Codable, Equatable, Sendable {
    /// In Codex's order (its `priority`).
    public let models: [CodexModel]

    public init(models: [CodexModel]) {
        self.models = models
    }

    private static let constants = codexModelConstants()

    public static let fileName = constants.fileName

    /// Every `model_reasoning_effort` value Codex knows, lowest first.
    public static let effortOrder = constants.effortOrder

    /// The ones `/model` lists.
    public var listed: [CodexModel] { models.filter(\.listed) }

    public func model(_ slug: String) -> CodexModel? {
        models.first { $0.slug.caseInsensitiveCompare(slug) == .orderedSame }
    }

    /// The efforts `slug` takes; for no model (Codex's default), those any
    /// listed model takes.
    public func efforts(for slug: String?) -> [String] {
        codexCatalogEfforts(catalog: ffi, slug: slug)
    }

    /// The model's name as Codex shows it; a slug the list lacks is named
    /// the way Codex names its models (`gpt-5.6-terra` → `GPT-5.6-Terra`).
    public static func displayName(_ slug: String, in catalog: CodexModelCatalog?) -> String {
        codexCatalogDisplayName(slug: slug, catalog: catalog?.ffi)
    }

    /// Reads the file with gzip on the way (`AgentRemote.runPacked`): most
    /// of its bytes are the instructions Codex sends each model.
    public static func commandLines(home: AgentHome) -> [String] {
        codexCatalogCommandLines(home: home.ffi)
    }

    /// Nil for a file that is missing or not the list.
    public static func parse(_ data: Data) -> CodexModelCatalog? {
        codexCatalogParse(text: String(decoding: data, as: UTF8.self)).map(CodexModelCatalog.init)
    }
}
