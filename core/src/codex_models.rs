// Port of agent/CodexModels.kt in android/agent-core/src/main/kotlin/app/local1st/muxview.
// Owner: G5

use crate::prelude::*;

/// One model Codex offers, as `~/.codex/models_cache.json` describes it.
/// Mirrors `CodexModel` on iOS.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodexModel {
    /// What `--model` and `config.toml` take (`gpt-6-luna`).
    pub slug: String,
    /// The name Codex shows (`GPT-6-Luna`).
    pub display_name: String,
    /// Codex's own line about it, in English.
    pub summary: Option<String>,
    /// `model_reasoning_effort` values it takes, lowest first.
    pub efforts: Vec<String>,
    pub default_effort: Option<String>,
    /// `/model` lists it. The others (a review model) serve Codex itself.
    pub listed: bool,
}

impl CodexModel {
    /// A model with Kotlin's defaults: no summary, no efforts, no default
    /// effort, listed.
    pub fn new(slug: &str, display_name: &str) -> Self {
        CodexModel {
            slug: slug.to_string(),
            display_name: display_name.to_string(),
            summary: None,
            efforts: Vec::new(),
            default_effort: None,
            listed: true,
        }
    }
}

/// The models Codex CLI (0.169) keeps in `~/.codex/models_cache.json`, the
/// list its `/model` shows. Codex fetches it from its servers; XFiles only
/// reads it, for the start options, the Setup model picker and the names of
/// models in a session. Grok Build (1.0.92) keeps the same kind of list under
/// the same name in `~/.grok`, read into this too for its start options.
/// Mirrors `CodexModelCatalog` on iOS.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodexModelCatalog {
    /// In Codex's order (its `priority`).
    pub models: Vec<CodexModel>,
}

impl CodexModelCatalog {
    pub const FILE_NAME: &str = "models_cache.json";

    /// Every `model_reasoning_effort` value Codex 0.169 knows, lowest first.
    pub const EFFORT_ORDER: &[&str] = &[
        "none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra",
    ];

    /// The ones `/model` lists.
    pub fn listed(&self) -> Vec<CodexModel> {
        self.models
            .iter()
            .filter(|model| model.listed)
            .cloned()
            .collect()
    }

    pub fn model(&self, slug: &str) -> Option<&CodexModel> {
        self.models
            .iter()
            .find(|model| kt::equals_ignore_case(&model.slug, slug))
    }

    /// The efforts `slug` takes; for no model (Codex's default), those any
    /// listed model takes.
    pub fn efforts(&self, slug: Option<&str>) -> Vec<String> {
        if let Some(model) = slug.and_then(|slug| self.model(slug)) {
            return model.efforts.clone();
        }
        let efforts: IndexSet<String> = self
            .models
            .iter()
            .filter(|model| model.listed)
            .flat_map(|model| model.efforts.iter().cloned())
            .collect();
        Self::sorted(&efforts)
    }

    /// As stored in the app record. Kotlin's `List<Map<String, Any?>>`, whose
    /// values are text, a list of text, a boolean or null, is a list of
    /// `JsonVal` objects here, which `Json::stringify` writes the same way.
    pub fn to_json(&self) -> Vec<IndexMap<String, JsonVal>> {
        let text = |value: &Option<String>| value.clone().map_or(JsonVal::Null, JsonVal::Str);
        self.models
            .iter()
            .map(|model| {
                IndexMap::from([
                    ("slug".to_string(), JsonVal::Str(model.slug.clone())),
                    (
                        "displayName".to_string(),
                        JsonVal::Str(model.display_name.clone()),
                    ),
                    ("summary".to_string(), text(&model.summary)),
                    (
                        "efforts".to_string(),
                        JsonVal::Arr(model.efforts.iter().cloned().map(JsonVal::Str).collect()),
                    ),
                    ("defaultEffort".to_string(), text(&model.default_effort)),
                    ("listed".to_string(), JsonVal::Bool(model.listed)),
                ])
            })
            .collect()
    }

    pub fn sorted(efforts: &IndexSet<String>) -> Vec<String> {
        let known: Vec<String> = Self::EFFORT_ORDER
            .iter()
            .filter(|effort| efforts.contains(**effort))
            .map(|effort| effort.to_string())
            .collect();
        let mut rest: Vec<String> = efforts
            .iter()
            .filter(|effort| !known.contains(effort))
            .cloned()
            .collect();
        rest.sort_by(|a, b| kt::compare_utf16(a, b));
        known.into_iter().chain(rest).collect()
    }

    /// The model's name as Codex shows it; a slug the list lacks is named the
    /// way Codex names its models (`gpt-5.6-terra` → `GPT-5.6-Terra`).
    pub fn display_name(slug: &str, catalog: Option<&CodexModelCatalog>) -> String {
        if let Some(model) = catalog.and_then(|catalog| catalog.model(slug)) {
            return model.display_name.clone();
        }
        slug.split('-')
            .map(|part| {
                if part.to_lowercase() == "gpt" {
                    "GPT".to_string()
                } else {
                    uppercase_first_unit(part)
                }
            })
            .collect::<Vec<_>>()
            .join("-")
    }

    /// Reads the file with gzip on the way (`AgentRemote::run_packed`): most
    /// of its bytes are the instructions Codex sends each model.
    pub fn command_lines(home: &AgentHome) -> Vec<String> {
        vec![format!(
            "cat {} 2>/dev/null",
            AgentShell::quote(&format!(
                "{}/{}",
                home.path.trim_end_matches('/'),
                Self::FILE_NAME
            ))
        )]
    }

    /// `None` for a file that is missing or not the list.
    pub fn parse(text: &str) -> Option<CodexModelCatalog> {
        let root = Json::parse(text).ok()?;
        let root = root.as_obj()?;
        if let Some(by_id) = root.get("models").and_then(JsonVal::as_obj) {
            return Self::parse_grok(by_id);
        }
        let items = root.get("models").and_then(JsonVal::as_arr)?;
        struct Ranked {
            priority: i64,
            order: usize,
            model: CodexModel,
        }
        let mut ranked: Vec<Ranked> = items
            .iter()
            .enumerate()
            .filter_map(|(order, item)| {
                let slug = non_empty(item.get("slug"))?;
                let name = non_empty(item.get("display_name"))
                    .map(str::to_string)
                    .unwrap_or_else(|| Self::display_name(slug, None));
                let mut efforts: Vec<String> = Vec::new();
                for level in item
                    .get("supported_reasoning_levels")
                    .map_or(&[][..], JsonVal::arr)
                {
                    if let Some(effort) = level.get("effort").and_then(JsonVal::as_str) {
                        if !efforts.iter().any(|known| known == effort) {
                            efforts.push(effort.to_string());
                        }
                    }
                }
                Some(Ranked {
                    // Kotlin's Double.toLong(), which `as` matches.
                    priority: item
                        .get("priority")
                        .and_then(JsonVal::as_num)
                        .map_or(i64::MAX, |priority| priority as i64),
                    order,
                    model: CodexModel {
                        slug: slug.to_string(),
                        display_name: name,
                        summary: non_empty(item.get("description")).map(str::to_string),
                        efforts,
                        default_effort: item
                            .get("default_reasoning_level")
                            .and_then(JsonVal::as_str)
                            .map(str::to_string),
                        // Older lists have no visibility: every model shows.
                        listed: item
                            .get("visibility")
                            .and_then(JsonVal::as_str)
                            .is_none_or(|visibility| visibility == "list"),
                    },
                })
            })
            .collect();
        if ranked.is_empty() {
            return None;
        }
        ranked.sort_by_key(|ranked| (ranked.priority, ranked.order));
        Some(CodexModelCatalog {
            models: ranked.into_iter().map(|ranked| ranked.model).collect(),
        })
    }

    /// Grok Build's list: its models by id, each with the name `/model`
    /// shows, its line about it, the efforts `/effort` offers on it and the
    /// one it starts on; a hidden one is not listed. In the file's order,
    /// which `/model` follows.
    fn parse_grok(by_id: &JsonValObj) -> Option<CodexModelCatalog> {
        let level = |item: &JsonVal| -> Option<String> {
            item.get("value")
                .and_then(JsonVal::as_str)
                .or_else(|| item.get("id").and_then(JsonVal::as_str))
                .map(str::to_string)
        };
        let models: Vec<CodexModel> = by_id
            .iter()
            .filter_map(|(key, value)| {
                let info = value.get("info").filter(|info| info.as_obj().is_some())?;
                let levels = info.get("reasoning_efforts").map_or(&[][..], JsonVal::arr);
                let efforts: Vec<String> = if info
                    .get("supports_reasoning_effort")
                    .map(|supports| supports.bool_or(true))
                    == Some(false)
                {
                    Vec::new()
                } else {
                    levels.iter().filter_map(level).collect()
                };
                let slug = non_empty(info.get("id")).unwrap_or(key).to_string();
                Some(CodexModel {
                    display_name: non_empty(info.get("name"))
                        .map_or_else(|| slug.clone(), str::to_string),
                    summary: non_empty(info.get("description")).map(str::to_string),
                    efforts: Self::sorted(&efforts.into_iter().collect()),
                    default_effort: levels
                        .iter()
                        .find(|item| item.get("default").map(JsonVal::bool) == Some(true))
                        .and_then(level)
                        .or_else(|| {
                            info.get("reasoning_effort")
                                .and_then(JsonVal::as_str)
                                .map(str::to_string)
                        }),
                    listed: info.get("hidden").map(JsonVal::bool) != Some(true),
                    slug,
                })
            })
            .collect();
        if models.is_empty() {
            None
        } else {
            Some(CodexModelCatalog { models })
        }
    }

    /// As [`CodexModelCatalog::to_json`] wrote it.
    pub fn from_json(value: Option<&JsonVal>) -> Option<CodexModelCatalog> {
        let items = value.and_then(JsonVal::as_arr)?;
        let models: Vec<CodexModel> = items
            .iter()
            .filter_map(|item| {
                let slug = item.get("slug").and_then(JsonVal::as_str)?;
                Some(CodexModel {
                    slug: slug.to_string(),
                    display_name: item
                        .get("displayName")
                        .and_then(JsonVal::as_str)
                        .map_or_else(|| Self::display_name(slug, None), str::to_string),
                    summary: item
                        .get("summary")
                        .and_then(JsonVal::as_str)
                        .map(str::to_string),
                    efforts: item
                        .get("efforts")
                        .map_or(&[][..], JsonVal::arr)
                        .iter()
                        .filter_map(JsonVal::as_str)
                        .map(str::to_string)
                        .collect(),
                    default_effort: item
                        .get("defaultEffort")
                        .and_then(JsonVal::as_str)
                        .map(str::to_string),
                    listed: item.get("listed").is_none_or(|listed| listed.bool_or(true)),
                })
            })
            .collect();
        if models.is_empty() {
            None
        } else {
            Some(CodexModelCatalog { models })
        }
    }
}

/// `(value as? JsonVal.Str)?.value?.takeIf { it.isNotEmpty() }`.
fn non_empty(value: Option<&JsonVal>) -> Option<&str> {
    value
        .and_then(JsonVal::as_str)
        .filter(|text| !text.is_empty())
}

/// Kotlin's `part.take(1).uppercase(Locale.ROOT) + part.drop(1)`. `take(1)`
/// is one UTF-16 unit, so a first character outside the BMP is half a pair,
/// which has no uppercase and stays as it is.
fn uppercase_first_unit(part: &str) -> String {
    let mut chars = part.chars();
    match chars.next() {
        Some(first) if (first as u32) <= 0xFFFF => first.to_uppercase().chain(chars).collect(),
        _ => part.to_string(),
    }
}
