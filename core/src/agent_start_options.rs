use crate::prelude::*;

/// How XFiles starts an agent through Herdr: the permissions and the effort
/// of the new process, put on its command line the way a person types them
/// at the desk (`claude --dangerously-skip-permissions --effort max`,
/// `codex --approve-for-me -c model_reasoning_effort="high"`). Unset adds
/// nothing, and the agent's own settings decide.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AgentStartOptions {
    /// One of `modes`; `None` leaves it to the agent's settings.
    pub mode: Option<String>,
    /// One of `efforts`; `None` leaves it to the agent.
    pub effort: Option<String>,
    /// One of `models`; `None` leaves it to the agent's settings. Given on the
    /// command line it holds for that session only, unlike `/model`, which
    /// Claude Code also saves as the default for new sessions.
    pub model: Option<String>,
    /// Claude Code starts with Ultracode on, at whatever effort. It holds for
    /// the process, so a session continued without this has it off.
    pub ultracode: bool,
}

impl AgentStartOptions {
    pub const BYPASS_MODE: &str = "bypassPermissions";

    /// The Permissions form's modes (`AgentPermissions::KNOWN_MODES`), plus
    /// Bypass permissions. XFiles turns that one on only for a session it
    /// starts, never in a settings file.
    pub const MODES: &[&str] = &["default", "acceptEdits", "plan", "auto", Self::BYPASS_MODE];

    /// Settings for one process, as `--settings` takes them; Claude Code
    /// never writes the key to a file.
    const ULTRACODE_SETTINGS: &str = r#"{"ultracode":true}"#;

    /// `claude --effort` levels, lowest first.
    pub const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

    /// `claude --model` aliases, the ones the Model setting offers.
    pub const MODELS: &[&str] = AgentClaudeSettings::KNOWN_MODELS;

    /// Codex's permission presets, as its `/permissions` lists them (Codex
    /// CLI 0.169): Ask for approval, Approve for me, Full Access, Read Only.
    pub const CODEX_ASK: &str = "on-request";
    pub const CODEX_APPROVE_FOR_ME: &str = "approve-for-me";
    pub const CODEX_FULL_ACCESS: &str = "full-access";
    pub const CODEX_READ_ONLY: &str = "read-only";
    pub const CODEX_MODES: &[&str] = &[
        Self::CODEX_ASK,
        Self::CODEX_APPROVE_FOR_ME,
        Self::CODEX_FULL_ACCESS,
        Self::CODEX_READ_ONLY,
    ];

    /// `model_reasoning_effort` values, lowest first; `/model` names them
    /// Low, Medium, High, Extra high and Max.
    pub const CODEX_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

    /// Grok Build's `--permission-mode` values, which are Claude Code's
    /// names, so they read as Claude Code's do; `bypassPermissions` is its
    /// "always-approve".
    pub const GROK_MODES: &[&str] = &["default", "acceptEdits", "auto", "plan", Self::BYPASS_MODE];

    /// `grok --reasoning-effort`: the levels `/effort` offers on its models.
    pub const GROK_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh"];

    /// The Antigravity CLI's `--mode` values, by Claude Code's names
    /// (`accept-edits` is Accept edits); Bypass permissions is its
    /// `--dangerously-skip-permissions`.
    pub const AGY_MODES: &[&str] = &["acceptEdits", "auto", "plan", Self::BYPASS_MODE];

    /// `agy --effort` levels, lowest first.
    pub const AGY_EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

    /// The values this version knows for `kind`; one stored by a newer
    /// version is dropped. A Codex or Grok Build model or effort is checked
    /// against the agent's list when it is at hand (`codex`); without it, any
    /// model the agent may take stays.
    pub fn known(&self, kind: AgentKind, codex: Option<&CodexModelCatalog>) -> AgentStartOptions {
        // A Codex or Grok Build model: the list's own spelling, or any
        // non-empty one without the list.
        let listed_model = || {
            self.model.as_deref().and_then(|id| match codex {
                None => Some(id.to_string()).filter(|id| !id.is_empty()),
                Some(codex) => codex.model(id).map(|model| model.slug.clone()),
            })
        };
        let keep = |value: &Option<String>, allowed: &[&str]| {
            value
                .clone()
                .filter(|value| allowed.contains(&value.as_str()))
        };
        if kind == AgentKind::Grok {
            let model = listed_model();
            let efforts = Self::efforts_for(AgentKind::Grok, model.as_deref(), codex);
            return AgentStartOptions {
                mode: keep(&self.mode, Self::GROK_MODES),
                effort: self
                    .effort
                    .clone()
                    .filter(|effort| efforts.contains(effort)),
                model,
                ultracode: false,
            };
        }
        if kind != AgentKind::Codex {
            let models = Self::models(kind, None);
            return AgentStartOptions {
                mode: keep(&self.mode, Self::modes(kind)),
                effort: keep(&self.effort, Self::efforts(kind)),
                model: self.model.clone().filter(|model| models.contains(model)),
                ultracode: self.ultracode && kind == AgentKind::Claude,
            };
        }
        let model = listed_model();
        let effort = self.effort.clone().filter(|level| match codex {
            Some(codex) => codex.efforts(model.as_deref()).contains(level),
            None => CodexModelCatalog::EFFORT_ORDER.contains(&level.as_str()),
        });
        AgentStartOptions {
            mode: keep(&self.mode, Self::CODEX_MODES),
            effort,
            model,
            ultracode: false,
        }
    }

    pub fn is_empty(&self, kind: AgentKind) -> bool {
        self.known(kind, None) == AgentStartOptions::default()
    }

    /// What goes on the agent's command line ahead of its own arguments.
    /// Claude Code takes "default" for Manual, as older versions do.
    pub fn arguments(&self, kind: AgentKind, codex: Option<&CodexModelCatalog>) -> Vec<String> {
        let options = self.known(kind, codex);
        let mut words: Vec<String> = Vec::new();
        let mut add = |list: &[&str]| words.extend(list.iter().map(|word| word.to_string()));
        match kind {
            AgentKind::Claude => {
                if let Some(mode) = &options.mode {
                    if mode == Self::BYPASS_MODE {
                        add(&["--dangerously-skip-permissions"]);
                    } else {
                        add(&["--permission-mode", mode]);
                    }
                }
                if let Some(model) = &options.model {
                    add(&["--model", model]);
                }
                if let Some(effort) = &options.effort {
                    add(&["--effort", effort]);
                }
                if options.ultracode {
                    // `--effort ultracode` would set the effort too.
                    add(&["--settings", Self::ULTRACODE_SETTINGS]);
                }
            }
            AgentKind::Codex => {
                match options.mode.as_deref() {
                    Some(Self::CODEX_ASK) => add(&[
                        "--sandbox",
                        "workspace-write",
                        "--ask-for-approval",
                        "on-request",
                    ]),
                    Some(Self::CODEX_APPROVE_FOR_ME) => add(&["--approve-for-me"]),
                    Some(Self::CODEX_FULL_ACCESS) => add(&[
                        "--sandbox",
                        "danger-full-access",
                        "--ask-for-approval",
                        "never",
                    ]),
                    Some(Self::CODEX_READ_ONLY) => {
                        add(&["--sandbox", "read-only", "--ask-for-approval", "on-request"])
                    }
                    _ => {}
                }
                if let Some(model) = &options.model {
                    add(&["--model", model]);
                }
                if let Some(effort) = &options.effort {
                    add(&["-c", &format!("model_reasoning_effort=\"{effort}\"")]);
                }
            }
            AgentKind::Grok => {
                if let Some(mode) = &options.mode {
                    add(&["--permission-mode", mode]);
                }
                if let Some(model) = &options.model {
                    add(&["--model", model]);
                }
                if let Some(effort) = &options.effort {
                    add(&["--reasoning-effort", effort]);
                }
            }
            AgentKind::Agy => {
                match options.mode.as_deref() {
                    Some(Self::BYPASS_MODE) => add(&["--dangerously-skip-permissions"]),
                    Some("acceptEdits") => add(&["--mode", "accept-edits"]),
                    None => {}
                    Some(mode) => add(&["--mode", mode]),
                }
                if let Some(model) = &options.model {
                    add(&["--model", model]);
                }
                if let Some(effort) = &options.effort {
                    add(&["--effort", effort]);
                }
            }
        }
        words
    }

    /// A preset's row in Codex's `/permissions`, in Codex's English.
    pub fn codex_preset_label(preset: &str) -> Option<String> {
        match preset {
            Self::CODEX_ASK => Some("Ask for approval"),
            Self::CODEX_APPROVE_FOR_ME => Some("Approve for me"),
            Self::CODEX_FULL_ACCESS => Some("Full Access"),
            Self::CODEX_READ_ONLY => Some("Read Only"),
            _ => None,
        }
        .map(str::to_string)
    }

    pub fn modes(kind: AgentKind) -> &'static [&'static str] {
        match kind {
            AgentKind::Claude => Self::MODES,
            AgentKind::Codex => Self::CODEX_MODES,
            AgentKind::Grok => Self::GROK_MODES,
            AgentKind::Agy => Self::AGY_MODES,
        }
    }

    pub fn efforts(kind: AgentKind) -> &'static [&'static str] {
        match kind {
            AgentKind::Claude => Self::EFFORTS,
            AgentKind::Codex => Self::CODEX_EFFORTS,
            AgentKind::Grok => Self::GROK_EFFORTS,
            AgentKind::Agy => Self::AGY_EFFORTS,
        }
    }

    /// Codex's and Grok Build's models come from the list each keeps
    /// ([`CodexModelCatalog`], passed as `codex` for either); without it,
    /// none are offered and a new session starts on the model its settings
    /// name. The Antigravity CLI keeps no such list, so it offers none.
    pub fn models(kind: AgentKind, codex: Option<&CodexModelCatalog>) -> Vec<String> {
        match kind {
            AgentKind::Claude => Self::MODELS.iter().map(|model| model.to_string()).collect(),
            AgentKind::Codex | AgentKind::Grok => codex
                .map(|codex| codex.listed().into_iter().map(|model| model.slug).collect())
                .unwrap_or_default(),
            AgentKind::Agy => Vec::new(),
        }
    }

    /// The efforts to offer; for Codex and Grok Build, those the model takes
    /// (any listed model's for no model), or the usual ones without its list.
    pub fn efforts_for(
        kind: AgentKind,
        model: Option<&str>,
        codex: Option<&CodexModelCatalog>,
    ) -> Vec<String> {
        let usual = |list: &[&str]| list.iter().map(|effort| effort.to_string()).collect();
        match kind {
            AgentKind::Codex => {
                codex.map_or_else(|| usual(Self::CODEX_EFFORTS), |codex| codex.efforts(model))
            }
            AgentKind::Grok => codex
                .map(|codex| codex.efforts(model))
                .filter(|efforts| !efforts.is_empty())
                .unwrap_or_else(|| usual(Self::GROK_EFFORTS)),
            AgentKind::Claude | AgentKind::Agy => usual(Self::efforts(kind)),
        }
    }

    /// The preset a Codex turn ran under, from its `turn_context`: the
    /// sandbox, the approval policy and who reviews approvals. `None` when it
    /// is none of the four (a custom profile).
    pub fn codex_preset(
        approval: Option<&str>,
        reviewer: Option<&str>,
        sandbox: Option<&str>,
    ) -> Option<String> {
        let preset = match sandbox {
            Some("read-only") => Some(Self::CODEX_READ_ONLY),
            Some("danger-full-access") => {
                if approval == Some("never") {
                    Some(Self::CODEX_FULL_ACCESS)
                } else {
                    None
                }
            }
            Some("workspace-write") => {
                if reviewer.is_some_and(|reviewer| reviewer != "user") {
                    Some(Self::CODEX_APPROVE_FOR_ME)
                } else if approval == Some("on-request") {
                    Some(Self::CODEX_ASK)
                } else {
                    None
                }
            }
            _ => None,
        };
        preset.map(str::to_string)
    }
}

/// A model id from a session log, as people say it: `claude-opus-5-5` is
/// "Opus 5.5". Ids of other makers (Codex's `gpt-5-codex`) stay as written.
pub struct AgentModelName;

impl AgentModelName {
    /// The model `id` names in a log of `kind`, as that agent's screen shows
    /// it: "Opus 5.5", "GPT-6-Luna", "Grok 4.7", "Gemini 4 Neon".
    pub fn on_screen(kind: AgentKind, id: &str) -> String {
        match kind {
            AgentKind::Claude => Self::display(id),
            AgentKind::Codex => CodexModelCatalog::display_name(id, None),
            AgentKind::Grok | AgentKind::Agy => {
                if !id.starts_with("grok-") && !id.starts_with("gemini-") {
                    return id.to_string();
                }
                // Grok Build's own: `grok-4.7-build`.
                let words = id.strip_suffix("-build").unwrap_or(id).split('-');
                let words: Vec<String> = words
                    .map(|word| {
                        let mut letters = word.chars();
                        letters.next().map_or_else(String::new, |first| {
                            first.to_uppercase().chain(letters).collect()
                        })
                    })
                    .collect();
                words.join(" ")
            }
        }
    }

    pub fn display(id: &str) -> String {
        let mut rest = id.trim();
        let mut suffix = "";
        // The whole id is lowercased first; only ASCII lowercases to
        // these letters, so comparing ASCII without case is the same test.
        let bytes = rest.as_bytes();
        if bytes.len() >= 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b"[1m]") {
            rest = &rest[..rest.len() - 4];
            suffix = " (1M)";
        }
        const PREFIX: &str = "claude-";
        let bytes = rest.as_bytes();
        if bytes.len() < PREFIX.len()
            || !bytes[..PREFIX.len()].eq_ignore_ascii_case(PREFIX.as_bytes())
        {
            return id.to_string();
        }
        // Dated snapshots end in -YYYYMMDD.
        let mut parts: Vec<&str> = rest[PREFIX.len()..]
            .split('-')
            .filter(|part| !part.is_empty())
            .collect();
        // Eight UTF-16 units that are each a digit count; a digit
        // outside the BMP is two units, neither of them a digit.
        if parts.last().is_some_and(|last| {
            last.chars().count() == 8
                && last
                    .chars()
                    .all(|ch| (ch as u32) <= 0xFFFF && ch.is_ascii_digit())
        }) {
            parts.pop();
        }
        let all_digits = |part: &&str| part.bytes().all(|byte| byte.is_ascii_digit());
        let numbers: Vec<&str> = parts.iter().copied().filter(all_digits).collect();
        let words: Vec<&str> = parts
            .iter()
            .copied()
            .filter(|part| !all_digits(part))
            .collect();
        // Older ids put the version first (claude-3-5-sonnet); newer ones the
        // family.
        if words.len() != 1 || numbers.is_empty() {
            return id.to_string();
        }
        let family = words[0];
        format!(
            "{} {}{}",
            uppercase_first_unit(family),
            numbers.join("."),
            suffix
        )
    }
}

/// The first UTF-16 unit uppercased (root locale), the rest as it is. A unit
/// is not a character, so a first character outside the BMP is half a pair,
/// which has no uppercase and stays as it is.
fn uppercase_first_unit(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if (first as u32) <= 0xFFFF => first.to_uppercase().chain(chars).collect(),
        _ => text.to_string(),
    }
}
