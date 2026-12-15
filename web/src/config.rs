//! What the server runs with: the environment, then the hosts file it names.
//! The names, defaults, checks and messages are the ones the server has
//! always had.

use muxview_core::json::Json;
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// One machine the agents run on, as the config file names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConfig {
    /// A short key for URLs: letters, digits, `-` and `_`.
    pub id: String,
    pub name: String,
    pub address: String,
    pub port: i32,
    pub user: String,
    /// A private key file (OpenSSH or PEM), read when the host is first
    /// reached.
    pub private_key: Option<String>,
    pub passphrase: Option<String>,
    pub password: Option<String>,
    /// The host key's fingerprint, `SHA256:…` as `ssh-keygen -lf` prints it.
    /// Without one, the first key seen is kept in the data folder and a later
    /// different key is refused.
    pub host_key: Option<String>,
    /// Whether Herdr keeps sessions running there; without it only history
    /// shows.
    pub herdr: bool,
}

impl HostConfig {
    /// A host with the defaults for every field that has one.
    pub fn new(id: &str, name: &str, address: &str, user: &str) -> HostConfig {
        HostConfig {
            id: id.to_string(),
            name: name.to_string(),
            address: address.to_string(),
            port: 22,
            user: user.to_string(),
            private_key: None,
            passphrase: None,
            password: None,
            host_key: None,
            herdr: true,
        }
    }
}

/// What the server runs with: the environment, then the config file it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebConfig {
    pub hosts: Vec<HostConfig>,
    /// The sign-in token; none makes the server pick one and print it.
    pub token: Option<String>,
    pub bind: String,
    pub port: i32,
    /// Where the server keeps what it learns (host keys, sign-ins); it never
    /// writes elsewhere.
    pub data_dir: PathBuf,
}

impl WebConfig {
    pub fn from_environment() -> Result<WebConfig, ConfigError> {
        let env = std::env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        WebConfig::from_env(&env)
    }

    pub fn from_env(env: &HashMap<String, String>) -> Result<WebConfig, ConfigError> {
        let file = java_path(
            env.get("MUXVIEW_CONFIG")
                .map_or("/config/muxview.json", String::as_str),
        );
        if !Path::new(&file).is_file() {
            return Err(ConfigError(format!(
                "No config file at {file}; set MUXVIEW_CONFIG"
            )));
        }
        // Read as UTF-8, with U+FFFD where it isn't.
        let bytes = std::fs::read(&file)
            .map_err(|error| ConfigError(java_io_message(Path::new(&file), &error)))?;
        Ok(WebConfig {
            hosts: ConfigFile::parse(&String::from_utf8_lossy(&bytes))?,
            token: env
                .get("MUXVIEW_TOKEN")
                .filter(|token| !token.trim().is_empty())
                .cloned(),
            bind: env
                .get("MUXVIEW_BIND")
                .cloned()
                .unwrap_or_else(|| "0.0.0.0".to_string()),
            port: env
                .get("MUXVIEW_PORT")
                .and_then(|port| port.parse::<i32>().ok())
                .unwrap_or(8080),
            data_dir: PathBuf::from(java_path(
                env.get("MUXVIEW_DATA").map_or("/data", String::as_str),
            )),
        })
    }
}

/// A path as `java.io.File` keeps it: repeated slashes as one, no slash at
/// the end but the root's.
pub fn java_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        if c == '/' && out.ends_with('/') {
            continue;
        }
        out.push(c);
    }
    if out.len() > 1 && out.ends_with('/') {
        out.pop();
    }
    out
}

/// The wording for a file it could not open: `<path> (<reason>)`.
pub fn java_io_message(path: &Path, error: &std::io::Error) -> String {
    format!("{} ({})", path.display(), os_reason(error))
}

/// The system's words for an I/O error, without Rust's "(os error N)".
pub fn os_reason(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(at) => text[..at].to_string(),
        None => text,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// The config file: `{"hosts": [{"id": "desk", "name": "Desk", "address":
/// "192.0.2.10", "user": "sam", "privateKey": "/config/id_ed25519"}]}`.
pub struct ConfigFile;

impl ConfigFile {
    pub fn parse(text: &str) -> Result<Vec<HostConfig>, ConfigError> {
        let root = match Json::parse(text) {
            Ok(root @ Json::Object(_)) => root,
            _ => {
                return Err(ConfigError(
                    "The config file is not a JSON object".to_string(),
                ));
            }
        };
        let hosts = root
            .get("hosts")
            .ok_or_else(|| ConfigError("The config file lists no \"hosts\"".to_string()))?
            .as_array()
            .unwrap_or_default();
        let parsed = hosts
            .iter()
            .enumerate()
            .map(|(index, value)| host(value, index))
            .collect::<Result<Vec<_>, _>>()?;
        // The order the ids first appear in is kept.
        let mut repeated: Vec<&str> = Vec::new();
        for (index, host) in parsed.iter().enumerate() {
            let id = host.id.as_str();
            if !repeated.contains(&id) && parsed[index + 1..].iter().any(|other| other.id == id) {
                repeated.push(id);
            }
        }
        if !repeated.is_empty() {
            return Err(ConfigError(format!(
                "Host ids must differ: {}",
                repeated.join(", ")
            )));
        }
        Ok(parsed)
    }
}

fn host(value: &Json, index: usize) -> Result<HostConfig, ConfigError> {
    let place = format!("hosts[{index}]");
    if !matches!(value, Json::Object(_)) {
        return Err(ConfigError(format!("{place} is not an object")));
    }
    let text = |key: &str| -> Option<String> {
        match value.get(key) {
            None | Some(Json::Null) => None,
            Some(field) => Some(field.text()).filter(|text| !text.is_empty()),
        }
    };
    let id = text("id").ok_or_else(|| ConfigError(format!("{place} has no \"id\"")))?;
    if !valid_id(&id) {
        return Err(ConfigError(format!(
            "{place}: the id may hold only letters, digits, - and _"
        )));
    }
    let address =
        text("address").ok_or_else(|| ConfigError(format!("{place} has no \"address\"")))?;
    let user = text("user").ok_or_else(|| ConfigError(format!("{place} has no \"user\"")))?;
    // Long.toInt() keeps the low 32 bits.
    let port = value
        .get("port")
        .map_or(22, |port| port.to_i64().unwrap_or(22) as i32);
    if !(1..=65535).contains(&port) {
        return Err(ConfigError(format!("{place}: port {port} is out of range")));
    }
    let private_key = text("privateKey");
    let password = text("password");
    if private_key.is_none() && password.is_none() {
        return Err(ConfigError(format!(
            "{place} needs a \"privateKey\" or a \"password\""
        )));
    }
    Ok(HostConfig {
        name: text("name").unwrap_or_else(|| id.clone()),
        id,
        address,
        port,
        user,
        private_key,
        passphrase: text("passphrase"),
        password,
        host_key: text("hostKey"),
        herdr: value
            .get("herdr")
            .is_none_or(|herdr| herdr.as_bool().unwrap_or(true)),
    })
}

/// `[A-Za-z0-9_-]{1,40}`, matched whole.
fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
