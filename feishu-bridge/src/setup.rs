//! `feishu-bridge setup`: makes the bridge's Feishu app from a QR code the
//! owner scans with Feishu. This is Feishu's own registration flow, the one
//! `lark-cli config init --new` and the official SDKs (`scene/registration`)
//! use, so nobody has to create an app in the developer console by hand.
//!
//! The app is a PersonalAgent: a bot app. The scan asks for exactly what the
//! bridge uses: the scopes, the message event and the card callback. It also
//! reports who scanned, and that person becomes the owner. The owner comes
//! from Feishu's own sign-in, never from a chat message.
//!
//! `feishu-bridge grant` gives an app made earlier whatever it lacks, by the
//! same kind of scan.

use std::io::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use serde_json::{Value, json};

const FEISHU_ACCOUNTS: &str = "https://accounts.feishu.cn";
const LARK_ACCOUNTS: &str = "https://accounts.larksuite.com";
const REGISTRATION: &str = "/oauth/v1/app/registration";

/// The app-level scopes the bridge uses.
pub const SCOPES: [&str; 6] = [
    // @-mentions of the bot in groups.
    "im:message.group_at_msg:readonly",
    // Replies, topics and cards.
    "im:message:send_as_bot",
    // The marks that say how far a message got.
    "im:message.reactions:write_only",
    // The owner's replies in a topic, which carry no @-mention. Without it
    // Feishu pushes only @-mentions (seen in the spike). Everyone else's
    // messages arrive too and are dropped unread. It also lets the bridge
    // read back a message the owner quotes (seen 2026-11-20).
    "im:message.group_msg",
    // A turn's card as a card entity, which can change many times and
    // stream its text, where an edited message stops taking changes.
    "cardkit:card:write",
    // The names of the people in a chat, so a quoted message or a topic's
    // discussion reaches Claude Code saying who wrote each part.
    "im:chat.members:read",
];
pub const EVENTS: [&str; 1] = ["im.message.receive_v1"];
pub const CALLBACKS: [&str; 1] = ["card.action.trigger"];

/// What the scan asks for, as the registration page reads it: JSON, gzip,
/// then URL-safe base64 without padding. Unused sides are empty lists.
pub fn encoded_addons() -> Result<String> {
    let addons = json!({
        "scopes": { "tenant": SCOPES, "user": [] },
        "events": { "items": { "tenant": EVENTS, "user": [] } },
        "callbacks": { "items": CALLBACKS },
    });
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gzip.write_all(addons.to_string().as_bytes())?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(gzip.finish()?))
}

/// The page the QR code opens: Feishu's own URL, with the app's name filled
/// in and what it asks for.
pub fn scan_url(verification_uri: &str) -> Result<String> {
    let mut url = reqwest::Url::parse(verification_uri).context("registration URL")?;
    url.query_pairs_mut()
        .append_pair("from", "sdk")
        .append_pair("tp", "sdk")
        .append_pair("source", "xfiles-feishu-bridge")
        .append_pair("name", "XFiles Bridge")
        .append_pair("desc", "Claude Code in Herdr, one Feishu topic per session")
        .append_pair("addons", &encoded_addons()?);
    Ok(url.to_string())
}

pub async fn run(config_path: &Path) -> Result<()> {
    if config_path.exists() {
        bail!(
            "{} already exists; move it away to make a new app",
            config_path.display()
        );
    }
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("xfiles-feishu-bridge/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let mut accounts = FEISHU_ACCOUNTS;

    let init = post(&http, accounts, &[("action", "init")]).await?;
    let methods = init["supported_auth_methods"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !methods.iter().any(|m| m == "client_secret") {
        bail!("Feishu's registration offers no client_secret sign-in: {init}");
    }
    let begin = post(
        &http,
        accounts,
        &[
            ("action", "begin"),
            ("archetype", "PersonalAgent"),
            ("auth_method", "client_secret"),
            ("request_user_info", "open_id tenant_brand"),
        ],
    )
    .await?;
    let device_code = begin["device_code"]
        .as_str()
        .ok_or_else(|| anyhow!("registration gave no device code: {begin}"))?
        .to_string();
    let uri = begin["verification_uri_complete"]
        .as_str()
        .ok_or_else(|| anyhow!("registration gave no URL: {begin}"))?;
    let mut interval = Duration::from_secs(begin["interval"].as_u64().unwrap_or(5).max(1));
    let expires = Duration::from_secs(begin["expires_in"].as_u64().unwrap_or(600));

    let url = scan_url(uri)?;
    show_qr("Scan with Feishu to create the bridge's app:", &url)?;
    eprintln!(
        "Waiting (the code expires in {} min)…",
        expires.as_secs() / 60
    );

    let deadline = Instant::now() + expires;
    let mut switched = false;
    let (app_id, app_secret, owner, lark) = loop {
        if Instant::now() > deadline {
            bail!("the QR code expired; run setup again");
        }
        tokio::time::sleep(interval).await;
        let poll = post(
            &http,
            accounts,
            &[("action", "poll"), ("device_code", &device_code)],
        )
        .await?;
        let brand = poll["user_info"]["tenant_brand"]
            .as_str()
            .unwrap_or_default();
        if let (Some(id), Some(secret)) =
            (poll["client_id"].as_str(), poll["client_secret"].as_str())
        {
            let owner = poll["user_info"]["open_id"].as_str().unwrap_or_default();
            break (
                id.to_string(),
                secret.to_string(),
                owner.to_string(),
                brand == "lark" || switched,
            );
        }
        if brand == "lark" && !switched {
            // A Lark tenant finishes on Lark's own accounts host.
            accounts = LARK_ACCOUNTS;
            switched = true;
            continue;
        }
        match poll["error"].as_str().unwrap_or_default() {
            "authorization_pending" => {}
            "slow_down" => interval += Duration::from_secs(5),
            "access_denied" => bail!("the app was not created: the scan was declined"),
            "expired_token" => bail!("the QR code expired; run setup again"),
            other => bail!(
                "registration failed: {other} {}",
                poll["error_description"].as_str().unwrap_or_default()
            ),
        }
    };

    let domain = if lark {
        "https://open.larksuite.com"
    } else {
        "https://open.feishu.cn"
    };
    write_config(config_path, &app_id, &app_secret, &owner, domain)?;
    eprintln!(
        "Created app {app_id}. Settings written to {}.",
        config_path.display()
    );
    if owner.is_empty() {
        eprintln!(
            "Feishu did not say who scanned: set owner_open_id in the config before using the bridge."
        );
    }
    eprintln!("Next: feishu-bridge spike");
    Ok(())
}

/// Prints a QR code for `url` and the URL itself, for a desktop browser.
fn show_qr(title: &str, url: &str) -> Result<()> {
    let qr = qrcode::QrCode::new(url.as_bytes()).context("drawing the QR code")?;
    let picture = qr
        .render::<qrcode::render::unicode::Dense1x2>()
        .quiet_zone(true)
        .build();
    eprintln!("{title}\n\n{picture}\n");
    eprintln!("Or open: {url}\n");
    Ok(())
}

/// The page that adds scopes, events and callbacks to an existing app:
/// Feishu's launcher, as `lark-cli` links to it. Whatever the app already
/// has is left as it is.
pub fn grant_url(domain: &str, app_id: &str) -> Result<String> {
    let mut url = reqwest::Url::parse(domain)
        .context("domain")?
        .join("/page/launcher")?;
    url.query_pairs_mut()
        .append_pair("clientID", app_id)
        .append_pair("addons", &encoded_addons()?);
    Ok(url.to_string())
}

/// `feishu-bridge grant`: a QR code that asks Feishu to give the app what
/// the bridge uses. Feishu may want the change published, or approved by an
/// admin, before it takes effect.
pub fn grant(config: &crate::config::Config) -> Result<()> {
    let url = grant_url(&config.domain, &config.app_id)?;
    show_qr(
        &format!(
            "Scan with Feishu to give {} what the bridge uses:",
            config.app_id
        ),
        &url,
    )?;
    eprintln!(
        "It asks for: {}; event {}; callback {}.",
        SCOPES.join(", "),
        EVENTS.join(", "),
        CALLBACKS.join(", ")
    );
    eprintln!("Restart the bridge once Feishu says the change is live.");
    Ok(())
}

async fn post(http: &reqwest::Client, accounts: &str, form: &[(&str, &str)]) -> Result<Value> {
    let response = http
        .post(format!("{accounts}{REGISTRATION}"))
        .form(form)
        .send()
        .await
        .context("Feishu app registration")?;
    let status = response.status();
    response
        .json()
        .await
        .with_context(|| format!("Feishu app registration: HTTP {status}, no JSON"))
}

/// Writes the settings readable by their owner only, and never over a file
/// that is already there.
fn write_config(path: &Path, app_id: &str, secret: &str, owner: &str, domain: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let text = format!(
        "# Written by `feishu-bridge setup`. Holds the app secret: keep it private.\n\
         app_id = {}\napp_secret = {}\nowner_open_id = {}\ndomain = {}\n",
        toml_string(app_id),
        toml_string(secret),
        toml_string(owner),
        toml_string(domain),
    );
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("creating {}", path.display()))?;
    file.write_all(text.as_bytes())?;
    Ok(())
}

fn toml_string(value: &str) -> String {
    toml::Value::String(value.to_string()).to_string()
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;

    #[test]
    fn addons_decode_to_what_the_bridge_uses() {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded_addons().unwrap())
            .unwrap();
        let mut json = String::new();
        flate2::read::GzDecoder::new(bytes.as_slice())
            .read_to_string(&mut json)
            .unwrap();
        let addons: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(addons["scopes"]["tenant"][1], "im:message:send_as_bot");
        assert_eq!(addons["scopes"]["user"], json!([]));
        assert_eq!(
            addons["events"]["items"]["tenant"][0],
            "im.message.receive_v1"
        );
        assert_eq!(addons["callbacks"]["items"][0], "card.action.trigger");
    }

    #[test]
    fn the_scan_url_keeps_feishus_own_query() {
        let url = scan_url("https://accounts.feishu.cn/page/x?user_code=AB-CD").unwrap();
        let url = reqwest::Url::parse(&url).unwrap();
        let pairs: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(pairs["user_code"], "AB-CD");
        assert_eq!(pairs["tp"], "sdk");
        assert!(!pairs["addons"].is_empty());
    }

    #[test]
    fn the_grant_url_names_the_app() {
        let url = grant_url("https://open.feishu.cn", "cli_1").unwrap();
        assert!(url.starts_with("https://open.feishu.cn/page/launcher?clientID=cli_1&addons="));
    }

    #[test]
    fn the_written_config_reads_back_and_stays_private() {
        let dir = std::env::temp_dir().join(format!("feishu-bridge-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = std::fs::remove_file(&path);
        write_config(
            &path,
            "cli_1",
            "se\"cret",
            "ou_me",
            "https://open.feishu.cn",
        )
        .unwrap();
        let config = crate::config::load(&path).unwrap();
        assert_eq!(config.app_secret, "se\"cret");
        assert_eq!(config.owner_open_id, "ou_me");
        assert!(
            write_config(&path, "cli_2", "s", "", "x").is_err(),
            "never over an existing file"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
