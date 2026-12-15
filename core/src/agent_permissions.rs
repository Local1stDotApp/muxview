use crate::prelude::*;

/// The permission part of Claude Code's `settings.json`, edited as a form:
/// the default mode and the allow / deny rules. Everything else in the file
/// is carried through untouched.
///
/// [`AgentPermissions::from_settings`] reads the form's fields from the file's
/// bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct AgentPermissions {
    /// `permissions.defaultMode` as written; `None` when the file does not set
    /// it. A value the form does not know (a newer mode) is kept, not
    /// replaced.
    pub mode: Option<String>,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

impl AgentPermissions {
    /// Modes the form offers. The raw values are Claude Code's own; it calls
    /// "default" Manual and also accepts "manual" for it.
    pub const KNOWN_MODES: &[&str] = &["default", "acceptEdits", "plan", "auto"];

    /// Reads the form's fields. An empty file is an empty settings object.
    pub fn from_settings(settings: &[u8]) -> Result<Self> {
        let root = AgentSettingsJson::read(settings)?;
        Ok(Self::from_block(
            root.get("permissions")
                .and_then(AgentSettingsJsonValue::as_obj),
        ))
    }

    fn from_block(block: Option<&IndexMap<String, AgentSettingsJsonValue>>) -> Self {
        let strings = |key: &str| -> Vec<String> {
            block
                .and_then(|block| block.get(key))
                .and_then(AgentSettingsJsonValue::as_arr)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(AgentSettingsJsonValue::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        AgentPermissions {
            mode: block
                .and_then(|block| block.get("defaultMode"))
                .and_then(AgentSettingsJsonValue::as_str)
                .map(str::to_string),
            allow: strings("allow"),
            deny: strings("deny"),
        }
    }

    /// The rows to offer. `None` is "not set": the key is left out and Claude
    /// Code starts in its own default, which depends on its version (Auto in
    /// a terminal since 2.1.283), so the form does not name one for it. The
    /// file's own mode is added when it is one the form does not know.
    pub fn offered_modes(&self) -> Vec<Option<String>> {
        let mut known: Vec<Option<String>> = std::iter::once(None)
            .chain(Self::KNOWN_MODES.iter().map(|mode| Some(mode.to_string())))
            .collect();
        if let Some(selected) = self.selected_mode()
            && !Self::KNOWN_MODES.contains(&selected)
        {
            known.push(Some(selected.to_string()));
        }
        known
    }

    /// The row that stands for the file's mode.
    pub fn selected_mode(&self) -> Option<&str> {
        match self.mode.as_deref() {
            Some("manual") => Some("default"),
            other => other,
        }
    }

    /// Writes the fields back into `to`, which is read again at save time so
    /// a change made on the server in between is not lost. One the file
    /// already says is left as the file has it, such as an empty list.
    pub fn applying(&self, to: &[u8]) -> Result<Vec<u8>> {
        let mut root = AgentSettingsJson::read(to)?;
        let block = root
            .get("permissions")
            .and_then(AgentSettingsJsonValue::as_obj);
        let now = Self::from_block(block);
        if *self == now {
            return Ok(AgentSettingsJson::data(&root));
        }
        let mut permissions = block.cloned().unwrap_or_default();
        match &self.mode {
            Some(mode) => {
                permissions.insert(
                    "defaultMode".to_string(),
                    AgentSettingsJsonValue::Str(mode.clone()),
                );
            }
            None => {
                permissions.shift_remove("defaultMode");
            }
        }
        if self.allow != now.allow {
            Self::set(&self.allow, "allow", &mut permissions);
        }
        if self.deny != now.deny {
            Self::set(&self.deny, "deny", &mut permissions);
        }
        if permissions.is_empty() {
            root.shift_remove("permissions");
        } else {
            root.insert(
                "permissions".to_string(),
                AgentSettingsJsonValue::Obj(permissions),
            );
        }
        Ok(AgentSettingsJson::data(&root))
    }

    fn set(
        rules: &[String],
        key: &str,
        permissions: &mut IndexMap<String, AgentSettingsJsonValue>,
    ) {
        if rules.is_empty() {
            permissions.shift_remove(key);
        } else {
            permissions.insert(
                key.to_string(),
                AgentSettingsJsonValue::Arr(
                    rules
                        .iter()
                        .map(|rule| AgentSettingsJsonValue::Str(rule.clone()))
                        .collect(),
                ),
            );
        }
    }

    /// A rule as typed: trimmed, and `None` when empty or already listed.
    pub fn cleaned(rule: &str, existing: &[String]) -> Option<String> {
        let trimmed = rule.trim_matches(AgentText::is_space_or_newline);
        if trimmed.is_empty() || existing.iter().any(|rule| rule == trimmed) {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}
