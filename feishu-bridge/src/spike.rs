//! `feishu-bridge spike`: connects to Feishu and answers the owner's
//! messages, to settle what the docs leave open before the bridge relies on
//! it. It touches no Herdr session and no agent.
//!
//! - Does a reply in a topic reach the bot without an @-mention?
//! - Does a thread reply in an ordinary group come back with a `thread_id`?
//! - Can the bot, as a plain member, put a reaction under a message?
//! - Do card button clicks arrive over the long connection?

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::config::Config;
use crate::lark::api::Api;
use crate::lark::content;
use crate::lark::event::{self, Event, MessageEvent, Text};
use crate::lark::ws::{self, Handler};
use crate::router::{self, Command, Route};

/// Message ids remembered against repeated pushes.
const REMEMBERED: usize = 2048;

struct Pushes {
    owner: String,
    queue: mpsc::UnboundedSender<MessageEvent>,
    seen: Mutex<(HashSet<String>, VecDeque<String>)>,
}

impl Pushes {
    /// True the first time a message id comes by.
    fn first_time(&self, id: &str) -> bool {
        let mut seen = self.seen.lock().unwrap();
        if !seen.0.insert(id.to_string()) {
            return false;
        }
        seen.1.push_back(id.to_string());
        if seen.1.len() > REMEMBERED
            && let Some(old) = seen.1.pop_front()
        {
            seen.0.remove(&old);
        }
        true
    }
}

impl Handler for Pushes {
    fn handle(&self, payload: &[u8]) -> Option<Value> {
        match event::parse(payload) {
            Err(error) => {
                warn!("unreadable push: {error:#}");
                None
            }
            Ok(Event::Message(message)) => {
                if self.first_time(&message.message_id) {
                    let _ = self.queue.send(message);
                } else {
                    info!("push repeated for {}; ignored", message.message_id);
                }
                None
            }
            Ok(Event::CardAction(click)) => {
                let who = click.operator_open_id.as_deref().unwrap_or("?");
                let mine = !self.owner.is_empty() && who == self.owner;
                info!(
                    "card click from {who} ({}) on {:?}: {}",
                    if mine { "owner" } else { "not the owner" },
                    click.message_id,
                    click.value
                );
                let (kind, content) = if mine {
                    ("success", "Spike: the click reached the bridge")
                } else {
                    ("warning", "Only the bridge's owner can use this")
                };
                Some(json!({ "toast": { "type": kind, "content": content } }))
            }
            Ok(Event::Other(kind)) => {
                info!("push of type {kind}; not used");
                None
            }
        }
    }
}

pub async fn run(config: Config) -> Result<()> {
    let api = Arc::new(Api::new(&config)?);
    if config.owner_open_id.is_empty() {
        info!("owner_open_id is not set: messages are only logged with their sender's open_id");
    }

    // Connect first: the console may want a connected client before it
    // saves the long-connection setting. Messages wait in the queue.
    let (queue, mut messages) = mpsc::unbounded_channel();
    let pushes = Arc::new(Pushes {
        owner: config.owner_open_id.clone(),
        queue,
        seen: Mutex::new((HashSet::new(), VecDeque::new())),
    });
    tokio::spawn(ws::run(api.clone(), pushes));

    let bot = loop {
        match api.bot_open_id().await {
            Ok(id) => break id,
            Err(error) => {
                warn!("bot info: {error:#}; trying again in 30s");
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            }
        }
    };
    info!("bot open_id {bot}");

    while let Some(message) = messages.recv().await {
        if let Err(error) = on_message(&api, &bot, &config.owner_open_id, &message).await {
            warn!("message {}: {error:#}", message.message_id);
        }
    }
    Ok(())
}

async fn on_message(api: &Api, bot: &str, owner: &str, m: &MessageEvent) -> Result<()> {
    let from = m.sender_open_id.as_deref().unwrap_or("?");
    let mentions_bot = m.mentions(bot);
    if owner.is_empty() {
        info!(
            "message from {from} in {} (mentions the bot: {mentions_bot})",
            m.chat_id
        );
        return Ok(());
    }
    if from != owner {
        info!("dropped a message from {from} (mentions the bot: {mentions_bot})");
        return Ok(());
    }
    info!(
        "owner message {}: chat {} ({}), type {}, thread {:?}, root {:?}, parent {:?}, mentions the bot: {mentions_bot}",
        m.message_id, m.chat_id, m.chat_type, m.message_type, m.thread_id, m.root_id, m.parent_id
    );
    // In a topic-mode group even a topic's first message may carry a
    // thread id; only a reply has a root.
    let in_topic = m.root_id.is_some();
    if !in_topic && !mentions_bot {
        info!("not a reply in a topic and not addressed to the bot; left alone");
        return Ok(());
    }

    match api.react(&m.message_id, "THUMBSUP").await {
        Ok(id) => info!("reaction {id} added"),
        Err(error) => warn!("reaction failed: {error:#}"),
    }

    let read = match m.text(bot) {
        Text::Plain(text) => match router::route(&text) {
            Route::Agent(text) => format!("Would go to the agent:\n\n{}", fenced(text)),
            Route::Bridge(Command::Unknown(word)) => format!("Unknown bridge command `//{word}`."),
            Route::Bridge(Command::Help) => Command::ALL
                .iter()
                .map(|(name, what)| format!("- `//{name}` {what}"))
                .collect::<Vec<_>>()
                .join("\n"),
            Route::Bridge(command) => format!("Bridge command `{command:?}`."),
        },
        Text::Unsupported(kind) => format!("A {kind} message: nothing the agent can take."),
    };
    let ids = format!(
        "| type | thread | root | mentions the bot |\n| --- | --- | --- | --- |\n| `{}` | `{}` | `{}` | {mentions_bot} |",
        m.message_type,
        m.thread_id.as_deref().unwrap_or("none"),
        m.root_id.as_deref().unwrap_or("none")
    );
    // Feishu takes a uuid of up to 50 characters.
    let uuid: String = format!("spike-{}", m.message_id).chars().take(50).collect();

    let sent = if !in_topic {
        let card = content::card(vec![
            content::markdown(&format!("**Spike** {read}\n\n{ids}")),
            content::tappable(
                "A line that opens (tap it) <font color='grey'>›</font>",
                json!({ "spike": "line" }),
            ),
            content::markdown("Reply in this topic **without @**, then press the button."),
            content::callback_button("Test the button", json!({ "spike": "click" })),
        ]);
        api.reply(&m.message_id, "interactive", &card, true, Some(&uuid))
            .await?
    } else {
        let markdown = format!("**Spike** {read}\n\n{ids}");
        api.reply(
            &m.message_id,
            "post",
            &content::markdown_post(&markdown),
            true,
            Some(&uuid),
        )
        .await?
    };
    info!(
        "replied {} in thread {:?} (root {:?})",
        sent.message_id, sent.thread_id, sent.root_id
    );
    Ok(())
}

/// `text` as a fenced code block, with a fence longer than any run of
/// backticks inside it.
fn fenced(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}\n{text}\n{fence}")
}

#[cfg(test)]
mod tests {
    use super::fenced;

    #[test]
    fn a_fence_outlasts_the_backticks_inside() {
        assert_eq!(fenced("hi"), "```\nhi\n```");
        assert_eq!(fenced("a ```b``` c"), "````\na ```b``` c\n````");
    }
}
