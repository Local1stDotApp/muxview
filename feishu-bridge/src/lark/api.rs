//! Feishu's REST API, as far as the bridge uses it.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::config::Config;

/// A tenant token is renewed this long before it runs out.
const TOKEN_MARGIN: Duration = Duration::from_secs(5 * 60);

pub struct Api {
    http: reqwest::Client,
    domain: String,
    app_id: String,
    app_secret: String,
    token: Mutex<Option<(String, Instant)>>,
}

/// What the long-connection endpoint hands out.
#[derive(Debug, Clone, Deserialize)]
pub struct Endpoint {
    #[serde(rename = "URL")]
    pub url: String,
    #[serde(rename = "ClientConfig", default)]
    pub client_config: ClientConfig,
}

/// Timings the server sets for the long connection, in seconds.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct ClientConfig {
    #[serde(rename = "PingInterval", default)]
    pub ping_interval: u64,
}

/// A message the bot sent.
#[derive(Debug, Clone, Deserialize)]
pub struct Sent {
    pub message_id: String,
    #[serde(default)]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub root_id: Option<String>,
}

/// A message read back by its id: what another message quotes.
#[derive(Debug, Clone, PartialEq)]
pub struct Fetched {
    pub message_id: String,
    /// Who sent it: an `open_id` for a person, an app id for a bot.
    pub sender_id: String,
    /// `user` or `app`.
    pub sender_type: String,
    /// When it was sent, in milliseconds.
    pub create_time: u64,
    pub msg_type: String,
    /// Its content, as the JSON string Feishu keeps.
    pub content: String,
    pub mentions: Vec<crate::lark::event::Mention>,
    /// Taken back by its sender; the content then only says so.
    pub deleted: bool,
}

impl Fetched {
    /// From one of `GET /im/v1/messages`'s items.
    fn from_item(item: &Value) -> Fetched {
        let mentions = item["mentions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| crate::lark::event::Mention {
                key: m["key"].as_str().unwrap_or_default().to_string(),
                open_id: m["id"].as_str().map(str::to_string),
                name: m["name"].as_str().unwrap_or_default().to_string(),
            })
            .collect();
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        Fetched {
            message_id: text(&item["message_id"]),
            sender_id: text(&item["sender"]["id"]),
            sender_type: text(&item["sender"]["sender_type"]),
            create_time: item["create_time"]
                .as_str()
                .and_then(|t| t.parse().ok())
                .unwrap_or_default(),
            msg_type: item["msg_type"].as_str().unwrap_or_default().to_string(),
            content: item["body"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            mentions,
            deleted: item["deleted"].as_bool().unwrap_or(false),
        }
    }
}

impl Api {
    pub fn new(config: &Config) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("xfiles-feishu-bridge/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Api {
            http,
            domain: config.domain.trim_end_matches('/').to_string(),
            app_id: config.app_id.clone(),
            app_secret: config.app_secret.clone(),
            token: Mutex::new(None),
        })
    }

    /// The address of a new long connection.
    pub async fn ws_endpoint(&self) -> Result<Endpoint> {
        let body = json!({ "AppID": self.app_id, "AppSecret": self.app_secret });
        let reply: Value = self
            .http
            .post(format!("{}/callback/ws/endpoint", self.domain))
            .header("locale", "zh")
            .json(&body)
            .send()
            .await
            .context("asking for a long connection")?
            .json()
            .await
            .context("reading the long-connection endpoint")?;
        check(&reply).context("long-connection endpoint")?;
        serde_json::from_value(reply["data"].clone()).context("long-connection endpoint")
    }

    async fn token(&self) -> Result<String> {
        let mut cached = self.token.lock().await;
        if let Some((token, until)) = cached.as_ref()
            && Instant::now() + TOKEN_MARGIN < *until
        {
            return Ok(token.clone());
        }
        let reply: Value = self
            .http
            .post(format!(
                "{}/open-apis/auth/v3/tenant_access_token/internal",
                self.domain
            ))
            .json(&json!({ "app_id": self.app_id, "app_secret": self.app_secret }))
            .send()
            .await
            .context("asking for a tenant token")?
            .json()
            .await?;
        check(&reply).context("tenant token")?;
        let token = reply["tenant_access_token"]
            .as_str()
            .ok_or_else(|| anyhow!("tenant token missing"))?
            .to_string();
        let lifetime = Duration::from_secs(reply["expire"].as_u64().unwrap_or(7200));
        *cached = Some((token.clone(), Instant::now() + lifetime));
        Ok(token)
    }

    /// Calls `path` and returns the whole reply once its `code` says it worked.
    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value> {
        let token = self.token().await?;
        let mut request = self
            .http
            .request(method.clone(), format!("{}{}", self.domain, path))
            .bearer_auth(token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request
            .send()
            .await
            .with_context(|| format!("{method} {path}"))?;
        let status = response.status();
        let reply: Value = response
            .json()
            .await
            .with_context(|| format!("{method} {path}: HTTP {status}, no JSON"))?;
        check(&reply).with_context(|| format!("{method} {path}"))?;
        Ok(reply)
    }

    /// The bot's own open_id: how a message that @-mentions it is told apart.
    pub async fn bot_open_id(&self) -> Result<String> {
        let reply = self
            .call(reqwest::Method::GET, "/open-apis/bot/v3/info", None)
            .await?;
        reply["bot"]["open_id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| anyhow!("bot info has no open_id"))
    }

    /// Answers `message_id`; in its thread (opening one) when `in_thread`.
    /// `uuid` makes a retried call send the message only once.
    pub async fn reply(
        &self,
        message_id: &str,
        msg_type: &str,
        content: &Value,
        in_thread: bool,
        uuid: Option<&str>,
    ) -> Result<Sent> {
        let mut body = json!({
            "msg_type": msg_type,
            "content": content.to_string(),
            "reply_in_thread": in_thread,
        });
        if let Some(uuid) = uuid {
            body["uuid"] = json!(uuid);
        }
        let path = format!("/open-apis/im/v1/messages/{message_id}/reply");
        let reply = self.call(reqwest::Method::POST, &path, Some(body)).await?;
        Ok(serde_json::from_value(reply["data"].clone())?)
    }

    /// A message in a chat the bot is in, by its id (the app's
    /// `im:message.group_msg` covers other people's messages too).
    pub async fn message(&self, message_id: &str) -> Result<Fetched> {
        let path = format!("/open-apis/im/v1/messages/{message_id}");
        let reply = self.call(reqwest::Method::GET, &path, None).await?;
        let item = reply["data"]["items"]
            .get(0)
            .ok_or_else(|| anyhow!("Feishu has no message {message_id}"))?;
        Ok(Fetched::from_item(item))
    }

    /// Every message in a topic (thread), oldest first.
    pub async fn thread(&self, thread_id: &str) -> Result<Vec<Fetched>> {
        let mut messages = Vec::new();
        let mut page: Option<String> = None;
        // 50 a page; a topic longer than 2,000 messages keeps its start.
        for _ in 0..40 {
            let mut path = format!(
                "/open-apis/im/v1/messages?container_id_type=thread&container_id={thread_id}&sort_type=ByCreateTimeAsc&page_size=50"
            );
            if let Some(token) = &page {
                path.push_str(&format!("&page_token={token}"));
            }
            let reply = self.call(reqwest::Method::GET, &path, None).await?;
            let data = &reply["data"];
            messages.extend(
                data["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(Fetched::from_item),
            );
            page = data["page_token"].as_str().map(str::to_string);
            if !data["has_more"].as_bool().unwrap_or(false) || page.is_none() {
                break;
            }
        }
        Ok(messages)
    }

    /// The people in a chat, as (`open_id`, name); needs
    /// `im:chat.members:read`.
    pub async fn members(&self, chat_id: &str) -> Result<Vec<(String, String)>> {
        let mut members = Vec::new();
        let mut page: Option<String> = None;
        for _ in 0..50 {
            let mut path = format!(
                "/open-apis/im/v1/chats/{chat_id}/members?member_id_type=open_id&page_size=100"
            );
            if let Some(token) = &page {
                path.push_str(&format!("&page_token={token}"));
            }
            let reply = self.call(reqwest::Method::GET, &path, None).await?;
            let data = &reply["data"];
            for member in data["items"].as_array().into_iter().flatten() {
                if let (Some(id), Some(name)) =
                    (member["member_id"].as_str(), member["name"].as_str())
                {
                    members.push((id.to_string(), name.to_string()));
                }
            }
            page = data["page_token"].as_str().map(str::to_string);
            if !data["has_more"].as_bool().unwrap_or(false) || page.is_none() {
                break;
            }
        }
        Ok(members)
    }

    /// Puts an emoji under a message; returns the reaction's id.
    pub async fn react(&self, message_id: &str, emoji: &str) -> Result<String> {
        let path = format!("/open-apis/im/v1/messages/{message_id}/reactions");
        let body = json!({ "reaction_type": { "emoji_type": emoji } });
        let reply = self.call(reqwest::Method::POST, &path, Some(body)).await?;
        reply["data"]["reaction_id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| anyhow!("reaction has no id"))
    }

    pub async fn unreact(&self, message_id: &str, reaction_id: &str) -> Result<()> {
        let path = format!("/open-apis/im/v1/messages/{message_id}/reactions/{reaction_id}");
        self.call(reqwest::Method::DELETE, &path, None).await?;
        Ok(())
    }

    /// Replaces a card the app sent (within 14 days; 5 updates a second at
    /// most per message). The card's `config.update_multi` must be true.
    pub async fn patch_card(&self, message_id: &str, card: &Value) -> Result<()> {
        let path = format!("/open-apis/im/v1/messages/{message_id}");
        let body = json!({ "content": card.to_string() });
        self.call(reqwest::Method::PATCH, &path, Some(body)).await?;
        Ok(())
    }

    /// Makes a card entity of a JSON 2.0 card (needs `cardkit:card:write`).
    pub async fn create_card(&self, card: &Value) -> Result<String> {
        let body = json!({ "type": "card_json", "data": card.to_string() });
        let reply = self
            .call(
                reqwest::Method::POST,
                "/open-apis/cardkit/v1/cards",
                Some(body),
            )
            .await?;
        reply["data"]["card_id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| anyhow!("card entity has no id"))
    }

    /// Replaces a card entity's whole content.
    pub async fn update_card(&self, card_id: &str, card: &Value, sequence: u64) -> Result<()> {
        let path = format!("/open-apis/cardkit/v1/cards/{card_id}");
        let body = json!({
            "card": { "type": "card_json", "data": card.to_string() },
            "sequence": sequence,
        });
        self.call(reqwest::Method::PUT, &path, Some(body)).await?;
        Ok(())
    }

    /// Changes a card entity's `config`.
    pub async fn card_settings(&self, card_id: &str, config: &Value, sequence: u64) -> Result<()> {
        let path = format!("/open-apis/cardkit/v1/cards/{card_id}/settings");
        let body = json!({
            "settings": json!({ "config": config }).to_string(),
            "sequence": sequence,
        });
        self.call(reqwest::Method::PATCH, &path, Some(body)).await?;
        Ok(())
    }

    /// Takes back a message the app sent.
    pub async fn recall(&self, message_id: &str) -> Result<()> {
        let path = format!("/open-apis/im/v1/messages/{message_id}");
        self.call(reqwest::Method::DELETE, &path, None).await?;
        Ok(())
    }
}

/// Feishu answers `{"code": 0, …}` when a call worked, and a code and a
/// message otherwise, often with HTTP 200.
fn check(reply: &Value) -> Result<()> {
    match reply["code"].as_i64() {
        Some(0) => Ok(()),
        Some(code) => bail!(
            "Feishu error {code}: {}",
            reply["msg"].as_str().unwrap_or("")
        ),
        None => bail!("unexpected reply: {reply}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_endpoint() {
        let data = json!({
            "URL": "wss://example.invalid/ws?device_id=1&service_id=2",
            "ClientConfig": { "ReconnectCount": -1, "ReconnectInterval": 120, "ReconnectNonce": 30, "PingInterval": 120 }
        });
        let endpoint: Endpoint = serde_json::from_value(data).unwrap();
        assert!(endpoint.url.ends_with("service_id=2"));
        assert_eq!(endpoint.client_config.ping_interval, 120);
    }

    #[test]
    fn reads_a_fetched_message() {
        // As `GET /im/v1/messages/{id}` returned one (2026-11-20).
        let item = json!({
            "message_id": "om_1", "msg_type": "text", "deleted": false, "create_time": "1795163694000",
            "body": { "content": "{\"text\":\"@_user_1 ship it?\"}" },
            "mentions": [{ "key": "@_user_1", "id": "ou_ann", "id_type": "open_id", "name": "Ann" }],
            "sender": { "id": "ou_ann", "id_type": "open_id", "sender_type": "user" }
        });
        let fetched = Fetched::from_item(&item);
        assert_eq!(fetched.msg_type, "text");
        assert_eq!(fetched.sender_id, "ou_ann");
        assert_eq!(fetched.sender_type, "user");
        assert_eq!(fetched.create_time, 1_795_163_694_000);
        assert_eq!(fetched.mentions[0].open_id.as_deref(), Some("ou_ann"));
        assert!(!fetched.deleted);
        let recalled = json!({ "msg_type": "text", "deleted": true,
            "body": { "content": "This message was recalled" } });
        assert!(Fetched::from_item(&recalled).deleted);
    }

    #[test]
    fn checks_the_code() {
        assert!(check(&json!({ "code": 0 })).is_ok());
        let error = check(&json!({ "code": 230002, "msg": "bot not in chat" })).unwrap_err();
        assert!(error.to_string().contains("230002"));
        assert!(check(&json!({})).is_err());
    }
}
