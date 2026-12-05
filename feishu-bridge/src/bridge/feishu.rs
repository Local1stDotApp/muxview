//! What the bridge sends to Feishu, behind a trait so scenarios can run
//! without it. Every message goes into a topic, as a reply in its thread.

use std::future::Future;

use anyhow::Result;
use serde_json::{Value, json};
use tracing::warn;

use crate::lark::api::{Api, Fetched, Sent};
use crate::lark::content;

pub trait Feishu: Send + Sync {
    /// Answers `message_id` in its topic, opening one if it has none.
    /// `uuid` (50 characters at most) makes a retried call send only once.
    fn reply(
        &self,
        message_id: &str,
        msg_type: &str,
        content: &Value,
        uuid: &str,
    ) -> impl Future<Output = Result<Sent>> + Send;
    /// Reads a message in a chat the bot is in: the one a message quotes.
    fn message(&self, message_id: &str) -> impl Future<Output = Result<Fetched>> + Send;
    /// Every message in a topic, oldest first.
    fn thread(&self, thread_id: &str) -> impl Future<Output = Result<Vec<Fetched>>> + Send;
    /// The people in a chat, as (`open_id`, name).
    fn members(&self, chat_id: &str) -> impl Future<Output = Result<Vec<(String, String)>>> + Send;
    fn react(&self, message_id: &str, emoji: &str) -> impl Future<Output = Result<String>> + Send;
    fn unreact(
        &self,
        message_id: &str,
        reaction_id: &str,
    ) -> impl Future<Output = Result<()>> + Send;
    /// Puts `card` in place of a card the bot sent, where it stands.
    fn patch(&self, message_id: &str, card: &Value) -> impl Future<Output = Result<()>> + Send;
    /// Takes back a message the bot sent.
    fn recall(&self, message_id: &str) -> impl Future<Output = Result<()>> + Send;
    /// Makes a card entity (CardKit) of `card`, to send once and then change
    /// as often as it needs; returns its id.
    fn create_card(&self, card: &Value) -> impl Future<Output = Result<String>> + Send;
    /// Puts `card` in place of a card entity's content. `sequence` rises
    /// with every change to the same card.
    fn update_card(
        &self,
        card_id: &str,
        card: &Value,
        sequence: u64,
    ) -> impl Future<Output = Result<()>> + Send;
    /// Changes a card entity's `config` (its streaming mode).
    fn card_settings(
        &self,
        card_id: &str,
        config: &Value,
        sequence: u64,
    ) -> impl Future<Output = Result<()>> + Send;
}

impl<T: Feishu> Feishu for std::sync::Arc<T> {
    async fn reply(
        &self,
        message_id: &str,
        msg_type: &str,
        content: &Value,
        uuid: &str,
    ) -> Result<Sent> {
        T::reply(self, message_id, msg_type, content, uuid).await
    }

    async fn message(&self, message_id: &str) -> Result<Fetched> {
        T::message(self, message_id).await
    }

    async fn thread(&self, thread_id: &str) -> Result<Vec<Fetched>> {
        T::thread(self, thread_id).await
    }

    async fn members(&self, chat_id: &str) -> Result<Vec<(String, String)>> {
        T::members(self, chat_id).await
    }

    async fn react(&self, message_id: &str, emoji: &str) -> Result<String> {
        T::react(self, message_id, emoji).await
    }

    async fn unreact(&self, message_id: &str, reaction_id: &str) -> Result<()> {
        T::unreact(self, message_id, reaction_id).await
    }

    async fn patch(&self, message_id: &str, card: &Value) -> Result<()> {
        T::patch(self, message_id, card).await
    }

    async fn recall(&self, message_id: &str) -> Result<()> {
        T::recall(self, message_id).await
    }

    async fn create_card(&self, card: &Value) -> Result<String> {
        T::create_card(self, card).await
    }

    async fn update_card(&self, card_id: &str, card: &Value, sequence: u64) -> Result<()> {
        T::update_card(self, card_id, card, sequence).await
    }

    async fn card_settings(&self, card_id: &str, config: &Value, sequence: u64) -> Result<()> {
        T::card_settings(self, card_id, config, sequence).await
    }
}

/// Notes the topic each reply lands in, by the message it answers (always
/// a topic's root), so the bridge finds a topic by its thread whichever
/// reply opened it. Feishu may root a topic opened under a quoting reply
/// at the quoted message rather than at the @-mention.
pub struct Threads<F> {
    inner: F,
    seen: std::sync::Mutex<Vec<(String, String)>>,
}

impl<F> Threads<F> {
    pub fn new(inner: F) -> Self {
        Threads {
            inner,
            seen: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The (root, thread) pairs noted since the last call.
    pub fn take_seen(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

impl<F: Feishu> Feishu for Threads<F> {
    async fn reply(
        &self,
        message_id: &str,
        msg_type: &str,
        content: &Value,
        uuid: &str,
    ) -> Result<Sent> {
        let sent = self
            .inner
            .reply(message_id, msg_type, content, uuid)
            .await?;
        if let Some(thread) = &sent.thread_id {
            self.seen
                .lock()
                .unwrap()
                .push((message_id.to_string(), thread.clone()));
        }
        Ok(sent)
    }

    async fn message(&self, message_id: &str) -> Result<Fetched> {
        self.inner.message(message_id).await
    }

    async fn thread(&self, thread_id: &str) -> Result<Vec<Fetched>> {
        self.inner.thread(thread_id).await
    }

    async fn members(&self, chat_id: &str) -> Result<Vec<(String, String)>> {
        self.inner.members(chat_id).await
    }

    async fn react(&self, message_id: &str, emoji: &str) -> Result<String> {
        self.inner.react(message_id, emoji).await
    }

    async fn unreact(&self, message_id: &str, reaction_id: &str) -> Result<()> {
        self.inner.unreact(message_id, reaction_id).await
    }

    async fn patch(&self, message_id: &str, card: &Value) -> Result<()> {
        self.inner.patch(message_id, card).await
    }

    async fn recall(&self, message_id: &str) -> Result<()> {
        self.inner.recall(message_id).await
    }

    async fn create_card(&self, card: &Value) -> Result<String> {
        self.inner.create_card(card).await
    }

    async fn update_card(&self, card_id: &str, card: &Value, sequence: u64) -> Result<()> {
        self.inner.update_card(card_id, card, sequence).await
    }

    async fn card_settings(&self, card_id: &str, config: &Value, sequence: u64) -> Result<()> {
        self.inner.card_settings(card_id, config, sequence).await
    }
}

impl Feishu for Api {
    async fn reply(
        &self,
        message_id: &str,
        msg_type: &str,
        content: &Value,
        uuid: &str,
    ) -> Result<Sent> {
        Api::reply(self, message_id, msg_type, content, true, Some(uuid)).await
    }

    async fn message(&self, message_id: &str) -> Result<Fetched> {
        Api::message(self, message_id).await
    }

    async fn thread(&self, thread_id: &str) -> Result<Vec<Fetched>> {
        Api::thread(self, thread_id).await
    }

    async fn members(&self, chat_id: &str) -> Result<Vec<(String, String)>> {
        Api::members(self, chat_id).await
    }

    async fn react(&self, message_id: &str, emoji: &str) -> Result<String> {
        Api::react(self, message_id, emoji).await
    }

    async fn unreact(&self, message_id: &str, reaction_id: &str) -> Result<()> {
        Api::unreact(self, message_id, reaction_id).await
    }

    async fn patch(&self, message_id: &str, card: &Value) -> Result<()> {
        Api::patch_card(self, message_id, card).await
    }

    async fn recall(&self, message_id: &str) -> Result<()> {
        Api::recall(self, message_id).await
    }

    async fn create_card(&self, card: &Value) -> Result<String> {
        Api::create_card(self, card).await
    }

    async fn update_card(&self, card_id: &str, card: &Value, sequence: u64) -> Result<()> {
        Api::update_card(self, card_id, card, sequence).await
    }

    async fn card_settings(&self, card_id: &str, config: &Value, sequence: u64) -> Result<()> {
        Api::card_settings(self, card_id, config, sequence).await
    }
}

/// The marks the bridge puts under the owner's messages. A mark is there
/// only so the owner does not wait on silence: there is none for "done",
/// because the answer that follows says that itself.
pub mod mark {
    /// Heard, and on its way to the agent. Taken off once an answer stands
    /// in the topic.
    pub const ON_ITS_WAY: &str = "OnIt";
    /// It did not reach the agent; a reply in the topic says why.
    pub const FAILED: &str = "CrossMark";
}

/// A uuid Feishu takes (50 characters at most) for the `part`th message
/// about `what` in a topic.
pub fn uuid(root: &str, what: &str, part: usize) -> String {
    let tail: String = root
        .chars()
        .rev()
        .take(20)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let what: String = what.chars().take(20).collect();
    format!("{tail}-{what}-{part}").chars().take(50).collect()
}

/// Posts Markdown into a topic as a rich-text `post`, or as plain text if
/// Feishu refuses that.
pub async fn post_markdown<F: Feishu>(
    feishu: &F,
    root: &str,
    markdown: &str,
    uuid: &str,
) -> Result<Sent> {
    match feishu
        .reply(root, "post", &content::markdown_post(markdown), uuid)
        .await
    {
        Ok(sent) => Ok(sent),
        Err(error) => {
            warn!("post refused ({error:#}); sending it as text");
            let text: String = markdown.chars().take(40_000).collect();
            feishu
                .reply(root, "text", &json!({ "text": text }), &format!("{uuid}t"))
                .await
        }
    }
}

/// Posts a card into a topic; if Feishu refuses it, the same words as a
/// `post`, then as text. Nothing is dropped without a trace.
pub async fn post_card<F: Feishu>(
    feishu: &F,
    root: &str,
    card: &Value,
    markdown: &str,
    uuid: &str,
) -> Result<Sent> {
    match feishu.reply(root, "interactive", card, uuid).await {
        Ok(sent) => Ok(sent),
        Err(error) => {
            warn!("card refused ({error:#}); sending it as a post");
            post_markdown(feishu, root, markdown, &format!("{uuid}p")).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_fit_and_differ() {
        let root = "om_x100b0123456789abcdef0123456789a";
        let a = uuid(root, "turn-12", 0);
        let b = uuid(root, "turn-12", 1);
        assert!(a.len() <= 50 && a != b);
        assert!(a.contains("0123456789a"));
    }
}
