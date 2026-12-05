import Foundation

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
/// options.
public struct CodexModelCatalog: Codable, Equatable, Sendable {
    /// In Codex's order (its `priority`).
    public let models: [CodexModel]

    public init(models: [CodexModel]) {
        self.models = models
    }

    public static let fileName = "models_cache.json"

    /// Every `model_reasoning_effort` value Codex 0.169 knows, lowest first.
    public static let effortOrder = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"]

    /// The ones `/model` lists.
    public var listed: [CodexModel] { models.filter(\.listed) }

    public func model(_ slug: String) -> CodexModel? {
        models.first { $0.slug.caseInsensitiveCompare(slug) == .orderedSame }
    }

    /// The efforts `slug` takes; for no model (Codex's default), those any
    /// listed model takes.
    public func efforts(for slug: String?) -> [String] {
        if let slug, let model = model(slug) { return model.efforts }
        var all = Set<String>()
        for model in listed { all.formUnion(model.efforts) }
        return Self.sorted(all)
    }

    static func sorted(_ efforts: Set<String>) -> [String] {
        let known = Self.effortOrder.filter(efforts.contains)
        return known + efforts.subtracting(known).sorted()
    }

    /// The model's name as Codex shows it; a slug the list lacks is named
    /// the way Codex names its models (`gpt-5.6-terra` → `GPT-5.6-Terra`).
    public static func displayName(_ slug: String, in catalog: CodexModelCatalog?) -> String {
        if let model = catalog?.model(slug) { return model.displayName }
        return slug.split(separator: "-", omittingEmptySubsequences: false).map { part in
            part.lowercased() == "gpt" ? "GPT" : part.prefix(1).uppercased() + part.dropFirst()
        }.joined(separator: "-")
    }

    /// Reads the file with gzip on the way (`AgentRemote.runPacked`): most
    /// of its bytes are the instructions Codex sends each model.
    public static func commandLines(home: AgentHome) -> [String] {
        let path = AgentShell.quote((home.path as NSString).appendingPathComponent(fileName))
        return ["cat \(path) 2>/dev/null"]
    }

    /// Nil for a file that is missing or not the list.
    public static func parse(_ data: Data) -> CodexModelCatalog? {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        if let byId = root["models"] as? [String: Any] { return parseGrok(byId, text: String(decoding: data, as: UTF8.self)) }
        guard let items = root["models"] as? [[String: Any]] else { return nil }
        var ranked: [(priority: Int, order: Int, model: CodexModel)] = []
        for (order, item) in items.enumerated() {
            guard let slug = item["slug"] as? String, !slug.isEmpty else { continue }
            let name = (item["display_name"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? displayName(slug, in: nil)
            let levels = (item["supported_reasoning_levels"] as? [[String: Any]] ?? []).compactMap { $0["effort"] as? String }
            var seen = Set<String>()
            let efforts = levels.filter { seen.insert($0).inserted }
            let model = CodexModel(
                slug: slug,
                displayName: name,
                summary: (item["description"] as? String).flatMap { $0.isEmpty ? nil : $0 },
                efforts: efforts,
                defaultEffort: item["default_reasoning_level"] as? String,
                // Older lists have no visibility: every model shows.
                listed: (item["visibility"] as? String).map { $0 == "list" } ?? true
            )
            ranked.append(((item["priority"] as? NSNumber)?.intValue ?? Int.max, order, model))
        }
        guard !ranked.isEmpty else { return nil }
        ranked.sort { ($0.priority, $0.order) < ($1.priority, $1.order) }
        return CodexModelCatalog(models: ranked.map(\.model))
    }

    /// Grok Build's list: its models by id, each with the name `/model`
    /// shows, its line about it, the efforts `/effort` offers on it and the
    /// one it starts on; a hidden one is not listed. In the file's order,
    /// which `/model` follows: a JSON object read keeps none, so each id is
    /// placed where it first appears in the text.
    static func parseGrok(_ byId: [String: Any], text: String) -> CodexModelCatalog? {
        var found: [(order: Int, model: CodexModel)] = []
        for (key, value) in byId {
            guard let info = (value as? [String: Any])?["info"] as? [String: Any] else { continue }
            let slug = (info["id"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? key
            let levels = info["reasoning_efforts"] as? [[String: Any]] ?? []
            func level(_ item: [String: Any]) -> String? { (item["value"] as? String) ?? (item["id"] as? String) }
            let efforts = (info["supports_reasoning_effort"] as? Bool) == false ? [] : levels.compactMap(level)
            let model = CodexModel(
                slug: slug,
                displayName: (info["name"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? slug,
                summary: (info["description"] as? String).flatMap { $0.isEmpty ? nil : $0 },
                efforts: sorted(Set(efforts)),
                defaultEffort: levels.first { ($0["default"] as? Bool) == true }.flatMap(level) ?? info["reasoning_effort"] as? String,
                listed: (info["hidden"] as? Bool) != true
            )
            let order = text.range(of: "\"" + key + "\"").map { text.distance(from: text.startIndex, to: $0.lowerBound) } ?? Int.max
            found.append((order, model))
        }
        guard !found.isEmpty else { return nil }
        return CodexModelCatalog(models: found.sorted { $0.order < $1.order }.map(\.model))
    }
}
