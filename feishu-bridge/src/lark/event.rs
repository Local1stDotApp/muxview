//! The pushes the bridge reads: a message (`im.message.receive_v1`) and a
//! card button (`card.action.trigger`).

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Message(MessageEvent),
    CardAction(CardAction),
    /// Anything else the app is subscribed to, by its type.
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageEvent {
    pub message_id: String,
    pub chat_id: String,
    pub chat_type: String,
    /// Set when the message sits in a topic.
    pub thread_id: Option<String>,
    pub root_id: Option<String>,
    pub parent_id: Option<String>,
    pub message_type: String,
    /// The message's content, as the JSON string Feishu sends.
    pub content: String,
    pub mentions: Vec<Mention>,
    pub sender_open_id: Option<String>,
    pub sender_type: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mention {
    /// How the mention is written in the content, e.g. `@_user_1`.
    pub key: String,
    pub open_id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardAction {
    pub operator_open_id: Option<String>,
    /// The `value` the button carries.
    pub value: Value,
    pub message_id: Option<String>,
    pub chat_id: Option<String>,
}

/// What a message gives the agent.
#[derive(Debug, Clone, PartialEq)]
pub enum Text {
    Plain(String),
    /// A kind of message that carries no text the agent can take: an image,
    /// a file, a sticker. The kind is named, to say so in the chat.
    Unsupported(String),
}

pub fn parse(payload: &[u8]) -> Result<Event> {
    let envelope: Envelope = serde_json::from_slice(payload).context("push is not JSON")?;
    let kind = envelope.header.event_type;
    match kind.as_str() {
        "im.message.receive_v1" => {
            let raw: RawReceive =
                serde_json::from_value(envelope.event).context("message event")?;
            Ok(Event::Message(raw.into()))
        }
        "card.action.trigger" => {
            let raw: RawCard = serde_json::from_value(envelope.event).context("card event")?;
            Ok(Event::CardAction(CardAction {
                operator_open_id: raw.operator.and_then(|o| o.open_id),
                value: raw.action.map(|a| a.value).unwrap_or(Value::Null),
                message_id: raw.context.as_ref().and_then(|c| c.open_message_id.clone()),
                chat_id: raw.context.and_then(|c| c.open_chat_id),
            }))
        }
        _ => Ok(Event::Other(kind)),
    }
}

impl MessageEvent {
    pub fn mentions(&self, open_id: &str) -> bool {
        self.mentions
            .iter()
            .any(|m| m.open_id.as_deref() == Some(open_id))
    }

    /// The person's words, as plain text. The bot's own mention is how the
    /// message was addressed and goes; other mentions read `@Name`, as the
    /// person typed them. Leading and trailing blanks go too.
    pub fn text(&self, bot_open_id: &str) -> Text {
        text_of(
            &self.message_type,
            &self.content,
            &self.mentions,
            bot_open_id,
        )
    }

    /// The message this one quotes (Feishu's reply), if any. `topic` is the
    /// root of the topic it sits in: every message in a topic names the
    /// topic's root as its parent, so only another parent is a quote.
    pub fn quoted(&self, topic: Option<&str>) -> Option<String> {
        let parent = self.parent_id.as_deref()?;
        let plain_in_topic =
            topic.is_some_and(|root| parent == root || self.root_id.as_deref() == Some(parent));
        (!plain_in_topic).then(|| parent.to_string())
    }
}

/// A message's words as plain text, however it reached the bridge (pushed,
/// or fetched as the message another one quotes).
pub fn text_of(message_type: &str, content: &str, mentions: &[Mention], bot_open_id: &str) -> Text {
    let content: Value = serde_json::from_str(content).unwrap_or(Value::Null);
    let mention = |key: &str| -> String {
        match mentions.iter().find(|m| m.key == key) {
            Some(m) if m.open_id.as_deref() == Some(bot_open_id) => String::new(),
            Some(m) => format!("@{}", m.name),
            None => key.to_string(),
        }
    };
    let text = match message_type {
        "text" => {
            let mut text = content["text"].as_str().unwrap_or_default().to_string();
            // Longest keys first: `@_user_10` before `@_user_1`.
            let mut keys: Vec<&str> = mentions.iter().map(|m| m.key.as_str()).collect();
            keys.sort_by_key(|k| std::cmp::Reverse(k.len()));
            for key in keys {
                text = text.replace(key, &mention(key));
            }
            text
        }
        "post" => match post_text(&content, &mention, false) {
            Some(text) => text,
            None => return Text::Unsupported("post with images or files".into()),
        },
        "interactive" => match card_text(&content) {
            Some(text) => text,
            None => return Text::Unsupported("card".into()),
        },
        other => return Text::Unsupported(other.to_string()),
    };
    Text::Plain(tidy(&text))
}

/// A card as Feishu hands it back when the message is fetched: its title
/// and its words, row by row. None when Feishu gives only its "upgrade your
/// client" stand-in, as it does for a JSON 2.0 card.
fn card_text(content: &Value) -> Option<String> {
    let mut lines = Vec::new();
    if let Some(title) = content["title"].as_str().filter(|t| !t.trim().is_empty()) {
        lines.push(title.to_string());
    }
    for row in content["elements"].as_array().into_iter().flatten() {
        let line: String = row
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|element| match element["tag"].as_str() {
                Some("img") => None,
                _ => element["text"].as_str(),
            })
            .collect();
        if !line.trim().is_empty() {
            lines.push(line);
        }
    }
    let text = lines.join("\n");
    let stand_in = text.contains("请升级至最新版本客户端")
        || text
            .to_lowercase()
            .contains("upgrade to the latest version");
    (!text.trim().is_empty() && !stand_in).then_some(text)
}

/// A message as it reads in a discussion handed to the agent: its words,
/// with an image, a file or anything else without words named in brackets
/// where it stood, since the agent cannot see it (`[image]`).
pub fn context_text(
    message_type: &str,
    content: &str,
    mentions: &[Mention],
    bot_open_id: &str,
) -> String {
    match text_of(message_type, content, mentions, bot_open_id) {
        Text::Plain(text) => text,
        Text::Unsupported(_) if message_type == "post" => {
            let content: Value = serde_json::from_str(content).unwrap_or(Value::Null);
            let mention = |key: &str| -> String {
                match mentions.iter().find(|m| m.key == key) {
                    Some(m) if m.open_id.as_deref() == Some(bot_open_id) => String::new(),
                    Some(m) => format!("@{}", m.name),
                    None => key.to_string(),
                }
            };
            tidy(&post_text(&content, &mention, true).unwrap_or_default())
        }
        Text::Unsupported(kind) => format!("[{kind}]"),
    }
}

/// A rich-text message as plain text: its title, then one line per
/// paragraph. None when it holds an image or a file the agent cannot take,
/// unless `named`: then each is named in brackets where it stood.
fn post_text(content: &Value, mention: &dyn Fn(&str) -> String, named: bool) -> Option<String> {
    // A sent post may be wrapped in its language (`zh_cn`); a received one is not.
    let post = if content.get("content").is_some() {
        content
    } else {
        content.as_object()?.values().next()?
    };
    let mut lines = Vec::new();
    if let Some(title) = post["title"].as_str().filter(|t| !t.is_empty()) {
        lines.push(title.to_string());
    }
    for paragraph in post["content"].as_array().into_iter().flatten() {
        let mut line = String::new();
        for element in paragraph.as_array().into_iter().flatten() {
            let text = element["text"].as_str().unwrap_or_default();
            match element["tag"].as_str().unwrap_or_default() {
                "text" | "md" => line.push_str(text),
                "a" => line.push_str(if text.is_empty() {
                    element["href"].as_str().unwrap_or_default()
                } else {
                    text
                }),
                "at" => line.push_str(&mention(element["user_id"].as_str().unwrap_or_default())),
                "code_block" => {
                    let language = element["language"]
                        .as_str()
                        .unwrap_or_default()
                        .to_lowercase();
                    line.push_str(&format!(
                        "```{language}\n{}\n```",
                        text.trim_end_matches('\n')
                    ));
                }
                "emotion" => line.push_str(&format!(
                    "[{}]",
                    element["emoji_type"].as_str().unwrap_or_default()
                )),
                "hr" => line.push_str("---"),
                "img" if named => line.push_str("[image]"),
                "media" if named => line.push_str("[video]"),
                "file" if named => line.push_str("[file]"),
                "img" | "media" | "file" => return None,
                _ => line.push_str(text),
            }
        }
        lines.push(line);
    }
    Some(lines.join("\n"))
}

/// Without the blanks a removed mention leaves at either end.
fn tidy(text: &str) -> String {
    text.trim().to_string()
}

#[derive(Deserialize)]
struct Envelope {
    header: EnvelopeHeader,
    #[serde(default)]
    event: Value,
}

#[derive(Deserialize)]
struct EnvelopeHeader {
    event_type: String,
}

#[derive(Deserialize)]
struct RawReceive {
    sender: RawSender,
    message: RawMessage,
}

#[derive(Deserialize)]
struct RawSender {
    #[serde(default)]
    sender_id: Option<RawIds>,
    #[serde(default)]
    sender_type: String,
}

#[derive(Deserialize, Default)]
struct RawIds {
    #[serde(default)]
    open_id: Option<String>,
}

#[derive(Deserialize)]
struct RawMessage {
    message_id: String,
    chat_id: String,
    #[serde(default)]
    chat_type: String,
    #[serde(default)]
    thread_id: Option<String>,
    #[serde(default)]
    root_id: Option<String>,
    #[serde(default)]
    parent_id: Option<String>,
    message_type: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    mentions: Vec<RawMention>,
}

#[derive(Deserialize)]
struct RawMention {
    key: String,
    #[serde(default)]
    id: RawIds,
    #[serde(default)]
    name: String,
}

impl From<RawReceive> for MessageEvent {
    fn from(raw: RawReceive) -> Self {
        let empty = |s: Option<String>| s.filter(|s| !s.is_empty());
        MessageEvent {
            message_id: raw.message.message_id,
            chat_id: raw.message.chat_id,
            chat_type: raw.message.chat_type,
            thread_id: empty(raw.message.thread_id),
            root_id: empty(raw.message.root_id),
            parent_id: empty(raw.message.parent_id),
            message_type: raw.message.message_type,
            content: raw.message.content,
            mentions: raw
                .message
                .mentions
                .into_iter()
                .map(|m| Mention {
                    key: m.key,
                    open_id: m.id.open_id,
                    name: m.name,
                })
                .collect(),
            sender_open_id: raw.sender.sender_id.and_then(|ids| ids.open_id),
            sender_type: raw.sender.sender_type,
        }
    }
}

#[derive(Deserialize)]
struct RawCard {
    #[serde(default)]
    operator: Option<RawIds>,
    #[serde(default)]
    action: Option<RawAction>,
    #[serde(default)]
    context: Option<RawCardContext>,
}

#[derive(Deserialize)]
struct RawAction {
    #[serde(default)]
    value: Value,
}

#[derive(Deserialize)]
struct RawCardContext {
    #[serde(default)]
    open_message_id: Option<String>,
    #[serde(default)]
    open_chat_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const BOT: &str = "ou_bot";

    fn message(message_type: &str, content: Value, mentions: Value) -> Vec<u8> {
        json!({
            "schema": "2.0",
            "header": { "event_id": "e1", "event_type": "im.message.receive_v1" },
            "event": {
                "sender": { "sender_id": { "open_id": "ou_me" }, "sender_type": "user" },
                "message": {
                    "message_id": "om_1", "root_id": "", "parent_id": "", "thread_id": "",
                    "chat_id": "oc_1", "chat_type": "group",
                    "message_type": message_type, "content": content.to_string(),
                    "mentions": mentions
                }
            }
        })
        .to_string()
        .into_bytes()
    }

    fn parsed(payload: &[u8]) -> MessageEvent {
        match parse(payload).unwrap() {
            Event::Message(m) => m,
            other => panic!("not a message: {other:?}"),
        }
    }

    #[test]
    fn drops_the_bot_mention_and_keeps_the_rest() {
        let mentions = json!([
            { "key": "@_user_1", "id": { "open_id": BOT }, "name": "Bridge" },
            { "key": "@_user_2", "id": { "open_id": "ou_ann" }, "name": "Ann" },
        ]);
        let m = parsed(&message(
            "text",
            json!({ "text": "@_user_1 ask @_user_2 about /model" }),
            mentions,
        ));
        assert!(m.mentions(BOT));
        assert_eq!(m.sender_open_id.as_deref(), Some("ou_me"));
        assert_eq!(m.thread_id, None, "an empty id is no id");
        assert_eq!(m.text(BOT), Text::Plain("ask @Ann about /model".into()));
    }

    #[test]
    fn a_tenth_mention_is_not_read_as_the_first() {
        let mentions = json!([
            { "key": "@_user_1", "id": { "open_id": "ou_a" }, "name": "A" },
            { "key": "@_user_10", "id": { "open_id": "ou_j" }, "name": "J" },
        ]);
        let m = parsed(&message(
            "text",
            json!({ "text": "@_user_10 and @_user_1" }),
            mentions,
        ));
        assert_eq!(m.text(BOT), Text::Plain("@J and @A".into()));
    }

    #[test]
    fn reads_a_post_line_by_line() {
        let content = json!({
            "title": "",
            "content": [
                [ { "tag": "at", "user_id": "@_user_1" }, { "tag": "text", "text": " fix the build" } ],
                [ { "tag": "code_block", "language": "Rust", "text": "fn main() {}\n" } ],
                [ { "tag": "a", "href": "https://example.com", "text": "" } ]
            ]
        });
        let mentions = json!([{ "key": "@_user_1", "id": { "open_id": BOT }, "name": "Bridge" }]);
        let m = parsed(&message("post", content, mentions));
        assert_eq!(
            m.text(BOT),
            Text::Plain("fix the build\n```rust\nfn main() {}\n```\nhttps://example.com".into())
        );
    }

    #[test]
    fn an_image_is_not_text() {
        let m = parsed(&message(
            "image",
            json!({ "image_key": "img_1" }),
            json!([]),
        ));
        assert_eq!(m.text(BOT), Text::Unsupported("image".into()));
        let post = json!({ "title": "", "content": [[ { "tag": "img", "image_key": "img_1" } ]] });
        assert!(matches!(
            parsed(&message("post", post, json!([]))).text(BOT),
            Text::Unsupported(_)
        ));
    }

    #[test]
    fn only_another_parent_in_a_topic_is_a_quote() {
        let mut m = parsed(&message("text", json!({ "text": "hi" }), json!([])));
        assert_eq!(m.quoted(None), None);
        m.parent_id = Some("om_ann".into());
        m.root_id = Some("om_ann".into());
        assert_eq!(
            m.quoted(None).as_deref(),
            Some("om_ann"),
            "a reply in the chat"
        );
        assert_eq!(m.quoted(Some("om_topic")), None, "the root it sits under");
        m.parent_id = Some("om_topic".into());
        assert_eq!(m.quoted(Some("om_topic")), None);
        m.parent_id = Some("om_card".into());
        assert_eq!(m.quoted(Some("om_topic")).as_deref(), Some("om_card"));
    }

    #[test]
    fn reads_a_fetched_card_unless_feishu_gives_a_stand_in() {
        let old = json!({ "title": "CI", "elements": [[
            { "tag": "text", "text": "build " }, { "tag": "text", "text": "failed" }
        ]] });
        assert_eq!(
            text_of("interactive", &old.to_string(), &[], BOT),
            Text::Plain("CI\nbuild failed".into())
        );
        let stand_in = json!({ "title": null, "elements": [[
            { "tag": "img", "image_key": "img_1" },
            { "tag": "text", "text": "请升级至最新版本客户端，以查看内容" },
            { "tag": "text", "text": "" }
        ]] });
        assert_eq!(
            text_of("interactive", &stand_in.to_string(), &[], BOT),
            Text::Unsupported("card".into())
        );
    }

    #[test]
    fn a_discussion_names_what_it_cannot_show() {
        let post = json!({ "title": "", "content": [[
            { "tag": "text", "text": "see " }, { "tag": "img", "image_key": "img_1" }
        ]] });
        assert_eq!(
            context_text("post", &post.to_string(), &[], BOT),
            "see [image]"
        );
        assert_eq!(context_text("image", "{}", &[], BOT), "[image]");
        assert_eq!(
            context_text("text", &json!({ "text": "hi" }).to_string(), &[], BOT),
            "hi"
        );
    }

    #[test]
    fn reads_a_card_click() {
        let payload = json!({
            "schema": "2.0",
            "header": { "event_type": "card.action.trigger" },
            "event": {
                "operator": { "open_id": "ou_me" },
                "action": { "value": { "do": "continue" }, "tag": "button" },
                "context": { "open_message_id": "om_9", "open_chat_id": "oc_1" }
            }
        });
        let Event::CardAction(click) = parse(payload.to_string().as_bytes()).unwrap() else {
            panic!()
        };
        assert_eq!(click.operator_open_id.as_deref(), Some("ou_me"));
        assert_eq!(click.value["do"], "continue");
        assert_eq!(click.message_id.as_deref(), Some("om_9"));
    }

    #[test]
    fn other_events_are_named() {
        let payload =
            json!({ "header": { "event_type": "im.chat.member.bot.added_v1" }, "event": {} });
        assert_eq!(
            parse(payload.to_string().as_bytes()).unwrap(),
            Event::Other("im.chat.member.bot.added_v1".into())
        );
    }
}
