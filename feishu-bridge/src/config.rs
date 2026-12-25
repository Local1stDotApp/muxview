//! The bridge's settings: `~/.config/xfiles-feishu-bridge/config.toml`.
//!
//! The file holds the app secret, so the bridge refuses one that others can
//! read. It lives outside the repository.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use muxview_core::AgentStartOptions;
use serde::Deserialize;

const APP_DIR: &str = "xfiles-feishu-bridge";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub app_id: String,
    pub app_secret: String,
    /// The one person whose messages and clicks the bridge acts on. Empty
    /// while it is being set up: the spike then only logs who wrote.
    #[serde(default)]
    pub owner_open_id: String,
    /// `https://open.feishu.cn`, or `https://open.larksuite.com` for Lark.
    #[serde(default = "default_domain")]
    pub domain: String,
    /// The Herdr session the bridge opens its tabs in.
    #[serde(default = "default_session")]
    pub herdr_session: String,
    /// The folder sessions start in, in a group that has not picked one
    /// with `//dir`. Unset: the first @-mention in such a group asks.
    #[serde(default)]
    pub default_dir: Option<String>,
    /// The model each session runs on, given to Claude Code whenever the
    /// bridge starts or resumes one (`claude --model opus`), so a new
    /// model's own default never takes over. Unset: Claude Code's settings
    /// decide.
    #[serde(default)]
    pub model: Option<String>,
    /// The effort each session runs at, given the same way
    /// (`claude --effort xhigh`).
    #[serde(default)]
    pub effort: Option<String>,
    /// Ultracode on in each session, at whatever effort, given the same way
    /// (`claude --settings '{"ultracode":true}'`). Claude Code keeps it for
    /// the running process only, so a session resumed without it would have
    /// lost it. False, like unset: Claude Code's settings decide.
    #[serde(default)]
    pub ultracode: bool,
}

impl Config {
    /// What goes on Claude Code's command line ahead of the session's id.
    pub fn start(&self) -> AgentStartOptions {
        AgentStartOptions {
            mode: None,
            effort: self.effort.clone(),
            model: self.model.clone(),
            ultracode: self.ultracode,
        }
    }
}

fn default_domain() -> String {
    "https://open.feishu.cn".into()
}

fn default_session() -> String {
    "flow".into()
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(variable: &str, fallback: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
        .join(APP_DIR)
}

pub fn default_path() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("config.toml")
}

/// Where the bridge keeps what it remembers, and its lock.
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state")
}

pub fn load(path: &Path) -> Result<Config> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)?.permissions().mode();
        if mode & 0o077 != 0 {
            bail!(
                "{} holds the app secret and others can read it; run: chmod 600 {}",
                path.display(),
                path.display()
            );
        }
    }
    let config: Config =
        toml::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
    if config.app_id.is_empty() || config.app_secret.is_empty() {
        bail!("{}: app_id and app_secret are required", path.display());
    }
    // It goes into the shell line that starts Herdr's server.
    if !is_session_name(&config.herdr_session) {
        bail!(
            "{}: herdr_session must be 1–32 letters, digits, `-` or `_`",
            path.display()
        );
    }
    if let Some(dir) = &config.default_dir {
        folder(dir).with_context(|| format!("{}: default_dir", path.display()))?;
    }
    // The core drops a value it does not know rather than pass it on.
    one_of("model", config.model.as_deref(), AgentStartOptions::MODELS)
        .and_then(|()| {
            one_of(
                "effort",
                config.effort.as_deref(),
                AgentStartOptions::EFFORTS,
            )
        })
        .with_context(|| path.display().to_string())?;
    Ok(config)
}

/// `value`, when set, is one of `allowed`.
fn one_of(key: &str, value: Option<&str>, allowed: &[&str]) -> Result<()> {
    match value {
        Some(value) if !allowed.contains(&value) => {
            bail!("{key} must be one of {}, not `{value}`", allowed.join(", "))
        }
        _ => Ok(()),
    }
}

/// `path` as the folder a session starts in: a full path, or one under
/// `~/`, that names a folder on this machine. Returned without links or
/// `..`, so the same folder is always the same text.
pub fn folder(path: &str) -> Result<String> {
    let path = path.trim();
    if path.is_empty() {
        bail!("Name a folder: `//dir /path/to/project`.");
    }
    let expanded = match path.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None if path == "~" => home(),
        None => PathBuf::from(path),
    };
    if !expanded.is_absolute() {
        bail!("`{path}` is not a full path; start it with `/` or `~/`.");
    }
    let folder = expanded
        .canonicalize()
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| anyhow::anyhow!("There is no folder `{path}` on this machine."))?;
    Ok(folder.to_string_lossy().into_owned())
}

/// A Herdr session name the bridge takes: a plain word.
pub fn is_session_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_defaults() {
        let config: Config = toml::from_str("app_id = \"cli_1\"\napp_secret = \"s\"").unwrap();
        assert_eq!(config.domain, "https://open.feishu.cn");
        assert_eq!(config.herdr_session, "flow");
        assert!(config.owner_open_id.is_empty());
        assert_eq!(config.default_dir, None);
        assert_eq!(config.start(), AgentStartOptions::default());
    }

    #[test]
    fn model_effort_and_ultracode_go_on_claudes_command_line() {
        let config: Config = toml::from_str(
            "app_id = \"cli_1\"\napp_secret = \"s\"\n\
             model = \"opus\"\neffort = \"xhigh\"\nultracode = true",
        )
        .unwrap();
        assert_eq!(
            config
                .start()
                .arguments(muxview_core::AgentKind::Claude, None),
            [
                "--model",
                "opus",
                "--effort",
                "xhigh",
                "--settings",
                r#"{"ultracode":true}"#
            ]
        );
    }

    #[test]
    fn ultracode_is_true_or_false() {
        let with = |value: &str| {
            toml::from_str::<Config>(&format!(
                "app_id = \"cli_1\"\napp_secret = \"s\"\nultracode = {value}"
            ))
        };
        assert!(with("true").unwrap().start().ultracode);
        assert_eq!(with("false").unwrap().start(), AgentStartOptions::default());
        assert!(with("\"on\"").is_err());
    }

    #[test]
    fn a_model_or_effort_claude_code_does_not_take_is_an_error() {
        assert!(one_of("model", Some("opus"), AgentStartOptions::MODELS).is_ok());
        assert!(one_of("model", None, AgentStartOptions::MODELS).is_ok());
        assert!(one_of("model", Some("claude-opus-5-6"), AgentStartOptions::MODELS).is_err());
        assert!(one_of("effort", Some("xhigh"), AgentStartOptions::EFFORTS).is_ok());
        assert!(one_of("effort", Some("extra"), AgentStartOptions::EFFORTS).is_err());
    }

    #[test]
    fn a_folder_is_a_full_path_to_a_folder() {
        let here = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(
            folder(&here.to_string_lossy()).unwrap(),
            here.to_string_lossy()
        );
        assert!(folder("relative/path").is_err());
        assert!(folder("").is_err());
        assert!(folder("/no/such/folder/anywhere").is_err());
        let file = here.join(format!("feishu-bridge-file-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        assert!(
            folder(&file.to_string_lossy()).is_err(),
            "a file is not a folder"
        );
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_session_name_is_a_plain_word() {
        assert!(is_session_name("flow"));
        assert!(is_session_name("my_flow-2"));
        assert!(!is_session_name(""));
        assert!(!is_session_name("flow; rm -rf ~"));
        assert!(!is_session_name(&"x".repeat(33)));
    }

    #[test]
    fn a_misspelt_key_is_an_error() {
        assert!(
            toml::from_str::<Config>("app_id = \"a\"\napp_secret = \"s\"\nowner = \"ou\"").is_err()
        );
    }
}
